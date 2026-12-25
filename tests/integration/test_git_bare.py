"""Real Git proof on generated data, never on the WeKa repository or user files."""

import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]


class GitBareProof(unittest.TestCase):
    @unittest.skipUnless(shutil.which("git"), "Git missing: gate BLOCKED")
    def test_two_versions_restore_exactly(self):
        runs = ROOT / ".weka-test-runs"
        runs.mkdir(exist_ok=True)
        if runs.is_symlink() or runs.resolve().parent != ROOT:
            self.fail("Unsafe fixture root")
        self.base = Path(tempfile.mkdtemp(prefix="git-", dir=runs))
        self.addCleanup(lambda: print(f"Fixture retained: {self.base.relative_to(ROOT)}"))
        home = self.base / "home"
        home.mkdir()
        hooks = self.base / "hooks"
        hooks.mkdir()
        template = self.base / "template"
        template.mkdir()
        self.env = {
            "PATH": os.defpath,
            "HOME": str(home),
            "XDG_CONFIG_HOME": str(home),
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_TERMINAL_PROMPT": "0",
            "GIT_ALLOW_PROTOCOL": "file",
            "GIT_TEMPLATE_DIR": str(template),
            "GIT_AUTHOR_DATE": "2026-01-01T00:00:00+00:00",
            "GIT_COMMITTER_DATE": "2026-01-01T00:00:00+00:00",
            "LC_ALL": "C.UTF-8",
        }
        self.git = [
            str(Path(shutil.which("git")).resolve()),
            "-c", "user.name=WeKa fixture",
            "-c", "user.email=fixture@example.invalid",
            "-c", "commit.gpgsign=false",
            "-c", f"core.hooksPath={hooks}",
            "-c", "core.autocrlf=false",
        ]
        source, bare = self.base / "source", self.base / "vault.git"
        self.run_git("init", "--initial-branch=main", str(source))
        self.run_git("init", "--bare", "--initial-branch=main", str(bare))
        (source / "texte été.txt").write_text("WeKa version 1\n", encoding="utf-8")
        (source / "empty").write_bytes(b"")
        (source / "binary.bin").write_bytes(bytes(range(256)) * 256)
        if os.name != "nt":
            (source / "line\nbreak.txt").write_bytes(b"unusual filename\n")
        self.run_git("add", "--all", cwd=source)
        self.run_git("commit", "-m", "fixture version 1", cwd=source)
        first = self.run_git("rev-parse", "HEAD", cwd=source).strip()
        v1 = self.fingerprints(source)
        (source / "texte été.txt").write_text("WeKa version 2\n", encoding="utf-8")
        (source / "binary.bin").write_bytes(bytes(reversed(range(256))) * 256)
        (source / "new file.txt").write_bytes(b"added in version 2\n")
        self.run_git("add", "--all", cwd=source)
        self.run_git("commit", "-m", "fixture version 2", cwd=source)
        second = self.run_git("rev-parse", "HEAD", cwd=source).strip()
        self.assertNotEqual(first, second)
        v2 = self.fingerprints(source)
        self.run_git("push", str(bare), "refs/heads/main:refs/heads/main", cwd=source)
        self.assertEqual(self.run_git("rev-list", "--count", "main", cwd=bare).strip(), "2")
        self.run_git("fsck", "--strict", cwd=bare)
        for index, (commit, expected) in enumerate(((first, v1), (second, v2)), 1):
            target = self.base / f"restore-{index}"
            self.assertFalse(target.exists())
            self.run_git("clone", "--no-local", str(bare), str(target))
            self.run_git("checkout", "--detach", commit, cwd=target)
            self.assertEqual(self.fingerprints(target), expected)
        self.assertEqual(self.fingerprints(source), v2)
        self.assertEqual(self.run_git("status", "--porcelain=v2", "-z", cwd=source), "")
        print(f"PASS Git bare: 2 commits, 2 exact SHA-256 restores, {len(v2)} files in v2")

    def run_git(self, *args, cwd=None):
        result = subprocess.run(
            [*self.git, *args], cwd=cwd or self.base, env=self.env,
            capture_output=True, text=True, encoding="utf-8", timeout=20,
        )
        if result.returncode:
            self.fail(f"Git {args[0]} failed ({result.returncode}): {result.stderr}")
        return result.stdout

    @staticmethod
    def fingerprints(directory):
        return {
            path.relative_to(directory).as_posix(): hashlib.sha256(path.read_bytes()).hexdigest()
            for path in directory.rglob("*")
            if path.is_file() and ".git" not in path.relative_to(directory).parts
        }


if __name__ == "__main__":
    unittest.main()
