use crate::{PACKAGES, Project, run};
use anyhow::{Result, ensure};
use std::{
    env,
    ffi::OsString,
    fs,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows_sys::Win32::UI::Shell::{CSIDL_DESKTOPDIRECTORY, CSIDL_PROGRAMS, SHGetFolderPathW};

pub const TARGET: &str = "x86_64-pc-windows-msvc";
const EXE: &str = "Open360 Link.exe";
const DLL: &str = "WinSparkle.dll";
const LICENSE: &str = "WinSparkle-LICENSE.txt";
const SETUP: &str = "Windows-x64-Setup.exe";
const ZIP: &str = "Windows-x64-Portable.zip";

pub fn tar() -> Command {
    // Git Bash's GNU tar cannot create or extract ZIP archives.
    Command::new(Path::new(&env::var_os("SystemRoot").unwrap()).join("System32/tar.exe"))
}

pub fn package(project: &Project, bin: &Path) -> Result<()> {
    let root = env::current_dir()?;
    let dist = root.join("dist");
    let compiler = PathBuf::from(env::var("ProgramFiles(x86)")?).join("Inno Setup 6/ISCC.exe");
    let mut iscc = Command::new(if compiler.is_file() {
        compiler
    } else {
        "ISCC.exe".into()
    });
    fs::copy(bin.join("open360.exe"), dist.join(EXE))?;
    let mut files = vec![EXE];
    if let Some(sdk) = env::var_os("OPEN360_SDK") {
        let sdk = Path::new(&sdk);
        fs::copy(sdk.join("x64/Release").join(DLL), dist.join(DLL))?;
        let licenses = [
            fs::read(sdk.join("COPYING"))?,
            fs::read(sdk.join("COPYING.expat"))?,
        ]
        .join(&b'\n');
        fs::write(dist.join(LICENSE), licenses)?;
        files.extend([DLL, LICENSE]);
        iscc.arg(format!("/DUpdaterDir={}", dist.display()));
    }
    run(iscc
        .arg(format!("/DAppVersion={}", project.version))
        .arg(format!(
            "/DNumericVersion={}",
            project.version.replace("-alpha.", ".")
        ))
        .arg(format!("/DBinary={}", dist.join(EXE).display()))
        .arg(format!("/O{}", root.join(PACKAGES).display()))
        .arg("xtask/assets/windows/installer.iss"))?;
    run(tar()
        .args(["-a", "-cf"])
        .arg(root.join(project.archive(ZIP)))
        .arg("-C")
        .arg(dist)
        .args(files))
}

fn shortcut(folder: u32) -> Result<PathBuf> {
    let mut path = [0u16; 260];
    // SAFETY: SHGetFolderPathW writes a null-terminated path into a MAX_PATH buffer.
    let result = unsafe {
        SHGetFolderPathW(
            std::ptr::null_mut(),
            folder as i32,
            std::ptr::null_mut(),
            0,
            path.as_mut_ptr(),
        )
    };
    ensure!(result == 0, "cannot resolve shortcut directory");
    let end = path.iter().position(|&c| c == 0).unwrap();
    Ok(PathBuf::from(OsString::from_wide(&path[..end])).join("Open360 Link.lnk"))
}

fn registered() -> Result<bool> {
    Ok(Command::new("reg.exe")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\VeriumLabs.Open360Link_is1",
        ])
        .output()?
        .status
        .success())
}

fn install(program: &Path, options: &[&str]) -> Result<()> {
    run(Command::new(program)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
        .args(options))
}

pub fn verify(project: &Project) -> Result<()> {
    ensure!(
        env::var("GITHUB_ACTIONS").as_deref() == Ok("true")
            && env::var("OPEN360_DISPOSABLE").as_deref() == Ok("1"),
        "installer tests require a disposable Windows CI runner"
    );
    let app = PathBuf::from(env::var("LOCALAPPDATA")?).join("Programs/Open360 Link");
    let data = PathBuf::from(env::var("APPDATA")?).join("Open360 Link");
    let menu = shortcut(CSIDL_PROGRAMS)?;
    let desktop = shortcut(CSIDL_DESKTOPDIRECTORY)?;
    ensure!(
        !app.exists() && !data.exists() && !registered()? && !menu.exists() && !desktop.exists(),
        "expected a clean runner"
    );
    let portable = tempfile::tempdir()?;
    run(tar()
        .arg("-xf")
        .arg(project.archive(ZIP))
        .arg("-C")
        .arg(portable.path()))?;
    let setup = project.archive(SETUP);
    install(&setup, &[])?;
    for dir in [app.as_path(), portable.path()] {
        for file in [EXE, DLL, LICENSE] {
            ensure!(
                fs::read(dir.join(file))? == fs::read(Path::new("dist").join(file))?,
                "unexpected {file} in {}",
                dir.display()
            );
        }
    }
    ensure!(
        menu.exists() && registered()? && !desktop.exists(),
        "unexpected installation defaults"
    );
    fs::create_dir_all(data.join("thumbnails"))?;
    let files = ["preferences.json", "scenes.json", "thumbnails/sample.png"];
    for file in files {
        fs::write(data.join(file), "preserve")?;
    }
    install(&setup, &["/TASKS=desktopicon"])?;
    ensure!(desktop.exists(), "missing optional shortcut");
    install(&app.join("unins000.exe"), &[])?;
    ensure!(
        !app.join(EXE).exists() && !menu.exists() && !desktop.exists() && !registered()?,
        "incomplete uninstall"
    );
    for file in files {
        ensure!(
            fs::read(data.join(file))? == b"preserve",
            "uninstall changed {file}"
        );
    }
    Ok(())
}
