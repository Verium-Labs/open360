use crate::{PACKAGES, Project, feeds::ARCHIVES, run};
use anyhow::{Context, Result, ensure};
use std::{env, process::Command};

fn release_history() -> Result<String> {
    const QUERY: &str = r#"
        .[] | select(.draft == false) | .tag_name as $tag
        | .assets[] | select(.name == "macos.xml")
        | [$tag, .id, (.label // "")] | @tsv
    "#;
    let releases = Command::new("gh")
        .args([
            "api",
            "--paginate",
            "repos/{owner}/{repo}/releases?per_page=100",
            "--jq",
            QUERY,
        ])
        .output()?;
    ensure!(
        releases.status.success(),
        "cannot check previously published build numbers"
    );
    Ok(String::from_utf8(releases.stdout)?)
}

fn check_build(build: u32, releases: &str) -> Result<()> {
    let mut highest = 0;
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
        highest = highest.max(published);
    }
    ensure!(
        build > highest,
        "build {build} must exceed the highest published build ({highest}). Increase package.metadata.release.build in Cargo.toml"
    );
    Ok(())
}

#[test]
fn builds_must_increase_across_channels() {
    let rows = "v1.1.0-alpha.1\t123\tmacos.xml (build 13)\nv1.0.0\t124\tmacos.xml (build 10)";
    check_build(3, "").unwrap();
    assert!(check_build(10, rows).is_err());
    assert!(
        check_build(12, rows)
            .unwrap_err()
            .to_string()
            .contains("(13)")
    );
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
    check_build(project.build, &release_history()?)?;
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
    for (platform, suffix) in ARCHIVES {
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
