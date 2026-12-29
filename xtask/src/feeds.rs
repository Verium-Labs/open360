use crate::{PACKAGES, Project, signing};
use anyhow::{Context, Result, ensure};
use std::{env, fs, path::Path};

pub const ARCHIVES: [(&str, &str); 3] = [
    ("macos", "macOS-arm64.dmg"),
    ("windows", "Windows-x64-Setup.exe"),
    ("portable", "Windows-x64-Portable.zip"),
];

fn write_feeds(dir: &Path, version: &str, build: u32, mac: &str, windows: &str) -> Result<()> {
    // CI already matched the tag against Cargo's version and release pattern.
    assert!(
        build > 2
            && !version.is_empty()
            && version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
    );
    let base = format!("https://github.com/Verium-Labs/open360/releases/download/v{version}");
    for (platform, suffix) in ARCHIVES {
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
            let signature = signing::sign(key, &archive)?;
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
            signing::sign(mac, &feed)?;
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
    for (_, suffix) in ARCHIVES {
        fs::write(dir.join(format!("Open360-Link-{version}-{suffix}")), "test").unwrap();
    }
    write_feeds(dir, version, 12, &mac, &windows).unwrap();
    for (platform, suffix) in ARCHIVES {
        let feed = dir.join(format!("{platform}.xml"));
        assert!(
            std::process::Command::new("xmllint")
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
        signing::verify(key, &archive, signature).unwrap();
        fs::write(&archive, "tampered").unwrap();
        assert!(signing::verify(key, &archive, signature).is_err());
    }
}

pub fn generate(project: &Project) -> Result<()> {
    project.validate_tag(&env::var("GITHUB_REF_NAME")?)?;
    write_feeds(
        Path::new(PACKAGES),
        &project.version,
        project.build,
        &signing::secret(project, "macos")?,
        &signing::secret(project, "windows")?,
    )
}
