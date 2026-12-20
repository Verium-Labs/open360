# Open360 Link

Rust and Native Shell controller for the original Insta360 Link (USB 2e1a / 4c01). This is an independent alpha build for Apple Silicon macOS and x64 Windows. The new Windows capture and device controls still need a Windows build and hardware test.

## Getting started

**macOS** — Open the downloaded DMG, drag Open360 Link onto Applications, then eject the disk image. Launch Open360 Link from Applications. The app is locally signed and has not been notarized.

**Windows** — Run the x64 `Setup.exe` download. It installs Open360 Link for your account under `%LOCALAPPDATA%\Programs\Open360 Link` and adds a Start menu entry. The desktop shortcut is optional. Quit the app before running a newer installer. Removing the app from Installed apps preserves your settings and scenes. For a standalone copy, extract the portable ZIP and open `Open360 Link.exe`. Both versions use the same per-user data. Windows builds are unsigned.

Scenes and preferences are stored per user in `~/Library/Application Support/Open360 Link/` on macOS and `%APPDATA%\Open360 Link\` on Windows. When `scenes.json` is absent, the app imports the first legacy file it finds in that folder, then beside the app if necessary. It checks `open360.presets.json`, `Open 360.presets.json` and `Frame.presets.json` in that order. The original stays untouched. If you move the app, copy the old file into the data folder before first launch.

On macOS, Open360 Link shows a monochrome menu bar icon and appears in the Dock while its window is open or minimized. The window and menu bar share one process. The red close button or Command-W closes the window, stops preview and releases the camera. The Dock icon disappears and the menu bar stays available. Choose Show Open360 Link to bring the window forward or start a fresh controller with Preview off. Save preset edits before closing. Choose Quit Open360 Link or use Command-Q in the window to exit completely. Minimizing keeps the controller running.

On Mac, Open360 Link reads controls when opened. On Windows closing the window exits the app. Click Preview on Windows to connect through DirectShow and start video. If a control is unavailable, the driver may not expose it. The camera box has Toolbar mode on the left and Settings on the right. Relaunch after unplugging the camera.

Click the video camera icon at the bottom left to start or stop preview. Click the format label (initially 1080p30) or its arrow to select resolution and frame rate or toggle Horizontal Flip. Flip mirrors the local preview where supported. Changing format restarts live preview and is disabled during recording. If a format is unavailable, choose another combination and start preview again. On first use, allow macOS camera access if desired and click the camera icon again. Minimizing the window may keep video active. Open360 Link has no local AI processing, transcription, or network feature. Camera firmware can retain settings across applications. A camera already in use for a call may respond to framing controls without a separate preview.

Hover over the four center buttons for their names. Click AI Tracking, Whiteboard, Overhead or DeskView to switch modes on the camera. Click the active mode again to return to normal. The green ring shows the mode reported by the camera. Start a stream if the camera does not confirm a change. The gimbal may move.

During live preview, click the still camera on the right to save a PNG. Click the video camera to start recording. Click the timer to pause or resume and the red stop square to save. Paused time is excluded from the file and timer. Minimizing keeps the recording active.

The microphone beside Preview starts muted each time you open the controller. Use its arrow to select an input or the system default. The selection is saved, and switching inputs leaves the mute state unchanged. Click the microphone to unmute or mute before or during a recording. The app opens the microphone only for unmuted recordings. On macOS, if asked for access, grant permission and click unmute again. Muted sections contain silence on the AAC audio track.

In Settings → General, choose separate folders for screenshots and recordings. Both default to Desktop when available. Recordings use H.264 in MP4 on both platforms, with MOV also available on macOS. Windows recording requires Media Foundation and a DirectShow preview graph that supports RGB32.

Click the chevron below AI Tracking or right-click its icon to choose Head, Half Body or Whole Body framing. Enable Smart Composition in Insta360 Link Controller. The switch in the demo only simulates the expanded and collapsed states.

## Settings

Click the hexagon next to the toolbar button, or press Command+, on macOS or Ctrl+, on Windows. Settings opens in a separate window. Changes save automatically per user in `~/Library/Application Support/Open360 Link/preferences.json` or `%APPDATA%\Open360 Link\preferences.json`.

- **General** changes the app language, capture folders, recording format and appearance. Auto follows the system. English, Spanish, French, Russian, Brazilian Portuguese, Arabic and Simplified Chinese are included.
- **Camera** changes tracking speed, automatic tracking, single-tap tracking, smart framing and horizontal offset on the connected Link. Unavailable controls are disabled. The reset arrow centers the offset.
- **Hotkeys** lets you click a shortcut and press its replacement. Escape cancels. Global shortcuts work while another app has focus if the controller or floating toolbar is open. Device slots default to enumeration order. The pencil assigns a specific camera by USB location on macOS or device path on Windows. Moving USB ports may require reassignment.

## Controls

- Open View and drag the center or press and hold an arrow to pan and tilt. Use + and − for zoom. Start Preview or an active camera stream before adjusting or saving framing.
- Under Image, green Exposure, White balance and Auto Focus switches mean automatic mode. Turn one off to reveal manual settings. Shutter shows the camera's raw value. Changes are sent on slider release. Click the anti-flicker value to cycle modes. The section reset restores Open360 Link's defaults for that section.
- Click a scene to recall it. Use +, type a short name and press Return to save current settings. Right-click a scene and choose Update from camera to save live settings immediately. Check the message above the preview. If the camera is parked, Open360 Link keeps the previous framing and saves available image settings.
- Scenes show their position number unless you set a thumbnail. Right-click to rename, delete, or change a thumbnail. Choose Use preview frame during a live preview or Choose image for a local file. Updating settings keeps the current thumbnail. Names, settings and optional thumbnails are stored unencrypted. Keep them private.
- To move scenes between computers, quit the app and copy `scenes.json` together with the `thumbnails/` folder. Back up any existing scenes first. Copy `preferences.json` separately if you also want your app settings.

## Building

Use Rust 1.100.1 or later. On macOS with Xcode, run `sh packaging/mac.sh` for the app alone or `sh packaging/dmg.sh` to build the app and verify `dist/Open360 Link.dmg`. The latter uses built-in macOS tools and a saved Finder layout. It runs without a graphical session.

On Windows use the MSVC Rust toolchain, Visual Studio C++ tools and Windows SDK. Run `cargo build --release --locked` for the executable alone. To create both Windows downloads in `dist`, install Inno Setup 6.3 or later and run `.\packaging\windows.ps1` from PowerShell. Run `cargo test --release` for offline tests. The ignored hardware_presets test temporarily changes a live camera and requires an active stream. Only run it when it is safe to change the image.

The interface uses the Rust API of Native Shell 0.10.1 with the native macOS and Windows backends. Its JavaScript runtime and shader effects are disabled. The main build uses published Cargo dependencies. No framework checkout or prototype build is required.

For a camera-free smoke test run `cargo run --release --locked -- --demo`. Preset edits stay in memory and live video is unavailable in this mode. See [the prototype comparisons](prototypes/README.md) for the separate UI benchmarks.

The macOS backend uses IOKit and AVFoundation. Windows uses DirectShow, IAMCameraControl, IAMVideoProcAmp and vendor extension controls through IKsControl. The preview uses a separate native video surface. USB register references are based on link-ctl 2.2.1, credited in LICENSE-link-ctl. This project has no affiliation with Insta360.

## Development

The application is a single binary crate. Keep control rules in [settings](src/settings.rs), where they can be tested without opening a camera. The order of the 17 values is shared by the device register table and existing preset files. Changing that order requires a migration.

- [Camera](src/camera.rs) reads and applies controls. [Registers](src/camera/registers.rs) encodes device messages. [FFI](src/camera/ffi.rs) owns native handles from `mac.m` and `win.cpp`. The [window](src/ui/view.rs) also calls a macOS function to change Dock visibility.
- [Presets](src/presets.rs) stores versioned JSON with stable scene IDs and named camera controls. Each optional thumbnail references a 144 × 144 PNG named by its SHA-256 digest. Saves lock `scenes.lock`, check for external edits, write new images, atomically replace the JSON, then remove unused images.
- [App](src/app.rs) coordinates camera controls, [preview](src/app/preview.rs), [scene operations](src/app/scenes.rs) and [delayed verification](src/app/readback.rs). Controller tests can use demo mode without a window or camera.
- [UI](src/ui/mod.rs) owns window state, thumbnail caching, input callbacks and timers. It forwards actions to the controller and schedules the readbacks the controller requests.

Run these checks at the repository root before submitting changes. The separate prototype projects are outside this build.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Use `cargo fmt` to apply standard Rust formatting. Clippy catches additional correctness and style issues beyond compiler warnings. The [Rust workflow](.github/workflows/rust.yml) runs these checks on macOS and Windows. The live hardware test stays opt-in.

## Diagnostics

### Live preview memory on macOS

On an M3 Pro running macOS 27.0.1 with the original Link, a diagnostic build with explicit preview teardown measured 36.8 MiB before camera use, 127–129 MiB during preview and 84.1, 87.1 and 87.8 MiB after three successive stops. The last reading stayed at 87.7 MiB after another eight seconds. These are sampled physical footprints. The transient startup peak reached 333 MiB.

A minimal AppKit window with an AVFoundation preview started at 16.3 MiB and measured 67.0, 68.0 and 68.4 MiB after stopping. Weak references confirmed the capture session and preview layer were released each time. In Open360 Link, `vmmap -summary` showed the default malloc zone's fragmentation rising from about 4 to 43 MiB. A test request for allocator pressure relief returned zero. These short runs suggest a large first-use cost and do not establish long-term behavior.

### Checking Metal memory on macOS

Run this standalone probe from the repository root to measure the cost of active Metal work without a window, camera or GPUI.

```sh
mkdir -p target
clang -fobjc-arc -framework Metal -framework Foundation tools/metal-memory.m -o target/metal-memory
target/metal-memory
```

The probe clears the same 64×64 texture 60 times, waiting for each command to finish. It samples the process footprint, the macOS graphics ledger and Metal's currentAllocatedSize in MiB. These counters overlap. Read each column separately.

On an M3 Pro, the graphics ledger rose from 0.09 to 107.72 MiB on the first clear, stayed flat through clear 60 and dropped to 1.48 MiB after two idle seconds. Metal reported 0.94 MiB allocated during the clears. This transient cost can appear even at a fixed window size. When investigating a leak, compare idle footprints after repeated resize cycles on the same machine.

## Alpha releases

CI checks both platforms on pushes and pull requests. The Windows job tests a silent install, reinstall, optional desktop shortcut, uninstall and data preservation on a clean runner.

To publish an alpha, update the Cargo version and lockfile, check the Windows version resource and macOS bundle version, then push a matching tag such as `v0.1.0-alpha.1` on the tested commit. Both platform jobs must pass before GitHub creates a prerelease with the Apple Silicon DMG, Windows x64 installer and portable ZIP. Branch pushes and pull requests never publish a release.
