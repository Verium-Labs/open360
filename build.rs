fn main() {
    let mac = std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos";
    let file = if mac { "mac.m" } else { "win.cpp" };
    println!("cargo:rerun-if-changed={file}");
    let mut b = cc::Build::new();
    if mac {
        b.flag("-fobjc-arc");
        println!("cargo:rerun-if-changed=layers.m");
        b.file("layers.m");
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
            "CoreImage","CoreMedia","CoreGraphics",
        ] {
            println!("cargo:rustc-link-lib=framework={lib}");
        }
    } else {
        println!("cargo:rerun-if-changed=packaging/open360.rc");
        println!("cargo:rerun-if-changed=assets/Open360.ico");
        embed_resource::compile("packaging/open360.rc", embed_resource::NONE)
            .manifest_required()
            .expect("Windows application icon");
        for lib in ["ole32", "oleaut32", "strmiids", "uuid", "ksuser", "user32"] {
            println!("cargo:rustc-link-lib={lib}");
        }
    }
}
