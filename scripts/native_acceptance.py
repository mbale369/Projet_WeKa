"""Candidate native checks; never backup, modify keychain or install anything.

Default is inventory only. --build and --read-volumes are separate explicit
opt-ins. Receipts contain counts/status, never native IDs, mount paths or keys.
"""
from pathlib import Path
import argparse
import json
import os
import platform
import shutil
import signal
import subprocess
import tempfile
import time

ROOT=Path(__file__).resolve().parents[1]


def rust_tool(name):
    found=shutil.which(name)
    if found:return found
    suffix=".exe" if os.name=="nt" else ""
    homes=[Path.home()/".cargo"]
    if os.environ.get("CARGO_HOME"):homes.insert(0,Path(os.environ["CARGO_HOME"]))
    return next((str(home/"bin"/(name+suffix)) for home in homes if (home/"bin"/(name+suffix)).is_file()),None)


def run_bounded(command,env,deadline,capture=False):
    options={"creationflags":subprocess.CREATE_NEW_PROCESS_GROUP} if os.name=="nt" else {"start_new_session":True}
    process=subprocess.Popen(command,cwd=ROOT,env=env,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE if capture else subprocess.DEVNULL,stderr=subprocess.DEVNULL,**options)
    try:
        output,_=process.communicate(timeout=max(1,deadline-time.monotonic()))
        return process.returncode,(output or b"").decode("utf-8",errors="replace")
    except subprocess.TimeoutExpired:
        if os.name=="nt":
            system=os.environ.get("SystemRoot")
            if system:
                killer=Path(system)/"System32"/"taskkill.exe"
                if killer.is_absolute() and killer.is_file():
                    try:subprocess.run([str(killer),"/PID",str(process.pid),"/T","/F"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=5)
                    except (OSError,subprocess.TimeoutExpired):pass
            if process.poll() is None:process.kill()
        else:os.killpg(process.pid,signal.SIGKILL)
        process.communicate(timeout=5)
        raise


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build",action="store_true")
    parser.add_argument("--read-volumes",action="store_true")
    parser.add_argument("--max-seconds",type=int,default=300)
    args=parser.parse_args()
    if not 5<=args.max_seconds<=1200:raise SystemExit("Choose a bounded 5..1200 second deadline")
    if args.read_volumes and not args.build:raise SystemExit("--read-volumes requires an explicitly built probe in this recipe")
    parent=ROOT/".weka-test-runs"
    if not parent.is_dir():raise SystemExit("Prepare the repository test-output directory explicitly first")
    root=Path(tempfile.mkdtemp(prefix="native-acceptance-",dir=parent))
    result={"status":"INVENTORY_ONLY_NOT_QUALIFIED","os":platform.system(),"architecture":platform.machine(),"rust_tools":{},"keychain_access_performed":False,"vault_writes_performed":False,"real_project_access":False,"cloud_or_installer_requested":False}
    deadline=time.monotonic()+args.max_seconds
    cargo=rust_tool("cargo");rustc=rust_tool("rustc")
    for name,binary in [("cargo",cargo),("rustc",rustc)]:
        if binary is None:result["rust_tools"][name]="missing";continue
        probe=subprocess.run([binary,"--version"],cwd=ROOT,env=dict(os.environ,RUSTUP_AUTO_INSTALL="0"),capture_output=True,text=True,timeout=min(10,max(1,deadline-time.monotonic())))
        result["rust_tools"][name]=probe.stdout.strip() if probe.returncode==0 else "unavailable"
    # Do not execute /usr/bin/git on macOS: it may be a developer-tools installer stub.
    result["git_operator_path_configured"]=bool(os.environ.get("WEKA_GIT_BINARY"))
    if args.build:
        if not cargo:raise SystemExit("STOP: Cargo unavailable; no installer is started")
        env=dict(os.environ,CARGO_BUILD_JOBS="2",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0",CARGO_NET_OFFLINE="true",RUSTUP_AUTO_INSTALL="0")
        # Explicit linker selection prevents accidentally invoking Apple's install
        # stubs or guessing a Windows build toolchain. No SDK path is exported.
        if platform.system() in ["Darwin","Windows"]:
            details=subprocess.run([rustc,"-vV"],cwd=ROOT,env=env,capture_output=True,text=True,timeout=10) if rustc else None
            host=next((line.split(": ",1)[1] for line in details.stdout.splitlines() if line.startswith("host: ")),"") if details and details.returncode==0 else ""
            linker=env.get("CARGO_TARGET_"+host.upper().replace("-","_")+"_LINKER","")
            linker_ok=bool(host and linker and Path(linker).is_file() and Path(linker).is_absolute())
            sdk_ok=platform.system()!="Darwin" or (Path(env.get("SDKROOT","/nonexistent-weka-sdk"))/"System/Library/Frameworks").is_dir()
            if not linker_ok or not sdk_ok:
                result["status"]="BLOCKED_NATIVE_TOOLCHAIN_NOT_VERIFIED"
                (root/"result.json").write_text(json.dumps(result,indent=2)+"\n")
                print(f"Native candidate receipt: {root.relative_to(ROOT)}/result.json; {result['status']}")
                raise SystemExit(3)
        try:
            code,_=run_bounded([cargo,"build","-p","weka-storage","--bin","weka-native-probe","--features","native-candidates","--locked","--offline"],env,deadline)
            result["build_exit"]=code
            if code!=0:
                result["status"]="BLOCKED_BUILD_NO_INSTALL"
            else:
                binary=ROOT/"target/debug"/("weka-native-probe.exe" if os.name=="nt" else "weka-native-probe")
                command=[str(binary)]+(["--read-volumes"] if args.read_volumes else [])
                probe_code,output=run_bounded(command,env,min(deadline,time.monotonic()+30),capture=True)
                result["probe_exit"]=probe_code
                try:result["probe"]=json.loads(output)
                except ValueError:result["probe"]={"status":"INVALID_OUTPUT"}
                valid=result["probe"].get("status")=="CANDIDATE_NOT_NATIVE_QUALIFIED"
                result["status"]="CANDIDATE_PROBED_NOT_BACKUP_QUALIFIED" if probe_code==0 and valid else "BLOCKED_NATIVE_PROBE"
        except subprocess.TimeoutExpired:result["status"]="BLOCKED_TIMEOUT"
    (root/"result.json").write_text(json.dumps(result,indent=2)+"\n")
    print(f"Native candidate receipt: {root.relative_to(ROOT)}/result.json; {result['status']}")
    if result["status"].startswith("BLOCKED"):raise SystemExit(3)


if __name__=="__main__":main()
