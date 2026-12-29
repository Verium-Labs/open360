use anyhow::{Context, Result, bail, ensure};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
mod release;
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
        if let Some(output) = env::var_os("GITHUB_OUTPUT") {
            use std::io::Write;
            writeln!(
                fs::OpenOptions::new().append(true).open(output)?,
                "build={}",
                project.build
            )?;
        }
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

fn main() -> Result<()> {
    env::set_current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())?;
    let project = Project::load()?;
    match env::args().nth(1).as_deref() {
        Some("setup") => signing::setup(&project),
        Some("sdk") => sdk::prepare(&project),
        Some("package") => package(&project),
        Some("verify") => platform::verify(&project),
        Some("release") => release::release(&project),
        Some("publish") => release::publish(&project),
        _ => bail!("Usage: cargo xtask setup | sdk | package | verify | release | publish"),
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
