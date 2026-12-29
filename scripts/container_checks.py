"""Fail-closed checks for bin/verify-containers (W0.43)."""

import datetime
import hashlib
import json
from pathlib import Path
import re
import sys
import tarfile


def require(ok, message):
    if not ok:
        raise ValueError(message)


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def exceptions(inventory):
    active = set()
    section = inventory.partition("## Vulnerability exception register")[2].split("\n## ")[0]
    for line in section.splitlines():
        if not line.startswith("|"):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if cells[0].lower() in {"advisory / cve", "---", "none", "*(none)*"}:
            continue
        require(len(cells) == 6 and all(cells), "incomplete vulnerability exception")
        require(datetime.date.fromisoformat(cells[5]) > datetime.date.today(), "expired exception")
        active.add(tuple(cells[:2]))
    return active


def check_scan(bom, sbom, image, catalog, inventory, build, locked):
    # cargo-cyclonedx puts the root package in metadata. Trivy reports it
    # alongside dependencies. The lockfile fallback includes it in both.
    root = bom["metadata"]["component"]
    expected = {(c["name"], c["version"]) for c in bom["components"]}
    expected.add((root["name"], root["version"]))
    scanned = {(p["Name"], p["Version"]) for result in sbom["Results"]
               for p in result.get("Packages") or []}
    require(build and build <= expected, f"build packages missing from SBOM: {sorted(build - expected)}")
    require(expected <= scanned, f"unscanned SBOM components: {sorted(expected - scanned)}")
    in_image = {(p["Name"], p["Version"]) for result in image.get("Results") or []
                if result.get("Target", "").lstrip("/") == "usr/share/doc/openehr-axa/Cargo.lock"
                for p in result.get("Packages") or []}
    require(locked and locked <= in_image, f"unscanned image packages: {sorted(locked - in_image)}")
    known = {entry["cveID"] for entry in catalog["vulnerabilities"]}
    require(known and len(known) == catalog["count"] and
            all(re.fullmatch(r"CVE-\d{4}-\d{4,}", c) for c in known), "invalid CISA KEV catalog")
    allowed = exceptions(inventory)
    blocked = []
    for report in (sbom, image):
        for result in report.get("Results") or []:
            for vuln in result.get("Vulnerabilities") or []:
                vid, pkg = vuln["VulnerabilityID"], vuln["PkgName"]
                # Rust advisories may carry a GHSA ID and a CVE alias.
                aliases = set(re.findall(r"CVE-\d{4}-\d{4,}", json.dumps([
                    vid, vuln.get("Aliases"), vuln.get("References"), vuln.get("PrimaryURL")
                ])))
                if known & aliases or vuln.get("KnownExploited") is True:
                    blocked.append(f"{vid} in {pkg} (known exploited)")
                elif vuln["Severity"] in {"HIGH", "CRITICAL"}:
                    if vuln.get("FixedVersion") and (vid, pkg) not in allowed:
                        blocked.append(f"{vid} in {pkg} (fix available)")
                    else:
                        print(f"review {vid} in {pkg} ({vuln['Severity']})")
    require(not blocked, ", ".join(blocked))
    print(f"Verified {len(locked)} locked packages in the image scan and "
          f"{len(expected)} SBOM components, checked {len(known)} KEVs")


def check_runtime(info, port):
    host, config = info["HostConfig"], info["Config"]
    require(config["User"] == "65532:65532", "wrong service user")
    require(host["ReadonlyRootfs"] and not host["Privileged"], "unsafe root filesystem or privileges")
    require(host["CapDrop"] and not info["EffectiveCaps"] and not info["BoundingCaps"], "capabilities retained")
    require(any(v in ("no-new-privileges", "no-new-privileges:true") for v in host["SecurityOpt"]),
            "missing no-new-privileges")
    require(host["PidsLimit"] == 64 and host["Memory"] == 256 * 1024**2, "wrong PID or memory limit")
    require(host.get("NanoCpus") == 10**9 or
            0 < host["CpuQuota"] == host["CpuPeriod"], "wrong CPU limit")
    require({"rw", "nodev", "nosuid", "noexec", "size=64m"} <= set(host["Tmpfs"]["/tmp"].split(",")),
            "incorrect tmpfs options")
    require(host["PortBindings"] == {"5150/tcp": [{"HostIp": "127.0.0.1", "HostPort": port}]},
            "unexpected port exposure")


def archive_identity(archive):
    """Read the saved manifest digest. Saving can change layer compression."""
    with tarfile.open(archive) as tar:
        index = json.load(tar.extractfile("index.json"))
        entry, = index["manifests"]
        digest = entry["digest"]
        require(re.fullmatch(r"sha256:[0-9a-f]{64}", digest), "invalid manifest digest")
        blob = tar.extractfile("blobs/sha256/" + digest[7:]).read()
        require(hashlib.sha256(blob).hexdigest() == digest[7:], "manifest mismatch")
        image_id = json.loads(blob)["config"]["digest"]
        require(re.fullmatch(r"sha256:[0-9a-f]{64}", image_id), "invalid config digest")
        return image_id[7:], digest


def verify_bundle(root):
    """Call only after verifying the signature with a separate trust file."""
    names = {"openehr-axa.oci.tar", "openehr-axa.cdx.json", "openehr-axa.provenance.json"}
    hashes = {}
    for line in (root / "release-manifest.sha256").read_text().splitlines():
        digest, name = line.split("  ", 1)
        require(name in names and name not in hashes, "unexpected or duplicate artifact")
        with (root / name).open("rb") as stream:
            require(hashlib.file_digest(stream, "sha256").hexdigest() == digest, f"{name} digest mismatch")
        hashes[name] = digest
    require(names == hashes.keys(), "incomplete manifest")
    provenance = read(root / "openehr-axa.provenance.json")
    for name in ("openehr-axa.oci.tar", "openehr-axa.cdx.json"):
        require({"name": name, "digest": {"sha256": hashes[name]}} in provenance["subject"],
                f"{name} missing from signed provenance")
    details = provenance["predicate"]["runDetails"]
    identity = archive_identity(root / "openehr-axa.oci.tar")
    require(identity == (details["imageId"].removeprefix("sha256:"), details["imageDigest"]),
            "OCI identity differs from signed provenance")
    return identity


if __name__ == "__main__":
    mode, *args = sys.argv[1:]
    if mode == "runtime":
        check_runtime(json.load(sys.stdin)[0], args[0])
    elif mode == "scan":
        import tomllib
        bom, sbom, image, kev, inventory, packages, lock = args
        locked = {(p["name"], p["version"]) for p in tomllib.loads(Path(lock).read_text())["package"]}
        build = {tuple(line.split(" v", 1)) for line in Path(packages).read_text().splitlines()}
        check_scan(read(bom), read(sbom), read(image), read(kev), Path(inventory).read_text(), build, locked)
    elif mode == "archive":
        print(*archive_identity(args[0]))
    elif mode == "verify":
        print(*verify_bundle(Path(args[0])))
    else:
        sys.exit("unknown check")
