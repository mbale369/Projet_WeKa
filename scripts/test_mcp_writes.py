"""Scoped MCP writes through real stdio + separate interactive CLI on a fixture PTY.

No user client/config/keyring, no real projects or disks. The pseudo-terminal
simulates a human only for this authorized synthetic test; it is not a sandbox
against an agent with arbitrary shell access as the same OS user.
"""
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import json
import os
import pty
import select
import sqlite3
import subprocess
import tempfile
import time
import uuid
from test_mcp_stdio import Client, ROOT, content, refused


def approve(data, plan_id, env, decision="APPROVE"):
    master, slave = pty.openpty()
    process = subprocess.Popen([str(ROOT / "target/debug/weka"), "--data-dir", str(data), "--json", "agent-plan", "approve", plan_id], stdin=slave, stdout=slave, stderr=slave, env=env, cwd=ROOT)
    os.close(slave)
    output = b""
    try:
        deadline = time.monotonic() + 5
        while b"Anything else refuses." not in output:
            left = deadline - time.monotonic()
            if left <= 0 or not select.select([master], [], [], left)[0]:
                raise RuntimeError("Interactive fixture review did not reach its prompt")
            output += os.read(master, 8192)
            if len(output) > 1024 * 1024:
                raise RuntimeError("Interactive fixture preview too large")
        os.write(master, f"{decision} {plan_id}\n".encode())
        process.wait(timeout=5)
        assert (process.returncode == 0) == (decision == "APPROVE")
    finally:
        if process.poll() is None:
            process.terminate()
            process.wait(timeout=5)
        os.close(master)


