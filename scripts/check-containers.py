#!/usr/bin/env python3
"""Static policy checker for containerization with Podman (`W0.43`).

Validates every container recipe, image pin list, compose file, devcontainer,
workflow, and container-backed verification script against
`spec/containerization-with-podman/index.md`.

Run from the repository root:

    python3 scripts/check-containers.py
    python3 scripts/check-containers.py --self-test
"""

from __future__ import annotations

import datetime
import json
import os
import pathlib
import re
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent

FORBIDDEN_PATTERNS: list[tuple[re.Pattern[str], str]] = [
    (re.compile(r"\bdocker\.io\b", re.IGNORECASE), "Docker Hub registry reference"),
    (re.compile(r"\bindex\.docker\.io\b", re.IGNORECASE), "Docker Hub index reference"),
    (re.compile(r"\bregistry-1\.docker\.io\b", re.IGNORECASE), "Docker Hub v2 registry reference"),
    (re.compile(r"\bgcr\.io\b", re.IGNORECASE), "Google Container Registry reference"),
    (re.compile(r"\bmirror\.gcr\.io\b", re.IGNORECASE), "Google registry mirror reference"),
    (re.compile(r"\b[a-z0-9-]+-docker\.pkg\.dev\b", re.IGNORECASE), "Google Artifact Registry reference"),
    (re.compile(r"\bdl\.google\.com\b", re.IGNORECASE), "Google download endpoint reference"),
    (re.compile(r"\bstorage\.googleapis\.com\b", re.IGNORECASE), "Google Cloud Storage endpoint reference"),
    (re.compile(r"\bdocker-in-docker\b", re.IGNORECASE), "Docker-in-Docker feature or tool reference"),
    (re.compile(r"\bdocker\.sock\b", re.IGNORECASE), "Docker engine socket reference"),
    (re.compile(r"privileged\s*:\s*true", re.IGNORECASE), "privileged container setting"),
    (re.compile(r"--privileged\b", re.IGNORECASE), "privileged container flag"),
    (re.compile(r"podman\.sock\s*:", re.IGNORECASE), "host podman socket mount"),
]

DIGEST_REF = re.compile(
    r"^[a-z0-9.-]+(?::[0-9]+)?/[a-z0-9._/-]+(?::[a-zA-Z0-9._-]+)?@sha256:[0-9a-f]{64}$"
)
NUMERIC_NONROOT_USER = re.compile(r"^([1-9][0-9]*):([1-9][0-9]*)$")
SECRET_NAME = re.compile(r"(PASSWORD|SECRET|PRIVATE_KEY|TOKEN|API_KEY)", re.IGNORECASE)


def _strip_comments(text: str, is_jsonc: bool = False) -> str:
    """Removes comments so policy checks judge active configuration lines."""
    lines: list[str] = []
    for line in text.splitlines():
        stripped = line.lstrip()
        if is_jsonc and stripped.startswith("//"):
            continue
        if not is_jsonc and stripped.startswith("#"):
            continue
        lines.append(line)
    return "\n".join(lines)


def _active_files(root: pathlib.Path) -> list[pathlib.Path]:
    """Derives the full set of active container, compose, workflow, and script files."""
    files: set[pathlib.Path] = set()
    for candidate in (
        root / "Containerfile",
        root / "compose.yaml",
        root / ".containerignore",
        root / ".devcontainer/devcontainer.json",
        root / "containers/images.sh",
        root / "bin/verify-containers",
        root / "openehr-store/scripts/verify-schema.sh",
        root / "openehr-postgresql/scripts/verify-store.sh",
    ):
        if candidate.is_file():
            files.add(candidate)
    for pattern in ("bin/verify-*", "*/scripts/verify-*.sh", "containers/**/Containerfile", ".github/workflows/*.yml", ".github/workflows/*.yaml"):
        for path in root.glob(pattern):
            if path.is_file():
                files.add(path)
    return sorted(files)


