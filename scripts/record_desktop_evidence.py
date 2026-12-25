"""Keep selected successful synthetic UI evidence at its canonical doc location."""
import hashlib
import json
from pathlib import Path
import shutil
import sys

ROOT=Path(__file__).resolve().parents[1]


def main():
    source=(ROOT/sys.argv[1]).resolve();native=(ROOT/sys.argv[2]).resolve()
    allowed=(ROOT/".weka-test-runs").resolve()
    if not source.is_relative_to(allowed) or not native.is_relative_to(allowed):raise RuntimeError("Only local test fixtures accepted")
    result=json.loads((source/"browser-result.json").read_text());native_result=json.loads((native/"result.json").read_text())
    if result.get("status")!="PASS" or native_result.get("native_ipc")!="PASS" or len(result["results"])<11:raise RuntimeError("Required real evidence missing")
    target=ROOT/"docs/design-system/desktop";hashes={}
    previous=json.loads((target/"evidence.json").read_text()) if (target/"evidence.json").exists() else None
    if previous:
        if "--refresh-own-evidence" not in sys.argv:raise RuntimeError("Evidence exists; explicit own-output refresh required")
        if set(previous["sha256"])!={"overview-1366-dark.png","overview-480-dark.png","overview-1366-verified.png"}:raise RuntimeError("Unexpected evidence paths")
        for name,digest in previous["sha256"].items():
            if hashlib.sha256((target/name).read_bytes()).hexdigest()!=digest:raise RuntimeError("Existing evidence was edited; refusing overwrite")
        for field,name,file in (("browser_fixture","browser-result.json","browser-result.json"),("native_fixture","native-result.json","result.json")):
            original=(ROOT/previous[field]).resolve()
            if not original.is_relative_to(allowed):raise RuntimeError("Invalid prior fixture path")
            expected=json.dumps(json.loads((original/file).read_text()),indent=2)+"\n"
            if (target/name).read_text()!=expected:raise RuntimeError("Existing receipt was edited; refusing overwrite")
    for name in ("overview-1366-dark.png","overview-480-dark.png","overview-1366-verified.png"):
        incoming=source/name;data=incoming.read_bytes()
        if data[:8]!=b"\x89PNG\r\n\x1a\n":raise RuntimeError("Invalid image signature")
        destination=target/name
        if destination.exists() and destination.read_bytes()!=data and not previous:raise RuntimeError("Refusing to overwrite existing evidence image")
        shutil.copyfile(incoming,destination)
        hashes[name]=hashlib.sha256(data).hexdigest()
    for name,data in (("browser-result.json",result),("native-result.json",native_result)):
        destination=target/name;content=json.dumps(data,indent=2)+"\n"
        if destination.exists() and destination.read_text()!=content and not previous:raise RuntimeError("Refusing to overwrite existing receipt")
        destination.write_text(content)
    record={"source":"synthetic fixtures only; local copy, no publication","browser_fixture":str(source.relative_to(ROOT)),"native_fixture":str(native.relative_to(ROOT)),"sha256":hashes}
    destination=target/"evidence.json"
    if destination.exists() and not previous:raise RuntimeError("Evidence index already exists; inspect rather than overwrite")
    destination.write_text(json.dumps(record,indent=2)+"\n")
    print("PASS: selected synthetic captures and distinct native receipt recorded locally")


if __name__=="__main__":main()
