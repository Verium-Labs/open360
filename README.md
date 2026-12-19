# Open 360

Portable Rust and GPUI controller for the original Insta360 Link (USB 2e1a / 4c01). This is an independent early build for Apple Silicon macOS and x64 Windows. The Windows build has been cross-compiled and inspected but needs a real Windows test.

## Getting started

Extract the archive into a writable folder in your own account. The app can also read a legacy Frame.presets.json when the new file is absent. Keep Open 360.presets.json beside Open 360.app or Open 360.exe. Double-click the app. No installer, administrative privileges, login item, account, driver replacement, or service is required. The Mac app is locally signed. The Windows executable is unsigned.

On macOS, Open 360 uses a camera icon in the menu bar and has no Dock icon. The window and menu bar share one process. The red close button or Command-W closes the window, stops preview and releases the camera. The menu bar stays available. Choose Show Open 360 to bring the window forward or start a fresh controller with Preview off. Save preset edits before closing. Choose Quit Open 360 or use Command-Q in the window to exit completely. Minimizing keeps the controller running.

On Mac, Open 360 reads controls when opened. On Windows choose Connect to bind the Link through DirectShow. If a control is unavailable, the driver may not expose it. Use the circular arrow next to the device to read settings. Relaunch after unplugging the camera.

Choose Preview to start video. On first use, allow macOS camera access if desired and click Preview again. Use Close preview or quit to stop video. Minimizing the window may keep video active. Open 360 has no microphone input, recording, tracking, transcription, or network feature. Camera firmware can retain settings across applications. A camera already in use for a call may respond to framing controls without a separate preview.

## Controls

- Open View and drag the dotted center or press and hold an arrow to pan and tilt. Use + and − for zoom. Start Preview or an active camera stream before adjusting or saving framing.
- Under Image, green Exposure, White balance and Auto Focus switches mean automatic mode. Turn one off to reveal manual settings. Shutter shows the camera's raw value. Changes are sent on slider release. Click the anti-flicker value to cycle modes. The section reset restores Open 360's defaults for that section.
- Click a scene to recall it. Use +, type a short name and press Return to save current settings. Right-click a scene and choose Update from camera to save live settings immediately. The Update button does the same for the selected scene. Check the message beside Preview. If the camera is parked, Open 360 keeps the previous framing and saves available image settings.
- Right-click to rename, delete, or change a thumbnail. Choose Use preview frame during a live preview or Choose image for a local file. Updating settings keeps the current thumbnail. Names, settings and optional thumbnails are stored unencrypted in the preset file. Keep it private.
- Copy Open 360.presets.json with the app to move between computers. Quit before replacing it. The bundled presets were sampled from the original controller. There is no ongoing sync or automatic change to the original application's preset file.

## Building

Use Rust 1.100.1 or later. On macOS with Xcode run `sh packaging/mac.sh`. On Windows use the MSVC Rust toolchain, Visual Studio C++ tools and Windows SDK with fxc.exe. Run `cargo build --release --locked` and copy target/release/open360.exe to a writable folder. Run `cargo test --release` for offline tests. The ignored hardware_presets test temporarily changes a live camera and requires an active stream. Only run it when it is safe to change the image.

The macOS backend uses IOKit and AVFoundation. Windows uses DirectShow, IAMCameraControl, IAMVideoProcAmp and vendor extension controls through IKsControl. The preview uses a separate native video surface. The GPUI 0.3.0 D3D11 renderer under vendor/d3d includes a cross-build fallback using the system D3DCompile function for embedded shaders. Native Windows builds use GPUI's original offline shader compilation. See vendor/d3d/LICENSE-APACHE. USB register references are based on link-ctl 2.2.1, credited in LICENSE-link-ctl. This project has no affiliation with Insta360.

## macOS rendering

The local Apache-2.0 GPUI macOS 0.3.0 adapter in vendor/macos uses Core Animation for the controller. GPUI still builds the scene, lays out controls, animates, and handles events. The adapter reuses native layers for the app's solid and gradient panels, borders, shadows, text, icons and image tiles. Live video uses a separate AVFoundation layer. The window handles preset names through key events and does not register as an AppKit text input client. Complex input methods may need additional support.

When adding UI, check the primitive coverage in vendor/macos/src/renderer.rs and layers.m. The adapter targets this app's controls. General GPUI paths, native view embedding, arbitrary gradients, transformed sprites and offscreen Metal capture are outside its scope. Windows continues to use D3D11.
