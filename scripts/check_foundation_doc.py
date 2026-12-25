"""Static local-link and JS interaction checks; not a browser rendering test."""
from html.parser import HTMLParser
from pathlib import Path
import subprocess
import shutil

ROOT=Path(__file__).resolve().parents[1]


class Page(HTMLParser):
    def __init__(self):
        super().__init__();self.links=[];self.scripts=[];self.in_script=False
    def handle_starttag(self,tag,attrs):
        values=dict(attrs)
        if tag=="a" and "href" in values:self.links.append(values["href"])
        if tag=="img" and "src" in values:self.links.append(values["src"])
        if tag=="script":
            if "src" in values:raise ValueError("Remote script not allowed")
            self.in_script=True
        if tag in ("link","img","iframe") and any(str(v).startswith("http") for _,v in attrs):
            raise ValueError("Remote resource not allowed")
    def handle_endtag(self,tag):
        if tag=="script":self.in_script=False
    def handle_data(self,data):
        if self.in_script:self.scripts.append(data)


def main():
    path=ROOT/"docs/architecture/foundation.html"
    page=Page();page.feed(path.read_text())
    for link in page.links:
        if link.startswith(("https:","#")):continue
        if not (path.parent/link).is_file():raise ValueError(f"Broken link: {link}")
    source="\n".join(page.scripts)
    node=shutil.which("node")
    if node is None:raise RuntimeError("Existing Node required; no automatic installation")
    subprocess.run([str(node),"--check"],input=source,text=True,check=True,timeout=5)
    harness='''const vm=require("node:vm"),assert=require("node:assert/strict");
const nodes={step:{textContent:""},prev:{},next:{}};
for(const name of ["prev","next"])nodes[name].addEventListener=(_,fn)=>{nodes[name].click=fn;};
const source=require("node:fs").readFileSync(0,"utf8");
vm.runInNewContext(source,{document:{getElementById:id=>nodes[id]}});
assert.equal(nodes.prev.disabled,true);assert.match(nodes.step.textContent,/1 \\/ 6/);
for(let i=0;i<10;i++)nodes.next.click();assert.equal(nodes.next.disabled,true);assert.match(nodes.step.textContent,/6 \\/ 6/);
for(let i=0;i<10;i++)nodes.prev.click();assert.equal(nodes.prev.disabled,true);assert.match(nodes.step.textContent,/1 \\/ 6/);
console.log("PASS: local HTML links, JS syntax and bounded previous/next interactions (stub DOM; not browser rendering)");'''
    subprocess.run([str(node),"-e",harness],input=source,text=True,check=True,timeout=5)


if __name__=="__main__":main()
