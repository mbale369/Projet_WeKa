"""Show public dependency versions/licenses from the locked Linux Cargo graph."""
import json
from pathlib import Path
import subprocess

ROOT=Path(__file__).resolve().parents[1]


def main():
    cargo=Path.home()/".cargo/bin/cargo"
    result=subprocess.run([str(cargo),"metadata","--format-version=1","--locked","--offline",
                           "--filter-platform","x86_64-unknown-linux-gnu"],cwd=ROOT,
                          capture_output=True,text=True,timeout=20,check=True)
    metadata=json.loads(result.stdout)
    packages=[{"name":p["name"],"version":p["version"],"license":p["license"],"rust_version":p.get("rust_version")}
              for p in metadata["packages"] if p.get("source")]
    if any(not p["license"] for p in packages):
        raise RuntimeError("Dependency missing declared license")
    print(json.dumps({"scope":"Cargo declared metadata, not a legal or vulnerability audit",
                      "external_packages":sorted(packages,key=lambda p:p["name"])},indent=2))


if __name__=="__main__":
    main()
