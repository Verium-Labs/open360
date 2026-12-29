use crate::{Project, run};
use anyhow::{Result, ensure};
use std::{env, fs, os::unix::fs::symlink, path::Path, process::Command};

pub const TARGET: &str = "aarch64-apple-darwin";
const APP: &str = "Open360 Link.app";
const DMG: &str = "xtask/assets/macos/dmg";
const LAYOUT: [(&str, &str); 2] = [
    ("FinderLayout", ".DS_Store"),
    ("background.tiff", ".background.tiff"),
];

pub fn package(project: &Project, bin: &Path) -> Result<()> {
    let stage = tempfile::tempdir_in("dist")?;
    let app = stage.path().join(APP);
    let contents = app.join("Contents");
    let resources = contents.join("Resources");
    fs::create_dir_all(&resources)?;
    fs::create_dir_all(contents.join("MacOS"))?;
    fs::copy(bin.join("open360"), contents.join("MacOS/Open360 Link"))?;
    fs::copy("assets/Open360.icns", resources.join("Open360.icns"))?;
    let plist = contents.join("Info.plist");
    fs::copy("xtask/assets/macos/Info.plist", &plist)?;
    let insert = |key: &str, kind: &str, value: &str| {
        run(Command::new("plutil")
            .args(["-insert", key, kind, value])
            .arg(&plist))
    };
    insert("CFBundleVersion", "-string", &project.build.to_string())?;
    insert(
        "CFBundleShortVersionString",
        "-string",
        project.version.split('-').next().unwrap(),
    )?;
    if let Some(sdk) = env::var_os("OPEN360_SDK") {
        let sdk = Path::new(&sdk);
        let channel = if project.version.contains("-alpha.") {
            "alpha"
        } else {
            "stable"
        };
        insert("SUPublicEDKey", "-string", &env::var("OPEN360_MACOS_KEY")?)?;
        insert(
            "SUFeedURL",
            "-string",
            &format!("https://verium-labs.github.io/open360/updates/{channel}/macos.xml"),
        )?;
        insert("SUScheduledCheckInterval", "-integer", "86400")?;
        for key in [
            "SURequireFeedBundleIdentifier",
            "SURequireSignedFeed",
            "SUVerifyUpdateBeforeExtraction",
        ] {
            insert(key, "-bool", "YES")?;
        }
        run(Command::new("ditto")
            .arg(sdk.join("Sparkle.framework"))
            .arg(contents.join("Frameworks/Sparkle.framework")))?;
        fs::copy(sdk.join("LICENSE"), resources.join("Sparkle-LICENSE"))?;
    }
    run(Command::new("codesign")
        .args(["--force", "--sign", "-"])
        .arg(&app))?;
    for (from, to) in LAYOUT {
        fs::copy(Path::new(DMG).join(from), stage.path().join(to))?;
    }
    symlink("/Applications", stage.path().join("Applications"))?;
    run(Command::new("hdiutil")
        .args([
            "create",
            "-ov",
            "-fs",
            "HFS+",
            "-format",
            "UDZO",
            "-volname",
            "Open360 Link",
            "-srcfolder",
        ])
        .arg(stage.path())
        .arg(project.archive("macOS-arm64.dmg")))?;
    let output = Path::new("dist").join(APP);
    if output.exists() {
        fs::rename(&output, stage.path().join("previous.app"))?;
    }
    fs::rename(app, output)?;
    Ok(())
}

pub fn verify(project: &Project) -> Result<()> {
    let image = project.archive("macOS-arm64.dmg");
    run(Command::new("hdiutil").arg("verify").arg(&image))?;
    let mount = tempfile::tempdir()?;
    let root = mount.path();
    run(Command::new("hdiutil")
        .args(["attach", "-readonly", "-nobrowse", "-mountpoint"])
        .arg(root)
        .arg(image))?;
    let result = verify_contents(root);
    run(Command::new("hdiutil").arg("detach").arg(root))?;
    result
}

fn verify_contents(root: &Path) -> Result<()> {
    for (from, to) in LAYOUT {
        ensure!(
            fs::read(Path::new(DMG).join(from))? == fs::read(root.join(to))?,
            "invalid DMG {from}"
        );
    }
    ensure!(
        fs::read_link(root.join("Applications"))? == Path::new("/Applications"),
        "invalid Applications shortcut"
    );
    run(Command::new("codesign")
        .args(["--verify", "--strict"])
        .arg(root.join(APP)))
}
