use crate::Project;
use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ed25519_dalek::SigningKey;
use std::{
    env,
    io::{self, Write},
    path::Path,
    process::{Command, Output, Stdio},
};

pub fn generate() -> Result<SigningKey> {
    let mut seed = [0; 32];
    getrandom::fill(&mut seed).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(SigningKey::from_bytes(&seed))
}

fn public(key: &SigningKey) -> String {
    STANDARD.encode(key.verifying_key().as_bytes())
}

pub fn build_key(project: &Project, platform: &str) -> Result<String> {
    let value = project.keys[platform]
        .as_str()
        .context("expected a public key string")?;
    if value.is_empty() {
        ensure!(
            env::var("GITHUB_REF_TYPE").as_deref() != Ok("tag"),
            "missing {platform} public key in Cargo.toml"
        );
        return Ok(public(&generate()?));
    }
    ensure!(
        STANDARD.decode(value)?.len() == 32,
        "invalid {platform} public key"
    );
    Ok(value.into())
}

fn secret_name(platform: &str) -> String {
    format!("OPEN360_{}_PRIVATE_KEY", platform.to_uppercase())
}

fn check(value: &str, expected: &str) -> Result<()> {
    let seed: [u8; 32] = STANDARD
        .decode(value)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("expected a 32-byte seed"))?;
    ensure!(
        public(&SigningKey::from_bytes(&seed)) == expected,
        "private key does not match Cargo.toml"
    );
    Ok(())
}

pub fn secret(project: &Project, platform: &str) -> Result<String> {
    let name = secret_name(platform);
    let value = env::var(&name).with_context(|| format!("missing {name}"))?;
    check(
        &value,
        project.keys[platform]
            .as_str()
            .context("missing public key")?,
    )
    .with_context(|| format!("invalid {name}"))?;
    Ok(value)
}

fn clipboard(data: &[u8]) -> Result<()> {
    let mut child = Command::new("pbcopy").stdin(Stdio::piped()).spawn()?;
    child.stdin.take().unwrap().write_all(data)?;
    ensure!(child.wait()?.success(), "clipboard unavailable");
    Ok(())
}

pub fn setup(project: &Project) -> Result<()> {
    ensure!(cfg!(target_os = "macos"), "run setup on a trusted Mac");
    println!(
        "Add the following public values under [package.metadata.release.keys] in Cargo.toml."
    );
    for platform in ["macos", "windows"] {
        if project.keys[platform].as_str() != Some("") {
            continue;
        }
        let key = generate()?;
        clipboard(STANDARD.encode(key.to_bytes()).as_bytes())?;
        println!(
            "Copied {}. Save it in your password manager and GitHub environment, then press Return to clear the clipboard.",
            secret_name(platform)
        );
        let answer = io::stdin().read_line(&mut String::new());
        clipboard(&[])?;
        ensure!(answer? > 0, "cancelled");
        println!("{platform} = {:?}", public(&key));
    }
    Ok(())
}

#[test]
fn check_matching_keys() {
    let key = generate().unwrap();
    let value = STANDARD.encode(key.to_bytes());
    check(&value, &public(&key)).unwrap();
    assert!(check(&value, &public(&generate().unwrap())).is_err());
    assert!(check("invalid", &public(&key)).is_err());
}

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

pub fn sign(key: &str, path: &Path) -> Result<String> {
    let result = sparkle(key, "-p", path, "")?;
    ensure!(result.status.success(), "Failed to sign {}", path.display());
    let signature = String::from_utf8(result.stdout)?.trim().to_owned();
    // Sparkle embeds the signature in XML, but returns it for archives.
    ensure!(
        signature.is_empty() == (path.extension().unwrap() == "xml"),
        "unexpected signature format"
    );
    verify(key, path, &signature)?;
    Ok(signature)
}

pub fn verify(key: &str, path: &Path, signature: &str) -> Result<()> {
    ensure!(
        sparkle(key, "--verify", path, signature)?.status.success(),
        "Verification failed for {}",
        path.display()
    );
    Ok(())
}
