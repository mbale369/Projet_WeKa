"""Hostile MCP client against the real stdio server; synthetic fixture only.

Tries to leave the granted scope, crash the server and mislead the human review.
Same limits as test_mcp_writes: this is not a sandbox against a program that
already runs with the user's own account.
"""
from pathlib import Path
import json
import os
import subprocess
import tempfile
import uuid
from test_mcp_stdio import Client, ROOT, content, refused


def alive(data, ids, extra, env, payload):
    """A broken message may close the session, never crash the process."""
    client = Client(data, ids, extra, env)
    try:
        client.start()
        try:
            client.send(payload)
            client.receive()
        except (RuntimeError, BrokenPipeError):
            pass
        code = client.process.poll()
        assert code is None or code >= 0, f"server killed by signal {code}"
    finally:
        client.process.kill()
        client.process.wait(timeout=5)


def main():
    root = Path(tempfile.mkdtemp(prefix="mcp-attacks-", dir=ROOT / ".weka-test-runs"))
    env = {"PATH": os.defpath, "HOME": str(root), "WEKA_MCP_FIXTURE_PASSWORD": f"{uuid.uuid4()}-{uuid.uuid4()}",
           "WEKA_KOPIA_BINARY": str(Path.home() / ".local/share/weka-tools/kopia/0.23.1/kopia-0.23.1-linux-x64/kopia")}
    made = subprocess.run([str(ROOT / "target/debug/weka-mcp-fixture"), str(root)], cwd=ROOT, env=env, capture_output=True, timeout=45)
    assert made.returncode == 0, "Synthetic bootstrap failed"
    fixture = json.loads((root / "fixture.json").read_text())
    data, vault = Path(fixture["data_dir"]), fixture["vault_id"]
    granted, hidden = fixture["projects"][0], fixture["projects"][1]
    extra = ["--enable-writes", "--allow-vault", vault, "--restore-root", fixture["restore_root"], "--fixture-volume", fixture["volume"]]
    client = Client(data, [granted["id"]], extra, env)
    try:
        client.start()
        # Another project or disk than the granted ones.
        for name, arguments in [
            ("get_project_status", {"project_id": hidden["id"]}),
            ("list_versions", {"project_id": hidden["id"]}),
            ("list_versions", {"project_id": "../" + granted["id"]}),
            ("list_versions", {"project_id": granted["id"] + "' OR '1'='1"}),
            ("plan_sync", {"projects": [hidden["id"]], "vault_id": vault}),
            ("plan_sync", {"projects": [granted["id"], hidden["id"]], "vault_id": vault}),
            ("plan_sync", {"projects": [granted["id"]], "vault_id": str(uuid.uuid4())}),
            ("plan_sync", {"projects": [granted["id"]] * 2, "vault_id": vault}),
        ]:
            refused(client.tool(name, arguments))

        def plan(message):
            return content(client.tool("plan_sync", {"projects": [granted["id"]], "vault_id": vault, "message": message}))["plan_id"]

        # Hidden characters must not repaint the review shown to the human.
        pid = plan("ok\u202e gnp.eliferp\u009b2J\u001b[2J\u200b")
        shown = subprocess.run([str(ROOT / "target/debug/weka"), "--data-dir", str(data), "agent-plan", "show", pid], env=env, capture_output=True, timeout=10)
        assert shown.returncode == 0
        text = shown.stdout.decode()
        assert "\\u202e" in text and "\\u009b" in text and "\\u001b" in text
        assert not any(c in text for c in "\u202e\u009b\u001b\u200b")

        # A real version, then restorations outside the granted folder.
        from test_mcp_writes import approve
        approve(data, pid, env)
        assert content(client.tool("sync_project", {"plan_id": pid}))["status"] == "completed"
        version = content(client.tool("list_versions", {"project_id": granted["id"]}))["versions"][0]["id"]
        inside = Path(fixture["restore_root"])
        outside = root / "outside"
        outside.mkdir()
        (inside / "link").symlink_to(outside)
        for target in [outside / "a", inside / ".." / "outside" / "a", inside / "link" / "a", Path(granted["source"]) / "a", Path(fixture["volume"]) / "a", Path("relative/a"), inside]:
            refused(client.tool("plan_restore", {"version_id": version, "target": str(target)}))
        assert not list(outside.iterdir())
    finally:
        client.process.kill()
        client.process.wait(timeout=5)
    deep = b"[" * 200_000 + b"]" * 200_000
    call = b'{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"list_projects","arguments":{"offset":%s}}}\n'
    for payload in [b"x" * (3 * 1024 * 1024) + b"\n", call % deep, b"\xff\xfe\x00\n", b'{"$serde_json::private::RawValue":"' + b"[" * 100_000 + b'"}\n']:
        alive(data, [granted["id"]], extra, env, payload)
    print("PASS MCP attacks: scope, SQL and path escapes, symlink, hidden characters, oversized and nested input; synthetic only")


if __name__ == "__main__":
    main()
