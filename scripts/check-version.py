"""Validate the single workspace version before checks or packaging (Python 3.11+)."""
from pathlib import Path
import re
import sys
import tomllib

root = Path(__file__).resolve().parents[1]
workspace = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]
version = workspace["package"]["version"]
errors = []
if not re.fullmatch(r"(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)", version):
    errors.append("Public app versions must use X.Y.Z without a prerelease suffix.")
packages = tomllib.loads((root / "Cargo.lock").read_text(encoding="utf-8"))["package"]
for member in workspace["members"]:
    package = tomllib.loads((root / member / "Cargo.toml").read_text(encoding="utf-8"))["package"]
    if package.get("version") != {"workspace": True}:
        errors.append(f"{member}: package version must inherit the workspace version.")
    if not any(p["name"] == package["name"] and p["version"] == version and "source" not in p for p in packages):
        errors.append(f"{member}: Cargo.lock does not match {version}.")
if not (root / "docs" / "releases" / f"{version}.md").is_file():
    errors.append(f"Release notes docs/releases/{version}.md are missing.")
if not re.search(rf"^## {re.escape(version)}(?:\s|$)", (root / "CHANGELOG.md").read_text(encoding="utf-8"), re.M):
    errors.append(f"CHANGELOG.md has no entry for {version}.")
if errors:
    print("\n".join(errors), file=sys.stderr)
    sys.exit(1)
print(f"Version {version}: workspace packages, lockfile, release notes and changelog agree.")
