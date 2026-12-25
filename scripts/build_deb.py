"""Build weka_<version>_amd64.deb: one file to double-click, with Kopia included.

Uses only release binaries already built and dpkg-deb. No network, no sudo, and
nothing is installed. Output: target/package/.
"""
from pathlib import Path
import hashlib
import json
import os
import shutil
import subprocess
import tomllib

ROOT=Path(__file__).resolve().parents[1]
KOPIA=Path.home()/".local/share/weka-tools/kopia/0.23.1/kopia-0.23.1-linux-x64"
KOPIA_SHA256="e306c3d48b47756912928738241baffe68d1a8a16ab804ab3fbabd725a61df7f"
DEPENDS="libc6 (>= 2.39), libgtk-3-0t64 | libgtk-3-0, libwebkit2gtk-4.1-0, git, udisks2"
DESKTOP="""[Desktop Entry]
Type=Application
Name=WeKa
Comment=Back up your projects on your own disk
Comment[fr]=Sauvegardez vos projets sur votre propre disque
Exec=weka-desktop
Icon=dev.weka.desktop
Terminal=false
Categories=Utility;Archiving;
StartupWMClass=weka-desktop
"""


def rust_notices():
    """Licence texts of the crates linked on Linux, read from the local Cargo cache."""
    cargo=shutil.which("cargo") or str(Path.home()/".cargo/bin/cargo")
    data=json.loads(subprocess.check_output([cargo,"metadata","--format-version=1","--locked","--offline","--filter-platform","x86_64-unknown-linux-gnu","--features","weka-desktop/native,weka-desktop/custom-protocol"],cwd=ROOT))
    lines=["Third-party Rust components of WeKa","Sources: https://crates.io/crates/<name>/<version>",""];missing=[]
    for package in sorted((p for p in data["packages"] if p["source"]),key=lambda p:(p["name"],p["version"])):
        folder=Path(package["manifest_path"]).parent
        texts=[p for p in sorted(folder.iterdir()) if p.is_file() and p.name.lower().startswith(("license","licence","copying","notice","copyright","unlicense"))]
        lines+=["="*78,f"{package['name']} {package['version']} - {package['license'] or package['license_file']}","Authors: "+(", ".join(package["authors"]) or "see the source page"),""]
        if not texts:missing.append(package["name"])
        for path in texts:lines+=[f"--- {path.name}",path.read_text(encoding="utf-8",errors="replace"),""]
    extra=(ROOT/"docs/setup/rust-licenses-upstream.txt").read_text()
    return "\n".join([*lines,extra]),[name for name in missing if name not in extra]


def main():
    version=tomllib.loads((ROOT/"Cargo.toml").read_text())["workspace"]["package"]["version"]
    out=ROOT/"target/package";tree=out/"tree"
    if tree.exists():shutil.rmtree(tree) # Only this script writes here.
    def put(source,target,mode=0o644):
        target=tree/target;target.parent.mkdir(parents=True,exist_ok=True)
        target.write_bytes(source if isinstance(source,bytes) else Path(source).read_bytes());target.chmod(mode)
    # Refuse to package binaries older than the code they should contain.
    program=ROOT/"target/release/weka-desktop";sources=[p for folder in ["crates","apps/desktop/src","apps/desktop/src-tauri/src","apps/desktop/src-tauri/icons"] for p in (ROOT/folder).rglob("*") if p.is_file() and "test" not in str(p.relative_to(ROOT))]
    stale=[p.name for p in sources if p.stat().st_mtime>program.stat().st_mtime]
    if stale or any(p.name.encode() not in program.read_bytes() for p in (ROOT/"apps/desktop/dist/assets").iterdir()):raise SystemExit(f"Rebuild the interface, then the release: {stale[:3]}")
    home=str(Path.home()).encode();neutral=b"/build"+b"/"*(len(home)-6)
    for name in ["weka","weka-desktop","weka-mcp"]:
        # Panic messages contain source paths: same-length replacement hides the builder's name.
        put((ROOT/"target/release"/name).read_bytes().replace(home,neutral),f"usr/bin/{name}",0o755)
        assert home not in (tree/"usr/bin"/name).read_bytes()
    kopia=(KOPIA/"kopia").read_bytes()
    if hashlib.sha256(kopia).hexdigest()!=KOPIA_SHA256:raise SystemExit("Kopia differs from the verified build")
    put(kopia,"usr/lib/weka/kopia",0o755)
    put(DESKTOP.encode(),"usr/share/applications/dev.weka.desktop.desktop")
    icons=ROOT/"apps/desktop/src-tauri/icons"
    put(icons/"mark.svg","usr/share/icons/hicolor/scalable/apps/dev.weka.desktop.svg")
    put(icons/"icon.png","usr/share/icons/hicolor/256x256/apps/dev.weka.desktop.png")
    notices,missing=rust_notices();doc="usr/share/doc/weka/"
    if missing:raise SystemExit("Licence text missing: "+", ".join(missing))
    put(ROOT/"LICENSE",doc+"copyright");put(KOPIA/"LICENSE",doc+"LICENSE.kopia")
    put(ROOT/"apps/desktop/THIRD_PARTY_NOTICES.md",doc+"THIRD_PARTY_NOTICES.md");put(notices.encode(),doc+"THIRD_PARTY_RUST.txt")
    size=sum(p.stat().st_size for p in tree.rglob("*") if p.is_file())//1024
    control=f"""Package: weka
Version: {version}
Architecture: amd64
Maintainer: mbale369 <219357319+mbale369@users.noreply.github.com>
Installed-Size: {size}
Depends: {DEPENDS}
Recommends: xdg-desktop-portal, gnome-keyring
Section: utils
Priority: optional
Homepage: https://github.com/mbale369/Projet_WeKa
Description: Local versions and backups for your projects
 WeKa keeps every version of your projects on your own external disk,
 without an account and without the Internet. Experimental.
"""
    put(control.encode(),"DEBIAN/control")
    for folder in [tree,*(p for p in tree.rglob("*") if p.is_dir())]:folder.chmod(0o755)
    package=out/f"weka_{version}_amd64.deb"
    subprocess.run(["dpkg-deb","--root-owner-group","-Zxz","--build",str(tree),str(package)],check=True,stdout=subprocess.DEVNULL,env={**os.environ,"XZ_OPT":"-T2"})
    digest=hashlib.sha256(package.read_bytes()).hexdigest()
    (out/"SHA256SUMS").write_text(f"{digest}  {package.name}\n")
    print(f"PASS: {package.relative_to(ROOT)} {package.stat().st_size/1048576:.1f} MiB")


if __name__=="__main__":main()
