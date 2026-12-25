"""Offline lockfile inventory, not an SPDX validation or redistribution clearance.

Reads only package metadata and root license candidates from existing caches.
No install, dependency execution, network, private configuration or cleanup.
"""
import hashlib
import json
from pathlib import Path
import re
import tomllib

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "docs/setup/licenses-v0.9.0.json"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def texts(directory, declared=None):
    candidates = [p for p in directory.iterdir()
                  if p.name.lower().startswith(("license", "licence", "notice", "copying", "copyright", "third_party", "third-party"))]
    if declared:
        candidates.append(directory / declared)
    result = []
    for path in sorted(set(candidates)):
        if path.is_symlink() or not path.is_file():
            continue
        if not path.resolve().is_relative_to(directory.resolve()):
            continue
        if path.stat().st_size > 1024 * 1024:
            raise ValueError("License candidate exceeds the local read bound")
        result.append({"file": path.relative_to(directory).as_posix(), "sha256": digest(path)})
    return result


def main():
    cargo_lock = ROOT / "Cargo.lock"
    npm_lock = ROOT / "apps/desktop/package-lock.json"
    registry = Path.home() / ".cargo/registry/src"
    rust = []
    for entry in tomllib.loads(cargo_lock.read_text())["package"]:
        name, version = entry["name"], entry["version"]
        if not re.fullmatch(r"[A-Za-z0-9_.+-]+", name + version):
            raise ValueError("Unexpected Cargo identifier")
        record = {"name": name, "version": version}
        if "source" not in entry:
            record["scope"] = "workspace; original WeKa code, inspect workspace licence"
        else:
            record["checksum"] = entry.get("checksum")
            matches = sorted(registry.glob(f"*/{name}-{version}/Cargo.toml"))
            if len(matches) != 1:
                record["status"] = "missing or ambiguous cached source"
            else:
                path = matches[0]
                package = tomllib.loads(path.read_text())["package"]
                if package["name"] != name or package["version"] != version:
                    raise ValueError("Cached Cargo identity differs from lockfile")
                record.update(license=package.get("license"),
                              license_file=package.get("license-file"),
                              root_text_candidates=texts(path.parent, package.get("license-file")))
        rust.append(record)
    frontend = ROOT / "apps/desktop"
    modules = (frontend / "node_modules").resolve()
    npm = []
    for key, entry in sorted(json.loads(npm_lock.read_text())["packages"].items()):
        if not key or entry.get("dev") and key != "node_modules/tailwindcss":
            continue
        directory = (frontend / key).resolve()
        if not directory.is_relative_to(modules):
            raise ValueError("Package outside local node_modules")
        record = {"path": key, "version": entry["version"], "integrity": entry.get("integrity")}
        path = directory / "package.json"
        if not path.is_file():
            record["status"] = "missing installed metadata"
        else:
            package = json.loads(path.read_text())
            if package["version"] != entry["version"]:
                raise ValueError("Installed npm version differs from lockfile")
            record.update(name=package["name"], license=package.get("license"),
                          root_text_candidates=texts(directory))
        npm.append(record)
    result = {
        "scope": "All Cargo.lock entries (superset of targets/features); npm runtime plus emitted Tailwind CSS. Not a validated SBOM.",
        "limitations": ["Root filenames/hashes are text candidates, not proof of full licence coverage or compatibility.",
                        "No recursive vendored-code audit; no native system dependency inventory; no vulnerability service queried.",
                        "No Git/Kopia redistribution clearance; shadcn adaptation remains documented in Desktop notices."],
        "lockfiles_sha256": {"Cargo.lock": digest(cargo_lock), "apps/desktop/package-lock.json": digest(npm_lock)},
        "rust": rust, "npm": npm,
        "summary": {"rust_entries": len(rust), "npm_entries": len(npm),
                    "rust_missing_or_ambiguous_cache": sum("status" in p for p in rust),
                    "rust_cached_without_root_text": sum("scope" not in p and "status" not in p and not p["root_text_candidates"] for p in rust)},
    }
    # Deterministic output; refuse to replace an unrelated file.
    if OUTPUT.exists() and "lockfiles_sha256" not in json.loads(OUTPUT.read_text()):
        raise ValueError("Refusing to overwrite unrelated data")
    OUTPUT.write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n")
    missing_rust = [p for p in rust if "scope" not in p and not p.get("root_text_candidates")]
    missing_npm = [p for p in npm if not p.get("root_text_candidates")]
    print(f"Inventory: {len(rust)} Cargo entries, {len(npm)} npm packages; "
          f"without root text candidates: Rust {len(missing_rust)}, npm {len(missing_npm)}")
    print("Evidence only; redistribution remains blocked. Output: docs/setup/licenses-v0.9.0.json")


if __name__ == "__main__":
    main()
