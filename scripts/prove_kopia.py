"""Real, bounded Kopia 0.23.1 proof on synthetic data only; no installation."""

import hashlib
import json
import os
from pathlib import Path
import secrets
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
INSTALL = Path.home() / ".local/share/weka-tools/kopia/0.23.1"
BINARY = INSTALL / "kopia-0.23.1-linux-x64/kopia"
ARCHIVE_SHA256 = "416d0f84a3dbb321a8b2d8f0997b1a0a6e915babe79ee76fa6e4d2bd1e1c5178"
BINARY_SHA256 = "e306c3d48b47756912928738241baffe68d1a8a16ab804ab3fbabd725a61df7f"


def hashes(directory):
    return {
        p.relative_to(directory).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest()
        for p in directory.rglob("*") if p.is_file()
    }


def main():
    started = time.monotonic()
    archive = INSTALL / "kopia-0.23.1-linux-x64.tar.gz"
    with archive.open("rb") as stream:
        archive_digest = hashlib.file_digest(stream, "sha256").hexdigest()
    if archive_digest != ARCHIVE_SHA256:
        raise RuntimeError("Archive checksum mismatch")
    with BINARY.open("rb") as stream:
        binary_digest = hashlib.file_digest(stream, "sha256").hexdigest()
    if binary_digest != BINARY_SHA256:
        raise RuntimeError("Installed binary differs from verified extraction")
    runs = ROOT / ".weka-test-runs"
    if runs.is_symlink() or runs.resolve().parent != ROOT:
        raise RuntimeError("Unsafe fixture root")
    runs.mkdir(exist_ok=True)
    base = Path(tempfile.mkdtemp(prefix="kopia-", dir=runs))
    print(f"Fixture retained: {base.relative_to(ROOT)}", flush=True)
    for name in ("home", "cache", "logs", "config", "source", "cache-reconnect", "cache-wrong"):
        (base / name).mkdir(mode=0o700)
    secret = secrets.token_urlsafe(32)
    wrong_secret = secrets.token_urlsafe(32)
    env = {
        "PATH": os.defpath, "HOME": str(base / "home"),
        "XDG_CONFIG_HOME": str(base / "config"),
        "XDG_CACHE_HOME": str(base / "cache"),
        "KOPIA_PASSWORD": secret, "KOPIA_CHECK_FOR_UPDATES": "false",
        "KOPIA_LOG_DIR": str(base / "logs"), "GOMAXPROCS": "2",
    }
    commands = []

    def disk_bytes():
        return sum(p.stat().st_size for directory in (INSTALL, runs)
                   for p in directory.rglob("*") if p.is_file())

    def run(*args, config="main", wrong=False, allow_failure=False):
        remaining = 100 - (time.monotonic() - started)
        if remaining <= 0:
            raise RuntimeError("Proof budget exceeded")
        if disk_bytes() > 150 * 1024 * 1024:
            raise RuntimeError("Cumulative installation and fixture disk budget exceeded")
        flags = [
            str(BINARY), "--config-file", str(base / "config" / f"{config}.config"),
            "--no-persist-credentials", "--no-use-keyring", "--no-auto-maintenance",
            "--disable-file-logging", "--disable-content-log", "--no-progress",
        ]
        child_env = dict(env, KOPIA_PASSWORD=wrong_secret if wrong else secret)
        result = subprocess.run(
            [*flags, *args], cwd=base, env=child_env, stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=min(20, remaining),
        )
        commands.append({"args": list(args), "config": config, "exit": result.returncode})
        if result.returncode and not allow_failure:
            safe = result.stderr.replace(secret, "[REDACTED]").replace(wrong_secret, "[REDACTED]")
            raise RuntimeError(f"Kopia command {args[:2]} failed: {safe[:1500]}")
        return result

    version = run("--version").stdout.strip()
    if not version.startswith("0.23.1 build:"):
        raise RuntimeError("Unexpected Kopia version")
    repo = base / "repository"
    connection = ["--path", str(repo), "--no-check-for-updates", "--no-enable-actions"]
    run("repository", "create", "filesystem", *connection,
        "--cache-directory", str(base / "cache"),
        "--content-cache-size-limit-mb=4", "--metadata-cache-size-limit-mb=4")
    # No server/scheduler is started; only these two explicit snapshots run.
    run("policy", "set", "--global", "--max-parallel-file-reads=2")
    source = base / "source"
    (source / "texte été.txt").write_text("WeKa version 1\n", encoding="utf-8")
    (source / "empty").write_bytes(b"")
    (source / "binary.bin").write_bytes(bytes(range(256)) * 256)
    (source / "line\nbreak.txt").write_bytes(b"unusual name\n")
    versions = []
    for index in (1, 2):
        if index == 2:
            (source / "texte été.txt").write_text("WeKa version 2\n", encoding="utf-8")
            (source / "binary.bin").write_bytes(bytes(reversed(range(256))) * 256)
            (source / "new file.txt").write_bytes(b"added in v2\n")
        expected = hashes(source)
        result = json.loads(run(
            "snapshot", "create", str(source), "--json", "--parallel=2",
            "--force-hash=100", "--pin=weka-bootstrap", "--no-send-snapshot-report",
        ).stdout)
        if not isinstance(result, dict) or result.get("incomplete"):
            raise RuntimeError("Unexpected or incomplete snapshot JSON")
        versions.append((result["id"], result["rootEntry"]["obj"], expected))
    ids = {v[0] for v in versions}
    if len(ids) != 2:
        raise RuntimeError("Expected two different snapshots")
    before_wrong = hashes(repo)
    bad = run("repository", "connect", "filesystem", *connection, "--readonly",
              "--cache-directory", str(base / "cache-wrong"),
              config="wrong", wrong=True, allow_failure=True)
    if bad.returncode == 0 or "invalid repository password" not in bad.stderr.lower():
        raise RuntimeError("Wrong password not rejected as expected")
    if hashes(repo) != before_wrong:
        raise RuntimeError("Repository changed during rejected connection")
    # A new configuration and cold cache prove a real independent reconnection.
    run("repository", "connect", "filesystem", *connection, "--readonly",
        "--cache-directory", str(base / "cache-reconnect"), config="reconnect")
    listed = json.loads(run("snapshot", "list", "--all", "--json", config="reconnect").stdout)
    if {item["id"] for item in listed} != ids:
        raise RuntimeError("Snapshot history mismatch")
    for index, (_, root_id, expected) in enumerate(versions, 1):
        target = base / f"restore-{index}"
        if target.exists():
            raise RuntimeError("Restore target must be new")
        run("snapshot", "restore", root_id, str(target), "--parallel=2",
            "--no-overwrite-files", "--no-overwrite-directories", "--no-overwrite-symlinks",
            config="reconnect")
        if hashes(target) != expected:
            raise RuntimeError("Restored names or SHA-256 mismatch")
    verify = run("snapshot", "verify", "--verify-files-percent=100", "--parallel=2",
                 "--file-parallelism=2", *sorted(ids), config="reconnect")
    if hashes(source) != versions[-1][2]:
        raise RuntimeError("Source changed during proof")
    # Check the generated configs only for persistence; never print their contents.
    for config in (base / "config").glob("*.config"):
        if secret in config.read_text() or wrong_secret in config.read_text():
            raise RuntimeError("Plaintext secret persisted unexpectedly")
    total = disk_bytes()
    if total > 150 * 1024 * 1024:
        raise RuntimeError("Disk budget exceeded")
    report = {
        "status": "PASS", "version": version, "archive_sha256": ARCHIVE_SHA256,
        "binary_sha256": binary_digest,
        "fixture": str(base.relative_to(ROOT)), "snapshot_ids": sorted(ids),
        "restored_versions": 2, "files_per_version": [len(v[2]) for v in versions],
        "sha256_by_version": [v[2] for v in versions],
        "wrong_password_exit": bad.returncode, "repository_unchanged_after_rejection": True,
        "verify_files_percent": 100, "verify_exit": verify.returncode,
        "seconds": round(time.monotonic() - started, 3), "install_and_fixture_bytes": total,
        "commands": commands, "secret_persisted": False,
    }
    with (base / "result.json").open("x", encoding="utf-8") as output:
        json.dump(report, output, ensure_ascii=False, indent=2)
        output.write("\n")
    print(f"PASS Kopia: 2 snapshots, 2 exact SHA-256 restores, wrong password rejected; {total} bytes")
    print(f"Proof seconds: {report['seconds']}; secret ephemeral, not saved")


if __name__ == "__main__":
    main()
