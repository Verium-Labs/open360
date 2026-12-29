use anyhow::{Context, Result, bail, ensure};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

mod feeds;
mod github;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
mod sdk;
mod signing;

const PACKAGES: &str = "dist/packages";

struct Project {
    version: String,
    build: u32,
    keys: toml::Table,
}

impl Project {
    fn load() -> Result<Self> {
        let manifest: toml::Table = include_str!("../../Cargo.toml").parse()?;
        let package = &manifest["package"];
        let release = &package["metadata"]["release"];
        let version = package["version"]
            .as_str()
            .context("missing version")?
            .to_owned();
        let build = u32::try_from(release["build"].as_integer().context("invalid build")?)?;
        ensure!(build > 2, "update builds start at 3");
        let keys = release["keys"]
            .as_table()
            .context("missing release keys")?
            .clone();
        Ok(Self {
            version,
            build,
            keys,
        })
    }

    fn archive(&self, suffix: &str) -> PathBuf {
        Path::new(PACKAGES).join(format!("Open360-Link-{}-{suffix}", self.version))
    }

    fn validate_tag(&self, tag: &str) -> Result<()> {
        let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let (base, alpha) = self
            .version
            .split_once("-alpha.")
            .map_or((self.version.as_str(), None), |(v, n)| (v, Some(n)));
        ensure!(
            tag == format!("v{}", self.version)
                && base.split('.').count() == 3
                && base.split('.').all(numeric)
                && alpha.is_none_or(numeric),
            "expected a stable or alpha tag matching Cargo.toml"
        );
        Ok(())
    }
}

fn run(cmd: &mut Command) -> Result<()> {
    let status = cmd.status().with_context(|| format!("starting {cmd:?}"))?;
    ensure!(status.success(), "{cmd:?} exited with {status}");
    Ok(())
}

fn package(project: &Project) -> Result<()> {
    if env::var("GITHUB_REF_TYPE").as_deref() == Ok("tag") {
        project.validate_tag(&env::var("GITHUB_REF_NAME")?)?;
        ensure!(
            env::var_os("OPEN360_SDK").is_some(),
            "tag builds require the updater SDK"
        );
        ensure!(
            matches!(
                (env::consts::OS, env::consts::ARCH),
                ("macos", "aarch64") | ("windows", "x86_64")
            ),
            "unsupported release architecture"
        );
    }
    let metadata = Command::new("cargo")
        .args(["metadata", "--locked", "--no-deps", "--format-version", "1"])
        .output()?;
    ensure!(metadata.status.success(), "cargo metadata failed");
    let metadata: serde_json::Value = serde_json::from_slice(&metadata.stdout)?;
    let target = Path::new(
        metadata["target_directory"]
            .as_str()
            .context("missing target directory")?,
    );
    run(Command::new("cargo").args([
        "build",
        "--locked",
        "--release",
        "-p",
        "open360",
        "--target",
        platform::TARGET,
    ]))?;
    fs::create_dir_all(PACKAGES)?;
    platform::package(project, &target.join(platform::TARGET).join("release"))
}

const HELP: &str = "\
Open360 Link packaging and releases

Usage: cargo xtask <command>

  package   Build a macOS DMG or Windows installer and ZIP in dist/packages/
  verify    Check the DMG on macOS or test installation on disposable Windows CI
  sdk       Prepare the pinned updater SDK and configure subsequent CI steps
  setup     Generate missing updater keys on a trusted Mac

Release automation (CI only)
  release   Sign packages and generate update feeds using the release secrets
  publish   Check the tag and build number, then publish the GitHub release

Options
  -h, --help    Show this help";

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "--help".into());
    ensure!(
        args.next().is_none(),
        "expected one command. See cargo xtask --help"
    );
    if matches!(command.as_str(), "-h" | "--help" | "help") {
        println!("{HELP}");
        return Ok(());
    };
    env::set_current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())?;
    let project = Project::load()?;
    match command.as_str() {
        "setup" => signing::setup(&project),
        "sdk" => sdk::prepare(&project),
        "package" => package(&project),
        "verify" => platform::verify(&project),
        "release" => feeds::generate(&project),
        "publish" => github::publish(&project),
        _ => bail!("unknown command '{command}'. See cargo xtask --help"),
    }
}

#[test]
fn matching_release_tags() {
    let mut project = Project::load().unwrap();
    for version in [
        "1.0.0",
        "0.1.0-alpha.2",
        "1.2.3-beta.1",
        "1.2.3-alpha.",
        "1.2.3+dev",
    ] {
        project.version = version.into();
        assert_eq!(
            project.validate_tag(&format!("v{version}")).is_ok(),
            matches!(version, "1.0.0" | "0.1.0-alpha.2")
        );
        assert!(project.validate_tag("v9.9.9").is_err());
    }
}
