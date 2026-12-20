"""Smoke-test packaging with disposable keys and the pinned Sparkle CLI."""
import base64
from pathlib import Path
import secrets
import subprocess
import tempfile
import unittest
import xml.etree.ElementTree as ET

import release


class UpdateTests(unittest.TestCase):
    def test_feeds(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            version = "0.1.0-alpha.10"
            for suffix in ["macOS-arm64.dmg", "Windows-x64-Setup.exe", "Windows-x64-Portable.zip"]:
                (root / f"Open360-Link-{version}-{suffix}").write_bytes(secrets.token_bytes(128))
            keys = {p: base64.b64encode(secrets.token_bytes(32)) for p in release.PLATFORMS}
            files = release.feeds(root, version, 12, keys, "Fix A & B")
            self.assertEqual(len(files), 6)
            for platform in (*release.PLATFORMS, "portable"):
                item = ET.parse(root / f"{platform}.xml").find("channel/item")
                self.assertEqual(item.findtext(f"{{{release.NS}}}version"), "12")
                self.assertEqual(item.findtext("description"), "Fix A & B")
                enclosure = item.find("enclosure")
                if platform == "portable":
                    self.assertIsNone(enclosure)
                    self.assertTrue(item.findtext("link").endswith("-Portable.zip"))
                    continue
                archive = root / enclosure.get("url").split("/")[-1]
                self.assertEqual(enclosure.get("length"), str(archive.stat().st_size))
                archive.write_bytes(b"tampered")
                result = subprocess.run([release.SDK, "--verify", "--ed-key-file", "-", archive,
                                         enclosure.get(f"{{{release.NS}}}edSignature")],
                                        input=keys[platform] + b"\n", capture_output=True)
                self.assertNotEqual(result.returncode, 0)


if __name__ == "__main__":
    unittest.main()
