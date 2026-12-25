"""Bounded subprocess runner for the approved Desktop work, with cumulative time.

No cleanup. Kills only its own process group on timeout. Does not log environment.
Cache growth is a conservative disk proxy, not a network traffic measurement.
"""
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import time

ROOT=Path(__file__).resolve().parents[1]
LEDGER=ROOT/".weka-test-runs/desktop-budget.json"


def kib(paths):
    existing=[str(p) for p in paths if p.exists()]
    result=subprocess.run(["du","-sk",*existing],capture_output=True,text=True,check=True,timeout=10)
    return sum(int(line.split()[0]) for line in result.stdout.splitlines())


def main():
    args=sys.argv[1:]
    release=bool(args and args[0]=="--release-prep")
    if release:args=args[1:]
    reliable=bool(args and args[0]=="--reliability")
    if reliable:args=args[1:]
    cross=bool(args and args[0]=="--cross-platform")
    if cross:args=args[1:]
    portable=bool(args and args[0]=="--portability")
    if portable:args=args[1:]
    agent=bool(args and args[0]=="--agent-integration")
    if agent:args=args[1:]
    smart=bool(args and args[0]=="--smart-storage")
    if smart:args=args[1:]
    ledger=ROOT/".weka-test-runs/smart-storage-budget.json" if smart else LEDGER
    limit_seconds=2700 if smart else 2400
    limit_generated=8*1024*1024 if smart else 6*1024*1024
    limit_cache=(500_000_000 if smart else 1_000_000_000)//1024
    if agent:
        ledger=ROOT/".weka-test-runs/agent-integration-budget.json"
        limit_seconds=2400;limit_generated=9*1024*1024;limit_cache=300_000_000//1024
    if portable:
        ledger=ROOT/".weka-test-runs/portability-budget.json"
        limit_seconds=1200;limit_generated=9*1024*1024;limit_cache=0
    if cross:
        ledger=ROOT/".weka-test-runs/cross-platform-budget.json"
        limit_seconds=2700;limit_generated=14*1024*1024;limit_cache=500_000_000//1024
    if reliable:
        ledger=ROOT/".weka-test-runs/reliability-budget.json"
        limit_seconds=1800;limit_generated=13*1024*1024;limit_cache=0
    if release:
        ledger=ROOT/".weka-test-runs/release-prep-budget.json"
        limit_seconds=1200;limit_generated=13*1024*1024;limit_cache=0
    if args and args[0]=="--reserve-interrupted":
        seconds=float(args[1]);data=json.loads(ledger.read_text())
        if not 0<seconds<=600:raise SystemExit("Invalid conservative reserve")
        if any(r.get("upper_bound_reserve") for r in data["runs"]):raise SystemExit("Reserve already recorded")
        data["seconds"]+=seconds;data["runs"].append({"command":["native check interrupted by tool transport; no success recorded"],"seconds":seconds,"exit":None,"upper_bound_reserve":True})
        ledger.write_text(json.dumps(data,indent=2)+"\n");print("Conservative interrupted-command reserve recorded, not a measured success");return
    if args and args[0]=="--":args=args[1:]
    if not args:raise SystemExit("Pass a command after --")
    cache_paths=[Path.home()/".npm/_cacache",Path.home()/".cargo/registry"]
    if cross:cache_paths += [Path.home()/".rustup/toolchains",Path.home()/".rustup/downloads"]
    cache=kib(cache_paths)
    data=json.loads(ledger.read_text()) if ledger.exists() else {"seconds":0,"cache_baseline_kib":cache,"runs":[]}
    remaining=limit_seconds-data["seconds"]
    generated=kib([ROOT/"target",ROOT/"apps/desktop/node_modules",ROOT/"apps/desktop/dist",ROOT/".weka-test-runs"])
    if agent or portable or cross or reliable or release:
        data.setdefault("generated_baseline_kib",generated)
        additional_limit=1024*1024 if reliable else 256*1024 if portable or release else 4*1024*1024 if cross else int(4.7*1024*1024)
        if generated-data["generated_baseline_kib"]>additional_limit:
            raise SystemExit("STOP: approved additional output ceiling reached")
    if remaining<=0 or generated>limit_generated or cache-data["cache_baseline_kib"]>limit_cache:
        raise SystemExit("STOP: approved Desktop budget reached; no cleanup")
    started=time.monotonic()
    proc=subprocess.Popen(args,cwd=ROOT,start_new_session=True)
    try:code=proc.wait(timeout=min(remaining,600))
    except subprocess.TimeoutExpired:
        os.killpg(proc.pid,signal.SIGTERM)
        try:proc.wait(timeout=5)
        except subprocess.TimeoutExpired:os.killpg(proc.pid,signal.SIGKILL);proc.wait()
        code=124
    duration=time.monotonic()-started
    data["seconds"]+=duration
    data["runs"].append({"command":args,"seconds":round(duration,3),"exit":code})
    data["generated_kib"]=kib([ROOT/"target",ROOT/"apps/desktop/node_modules",ROOT/"apps/desktop/dist",ROOT/".weka-test-runs"])
    data["cache_growth_kib"]=kib(cache_paths)-data["cache_baseline_kib"]
    ledger.write_text(json.dumps(data,indent=2)+"\n")
    print(f"{'Release prep' if release else 'Reliability' if reliable else 'Cross-platform' if cross else 'Portability' if portable else 'Agent Integration' if agent else 'Smart Storage' if smart else 'Desktop'} budget: {data['seconds']:.1f}/{limit_seconds} seconds; generated {data['generated_kib']/1024:.1f} MiB; cache growth {data['cache_growth_kib']/1024:.1f} MiB",flush=True)
    if (agent or portable or cross or reliable or release) and data["generated_kib"]-data["generated_baseline_kib"]>additional_limit:
        raise SystemExit("STOP: approved additional output ceiling reached; no cleanup")
    if data["generated_kib"]>limit_generated or data["cache_growth_kib"]>limit_cache:
        raise SystemExit("STOP: resource ceiling reached; artifacts preserved")
    raise SystemExit(code)


if __name__=="__main__":main()