def _check_forbidden_files(root: pathlib.Path) -> list[str]:
    errors: list[str] = []
    pruned = {".git", "target", "node_modules", ".svelte-kit", "build"}
    forbidden = {"Dockerfile", ".dockerignore"}
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = [d for d in dirnames if d not in pruned]
        for name in filenames:
            if name in forbidden:
                rel = pathlib.Path(dirpath, name).relative_to(root).as_posix()
                errors.append(f"forbidden Docker file present: {rel}")
    return errors


def _check_forbidden_references(root: pathlib.Path) -> list[str]:
    errors: list[str] = []
    for path in _active_files(root):
        rel = path.relative_to(root).as_posix()
        text = path.read_text(encoding="utf-8")
        cleaned = _strip_comments(text, is_jsonc=path.suffix == ".json")
        for lineno, line in enumerate(cleaned.splitlines(), 1):
            # Only a standalone loopback block in the verifier is exempt.
            if rel == "bin/verify-containers" and re.fullmatch(
                r"\s*--add-host [a-z0-9.-]+:127\.0\.0\.1\s*", line
            ):
                continue
            for pattern, desc in FORBIDDEN_PATTERNS:
                if pattern.search(line):
                    errors.append(f"{rel}:{lineno}: forbidden {desc}: {line.strip()}")
    return errors


def _check_containerfile_pins(path: pathlib.Path, rel: str, inventory: str, is_service: bool) -> list[str]:
    errors: list[str] = []
    lines = path.read_text(encoding="utf-8").splitlines()
    stages: set[str] = set()
    final_from: str | None = None
    final_user: str | None = None
    final_entrypoint: str | None = None

    for idx, raw in enumerate(lines):
        stripped = raw.strip()
        if not stripped or stripped.startswith("#"):
            continue
        m_from = re.match(r"^FROM\s+(?:--platform=\S+\s+)?(\S+)(?:\s+AS\s+(\S+))?$", stripped, re.IGNORECASE)
        if m_from:
            image, alias = m_from.group(1), m_from.group(2)
            final_from = image
            final_user = None
            final_entrypoint = None
            if image != "scratch" and image not in stages:
                if not DIGEST_REF.match(image):
                    errors.append(f"{rel}:{idx + 1}: external FROM is not fully qualified and SHA-256 pinned: {image}")
                prev = lines[idx - 1].strip() if idx > 0 else ""
                if not re.match(r"^#\s*version:\s*\S+", prev, re.IGNORECASE):
                    errors.append(f"{rel}:{idx + 1}: external FROM must have an immediately preceding `# version: ...` comment")
                if image not in inventory:
                    errors.append(f"{rel}:{idx + 1}: external image missing from inventory.md: {image}")
            if alias:
                stages.add(alias)
            continue

        m_user = re.match(r"^USER\s+(\S+)$", stripped, re.IGNORECASE)
        if m_user:
            final_user = m_user.group(1)
            continue

        m_ep = re.match(r"^ENTRYPOINT\s+(.+)$", stripped, re.IGNORECASE)
        if m_ep:
            final_entrypoint = m_ep.group(1).strip()
            continue

        m_arg_env = re.match(r"^(?:ARG|ENV)\s+([A-Za-z_][A-Za-z0-9_]*)", stripped, re.IGNORECASE)
        if m_arg_env and SECRET_NAME.search(m_arg_env.group(1)):
            errors.append(f"{rel}:{idx + 1}: potential secret in ARG/ENV: {m_arg_env.group(1)}")

    if final_from is None:
        errors.append(f"{rel}: no FROM instruction found")
        return errors

    if is_service and final_from != "scratch":
        errors.append(f"{rel}: final runtime stage must be `FROM scratch`, found `{final_from}`")

    if final_user is None or not NUMERIC_NONROOT_USER.match(final_user):
        errors.append(f"{rel}: final stage must set explicit numeric non-root `USER uid:gid`, found `{final_user}`")

    if final_entrypoint is None or not (final_entrypoint.startswith("[") and final_entrypoint.endswith("]")):
        errors.append(f"{rel}: final stage must use executable-form JSON array ENTRYPOINT, found `{final_entrypoint}`")
    elif is_service:
        try:
            argv = json.loads(final_entrypoint)
            if not isinstance(argv, list) or not argv or not str(argv[0]).startswith("/"):
                errors.append(f"{rel}: service ENTRYPOINT must use an absolute executable path: {final_entrypoint}")
        except json.JSONDecodeError as exc:
            errors.append(f"{rel}: invalid JSON array in ENTRYPOINT: {exc}")

    return errors


