use crate::{Project, run, signing};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{env, fs, io::Write, process::Command};

#[cfg(target_os = "macos")]
const SDK: (&str, &str, &str) = (
    "https://github.com/sparkle-project/Sparkle/releases/download/2.11.0/Sparkle-2.11.0.tar.xz",
    "34940e60a4f8a0b1c3bcbb8a6ecc15a0708b55d0b667e9a3bfc732df354bb89e",
    "build/sdk",
);
#[cfg(windows)]
const SDK: (&str, &str, &str) = (
    "https://github.com/vslavik/winsparkle/releases/download/v0.9.4/WinSparkle-0.9.4.zip",
    "6037df37fc263bd1650a1c4949681a9d40ffe991d01f35892a406cb5d103c976",
    "build/sdk/WinSparkle-0.9.4",
);

pub fn prepare(project: &Project) -> Result<()> {
    let (url, expected, path) = SDK;
    fs::create_dir_all("build/sdk")?;
    let archive = format!("build/{}", url.rsplit('/').next().unwrap());
    let verified = || -> Result<bool> {
        Ok(std::path::Path::new(&archive).is_file()
            && format!("{:x}", Sha256::digest(fs::read(&archive)?)) == expected)
    };
    if !verified()? {
        run(Command::new("curl").args(["-fsSL", "--retry", "3", url, "-o", &archive]))?;
        ensure!(verified()?, "SDK checksum mismatch");
    }
    #[cfg(windows)]
    let mut tar = crate::platform::tar();
    #[cfg(target_os = "macos")]
    let mut tar = Command::new("tar");
    run(tar.args(["xf", &archive, "-C", "build/sdk"]))?;
    // Use native paths, including on Windows runners launched from Git Bash.
    let sdk = env::current_dir()?.join(path);
    if let Some(file) = env::var_os("GITHUB_ENV") {
        let mut output = fs::OpenOptions::new().append(true).open(file)?;
        writeln!(output, "OPEN360_SDK={}", sdk.display())?;
        #[cfg(target_os = "macos")]
        writeln!(output, "DYLD_FRAMEWORK_PATH={}", sdk.display())?;
        #[cfg(windows)]
        writeln!(
            fs::OpenOptions::new()
                .append(true)
                .open(env::var_os("GITHUB_PATH").unwrap())?,
            "{}",
            sdk.join("x64/Release").display()
        )?;
        for platform in ["macos", "windows"] {
            writeln!(
                output,
                "OPEN360_{}_KEY={}",
                platform.to_uppercase(),
                signing::build_key(project, platform)?
            )?;
        }
    }
    println!("Prepared {}", sdk.display());
    Ok(())
}
