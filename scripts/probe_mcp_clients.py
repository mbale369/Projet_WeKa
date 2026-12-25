"""Inspect installed client CLI help in isolated HOME/XDG/CODEX directories only.

No model/API call, login, profile mutation, install, or persistent MCP activation.
This probe is not by itself a successful integration test.
"""
from pathlib import Path
import json
import os
import shutil
import subprocess
import tempfile

ROOT=Path(__file__).resolve().parents[1]


def main():
    root=Path(tempfile.mkdtemp(prefix="mcp-client-probe-",dir=ROOT/".weka-test-runs"))
    home=root/"home";home.mkdir()
    env={"PATH":os.defpath,"HOME":str(home),"XDG_CONFIG_HOME":str(root/"config"),"XDG_DATA_HOME":str(root/"data"),"XDG_CACHE_HOME":str(root/"cache"),"CODEX_HOME":str(root/"codex"),"OPENCODE_CONFIG_DIR":str(root/"opencode"),"OPENCODE_DISABLE_AUTOUPDATE":"true","NO_COLOR":"1","TERM":"dumb"}
    results=[]
    for client in ["codex","opencode"]:
        binary=shutil.which(client)
        if binary is None:
            results.append({"client":client,"status":"UNAVAILABLE"});continue
        for label,args in [("version",["--version"]),("mcp-help",["mcp","--help"]),("server-help",["app-server" if client=="codex" else "serve","--help"])]:
            result=subprocess.run([binary,*args],cwd=root,env=env,capture_output=True,text=True,timeout=15)
            (root/f"{client}-{label}.txt").write_text(result.stdout+result.stderr)
            results.append({"client":client,"probe":label,"exit":result.returncode})
    (root/"result.json").write_text(json.dumps({"status":"PROBED_NOT_QUALIFIED","checks":results},indent=2)+"\n")
    print(f"Client discovery only, no qualification: {root.relative_to(ROOT)}/result.json")


if __name__=="__main__":main()
