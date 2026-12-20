# Open360 Link

Open360 Link is a desktop app for the **original Insta360 Link** webcam. Adjust the camera, save your framing and image settings as scenes, and switch between them with a click or a keyboard shortcut.

The app is in alpha and has been tested on **macOS (Apple Silicon)** and **Windows (x64)**.

## Features

- Pan, tilt, and zoom with a live preview.
- Adjust exposure, white balance, and focus.
- Switch between AI Tracking, Whiteboard, Overhead, and DeskView.
- Use the floating toolbar or global shortcuts while another app has focus.
- Capture PNG screenshots and record MP4 video with optional microphone audio.

## Install

Choose a download from [GitHub Releases](https://github.com/Verium-Labs/open360/releases).

On macOS, drag Open360 Link to Applications before launching. On Windows, run Setup for a per-user installation, or extract the entire portable ZIP to a folder.

Updater-enabled releases include **Settings → General → Check for Updates**. The first alpha requires a manual upgrade. Portable Windows builds offer the new ZIP in your browser. See the [release guide](packaging/UPDATES.md) for signing and publishing.

Windows preview requires the DirectShow Sample Grabber and a camera format that can deliver RGB32 frames. If preview fails, try 1080p at 30 fps.

## Build from source

The application is written in Rust. The camera backends in `src/camera/ffi` use Rust bindings to IOKit and AVFoundation on macOS and DirectShow, Media Foundation and WinMM on Windows.

Install stable Rust and the native build tools for your platform. On macOS, use Xcode. On Windows, use the MSVC Rust toolchain, Visual Studio C++ build tools, and the Windows SDK.

```sh
cargo build --release --locked
cargo test --locked
```

To explore the interface without a camera, run `cargo run --release --locked -- --demo`. Demo scenes last only for the current session.

## Credits

Open360 Link is an independent project with no affiliation with Insta360.
