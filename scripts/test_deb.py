"""Install, upgrade and remove the .deb in a private root; the computer is not changed.

dpkg runs unprivileged on an empty temporary root. Dependencies are resolved by
apt in simulation mode only. The installed window is then started on empty data.
"""
from pathlib import Path
import json
import os
import subprocess
import tempfile

ROOT=Path(__file__).resolve().parents[1]
FILES=["usr/bin/weka","usr/bin/weka-desktop","usr/bin/weka-mcp","usr/lib/weka/kopia","usr/share/applications/dev.weka.desktop.desktop","usr/share/icons/hicolor/scalable/apps/dev.weka.desktop.svg"]


def main():
    package=next((ROOT/"target/package").glob("weka_*_amd64.deb"))
    subprocess.run(["sha256sum","-c","--quiet","SHA256SUMS"],cwd=package.parent,check=True)
    plan=subprocess.run(["apt-get","install","--simulate","--no-install-recommends",str(package)],capture_output=True,text=True,env={**os.environ,"LC_ALL":"C"})
    if plan.returncode or "Inst weka " not in plan.stdout:raise SystemExit("FAIL dependencies: "+plan.stderr[-800:])
    with tempfile.TemporaryDirectory(prefix="weka-deb-") as folder:
        root=Path(folder)/"root";admin=root/"var/lib/dpkg";home=Path(folder)/"home"
        for path in [admin/"info",admin/"updates",admin/"triggers",home]:path.mkdir(parents=True)
        (admin/"status").touch()
        def dpkg(*args):
            subprocess.run(["dpkg","--force-not-root","--force-depends","--force-bad-path",f"--root={root}",f"--log={folder}/log",*args],check=True,capture_output=True,text=True)
        dpkg("--install",str(package))
        for name in FILES:assert (root/name).is_file(),name
        env={key:os.environ[key] for key in ["DISPLAY","WAYLAND_DISPLAY","XDG_RUNTIME_DIR","DBUS_SESSION_BUS_ADDRESS","LANG"] if key in os.environ}
        env.update(PATH="/usr/bin:/bin",HOME=str(home))
        version=subprocess.check_output([str(root/"usr/bin/weka"),"--version"],text=True,env=env).strip()
        data=home/".local/share/weka"
        window=subprocess.run([str(root/"usr/bin/weka-desktop"),"--data-dir",str(data),"--smoke-check"],capture_output=True,text=True,timeout=40,env=env)
        lines=[json.loads(line) for line in window.stdout.splitlines() if line.startswith("{")]
        assert window.returncode==0 and lines[0]["native_ipc"]=="PASS",window.stderr[-800:]
        before=(data/"catalog.sqlite").read_bytes()
        dpkg("--install",str(package)) # Same package again, as for an update.
        dpkg("--remove","weka")
        assert not any((root/name).exists() for name in FILES),"Files left after removal"
        assert (data/"catalog.sqlite").read_bytes()==before,"Removal must keep the person's data"
    print(f"PASS: {package.name}: dependencies, install, real window, reinstall, removal; user data kept ({version})")


if __name__=="__main__":main()