def _check_images_sh(root: pathlib.Path, inventory: str) -> list[str]:
    errors: list[str] = []
    path = root / "containers/images.sh"
    if not path.is_file():
        return ["missing containers/images.sh"]
    lines = path.read_text(encoding="utf-8").splitlines()
    values: dict[str, str] = {}
    for lineno, line in enumerate(lines, 1):
        m = re.match(r'^([A-Z0-9_]+)="([^"]*)"$', line.strip())
        if m:
            values[m.group(1)] = m.group(2)
            key, val = m.group(1), m.group(2)
            if key.endswith("_IMAGE") or "_IMAGE_" in key and not key.endswith("_VERSION"):
                if not DIGEST_REF.match(val):
                    errors.append(f"containers/images.sh:{lineno}: {key} is not fully qualified and SHA-256 pinned: {val}")
                if val not in inventory:
                    errors.append(f"containers/images.sh:{lineno}: {key} missing from inventory.md: {val}")
    for key in sorted(values):
        if key.endswith("_IMAGE") or ("_IMAGE_" in key and not key.endswith("_VERSION")):
            version_key = f"{key}_VERSION"
            if not values.get(version_key):
                errors.append(f"containers/images.sh: missing non-empty {version_key} for {key}")
    return errors


def _check_compose(root: pathlib.Path) -> list[str]:
    path = root / "compose.yaml"
    if not path.is_file():
        return ["missing compose.yaml"]
    text = _strip_comments(path.read_text(encoding="utf-8"))
    errors: list[str] = []
    requirements = [
        (r'user:\s*["\']?[1-9][0-9]*:[1-9][0-9]*["\']?', "explicit numeric non-root `user`"),
        (r"read_only:\s*true", "`read_only: true`"),
        (r"cap_drop:\s*\n(?:\s*-\s*ALL\b)|\bcap_drop:\s*\[\s*[\"']?ALL[\"']?\s*\]", "`cap_drop: [ALL]`"),
        (r"no-new-privileges:true", "`security_opt: [no-new-privileges:true]`"),
        (r"tmpfs:", "`tmpfs` writable scratch mount"),
        (r"cpus:", "`cpus` resource limit"),
        (r"mem_limit:", "`mem_limit` resource limit"),
        (r"pids_limit:", "`pids_limit` resource limit"),
        (r"127\.0\.0\.1", "loopback default port binding (`127.0.0.1`)"),
    ]
    for pattern, label in requirements:
        if not re.search(pattern, text, re.MULTILINE):
            errors.append(f"compose.yaml: missing {label}")
    if re.search(r'^\s*-\s*["\']?[0-9]+:[0-9]+["\']?\s*$', text, re.MULTILINE):
        errors.append("compose.yaml: port published on all interfaces instead of loopback")
    return errors


def _check_containerignore(root: pathlib.Path) -> list[str]:
    path = root / ".containerignore"
    if not path.is_file():
        return ["missing .containerignore"]
    lines = {ln.strip() for ln in _strip_comments(path.read_text(encoding="utf-8")).splitlines() if ln.strip()}
    errors: list[str] = []
    for required in ("**/target/", ".git/", ".env", "*.key", "*.pem"):
        if required not in lines:
            errors.append(f".containerignore: missing exclusion `{required}`")
    return errors


