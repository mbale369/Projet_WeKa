"""Render icons/mark.svg (single source of the WeKa logo) to icons/icon.png.

Uses the Chrome already installed, offline, with a throw-away profile.
"""
from pathlib import Path
import struct
import subprocess
import tempfile

ICONS=Path(__file__).resolve().parents[1]/"apps/desktop/src-tauri/icons"
SIZE=256


def main():
    source=(ICONS/"mark.svg").read_text()
    with tempfile.TemporaryDirectory(prefix="weka-icon-") as folder:
        page=Path(folder)/"icon.html";image=Path(folder)/"icon.png"
        page.write_text(f"<style>*{{margin:0}}svg{{display:block;width:{SIZE}px;height:{SIZE}px}}</style>{source}")
        subprocess.run(["/usr/bin/google-chrome","--headless","--hide-scrollbars","--force-device-scale-factor=1",
            "--default-background-color=00000000",f"--user-data-dir={folder}/profile",f"--window-size={SIZE},{SIZE}",
            f"--screenshot={image}",page.as_uri()],check=True,capture_output=True,timeout=60)
        data=image.read_bytes()
    assert data[:8]==b"\x89PNG\r\n\x1a\n"
    width,height,depth,color=struct.unpack("!2I2B",data[16:26])
    assert (width,height,depth,color)==(SIZE,SIZE,8,6),"Square RGBA icon required"
    (ICONS/"icon.png").write_bytes(data)
    print(f"PASS: {SIZE}x{SIZE} RGBA icon rendered from mark.svg")


if __name__=="__main__":main()
