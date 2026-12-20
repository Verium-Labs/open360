fn main() {
    let target = std::env::var("CARGO_CFG_TARGET_OS").expect("Cargo target OS");
    let file = match target.as_str() {
        "macos" => "mac.m",
        "windows" => "win.cpp",
        other => panic!("Open360 Link supports macOS and Windows. Unsupported target {other}"),
    };
    let mac = target == "macos";
    println!("cargo:rerun-if-changed={file}");
    let mut b = cc::Build::new();
    if mac {
        b.flag("-fobjc-arc");
    } else {
        b.cpp(true).cpp_link_stdlib(None);
        if std::env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu" {
            b.flag("-fno-exceptions").flag("-fno-rtti");
        }
    }
    b.file(file).compile("camera");
    if mac {
        for lib in [
            "IOKit",
            "CoreFoundation",
            "AppKit",
            "AVFoundation",
            "QuartzCore",
            "CoreImage",
            "CoreMedia",
            "CoreGraphics",
        ] {
            println!("cargo:rustc-link-lib=framework={lib}");
        }
    } else {
        println!("cargo:rerun-if-changed=recording.h");
        println!("cargo:rerun-if-changed=packaging/open360.rc");
        println!("cargo:rerun-if-changed=assets/Open360.ico");
        embed_resource::compile("packaging/open360.rc", embed_resource::NONE)
            .manifest_required()
            .expect("Windows application icon");
        for lib in [
            "ole32",
            "oleaut32",
            "strmiids",
            "uuid",
            "ksuser",
            "user32",
            "winmm",
            "mfplat",
            "mfreadwrite",
            "mfuuid",
        ] {
            println!("cargo:rustc-link-lib={lib}");
        }
    }
}
