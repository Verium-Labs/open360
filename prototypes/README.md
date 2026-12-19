# Open 360 UI comparisons

These independent prototypes exercise the same sliders, framing presets and preview switch. They share a generated 720 × 450 RGBA landscape. Moving a slider or selecting a preset redraws the scene. The image stays static during window resizing. No prototype opens the camera, edits presets on disk or installs a menu item.

Iced is built twice from the same source. The Iced bundle uses tiny-skia with WGPU disabled. The WGPU bundle disables tiny-skia and uses WGPU with Metal on macOS. Slint uses winit and the Slint software renderer. egui 0.33 uses eframe on the same WGPU 27 version as Iced. The native macOS version uses AppKit controls and a small Rust bridge to the shared scene. All prototypes use framework-provided window presentation. The main Open 360 app has separate native video presentation, so these tests cannot predict live video performance.

## Build and run

From this directory, using Rust 1.100.1, build each package separately to match the measured release builds.

```sh
sh build.sh
sh package.sh
open "target/Open 360 Iced.app"
open "target/Open 360 WGPU.app"
open "target/Open 360 Slint.app"
open "target/Open 360 egui.app"
open "target/Open 360 AppKit.app"
```

The last six commands are macOS-specific. The binaries can also be run directly from target/release. Use `--paused` to open with a text-only preview placeholder. Normal builds exit when you close the window.

### Native Shell and Rune on macOS

Run these commands from this directory. The first command checks out the pinned sources under the ignored target directory, builds the two separate Cargo workspaces and signs three local app bundles.

```sh
sh build-extra.sh
open "target/Open 360 NSH.app"
open "target/Open 360 Rune.app"
open "target/Open 360 RuneCPU.app"
```

[Native Shell](https://github.com/longbridge/nsh/tree/d0c7afdcab38d14585ad862e4915380949253d1c) uses its macOS Rust platform backend, with default features disabled. The controls use NSH layout, reactive signals, buttons, sliders and an RGBA image. This prototype does not load a JS runtime or request shader effects.

[Rune](https://github.com/anomalyco/rune/tree/2d290c880c392249b4452c8865fdda2c8ea63514) uses the same executable under two names. The executable name selects `CpuFirst::Off` (Rune) or `CpuFirst::Only` (RuneCPU). Check the renderer label in the header or the process log to confirm the actual mode. The CPU path presents a window-sized image through a Core Animation layer. The GPU path uses Rune’s Apple GPU backend.

## macOS measurement

Use `sh measure.sh` for the first five builds or `sh measure.sh nsh rune runecpu` for the additional three. To test a single build, use its name alone, for example `sh measure.sh nsh`. The terminal needs Accessibility access to resize the test windows. Leave the windows alone until the selected runs finish. The sampler addresses only the process it just launched.

Each run starts at 1160 × 870 points and cycles down to 800 × 560 and back three times in about six seconds. The sampler requests up to 60 changes per second, skipping missed intermediate sizes if the app falls behind. The request count measures accepted window-size changes. It does not measure rendered frames. CPU uses process time divided by elapsed time, with 100% representing one core.

Memory values use the macOS physical footprint counter in MiB. The sampler records idle footprint, peak sampled during resize, footprint three seconds later and footprint three seconds after close. The `--bench` option requests a five-second wait after the window closes. Rune exited before the post-close sample, so its closed footprint is unavailable. Native Shell, Iced and AppKit close the window, Slint hides it and egui returns from its event loop before waiting. This approximates a background utility with no visible UI. A full menu-bar integration may retain different resources.

## Results on Apple M3 Pro

One run per configuration at 2× display scale. Memory is in MiB. The CPU column covers resizing only. Compare the request count alongside CPU because slower configurations skipped more updates. The executable sizes exclude icons and bundle metadata.

| Build | Preview | Idle | Peak | Settled | Closed | CPU | Requests | Binary |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Native Shell | paused | 21.34 | 21.49 | 21.45 | 21.31 | 20.7% | 360 | 13.30 MiB |
| AppKit | paused | 23.33 | 23.72 | 23.00 | 21.89 | 24.6% | 360 | 0.37 MiB |
| Rune CPU | paused | 46.66 | 71.30 | 47.42 | Exited | 77.7% | 360 | 26.76 MiB |
| Rune GPU | paused | 56.45 | 204.88 | 64.58 | Exited | 12.5% | 160 | 26.76 MiB |
| Iced WGPU | paused | 61.02 | 259.67 | 61.38 | 56.92 | 22.6% | 204 | 7.76 MiB |
| egui WGPU | paused | 84.34 | 301.24 | 89.55 | 81.45 | 25.1% | 193 | 8.49 MiB |
| Slint software | paused | 97.00 | 151.03 | 141.33 | 141.49 | 81.0% | 357 | 9.32 MiB |
| Iced tiny-skia | paused | 116.80 | 148.41 | 148.38 | 133.42 | 97.4% | 229 | 3.90 MiB |
| Native Shell | scene | 24.28 | 24.39 | 24.39 | 24.28 | 20.1% | 360 | 13.30 MiB |
| AppKit | scene | 29.91 | 30.28 | 29.38 | 24.49 | 25.1% | 360 | 0.37 MiB |
| Rune CPU | scene | 50.17 | 109.17 | 66.63 | Exited | 417.7% | 359 | 26.76 MiB |
| Rune GPU | scene | 54.45 | 210.81 | 63.99 | Exited | 9.6% | 149 | 26.76 MiB |
| Iced WGPU | scene | 81.03 | 279.36 | 81.27 | 56.59 | 21.6% | 212 | 7.76 MiB |
| egui WGPU | scene | 94.81 | 302.75 | 94.86 | 84.80 | 27.4% | 183 | 8.49 MiB |
| Slint software | scene | 113.74 | 128.17 | 113.61 | 113.72 | 79.9% | 358 | 9.32 MiB |
| Iced tiny-skia | scene | 118.80 | 136.19 | 136.20 | 121.22 | 99.4% | 79 | 3.90 MiB |