def main():
    root = Path(tempfile.mkdtemp(prefix="mcp-writes-", dir=ROOT / ".weka-test-runs"))
    secret = f"{uuid.uuid4()}-{uuid.uuid4()}"
    env = {"PATH": os.defpath, "HOME": str(root), "WEKA_MCP_FIXTURE_PASSWORD": secret,
           "WEKA_KOPIA_BINARY": str(Path.home() / ".local/share/weka-tools/kopia/0.23.1/kopia-0.23.1-linux-x64/kopia")}
    prepared = subprocess.run([str(ROOT / "target/debug/weka-mcp-fixture"), str(root)], cwd=ROOT, env=env, capture_output=True, timeout=45)
    assert prepared.returncode == 0, "Synthetic Git/Kopia bootstrap failed"
    manifest = json.loads((root / "fixture.json").read_text())
    data = Path(manifest["data_dir"])
    ids = [p["id"] for p in manifest["projects"]]
    extra = ["--enable-writes", "--allow-vault", manifest["vault_id"], "--restore-root", manifest["restore_root"], "--fixture-volume", manifest["volume"]]
    clients = []

    def client():
        value = Client(data, ids, extra, env)
        clients.append(value)
        value.start()
        return value

    def plan(c, project):
        return content(c.tool("plan_sync", {"projects": [project["id"]], "vault_id": manifest["vault_id"], "message": "synthetic reviewed request"}))["plan_id"]

    def status(c, pid):
        return content(c.tool("get_plan_status", {"plan_id": pid}))

    def call(c, name, pid):
        return c.tool(name, {"plan_id": pid})

    try:
        c = client()
        tools = {t["name"] for t in c.request("tools/list")["result"]["tools"]}
        assert "plan_sync" in tools and "approve" not in tools and "approve_plan" not in tools
        git_project = manifest["projects"][0]
        pid = plan(c, git_project)
        assert status(c, pid)["status"] == "pending"
        refused(call(c, "sync_project", pid))
        refused(c.tool("sync_project", {"plan_id": pid, "confirm": True}))
        refused(c.tool("approve_plan", {"plan_id": pid}))
        refused(call(c, "restore_version", pid))
        piped = subprocess.run([str(ROOT / "target/debug/weka"), "--data-dir", str(data), "--json", "agent-plan", "approve", pid], input=f"APPROVE {pid}\n".encode(), capture_output=True, env=env, timeout=5)
        assert piped.returncode != 0 and json.loads(piped.stdout)["error"]["code"] == "interactive_required"
        assert not list((Path(manifest["volume"]) / "vault/git").iterdir()), "Planning must not create a backup"
        approve(data, pid, env, "WRONG")
        assert status(c, pid)["status"] == "pending"
        approve(data, pid, env)
        assert content(call(c, "sync_project", pid))["status"] == "completed"
        refused(call(c, "sync_project", pid))
        assert len(content(c.tool("list_versions", {"project_id": git_project["id"]}))["versions"]) == 1

        # A second server shares the persistent approval, not an in-memory token.
        other = client()
        source = Path(git_project["source"])
        (source / "model.txt").write_bytes(b"synthetic version two\n")
        git_env = {"PATH": os.defpath, "HOME": str(root), "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull}
        for args in [["add", "model.txt"], ["commit", "-m", "second synthetic version"]]:
            subprocess.run(["/usr/bin/git", "-c", "user.name=WeKa fixture", "-c", "user.email=fixture@example.invalid", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", *args], cwd=source, env=git_env, capture_output=True, check=True, timeout=10)
        pid = plan(c, git_project)
        approve(data, pid, env)
        with ThreadPoolExecutor(max_workers=2) as pool:
            replies = list(pool.map(lambda cl: call(cl, "sync_project", pid), [c, other]))
        successes = [r for r in replies if "error" not in r and not r.get("result", {}).get("isError", False)]
        assert len(successes) == 1
        assert len(content(c.tool("list_versions", {"project_id": git_project["id"]}))["versions"]) == 2

        # Expiration and tampering cannot reuse an independent approval.
        for column, value in [("expires", 0), ("body", "tampered")]:
            pid = plan(c, git_project)
            approve(data, pid, env)
            with sqlite3.connect(data / "agent-plans.sqlite") as db:
                if column == "expires": db.execute("UPDATE plans SET expires=? WHERE id=?", (value, pid))
                else: db.execute("UPDATE plans SET body=? WHERE id=?", (value, pid))
            refused(call(c, "sync_project", pid))

        hybrid = manifest["projects"][2]
        pid = plan(c, hybrid)
        approve(data, pid, env)
        model = Path(hybrid["source"]) / "model.bin"
        original = model.read_bytes()
        stamp = model.stat()
        model.write_bytes(bytes([original[0] ^ 1]) + original[1:])
        os.utime(model, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
        rejected = call(c, "sync_project", pid)
        refused(rejected)
        assert "source_changed" in json.dumps(rejected), "Content fingerprint must detect equal size/mtime mutation"
        assert status(c, pid)["status"] == "failed"
        model.write_bytes(original)
        os.utime(model, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))

        # Scope is checked before creating a new plan or looking up an arbitrary target.
        refused(c.tool("plan_sync", {"projects": [str(uuid.uuid4())], "vault_id": manifest["vault_id"]}))
        refused(c.tool("plan_sync", {"projects": [git_project["id"]], "vault_id": str(uuid.uuid4())}))

        restored = []
        for project in manifest["projects"]:
            if project["mode"] != "git":
                pid = plan(c, project)
                if project["mode"] == "snapshot":
                    c.close()
                    clients.remove(c)
                    c = client()
                    assert status(c, pid)["status"] == "pending"
                approve(data, pid, env)
                assert content(call(c, "sync_project", pid))["status"] == "completed"
            version = content(c.tool("list_versions", {"project_id": project["id"]}))["versions"][0]["id"]
            verification = content(c.tool("plan_verify", {"version_id": version}))["plan_id"]
            approve(data, verification, env)
            assert content(call(c, "verify_backup", verification))["status"] == "completed"
            refused(c.tool("plan_restore", {"version_id": version, "target": str(root / "unapproved-target")}))
            target = Path(manifest["restore_root"]) / project["mode"]
            restoration = content(c.tool("plan_restore", {"version_id": version, "target": str(target)}))["plan_id"]
            assert not target.exists()
            approve(data, restoration, env)
            assert content(call(c, "restore_version", restoration))["status"] == "completed"
            for name in ["model.txt", "model.bin"]:
                assert (target / name).read_bytes() == (Path(project["source"]) / name).read_bytes()
            if project["mode"] != "git": assert not (target / "cache").exists()
            if project["mode"] == "hybrid": assert (target / ".git").is_dir()
            refused(call(c, "restore_version", restoration))
            restored.append(project["mode"])
        for name in ["catalog.sqlite", "agent-plans.sqlite"]:
            assert secret.encode() not in (data / name).read_bytes(), "No password in catalogue or plans"
        receipt = {"status": "PASS", "transport": "real MCP stdio", "approval": "separate CLI process; interactive fixture pseudo-terminal", "noninteractive_approval": "refused", "scope": "project, vault and restore root", "replay": "refused", "tampered_or_expired": "refused", "concurrent_execution": "one winner across two servers", "source_changed_equal_metadata": "refused", "durability": "pending plan survived server restart", "restored_exactly": restored, "secret_in_catalogue_or_plans": False, "user_profiles_or_keyring": "not accessed", "same_uid_shell_isolation": "not claimed"}
        (root / "result.json").write_text(json.dumps(receipt, indent=2) + "\n")
        print(f"PASS: scoped MCP plans, independent CLI approval, replay/races and Git/Snapshot/Hybrid restores; proof {root.relative_to(ROOT)}/result.json")
    finally:
        for item in clients:
            item.close()


if __name__ == "__main__":
    main()
