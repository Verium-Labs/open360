# Publishing Open360 Link updates

Blacksmith builds and tests both applications. Tagged runs keep the DMG, installer and ZIP as staging artifacts for seven days. Treat build artifacts as public on this public repository. Publishing requires a separate local signing step.

## One-time setup

Use a trusted Mac with Xcode tools, Python 3, Rust, GitHub CLI and a private storage bucket. Block public access to the bucket, enable encryption at rest and restrict access to release maintainers. Keep the bucket separate from the public update feeds. The script does not connect to your storage provider. Review the checkout, especially the release script and workflows. A compromised script or unlocked computer can read a key while you use it. Disable clipboard history and sharing while handling keys.

```sh
python3 packaging/release.py setup
```

For each platform the script copies a new random Ed25519 seed to the clipboard. Save the exact text as a private object named `open360-macos.key` or `open360-windows.key` in the bucket, return to Terminal and press Return to clear the clipboard. Copy the saved key back into the hidden prompt to confirm. The script clears the clipboard again and writes only the public keys to packaging/macos.pub and packaging/windows.pub. Keep a separate encrypted backup of both keys. Losing a key may require users to reinstall manually.

Commit both public files and merge them with the updater before tagging. Ordinary CI runs without public keys use disposable keys. Tagged builds fail if either key is missing. No production key belongs in GitHub or the checkout.

GitHub Pages should use GitHub Actions with the github-pages environment restricted to main. The Update feeds workflow publishes the entire Pages site for this repository.

## Each release

1. Bump the Cargo version and lockfile, and increment packaging/build-number across **all** channels. The first updater build is 0.1.0-alpha.2, build 3. Merge before tagging. Review the scripts, embedded public keys and commit.
2. Push a matching tag, for example `git tag v0.1.0-alpha.2 && git push origin v0.1.0-alpha.2`. Wait for both Blacksmith jobs. Find the numeric run ID in the Actions URL.
3. In a clean checkout at that exact tagged commit, download the pinned Sparkle tools and run the signer.

```sh
bash packaging/update-sdk.sh local
python3 packaging/test_updates.py
python3 packaging/release.py RUN_ID
```

Replace RUN_ID with the number. Check the commit and artifact hashes against the builds you trust before confirming. CI builds are part of the trust chain. Signing a compromised build would authorize it. Enter each key from the private bucket at the hidden prompts. The tool verifies key matches and signatures, publishes the GitHub release, then dispatches Update feeds on main. If deployment fails after publishing, rerun Update feeds on main without signing again.

4. Verify the XML at https://verium-labs.github.io/open360/updates/alpha/macos.xml and the adjacent windows.xml and portable.xml. Stable releases also populate updates/stable/ and move alpha testers onto stable builds. Subsequent alphas leave the stable feed alone.
5. On test machines, install the previous updater build and check Settings → General. Confirm the offered version, defer while recording, then install and check relaunch, preferences and scenes. Test a paused recording too. Windows portable should offer a ZIP download only. The original alpha.1 needs one manual upgrade.

Sparkle verifies the signed feed and DMG. WinSparkle verifies the installer signature and uses fixed local installer arguments. The Windows feed, portable browser downloads and first downloads still rely on GitHub and HTTPS. Apple Developer ID, notarization and Windows publisher signing remain separate.
