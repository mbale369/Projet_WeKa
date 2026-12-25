"""Fixture-only stdio relay: observe method names/counts, never arguments/results.

Used by isolated real client recipes, not bundled or installed as an MCP server.
"""
from pathlib import Path
import json
import os
import subprocess
import sys
import threading
import uuid

ROOT=Path(__file__).resolve().parents[1]


def main():
    output=Path(sys.argv[1]).resolve()
    assert output.is_relative_to((ROOT/".weka-test-runs").resolve()) and output.is_dir()
    command=sys.argv[2:]
    assert command and Path(command[0]).resolve()==ROOT/"target/debug/weka-mcp"
    child=subprocess.Popen(command,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,bufsize=0)
    lock=threading.Lock();methods={};calls={};pending={};malformed=0
    record_path=output/f"{uuid.uuid4()}.json"
    def save():
        record={"methods":methods,"tool_calls":calls,"malformed":malformed,"child_exit":child.poll(),"arguments_or_results_recorded":False}
        temporary=record_path.with_suffix(".part")
        temporary.write_text(json.dumps(record,indent=2)+"\n")
        os.replace(temporary,record_path)
    def observe(line,inbound):
        nonlocal malformed
        try:value=json.loads(line)
        except (ValueError,UnicodeDecodeError):
            with lock:malformed+=1
            return
        with lock:
            method=value.get("method")
            if inbound and isinstance(method,str) and len(method)<80:
                methods[method]=methods.get(method,0)+1
                if method=="tools/call" and len(pending)<256:
                    name=value.get("params",{}).get("name","")
                    if isinstance(name,str) and len(name)<80:pending[str(value.get("id"))]=name
            elif not inbound:
                name=pending.pop(str(value.get("id")),None)
                if name:
                    counts=calls.setdefault(name,{"success":0,"error":0})
                    counts["error" if value.get("error") or value.get("result",{}).get("isError") else "success"]+=1
            save()
    def incoming():
        try:
            while line:=sys.stdin.buffer.readline(1024*1024+1):
                if len(line)>1024*1024:break
                observe(line,True);child.stdin.write(line);child.stdin.flush()
        except (BrokenPipeError,OSError):pass
        finally:
            try:child.stdin.close()
            except OSError:pass
    thread=threading.Thread(target=incoming,daemon=True);thread.start()
    try:
        while line:=child.stdout.readline(1024*1024+1):
            if len(line)>1024*1024:raise RuntimeError("Fixture relay message limit")
            observe(line,False);sys.stdout.buffer.write(line);sys.stdout.buffer.flush()
        child.wait(timeout=5)
    finally:
        if child.poll() is None:child.terminate();child.wait(timeout=5)
        with lock:save()
    raise SystemExit(child.returncode)


if __name__=="__main__":main()
