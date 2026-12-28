"""Verify Windows, macOS and (for release builds) the Git tag agree."""
import json
import os
from pathlib import Path
import re
import sys
import tomllib


ROOT = Path(__file__).resolve().parents[1]


def read(name):
    return (ROOT / name).read_text(encoding="utf-8")


def versions():
    workspace = tomllib.loads(read("windows/Cargo.toml"))["workspace"]
    result = {"Cargo.toml": workspace["package"]["version"]}
    lock = tomllib.loads(read("windows/Cargo.lock"))["package"]
    for crate in ("limita", "limita-core", "limita-cli"):
        result[f"Cargo.lock ({crate})"] = next(p["version"] for p in lock if p["name"] == crate)
    result["cli/Cargo.toml"] = tomllib.loads(read("cli/Cargo.toml"))["package"]["version"]
    lock = tomllib.loads(read("cli/Cargo.lock"))["package"]
    for crate in ("limita", "limita-core"):
        result[f"cli/Cargo.lock ({crate})"] = next(p["version"] for p in lock if p["name"] == crate)
    for name in ("package.json", "package-lock.json", "src-tauri/tauri.conf.json"):
        manifest = json.loads(read(f"windows/app/{name}"))
        result[name] = manifest["version"]
        if name == "package-lock.json":
            result["package-lock.json (root)"] = manifest["packages"][""]["version"]
    for name in ("project.yml", "Limita.xcodeproj/project.pbxproj"):
        matches = re.findall(r'(?m)^\s*MARKETING_VERSION\s*[:=]\s*"?([^";\s]+)', read(f"macos/{name}"))
        if not matches:
            sys.exit(f"Missing MARKETING_VERSION in {name}")
        for index, value in enumerate(matches, start=1):
            result[f"{name} ({index})"] = value
    return result


def check(result, tag=None):
    for source, value in result.items():
        print(f"{source} = {value}")
    expected = result["Cargo.toml"]
    if not expected or any(value != expected for value in result.values()):
        sys.exit("App versions do not match")
    if tag is not None and tag != f"v{expected}":
        sys.exit(f"Release tag {tag!r} does not match v{expected}")


if __name__ == "__main__":
    check(versions(), os.environ["GITHUB_REF_NAME"] if "--release" in sys.argv else None)
