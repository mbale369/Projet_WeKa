"""Static boundary checks, not a penetration or dependency vulnerability audit."""
import json
from pathlib import Path
import re
import tomllib

ROOT=Path(__file__).resolve().parents[1]


def main():
    native=ROOT/"apps/desktop/src-tauri"
    config=json.loads((native/"tauri.conf.json").read_text())
    capability=json.loads((native/"capabilities/main.json").read_text())
    assert capability["windows"]==["main"] and capability["permissions"]==["allow-desktop-call"] and "remote" not in capability
    policy=config["app"]["security"]["csp"]
    assert "script-src 'self';" in policy and "unsafe-eval" not in policy and "frame-src 'none'" in policy and "object-src 'none'" in policy
    assert "https:" not in policy and "*" not in policy
    assert config["app"]["windows"][0]["minWidth"]==480 and config["app"]["windows"][0]["minHeight"]==640
    cargo=tomllib.loads((native/"Cargo.toml").read_text())
    assert cargo["features"]["default"]==[]
    fixture=next(b for b in cargo["bin"] if b["name"]=="weka-desktop-fixture")
    assert fixture["required-features"]==["fixture-harness"]
    assert all("shell" not in p and "plugin-fs" not in p for p in cargo["dependencies"])
    bundles=list((ROOT/"apps/desktop/dist/assets").glob("*.js"))
    assert bundles
    for path in bundles:
        content=path.read_text()
        assert "/_rpc" not in content and "WEKA_TEST_TOKEN" not in content
    for path in (ROOT/"apps/desktop/dist/assets").glob("*.css"):
        assert not re.search(r"url\([\"']?https?://",path.read_text())
    print("PASS: local-only capability/CSP, separate fixture executable, no test HTTP transport or remote CSS resource in production bundle")


if __name__=="__main__":main()