def _check_exceptions(inventory: str, today: datetime.date) -> list[str]:
    errors: list[str] = []
    marker = "## Vulnerability exception register"
    if marker not in inventory:
        return ["spec/containerization-with-podman/inventory.md: missing Vulnerability exception register section"]
    section = inventory.split(marker, 1)[1].split("\n## ", 1)[0]
    for raw in section.splitlines():
        line = raw.strip()
        if not line.startswith("|"):
            continue
        cells = [c.strip() for c in line.strip("|").split("|")]
        if len(cells) < 6:
            continue
        if cells[0] in ("Advisory / CVE", "---") or all(set(c) <= {"-", " "} for c in cells):
            continue
        if cells[0].lower() in ("none", "*(none)*"):
            continue
        for idx, name in enumerate(("Advisory / CVE", "Package", "Reason", "Owner", "Mitigation", "Expires")):
            if not cells[idx]:
                errors.append(f"inventory.md exception row missing {name}: {line}")
        try:
            expires = datetime.date.fromisoformat(cells[5])
            if expires <= today:
                errors.append(f"inventory.md exception expired ({cells[5]} <= {today}): {cells[0]}")
        except ValueError:
            errors.append(f"inventory.md exception has invalid ISO-8601 expiry date `{cells[5]}`: {cells[0]}")
    return errors


def check_repo(root: pathlib.Path, today: datetime.date | None = None) -> list[str]:
    today = today or datetime.date.today()
    inv_path = root / "spec/containerization-with-podman/inventory.md"
    if not inv_path.is_file():
        return ["missing spec/containerization-with-podman/inventory.md"]
    inventory = inv_path.read_text(encoding="utf-8")

    errors: list[str] = []
    errors.extend(_check_forbidden_files(root))
    errors.extend(_check_forbidden_references(root))
    errors.extend(_check_images_sh(root, inventory))
    errors.extend(_check_compose(root))
    errors.extend(_check_containerignore(root))
    errors.extend(_check_exceptions(inventory, today))

    service_cf = root / "Containerfile"
    if service_cf.is_file():
        errors.extend(_check_containerfile_pins(service_cf, "Containerfile", inventory, is_service=True))
    else:
        errors.append("missing Containerfile")

    for cf in sorted(root.glob("containers/**/Containerfile")):
        rel = cf.relative_to(root).as_posix()
        errors.extend(_check_containerfile_pins(cf, rel, inventory, is_service=False))

    return errors


