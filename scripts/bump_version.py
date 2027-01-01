#!/usr/bin/env python3
"""Single-Source-of-Truth (SSOT) version bumper and CI consistency checker
for PRISM Archiver.

Usage:
  python3 scripts/bump_version.py 1.1.0 --build 2
  python3 scripts/bump_version.py --check
  python3 scripts/bump_version.py --check --tag v1.1.0
"""

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

VERSION_FILE = ROOT / "VERSION"
PUBSPEC_FILE = ROOT / "pubspec.yaml"
CARGO_FILE = ROOT / "native" / "prism_archiver_core" / "Cargo.toml"
FFI_FILE = ROOT / "native" / "prism_archiver_core" / "src" / "ffi.rs"
DART_VER_FILE = ROOT / "lib" / "version" / "version_manager.dart"
README_FILE = ROOT / "README.md"

SEMVER_RE = re.compile(r"^\d+\.\d+\.\d+$")


def read_versions() -> dict[str, str]:
    results: dict[str, str] = {}

    results["VERSION"] = VERSION_FILE.read_text(encoding="utf-8").strip()

    pubspec = PUBSPEC_FILE.read_text(encoding="utf-8")
    m = re.search(r"^version:\s*([0-9]+\.[0-9]+\.[0-9]+)\+([0-9]+)", pubspec, re.M)
    if not m:
        raise ValueError("Could not find 'version: X.Y.Z+N' in pubspec.yaml")
    results["pubspec.yaml"] = m.group(1)
    results["pubspec.yaml(build)"] = m.group(2)

    cargo = CARGO_FILE.read_text(encoding="utf-8")
    m = re.search(r'^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"', cargo, re.M)
    if not m:
        raise ValueError("Could not find package version in native/prism_archiver_core/Cargo.toml")
    results["Cargo.toml"] = m.group(1)

    ffi = FFI_FILE.read_text(encoding="utf-8")
    m = re.search(r'PRISM Archiver Engine ([0-9]+\.[0-9]+\.[0-9]+)', ffi)
    if not m:
        raise ValueError("Could not find ENGINE_VERSION_CSTR in native/prism_archiver_core/src/ffi.rs")
    results["ffi.rs"] = m.group(1)

    dart = DART_VER_FILE.read_text(encoding="utf-8")
    m_v = re.search(r"static const String currentVersion = '([0-9]+\.[0-9]+\.[0-9]+)';", dart)
    m_b = re.search(r"static const int buildNumber = ([0-9]+);", dart)
    if not m_v or not m_b:
        raise ValueError("Could not find currentVersion/buildNumber in lib/version/version_manager.dart")
    results["version_manager.dart"] = m_v.group(1)
    results["version_manager.dart(build)"] = m_b.group(1)

    return results


def check_versions(expected_tag: str | None = None) -> int:
    vers = read_versions()
    canonical = vers["VERSION"]
    errors: list[str] = []

    for key in ("pubspec.yaml", "Cargo.toml", "ffi.rs", "version_manager.dart"):
        if vers[key] != canonical:
            errors.append(f"Mismatch in {key}: expected {canonical}, found {vers[key]}")

    if vers["pubspec.yaml(build)"] != vers["version_manager.dart(build)"]:
        errors.append(
            f"Build number mismatch: pubspec.yaml has +{vers['pubspec.yaml(build)']} "
            f"vs version_manager.dart has {vers['version_manager.dart(build)']}"
        )

    if expected_tag:
        tag_ver = expected_tag[1:] if expected_tag.startswith("v") else expected_tag
        if tag_ver != canonical:
            errors.append(f"Git tag {expected_tag} does not match VERSION {canonical}")

    if errors:
        print("VERSION CHECK FAILED:", file=sys.stderr)
        for e in errors:
            print(f"  - {e}", file=sys.stderr)
        return 1

    print(
        f"VERSION CHECK OK: v{canonical}+{vers['pubspec.yaml(build)']} "
        f"(VERSION, pubspec.yaml, Cargo.toml, ffi.rs, version_manager.dart all aligned)"
    )
    return 0


def bump_version(new_ver: str, new_build: int | None) -> int:
    if not SEMVER_RE.match(new_ver):
        print(f"Invalid SemVer '{new_ver}' (expected X.Y.Z)", file=sys.stderr)
        return 1

    cur = read_versions()
    build_num = new_build if new_build is not None else int(cur["pubspec.yaml(build)"]) + 1

    VERSION_FILE.write_text(f"{new_ver}\n", encoding="utf-8")

    pubspec = PUBSPEC_FILE.read_text(encoding="utf-8")
    pubspec = re.sub(
        r"^version:\s*[0-9]+\.[0-9]+\.[0-9]+\+[0-9]+",
        f"version: {new_ver}+{build_num}",
        pubspec,
        count=1,
        flags=re.M,
    )
    PUBSPEC_FILE.write_text(pubspec, encoding="utf-8")

    cargo = CARGO_FILE.read_text(encoding="utf-8")
    cargo = re.sub(
        r'^version\s*=\s*"[0-9]+\.[0-9]+\.[0-9]+"',
        f'version = "{new_ver}"',
        cargo,
        count=1,
        flags=re.M,
    )
    CARGO_FILE.write_text(cargo, encoding="utf-8")

    ffi = FFI_FILE.read_text(encoding="utf-8")
    ffi = re.sub(
        r"PRISM Archiver Engine [0-9]+\.[0-9]+\.[0-9]+",
        f"PRISM Archiver Engine {new_ver}",
        ffi,
    )
    FFI_FILE.write_text(ffi, encoding="utf-8")

    dart = DART_VER_FILE.read_text(encoding="utf-8")
    dart = re.sub(
        r"static const String currentVersion = '[0-9]+\.[0-9]+\.[0-9]+';",
        f"static const String currentVersion = '{new_ver}';",
        dart,
    )
    dart = re.sub(
        r"static const int buildNumber = [0-9]+;",
        f"static const int buildNumber = {build_num};",
        dart,
    )
    DART_VER_FILE.write_text(dart, encoding="utf-8")

    if README_FILE.exists():
        readme = README_FILE.read_text(encoding="utf-8")
        readme = re.sub(
            r"PRISM-Archiver-[0-9]+\.[0-9]+\.[0-9]+-",
            f"PRISM-Archiver-{new_ver}-",
            readme,
        )
        README_FILE.write_text(readme, encoding="utf-8")

    print(f"Bumped PRISM Archiver to v{new_ver}+{build_num}")
    return check_versions()


def main() -> int:
    parser = argparse.ArgumentParser(description="PRISM Archiver SSOT Version Manager")
    parser.add_argument("version", nargs="?", help="New semantic version (e.g. 1.1.0)")
    parser.add_argument("--build", type=int, default=None, help="Explicit Android/Flutter build number")
    parser.add_argument("--check", action="store_true", help="Verify all version files are synchronized")
    parser.add_argument("--tag", type=str, default=None, help="Optional Git tag (e.g. v1.1.0) to check against")
    args = parser.parse_args()

    if args.check:
        return check_versions(args.tag)
    if not args.version:
        parser.print_help()
        return 1
    return bump_version(args.version, args.build)


if __name__ == "__main__":
    raise SystemExit(main())
