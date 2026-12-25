"""Launch only WeKa's own native window on a fresh synthetic catalogue, then exit.

The application exits after its actual main-window snapshot IPC succeeds.
No full-desktop capture, user catalogue, vault write or sandbox override.
"""
from pathlib import Path
import json
import os
import subprocess
import tempfile
import time

ROOT=Path(__file__).resolve().parents[1]


def main():
    root=Path(tempfile.mkdtemp(prefix="desktop-native-",dir=ROOT/".weka-test-runs"))
    binary=ROOT/"target/debug/weka-desktop"
    env={key:value for key,value in os.environ.items() if key in {"PATH","HOME","DISPLAY","WAYLAND_DISPLAY","XDG_RUNTIME_DIR","DBUS_SESSION_BUS_ADDRESS","LANG","LC_ALL","XDG_SESSION_TYPE"}}
    env["XDG_CACHE_HOME"]=str(root/"cache");env["XDG_CONFIG_HOME"]=str(root/"config")
    (root/"home").mkdir(mode=0o700);env["HOME"]=str(root/"home");env["XDG_DATA_HOME"]=str(root/"xdg-data")
    started=time.monotonic()
    process=subprocess.Popen([str(binary),"--data-dir",str(root/"data"),"--smoke-check"],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
    try:
        stdout,stderr=process.communicate(timeout=25)
    except subprocess.TimeoutExpired:
        process.terminate()
        try:stdout,stderr=process.communicate(timeout=5)
        except subprocess.TimeoutExpired:process.kill();stdout,stderr=process.communicate()
        with (root/"result.json").open("x") as out:json.dump({"status":"BLOCKED","reason":"native snapshot IPC not observed before timeout","seconds":time.monotonic()-started},out)
        raise SystemExit("BLOCKED: native launch/IPC timed out; no success assumed") from None
    result=None
    for line in stdout.splitlines():
        try:value=json.loads(line)
        except json.JSONDecodeError:continue
        if value.get("native_ipc")=="PASS":result=value
    if process.returncode!=0 or result is None:
        print(stderr[-2000:])
        raise SystemExit(f"Native IPC smoke failed (exit {process.returncode}); no success assumed")
    result.update({"status":"PASS","surface":"actual Tauri/WebKit main-window IPC, empty synthetic catalogue","seconds":round(time.monotonic()-started,3),"sandbox_overrides":False})
    with (root/"result.json").open("x") as out:json.dump(result,out,indent=2);out.write("\n")
    print(f"PASS: actual native Tauri snapshot IPC; app exited; proof {root.relative_to(ROOT)}/result.json")


if __name__=="__main__":main()
