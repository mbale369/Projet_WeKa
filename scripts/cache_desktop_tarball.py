"""Recover one timed-out npm archive through curl, verifying the existing lockfile.

Uses the same npm content-addressed cache, no index modification or install script.
Only registry.npmjs.org URLs and SHA-512 integrity from this project's lockfile.
"""
import base64
import hashlib
import json
from pathlib import Path
import subprocess
import sys

ROOT=Path(__file__).resolve().parents[1]


def cache_one(name,package):
    url,integrity=package["resolved"],package["integrity"]
    if not url.startswith("https://registry.npmjs.org/") or not integrity.startswith("sha512-"):
        raise RuntimeError("Unsupported archive origin/integrity; refusing")
    path=ROOT/".weka-test-runs"/("desktop-archive-"+hashlib.sha256(url.encode()).hexdigest()[:16]+".tgz")
    if not path.exists():
        subprocess.run(["curl","--fail","--location","--proto","=https","--connect-timeout","5","--max-time","30","--max-filesize","20000000","--output",str(path),url],check=True,timeout=35)
    digest=base64.b64encode(hashlib.sha512(path.read_bytes()).digest()).decode()
    if "sha512-"+digest!=integrity:raise RuntimeError("Archive integrity mismatch; no cache insertion")
    subprocess.run(["npm","cache","add",str(path),"--ignore-scripts","--no-audit","--no-fund"],check=True,timeout=20)
    print(f"PASS: {name} archive matches locked SHA-512 and is in the existing npm cache")


def main():
    lock=json.loads((ROOT/"apps/desktop/package-lock.json").read_text())
    if sys.argv[1]!="--missing":
        name=sys.argv[1];cache_one(name,lock["packages"][f"node_modules/{name}"]);return
    candidates=[]
    for key,package in lock["packages"].items():
        if not key or not package.get("resolved","").startswith("https://registry.npmjs.org/"):continue
        if package.get("os") and "linux" not in package["os"]:continue
        if package.get("cpu") and "x64" not in package["cpu"]:continue
        if package.get("libc") and "glibc" not in package["libc"]:continue
        candidates.append({"name":key,"integrity":package["integrity"]})
    probe='''const fs=require("node:fs"),path=require("node:path"),{createRequire}=require("node:module");
const req=createRequire(process.execPath);const cache=req("../lib/node_modules/npm/node_modules/cacache");
const input=JSON.parse(fs.readFileSync(0,"utf8"));
Promise.all(input.map(async p=>await cache.get.hasContent(path.join(process.env.HOME,".npm/_cacache"),p.integrity)?null:p.name)).then(v=>console.log(JSON.stringify(v.filter(Boolean))));'''
    result=subprocess.run(["node","-e",probe],input=json.dumps(candidates),text=True,capture_output=True,check=True,timeout=15)
    missing=json.loads(result.stdout)
    if len(missing)>80:raise RuntimeError("Too many missing archives; re-evaluate download budget")
    print(f"Missing locked host-compatible archives: {len(missing)}",flush=True)
    for key in missing:
        cache_one(key.removeprefix("node_modules/"),lock["packages"][key])


if __name__=="__main__":main()
