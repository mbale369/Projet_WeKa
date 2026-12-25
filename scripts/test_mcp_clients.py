"""Real installed Codex/OpenCode discovery in isolated test-only configurations.

No turn/model/API call or login. Profiles exist only in the generated fixture.
Codex app-server can call a read tool directly without a model turn.
"""
from pathlib import Path
import json
import os
import select
import shutil
import signal
import sqlite3
import subprocess
import tempfile
import time
import uuid

ROOT=Path(__file__).resolve().parents[1]


def main():
    root=Path(tempfile.mkdtemp(prefix="mcp-clients-",dir=ROOT/".weka-test-runs"))
    data=root/"catalogue";data.mkdir()
    project=str(uuid.uuid4())
    with sqlite3.connect(data/"catalog.sqlite") as db:
        db.executescript("CREATE TABLE projects(id TEXT PRIMARY KEY,path TEXT,payload TEXT); PRAGMA user_version=2;")
        payload={"id":project,"name":"Isolated client fixture","path":str(root/"absent-source"),"mode":"git"}
        db.execute("INSERT INTO projects VALUES(?,?,?)",(project,payload["path"],json.dumps(payload)))
    results=[]
    def environment(base):
        for part in ["home","config","data","cache","codex","opencode"]:(base/part).mkdir(parents=True)
        return {"PATH":os.defpath,"HOME":str(base/"home"),"XDG_CONFIG_HOME":str(base/"config"),"XDG_DATA_HOME":str(base/"data"),"XDG_CACHE_HOME":str(base/"cache"),"CODEX_HOME":str(base/"codex"),"OPENCODE_CONFIG_DIR":str(base/"opencode"),"OPENCODE_DISABLE_AUTOUPDATE":"true","OPENCODE_DISABLE_MODELS_FETCH":"true","OPENCODE_DISABLE_DEFAULT_PLUGINS":"true","NO_COLOR":"1","TERM":"dumb"}
    def command(base):
        observed=base/"observed";observed.mkdir()
        return ["/usr/bin/python3","-B",str(ROOT/"scripts/mcp_stdio_observer.py"),str(observed),str(ROOT/"target/debug/weka-mcp"),"--data-dir",str(data),"--allow-project",project]
    def observations(base):
        records=[json.loads(p.read_text()) for p in (base/"observed").glob("*.json")]
        assert records and all(r["malformed"]==0 for r in records)
        assert any(r["methods"].get("initialize",0) and r["methods"].get("tools/list",0) for r in records)
        return records

    binary=shutil.which("codex")
    if binary is None:raise RuntimeError("Codex unavailable; no success assumed")
    base=root/"codex-client";env=environment(base);cmd=command(base)
    config='cli_auth_credentials_store = "file"\n[analytics]\nenabled = false\n[feedback]\nenabled = false\n[mcp_servers.weka]\ncommand = '+json.dumps(cmd[0])+'\nargs = '+json.dumps(cmd[1:])+'\nstartup_timeout_sec = 10\ntool_timeout_sec = 15\n'
    (base/"codex/config.toml").write_text(config)
    process=subprocess.Popen([binary,"app-server","--stdio"],cwd=base,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,bufsize=0,start_new_session=True)
    buffer=b"";sequence=0
    def rpc(method,params):
        nonlocal buffer,sequence
        sequence+=1
        process.stdin.write(json.dumps({"id":sequence,"method":method,"params":params}).encode()+b"\n")
        deadline=time.monotonic()+15
        while time.monotonic()<deadline:
            if b"\n" not in buffer:
                if not select.select([process.stdout],[],[],max(0,deadline-time.monotonic()))[0]:break
                block=os.read(process.stdout.fileno(),65536)
                if not block:break
                buffer+=block
                if len(buffer)>2*1024*1024:raise RuntimeError("Codex test response limit")
                continue
            line,buffer=buffer.split(b"\n",1)
            value=json.loads(line)
            if value.get("id")==sequence:
                if "error" in value:raise RuntimeError(f"Codex method refused: {method}, code {value['error'].get('code')}")
                return value["result"]
        raise RuntimeError(f"Codex method did not complete: {method}")
    try:
        rpc("initialize",{"clientInfo":{"name":"weka_local_recipe","version":"1"},"capabilities":{"experimentalApi":True}})
        process.stdin.write(b'{"method":"initialized","params":{}}\n')
        started=rpc("thread/start",{"cwd":str(base),"ephemeral":True,"approvalPolicy":"never","sandbox":"read-only"})
        tid=started["thread"]["id"]
        status=rpc("mcpServerStatus/list",{"threadId":tid,"limit":20})
        assert "get_project_status" in json.dumps(status),"Codex did not discover WeKa tools"
        called=rpc("mcpServer/tool/call",{"threadId":tid,"server":"weka","tool":"get_project_status","arguments":{"project_id":project}})
        assert "not_performed" in json.dumps(called) and "not_checked" in json.dumps(called)
        process.stdin.close()
        process.wait(timeout=8)
    finally:
        if process.poll() is None:os.killpg(process.pid,signal.SIGTERM);process.wait(timeout=5)
        process.stdout.close();process.stderr.close()
    records=observations(base)
    assert any(r["tool_calls"].get("get_project_status",{}).get("success",0) for r in records)
    results.append({"client":"codex","status":"PASS","surface":"app-server stdio; real read tool call without model turn"})

    binary=shutil.which("opencode")
    if binary is None:raise RuntimeError("OpenCode unavailable; no success assumed")
    base=root/"opencode-client";env=environment(base);cmd=command(base)
    (base/"opencode/opencode.json").write_text(json.dumps({"mcp":{"weka":{"type":"local","command":cmd,"enabled":True,"timeout":10000}}})+"\n")
    result=subprocess.run([binary,"mcp","list","--pure"],cwd=base,env=env,capture_output=True,timeout=20)
    assert result.returncode==0,"OpenCode MCP listing failed"
    # Client output is not a proof: inspect protocol method counters from the relay.
    records=observations(base)
    results.append({"client":"opencode","status":"PASS","surface":"real initialization and tools/list; no model turn/tool execution claimed"})
    (root/"result.json").write_text(json.dumps({"status":"PASS","results":results,"real_user_profiles":"unchanged; isolated HOME/XDG/CODEX_HOME","model_calls":0,"paid_services":False},indent=2)+"\n")
    print(f"PASS: installed Codex read call and OpenCode discovery on isolated configs; proof {root.relative_to(ROOT)}/result.json")


if __name__=="__main__":main()
