use crate::{PACKAGES, Project, run, signing};
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn sparkle(key: &str, operation: &str, path: &Path, signature: &str) -> Result<Output> {
    let mut command = Command::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../build/sdk/bin/sign_update"
    ));
    command
        .env_remove("OPEN360_MACOS_PRIVATE_KEY")
        .env_remove("OPEN360_WINDOWS_PRIVATE_KEY")
        .args(["--ed-key-file", "-", operation])
        .arg(path);
    if !signature.is_empty() {
        command.arg(signature);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("run cargo xtask sdk to prepare Sparkle")?;
    writeln!(child.stdin.take().unwrap(), "{key}")?;
    Ok(child.wait_with_output()?)
}

fn sign(key: &str, path: &Path) -> Result<String> {
    let result = sparkle(key, "-p", path, "")?;
    ensure!(result.status.success(), "Failed to sign {}", path.display());
    let signature = String::from_utf8(result.stdout)?.trim().to_owned();
    // Sparkle embeds the signature in XML, but returns it for archives.
    ensure!(
        signature.is_empty() == (path.extension().unwrap() == "xml"),
        "unexpected signature format"
    );
    ensure!(
        sparkle(key, "--verify", path, &signature)?.status.success(),
        "Verification failed for {}",
        path.display()
    );
    Ok(signature)
}

const PACKAGES_FOR_RELEASE: [(&str, &str); 3] = [
    ("macos", "macOS-arm64.dmg"),
    ("windows", "Windows-x64-Setup.exe"),
    ("portable", "Windows-x64-Portable.zip"),
];

