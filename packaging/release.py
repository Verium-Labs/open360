"""Run only on a trusted Mac. CI never needs access to signing keys."""
import base64
import getpass
import hashlib
import json
from pathlib import Path
import re
import secrets
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

REPO = "Verium-Labs/open360"
NS = "http://www.andymatuschak.org/xml-namespaces/sparkle"
ET.register_namespace("sparkle", NS)
SDK = Path("build/bin/sign_update")
PLATFORMS = ("macos", "windows")


def run(*args, data=None):
    return subprocess.check_output(args, input=data).decode().strip()


def public(seed):
    return run("swift", "-module-cache-path", "build/swift", "-e", """
        import CryptoKit
        import Foundation
        let key = try Curve25519.Signing.PrivateKey(
            rawRepresentation: FileHandle.standardInput.readDataToEndOfFile())
        print(key.publicKey.rawRepresentation.base64EncodedString())
    """, data=base64.b64decode(seed, validate=True))


def read_key(platform):
    return getpass.getpass(f"Paste the {platform} key from your private storage bucket (hidden): ").strip().encode()


def setup():
    for platform in PLATFORMS:
        path = Path(f"packaging/{platform}.pub")
        if path.exists():
            print(f"Keeping existing {path}")
            continue
        input(f"Prepare to save open360-{platform}.key in your private storage bucket. Press Return to copy the key.")
        seed = base64.b64encode(secrets.token_bytes(32))
        run("pbcopy", data=seed)
        input("Save the key as a private object in the bucket, then press Return to clear the clipboard.")
        run("pbcopy", data=b"")
        if not secrets.compare_digest(seed, read_key(platform)):
            raise SystemExit("Key mismatch. No public key written for this platform.")
        run("pbcopy", data=b"")
        path.write_text(public(seed) + "\n")


def sign(seed, path):
    args = [SDK, "--ed-key-file", "-", "-p", path]
    signature = run(*args, data=seed + b"\n")
    verify = [SDK, "--ed-key-file", "-", "--verify", path]
    if signature:
        verify.append(signature)
    run(*verify, data=seed + b"\n")
    return signature


def feeds(folder, version, build, keys, notes):
    base = f"https://github.com/{REPO}/releases/download/v{version}/"
    outputs = []
    for platform, suffix in (("macos", "macOS-arm64.dmg"), ("windows", "Windows-x64-Setup.exe"),
                             ("portable", "Windows-x64-Portable.zip")):
        archive = folder / f"Open360-Link-{version}-{suffix}"
        rss = ET.Element("rss", version="2.0")
        channel = ET.SubElement(rss, "channel")
        ET.SubElement(channel, "title").text = "Open360 Link"
        if platform == "macos":
            ET.SubElement(channel, f"{{{NS}}}bundleIdentifier").text = "local.frame.link"
        item = ET.SubElement(channel, "item")
        ET.SubElement(item, "title").text = f"Open360 Link {version}"
        ET.SubElement(item, f"{{{NS}}}version").text = str(build)
        ET.SubElement(item, f"{{{NS}}}shortVersionString").text = version
        ET.SubElement(item, "description").text = notes
        if platform == "portable":
            # A link-only WinSparkle item opens the ZIP in the browser.
            ET.SubElement(item, "link").text = base + archive.name
        else:
            enclosure = ET.SubElement(item, "enclosure", url=base + archive.name,
                                      length=str(archive.stat().st_size), type="application/octet-stream")
            enclosure.set(f"{{{NS}}}edSignature", sign(keys[platform], archive))
            if platform == "windows":
                enclosure.set(f"{{{NS}}}os", "windows")
        feed = folder / f"{platform}.xml"
        ET.ElementTree(rss).write(feed, encoding="utf-8", xml_declaration=True)
        if platform == "macos":
            sign(keys[platform], feed)
        outputs.extend([archive, feed])
    return outputs


def release(run_id):
    if not SDK.is_file():
        raise SystemExit("Prepare Sparkle first. See packaging/UPDATES.md.")
    version = json.loads(run("cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"))["packages"][0]["version"]
    tag = "v" + version
    build = int(Path("packaging/build-number").read_text())
    if not re.fullmatch(r"v\d+\.\d+\.\d+(-alpha\.\d+)?", tag) or build <= 2:
        raise SystemExit("Invalid version or build number.")
    info = json.loads(run("gh", "run", "view", run_id, "-R", REPO, "--json",
                          "workflowName,headSha,headBranch,conclusion,event"))
    if (info["workflowName"] != "Rust" or info["event"] != "push" or info["conclusion"] != "success"
            or info["headBranch"] != tag or info["headSha"] != run("git", "rev-parse", "HEAD")
            or run("git", "rev-parse", tag + "^{commit}") != info["headSha"]
            or run("git", "status", "--porcelain")):
        raise SystemExit("Expected a clean checkout at the successful tag build.")
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        for os_name in ("macOS", "Windows"):
            run("gh", "run", "download", run_id, "-R", REPO, "-n", "release-" + os_name, "-D", folder)
        print(f"{tag}, build {build}, commit {info['headSha']}")
        for path in sorted(folder.iterdir()):
            print(hashlib.sha256(path.read_bytes()).hexdigest(), path.name)
        notes = input("Short release summary for the updater: ").strip()
        if not notes or input(f"Type {tag} to sign these packages and publish: ") != tag:
            raise SystemExit("Cancelled.")
        keys = {}
        for platform in PLATFORMS:
            seed = read_key(platform)
            run("pbcopy", data=b"")
            if public(seed) != Path(f"packaging/{platform}.pub").read_text().strip():
                raise SystemExit(f"Wrong {platform} key.")
            keys[platform] = seed
        files = feeds(folder, version, build, keys, notes)
        flags = ["--prerelease", "--latest=false"] if "-alpha." in tag else []
        print(run("gh", "release", "create", tag, "-R", REPO, "--verify-tag", "--generate-notes",
                  "--title", f"Open360 Link {tag}", "--notes", notes + "\n\nThe macOS app is locally signed and unnotarized. Windows builds are unsigned.",
                  *flags, *files))
        run("gh", "workflow", "run", "updates.yml", "-R", REPO, "--ref", "main")
        print("Update feeds queued. Check the Update feeds workflow on GitHub.")


if __name__ == "__main__":
    if len(sys.argv) != 2 or not (sys.argv[1] == "setup" or sys.argv[1].isdigit()):
        raise SystemExit("Usage: python3 packaging/release.py setup | RUN_ID")
    if not sys.stdin.isatty():
        raise SystemExit("Run interactively on a trusted Mac.")
    if sys.argv[1] == "setup":
        setup()
    else:
        release(sys.argv[1])
