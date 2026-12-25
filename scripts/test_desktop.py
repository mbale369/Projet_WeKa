"""Serve built UI with token-gated fixture RPC, then run existing Chrome/Playwright.

No real projects or volumes. The browser transport is injected by the test,
never bundled as a production HTTP backend. All processes are stopped in finally.
"""
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import json
import os
import secrets
import subprocess
import tempfile
import threading

ROOT=Path(__file__).resolve().parents[1]


def main():
    root=Path(tempfile.mkdtemp(prefix="desktop-ui-",dir=ROOT/".weka-test-runs"))
    print(f"Desktop browser fixture: {root.relative_to(ROOT)}",flush=True)
    home=root/"home";home.mkdir()
    env={"PATH":os.defpath,"HOME":str(home),"GIT_CONFIG_NOSYSTEM":"1","GIT_CONFIG_GLOBAL":os.devnull}
    env["WEKA_KOPIA_BINARY"]=str(Path.home()/".local/share/weka-tools/kopia/0.23.1/kopia-0.23.1-linux-x64/kopia")
    def git(source,*args):
        subprocess.run(["/usr/bin/git","-c","user.name=WeKa fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false","-c","core.hooksPath=/dev/null",*args],cwd=source,env=env,capture_output=True,check=True,timeout=10)
    binary=ROOT/"target/debug/weka-desktop-fixture"
    process=subprocess.Popen([str(binary),str(root)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env,cwd=ROOT)
    lock=threading.Lock()
    def rpc(request):
        with lock:
            process.stdin.write(json.dumps(request)+"\n");process.stdin.flush()
            line=process.stdout.readline()
            if not line:raise RuntimeError("Fixture backend stopped; no success assumed")
            return json.loads(line)
    def call(request):
        response=rpc(request)
        if not response["ok"]:raise RuntimeError(response["error"]["code"])
        return response["data"]
    def apply(action):
        plan=call({"op":"plan","action":action});return call({"op":"apply","plan_id":plan["id"]})
    server=None
    try:
        for directory in ["source-atlas","source-nova"]:
            source=root/directory;source.mkdir();git(source,"init","--initial-branch=main","--template=")
            (source/"model.txt").write_text("version one\n");(source/"binary.bin").write_bytes(bytes(range(256))*32)
            git(source,"add","--all");git(source,"commit","-m","synthetic version one")
        for mode in ["snapshot", "hybrid"]:
            source=root/f"source-smart-{mode}";source.mkdir()
            (source/"model.bin").write_bytes(bytes(range(256))*32)
            (source/"cache").mkdir();(source/"cache/excluded.tmp").write_text("excluded synthetic content")
            if mode=="hybrid":
                git(source,"init","--initial-branch=main","--template=")
                git(source,"add","--all");git(source,"commit","-m","synthetic hybrid baseline")
                (source/"model.bin").write_bytes(b"uncommitted synthetic binary\x00")
        atlas=call({"op":"add_project","name":"Projet Atlas","path":str(root/"source-atlas")})
        call({"op":"add_project","name":"Prototype Nova","path":str(root/"source-nova")})
        vault=apply({"kind":"initialize","mount":str(root/"volume"),"name":"test-vault"})
        apply({"kind":"sync","projects":[atlas["id"]],"vault_id":vault["id"]})
        (root/"source-atlas/model.txt").write_text("version two\n");git(root/"source-atlas","add","--all");git(root/"source-atlas","commit","-m","synthetic version two")
        token=secrets.token_urlsafe(32)
        class Handler(SimpleHTTPRequestHandler):
            def __init__(self,*args,**kwargs):super().__init__(*args,directory=str(ROOT/"apps/desktop/dist"),**kwargs)
            def log_message(self,*args):pass
            def do_GET(self):
                if self.path=="/favicon.ico":self.send_response(204);self.end_headers();return
                super().do_GET()
            def do_POST(self):
                if self.path!="/_rpc" or self.headers.get("Host")!=f"127.0.0.1:{self.server.server_port}" or self.headers.get("X-WeKa-Test")!=token:
                    self.send_error(403);return
                length=int(self.headers.get("Content-Length","0"))
                if not 0<length<=65536:self.send_error(413);return
                try:response=rpc(json.loads(self.rfile.read(length)))
                except (ValueError,RuntimeError):response={"ok":False,"error":{"code":"internal"}}
                data=json.dumps(response).encode();self.send_response(200);self.send_header("Content-Type","application/json");self.send_header("Content-Length",str(len(data)));self.end_headers();self.wfile.write(data)
        server=ThreadingHTTPServer(("127.0.0.1",0),Handler)
        thread=threading.Thread(target=server.serve_forever,daemon=True);thread.start()
        node_env={key:value for key,value in os.environ.items() if key in {"PATH","HOME","TMPDIR","LANG","LC_ALL","XDG_RUNTIME_DIR"}}
        node_env.update(WEKA_TEST_URL=f"http://127.0.0.1:{server.server_port}",WEKA_TEST_TOKEN=token,WEKA_TEST_ROOT=str(root))
        subprocess.run(["node",str(ROOT/"scripts/test_desktop_browser.mjs")],cwd=ROOT,env=node_env,check=True,timeout=240)
        assert (root/"source-atlas/model.txt").read_text()=="version two\n"
        assert (root/"restored-through-ui/model.txt").read_text()=="version one\n"
        print(f"Browser/Rust fixture report: {root.relative_to(ROOT)}/browser-result.json")
    finally:
        if server is not None:server.shutdown();server.server_close()
        if process.stdin:process.stdin.close()
        try:process.wait(timeout=5)
        except subprocess.TimeoutExpired:process.terminate();process.wait(timeout=5)


if __name__=="__main__":main()
