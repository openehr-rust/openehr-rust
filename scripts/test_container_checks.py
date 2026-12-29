"""Offline controls for container findings 08–10."""
import hashlib
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest

from container_checks import archive_identity, check_runtime, check_scan, verify_bundle


class ContainerPolicy(unittest.TestCase):
    def setUp(self):
        self.bom = {"metadata": {"component": {"name": "service", "version": "1"}},
                    "components": [{"name": "example", "version": "1"}]}
        self.package = {"Name": "example", "Version": "1"}
        self.result = {"Packages": [self.package, {"Name": "service", "Version": "1"}], "Vulnerabilities": []}
        self.kev = {"count": 1, "vulnerabilities": [{"cveID": "CVE-2026-1234"}]}
        self.image = {"Results": [{"Target": "usr/share/doc/openehr-axa/Cargo.lock",
                                   "Packages": [dict(self.package), {"Name": "service", "Version": "1"},
                                                {"Name": "other-target", "Version": "2"}]}]}
        self.inventory = ""

    def scan(self):
        build = {("example", "1"), ("service", "1")}
        check_scan(self.bom, {"Results": [self.result]}, self.image, self.kev,
                   self.inventory, build, build | {("other-target", "2")})

    def test_image_scan_covers_the_lockfile_independently(self):
        self.scan()
        report = self.image["Results"][0]
        report["Packages"][-1]["Version"] = "1"
        with self.assertRaisesRegex(ValueError, "unscanned image packages.*other-target"):
            self.scan()
        report["Packages"][-1]["Version"] = "2"
        report["Target"] = "other/Cargo.lock"
        with self.assertRaisesRegex(ValueError, "unscanned image packages"):
            self.scan()
        self.image["Results"].clear()
        with self.assertRaisesRegex(ValueError, "unscanned image packages"):
            self.scan()

    def test_coverage_uses_identity(self):
        self.scan()
        self.package["Version"] = "2"
        with self.assertRaisesRegex(ValueError, "unscanned"):
            self.scan()
        self.bom["components"][0]["version"] = "2"
        with self.assertRaisesRegex(ValueError, "missing from SBOM"):
            self.scan()

    def test_root_component_must_be_scanned_too(self):
        self.result["Packages"].pop()
        with self.assertRaisesRegex(ValueError, "unscanned"):
            self.scan()

    def test_kev_overrides_severity_fix_and_exception(self):
        vuln = {"VulnerabilityID": "GHSA-example", "Severity": "MEDIUM", "PkgName": "example",
                "References": ["https://example.org/CVE-2026-1234"]}
        self.image["Results"].append({"Vulnerabilities": [vuln]})
        self.inventory = "## Vulnerability exception register\n| GHSA-example | example | reason | owner | plan | 2999-01-01 |"
        for severity in ["MEDIUM", "HIGH"]:
            vuln["Severity"] = severity
            with self.assertRaisesRegex(ValueError, "known exploited"):
                self.scan()
        vuln.update(References=[], FixedVersion="2")
        self.scan()
        self.inventory = ""
        with self.assertRaisesRegex(ValueError, "fix available"):
            self.scan()
        self.kev["count"] = 2
        with self.assertRaisesRegex(ValueError, "invalid CISA"):
            self.scan()

    def test_runtime(self):
        host = dict(CapDrop=["CAP_SETUID"], ReadonlyRootfs=True, Privileged=False,
                    SecurityOpt=["no-new-privileges"], PidsLimit=64, Memory=268435456,
                    CpuPeriod=100000, CpuQuota=100000, Tmpfs={"/tmp": "rw,nosuid,nodev,noexec,size=64m"},
                    PortBindings={"5150/tcp": [{"HostIp": "127.0.0.1", "HostPort": "5151"}]})
        info = dict(HostConfig=host, Config={"User": "65532:65532"}, EffectiveCaps=[], BoundingCaps=[])
        check_runtime(info, "5151")
        for key, value in dict(CapDrop=[], ReadonlyRootfs=False, Privileged=True, SecurityOpt=[],
                               PidsLimit=0, Memory=0, CpuQuota=0, Tmpfs={"/tmp": "rw"},
                               PortBindings={}).items():
            with self.subTest(key=key), self.assertRaises(ValueError):
                check_runtime(dict(info, HostConfig=dict(host, **{key: value})), "5151")

    def test_bundle_binds_image_id_and_digest(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            archive = root / "openehr-axa.oci.tar"
            sbom = root / "openehr-axa.cdx.json"
            provenance = root / "openehr-axa.provenance.json"
            sbom.write_text("{}")
            manifest = json.dumps({"config": {"digest": "sha256:" + "a" * 64}}).encode()
            digest = hashlib.sha256(manifest).hexdigest()
            index = json.dumps({"manifests": [{"digest": "sha256:" + digest}]}).encode()
            with tarfile.open(archive, "w") as tar:
                for name, blob in [("index.json", index), ("blobs/sha256/" + digest, manifest)]:
                    entry = tarfile.TarInfo(name)
                    entry.size = len(blob)
                    tar.addfile(entry, io.BytesIO(blob))
            identity = archive_identity(archive)
            for image_id in (identity[0], "b" * 64):
                sums = {path.name: hashlib.sha256(path.read_bytes()).hexdigest() for path in (archive, sbom)}
                provenance.write_text(json.dumps({
                    "subject": [{"name": k, "digest": {"sha256": v}} for k, v in sums.items()],
                    "predicate": {"runDetails": {"imageId": image_id, "imageDigest": identity[1]}},
                }))
                sums[provenance.name] = hashlib.sha256(provenance.read_bytes()).hexdigest()
                (root / "release-manifest.sha256").write_text("".join(f"{v}  {k}\n" for k, v in sums.items()))
                if image_id == identity[0]:
                    self.assertEqual(verify_bundle(root), identity)
                else:
                    with self.assertRaisesRegex(ValueError, "OCI identity"):
                        verify_bundle(root)
            sbom.write_text("changed")
            with self.assertRaisesRegex(ValueError, "digest mismatch"):
                verify_bundle(root)


if __name__ == "__main__":
    unittest.main()