def _self_test() -> int:
    """Negative controls (`db:T11.10`): every check must reject synthetic defects."""
    cases: list[tuple[str, callable]] = []

    def make_valid(base: pathlib.Path) -> None:
        pin = "registry.fedoraproject.org/fedora:43@sha256:" + "a" * 64
        (base / "spec/containerization-with-podman").mkdir(parents=True)
        (base / "containers").mkdir(parents=True)
        (base / "bin").mkdir()
        (base / "bin/verify-containers").write_text("    --add-host docker.io:127.0.0.1\n")
        (base / ".devcontainer").mkdir(parents=True)
        (base / "spec/containerization-with-podman/inventory.md").write_text(
            f"# Inv\n{pin}\n\n## Vulnerability exception register\n"
            "| Advisory / CVE | Package | Reason | Owner | Mitigation | Expires |\n"
            "| --- | --- | --- | --- | --- | --- |\n"
        )
        (base / "containers/images.sh").write_text(
            f'BUILDER_IMAGE="{pin}"\nBUILDER_IMAGE_VERSION="Fedora 43"\n'
        )
        (base / "Containerfile").write_text(
            f"# version: Fedora 43\nFROM {pin} AS builder\n"
            "FROM scratch AS runtime\nUSER 65532:65532\n"
            'ENTRYPOINT ["/usr/local/bin/app"]\n'
        )
        (base / "compose.yaml").write_text(
            "services:\n  app:\n    user: \"65532:65532\"\n    read_only: true\n"
            "    cap_drop:\n      - ALL\n    security_opt:\n      - no-new-privileges:true\n"
            "    tmpfs:\n      - /tmp\n    cpus: 1\n    mem_limit: 256m\n    pids_limit: 64\n"
            '    ports:\n      - "127.0.0.1:5150:5150"\n'
        )
        (base / ".containerignore").write_text("**/target/\n.git/\n.env\n*.key\n*.pem\n")
        (base / ".devcontainer/devcontainer.json").write_text('{"name":"test"}\n')

    def expect_fail(name: str, mutate, needle: str) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = pathlib.Path(tmp)
            make_valid(base)
            mutate(base)
            errs = check_repo(base, today=datetime.date(2026, 12, 26))
            if not any(needle in e for e in errs):
                raise AssertionError(f"self-test `{name}` failed to detect `{needle}`; got: {errs}")

    # Baseline valid repo must pass cleanly.
    with tempfile.TemporaryDirectory() as tmp:
        base = pathlib.Path(tmp)
        make_valid(base)
        errs = check_repo(base, today=datetime.date(2026, 12, 26))
        if errs:
            raise AssertionError(f"self-test baseline failed: {errs}")

    expect_fail("verifier", lambda b: (b / "bin/verify-containers").write_text(
        "podman pull docker.io/library/alpine\n"), "Docker Hub")
    expect_fail("dockerignore", lambda b: (b / ".dockerignore").write_text("target/\n"), ".dockerignore")
    expect_fail("docker.io", lambda b: (b / "compose.yaml").write_text(
        (b / "compose.yaml").read_text() + "    image: docker.io/library/alpine\n"), "Docker Hub")
    expect_fail("gcr.io", lambda b: (b / ".devcontainer/devcontainer.json").write_text(
        '{"image":"gcr.io/distroless/static"}\n'), "Google Container Registry")
    expect_fail("dind", lambda b: (b / ".devcontainer/devcontainer.json").write_text(
        '{"features":{"ghcr.io/devcontainers/features/docker-in-docker:2":{}}}\n'), "Docker-in-Docker")
    expect_fail("unpinned_from", lambda b: (b / "Containerfile").write_text(
        "# version: Fedora 43\nFROM registry.fedoraproject.org/fedora:43 AS builder\n"
        'FROM scratch AS runtime\nUSER 65532:65532\nENTRYPOINT ["/app"]\n'), "SHA-256 pinned")
    expect_fail("non_scratch", lambda b: (b / "Containerfile").write_text(
        "# version: Fedora 43\nFROM registry.fedoraproject.org/fedora:43@sha256:" + "a" * 64 + " AS runtime\n"
        'USER 65532:65532\nENTRYPOINT ["/app"]\n'), "FROM scratch")
    expect_fail("root_user", lambda b: (b / "Containerfile").write_text(
        "# version: Fedora 43\nFROM registry.fedoraproject.org/fedora:43@sha256:" + "a" * 64 + " AS builder\n"
        'FROM scratch AS runtime\nUSER 0:0\nENTRYPOINT ["/app"]\n'), "numeric non-root")
    expect_fail("shell_entrypoint", lambda b: (b / "Containerfile").write_text(
        "# version: Fedora 43\nFROM registry.fedoraproject.org/fedora:43@sha256:" + "a" * 64 + " AS builder\n"
        "FROM scratch AS runtime\nUSER 65532:65532\nENTRYPOINT /app\n"), "JSON array ENTRYPOINT")
    expect_fail("wildcard_port", lambda b: (b / "compose.yaml").write_text(
        (b / "compose.yaml").read_text().replace("127.0.0.1:5150:5150", "5150:5150")), "all interfaces")
    expect_fail("expired_exception", lambda b: (b / "spec/containerization-with-podman/inventory.md").write_text(
        (b / "spec/containerization-with-podman/inventory.md").read_text()
        + "| CVE-2026-0001 | foo | test | me | none | 2026-01-01 |\n"), "expired")

    print("check-containers.py self-test: all checks passed")
    return 0


def main() -> int:
    if "--self-test" in sys.argv:
        return _self_test()
    errors = check_repo(ROOT)
    if errors:
        for err in errors:
            print(f"::error::{err}", file=sys.stderr)
        return 1
    files = _active_files(ROOT)
    print(f"container policy OK ({len(files)} active files checked against W0.43)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
