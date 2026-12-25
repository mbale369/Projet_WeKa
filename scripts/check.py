"""Dependency-free bootstrap checks; no installs, network or user data access."""

import argparse
import ast
import hashlib
import glob
from pathlib import Path
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--original-spec", type=Path)
    args = parser.parse_args()
    workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())
    packages = set()
    for pattern in workspace["workspace"]["members"]:
        for member in glob.glob(str(ROOT / pattern)):
            member = Path(member)
            manifest = tomllib.loads((member / "Cargo.toml").read_text())
            packages.add((manifest["package"]["name"], workspace["workspace"]["package"]["version"]))
            for name, spec in manifest.get("dependencies", {}).items():
                if not isinstance(spec, dict) or not (spec.get("workspace") or spec.get("path")):
                    raise ValueError(f"Dependency not centralized or local: {name}")
            if not any((member / p).is_file() for p in ("src/lib.rs", "src/main.rs")):
                raise ValueError("Missing package source")
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
    locked_local = {(p["name"], p["version"]) for p in lock["package"] if "source" not in p}
    if locked_local != packages:
        raise ValueError("Local package/lockfile mismatch")
    spec = (ROOT / "docs/architecture/MASTER_SPEC.md").read_bytes()
    if hashlib.sha256(spec).hexdigest() != (
        "ad1a8430ef4851c0d6e4db3cee628bfd5e03b1f5bf0d11a52b8e6d8e605b94fe"
    ):
        raise ValueError("Master specification changed: explicit review required")
    if args.original_spec is not None:
        if args.original_spec.read_bytes() != spec:
            raise ValueError("Master spec copy differs from original")
        print(f"PASS: source-copy byte identity; SHA-256 {hashlib.sha256(spec).hexdigest()}")
    # Git checks only tracked/untracked repository paths, never an entire home.
    subprocess.run(["git", "diff", "--check"], cwd=ROOT, check=True, timeout=10)
    paths = subprocess.check_output(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"],
        cwd=ROOT, timeout=10,
    )
    checked = 0
    for name in set(os_name for os_name in paths.decode("utf-8").split("\0") if os_name):
        path = ROOT / name
        if not path.resolve().is_relative_to(ROOT):
            raise ValueError("Repository path escapes workspace")
        if not path.is_file():
            continue
        if path.suffix==".png":
            if path.read_bytes()[:8]!=b"\x89PNG\r\n\x1a\n":raise ValueError("Invalid PNG asset")
            continue
        text = path.read_text(encoding="utf-8")
        if not text.endswith("\n"):
            raise ValueError(f"Missing final newline: {name}")
        if any(line.rstrip() != line for line in text.splitlines()):
            raise ValueError(f"Trailing whitespace: {name}")
        if path.suffix == ".py":
            ast.parse(text, filename=name)
        checked += 1
    print(f"PASS: TOML, workspace, lockfile, pinned spec, Python syntax and {checked} text files")
    if args.original_spec is None:
        print("NOTE: source-copy identity not checked without --original-spec")
    return 0


if __name__ == "__main__":
    sys.exit(main())
