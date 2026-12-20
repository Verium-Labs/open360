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

## Build from source

Install stable Rust and the native build tools for your platform. On macOS, use Xcode. On Windows, use the MSVC Rust toolchain, Visual Studio C++ build tools, and the Windows SDK.

```sh
cargo build --release --locked
cargo test --locked
```

To explore the interface without a camera, run `cargo run --release --locked -- --demo`. Demo scenes last only for the current session.

## Credits

Open360 Link is an independent project with no affiliation with Insta360.