fn feeds(dir: &Path, version: &str, build: u32, mac: &str, windows: &str) -> Result<()> {
    // CI already matched the tag against Cargo's version and release pattern.
    assert!(
        build > 2
            && !version.is_empty()
            && version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
    );
    let base = format!("https://github.com/Verium-Labs/open360/releases/download/v{version}");
    for (platform, suffix) in PACKAGES_FOR_RELEASE {
        let name = format!("Open360-Link-{version}-{suffix}");
        let archive = dir.join(&name);
        let size = archive
            .metadata()
            .with_context(|| format!("missing {name}"))?
            .len();
        ensure!(archive.is_file() && size > 0, "invalid {name}");
        let mut bundle = "";
        let download = if platform == "portable" {
            format!("<link>{base}/{name}</link>")
        } else {
            let (key, os) = if platform == "macos" {
                bundle = "<sparkle:bundleIdentifier>local.frame.link</sparkle:bundleIdentifier>";
                (mac, "")
            } else {
                (windows, r#" sparkle:os="windows""#)
            };
            let signature = sign(key, &archive)?;
            format!(
                r#"<enclosure url="{base}/{name}" length="{size}" type="application/octet-stream" sparkle:edSignature="{signature}"{os}/>"#
            )
        };
        let feed = dir.join(format!("{platform}.xml"));
        fs::write(
            &feed,
            format!(
                r#"<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>Open360 Link</title>
    {bundle}
    <item>
      <title>Open360 Link {version}</title>
      <sparkle:version>{build}</sparkle:version>
      <sparkle:shortVersionString>{version}</sparkle:shortVersionString>
      <description>Open360 Link {version} is available.</description>
      {download}
    </item>
  </channel>
</rss>
"#
            ),
        )?;
        if platform == "macos" {
            sign(mac, &feed)?;
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
#[ignore = "requires cargo xtask sdk"]
#[test]
fn signed_feeds() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let version = "0.1.0-alpha.10";
    let key = || {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(signing::generate().unwrap().to_bytes())
    };
    let (mac, windows) = (key(), key());
    for (_, suffix) in PACKAGES_FOR_RELEASE {
        fs::write(dir.join(format!("Open360-Link-{version}-{suffix}")), "test").unwrap();
    }
    feeds(dir, version, 12, &mac, &windows).unwrap();
    for (platform, suffix) in PACKAGES_FOR_RELEASE {
        let feed = dir.join(format!("{platform}.xml"));
        assert!(
            Command::new("xmllint")
                .arg("--noout")
                .arg(&feed)
                .status()
                .unwrap()
                .success()
        );
        let xml = fs::read_to_string(feed).unwrap();
        assert!(xml.contains("<sparkle:version>12</sparkle:version>"));
        assert!(xml.contains(&format!("v{version}/Open360-Link-{version}-{suffix}")));
        if platform == "portable" {
            assert!(xml.contains(".zip</link>") && !xml.contains("<enclosure"));
            continue;
        }
        assert!(xml.contains(r#"length="4""#));
        let signature = xml
            .split_once("sparkle:edSignature=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        let archive = dir.join(format!("Open360-Link-{version}-{suffix}"));
        let key = if platform == "macos" { &mac } else { &windows };
        assert!(
            sparkle(key, "--verify", &archive, signature)
                .unwrap()
                .status
                .success()
        );
        fs::write(&archive, "tampered").unwrap();
        assert!(
            !sparkle(key, "--verify", &archive, signature)
                .unwrap()
                .status
                .success()
        );
    }
}

pub fn release(project: &Project) -> Result<()> {
    project.validate_tag(&env::var("GITHUB_REF_NAME")?)?;
    feeds(
        Path::new(PACKAGES),
        &project.version,
        project.build,
        &signing::secret(project, "macos")?,
        &signing::secret(project, "windows")?,
    )?;
    Ok(())
}

fn check_build(build: u32, releases: &str) -> Result<()> {
    for row in releases.lines() {
        let mut fields = row.splitn(3, '\t');
        let tag = fields.next().unwrap();
        let asset = fields.next().context("missing macos.xml asset ID")?;
        let label = fields.next().unwrap_or_default();
        let published = if let Some(number) = label
            .strip_prefix("macos.xml (build ")
            .and_then(|s| s.strip_suffix(')'))
        {
            number.parse::<u32>()?
        } else {
            // Releases created by the original local signer have no asset label.
            let feed = Command::new("gh")
                .args([
                    "api",
                    "-H",
                    "Accept: application/octet-stream",
                    &format!("repos/{{owner}}/{{repo}}/releases/assets/{asset}"),
                ])
                .output()?;
            ensure!(feed.status.success(), "cannot read the feed for {tag}");
            std::str::from_utf8(&feed.stdout)?
                .split_once("<sparkle:version>")
                .and_then(|(_, value)| value.split_once("</sparkle:version>"))
                .with_context(|| format!("missing build for {tag}"))?
                .0
                .trim()
                .parse()?
        };
        ensure!(
            build != published,
            "build {build} already published as {tag}. Increment package.metadata.release.build in Cargo.toml"
        );
    }
    Ok(())
}

#[test]
fn duplicate_builds_across_channels() {
    let rows = "v1.0.0-alpha.9\t123\tmacos.xml (build 12)\nv1.0.0\t124\tmacos.xml (build 13)";
    assert!(check_build(12, rows).is_err());
    assert!(check_build(13, rows).is_err());
    check_build(14, rows).unwrap();
}

pub fn publish(project: &Project) -> Result<()> {
    let tag = env::var("GITHUB_REF_NAME")?;
    project.validate_tag(&tag)?;
    let commit = Command::new("gh")
        .args([
            "api",
            &format!("repos/{}/commits/{tag}", env::var("GITHUB_REPOSITORY")?),
            "--jq",
            ".sha",
        ])
        .output()?;
    let head = Command::new("git").args(["rev-parse", "HEAD"]).output()?;
    ensure!(
        commit.status.success() && head.status.success() && commit.stdout == head.stdout,
        "release tag moved"
    );
    let releases=Command::new("gh").args(["api","--paginate","repos/{owner}/{repo}/releases?per_page=100","--jq",
        r#".[] | select(.draft == false) | .tag_name as $tag | .assets[] | select(.name == "macos.xml") | [$tag, .id, (.label // "")] | @tsv"#]).output()?;
    ensure!(
        releases.status.success(),
        "cannot check previously published build numbers"
    );
    check_build(project.build, std::str::from_utf8(&releases.stdout)?)?;
    let mut gh = Command::new("gh");
    gh.args([
        "release",
        "create",
        &tag,
        "--verify-tag",
        "--generate-notes",
        "--title",
        &format!("Open360 Link {tag}"),
        "--notes",
        "The macOS app is locally signed and unnotarized. Windows builds are unsigned.",
    ]);
    if tag.contains("-alpha.") {
        gh.args(["--prerelease", "--latest=false"]);
    }
    for (platform, suffix) in PACKAGES_FOR_RELEASE {
        gh.arg(project.archive(suffix));
        let label = if platform == "macos" {
            format!("#macos.xml (build {})", project.build)
        } else {
            String::new()
        };
        gh.arg(format!("{PACKAGES}/{platform}.xml{label}"));
    }
    run(&mut gh)
}
