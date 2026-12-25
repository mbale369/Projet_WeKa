"""Bounded local tests of licence discovery; synthetic files only, retained."""
import hashlib
import importlib.util
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("release_inventory", ROOT / "scripts/release_inventory.py")
INVENTORY = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(INVENTORY)


class LicenceDiscovery(unittest.TestCase):
    def test_candidates_include_third_party_and_declared_file_without_following_links(self):
        fixture = Path(tempfile.mkdtemp(prefix="license-inventory-", dir=ROOT / ".weka-test-runs"))
        package = fixture / "package"
        package.mkdir()
        (package / "LICENSE-MIT").write_text("synthetic license, not a legal grant\n")
        (package / "THIRD_PARTY").write_text("synthetic separate notice\n")
        (package / "terms.txt").write_text("synthetic declared license\n")
        outside = fixture / "outside.txt"
        outside.write_text("must not be inventoried\n")
        (package / "NOTICE-link").symlink_to(outside)
        candidates = INVENTORY.texts(package, "terms.txt")
        self.assertEqual([p["file"] for p in candidates], ["LICENSE-MIT", "THIRD_PARTY", "terms.txt"])
        self.assertEqual(candidates[0]["sha256"], hashlib.sha256((package / "LICENSE-MIT").read_bytes()).hexdigest())
        self.assertEqual(INVENTORY.texts(package, "../outside.txt"), INVENTORY.texts(package))


if __name__ == "__main__":
    unittest.main()
