"""CLI smoke tests and read-only UDisks2 probe; synthetic data only."""
from pathlib import Path
import json
import subprocess
import tempfile

ROOT=Path(__file__).resolve().parents[1]


def main():
    root=Path(tempfile.mkdtemp(prefix="cli-", dir=ROOT/".weka-test-runs"))
    binary=ROOT/"target/debug/weka"
    data=root/"data"
    checks=[]
    def run(*args, code=0, data_dir=data):
        result=subprocess.run([str(binary),"--data-dir",str(data_dir),"--json",*args],
                              capture_output=True,text=True,timeout=10)
        if result.returncode != code:
            raise RuntimeError(f"CLI {args[0]} unexpected exit {result.returncode}: {result.stdout[:500]}")
        checks.append({"command":args[0],"exit":result.returncode})
        return json.loads(result.stdout)
    assert run("project","list")==[]
    drives=run("drive","list")
    assert isinstance(drives,list)
    # Do not export native UUIDs, device identities or mount paths into reports.
    drive_count=len(drives)
    external_count=sum(bool(d["external"]) for d in drives)
    error=run("vault","init","--mount",str(root/"absent-volume"),"--name","fixture","--confirm",code=3)
    assert error["error"]["code"]=="drive_absent"
    assert not (root/"absent-volume").exists()
    assert run("scan","not-a-uuid",code=2)["error"]["code"]=="invalid_id"
    assert run("sync","00000000-0000-4000-8000-000000000001","--vault","00000000-0000-4000-8000-000000000002",code=2)["error"]["code"]=="confirmation_required"
    target=root/"restore"
    assert run("restore","not-a-uuid","--target",str(target),"--confirm",code=2)["error"]["code"]=="invalid_id"
    assert not target.exists()
    outside=root/"outside";outside.mkdir()
    (root/"redirect").symlink_to(outside,target_is_directory=True)
    assert run("project","list",code=2,data_dir=root/"redirect/new")["error"]["code"]=="unsafe_path"
    assert not (outside/"new").exists()
    report={"status":"PASS","cli_checks":len(checks),"udisks2":"real_read_only_probe_passed",
            "mounted_volume_count":drive_count,"external_volume_count":external_count,
            "source_data":"synthetic_only","checks":checks}
    with (root/"result.json").open("x",encoding="utf-8") as out:
        json.dump(report,out,indent=2);out.write("\n")
    print(f"PASS: {len(checks)} CLI checks, real UDisks2 probe ({drive_count} mounted volumes, {external_count} external); fixture {root.relative_to(ROOT)}")


if __name__=="__main__":
    main()
