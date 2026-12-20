use super::Open360;
use crate::camera;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Preview {
    Closed,
    Opening,
    Live(Option<(u32, u32)>),
}

impl Preview {
    pub(crate) fn is_live(self) -> bool {
        matches!(self, Self::Live(_))
    }
}

impl Open360 {
    pub(crate) fn preview(&self) -> Preview {
        self.preview
    }
    pub(crate) fn preview_format(&self) -> (u32, u32) {
        self.preview_format
    }

    pub(crate) fn can_change_format(&self) -> bool {
        self.preview != Preview::Opening && !self.recording()
    }

    /// Return whether the view needs to reopen the stream.
    pub(crate) fn select_format(&mut self, format: (u32, u32)) -> bool {
        if !self.can_change_format() || self.preview_format == format {
            return false;
        }
        self.preview_format = format;
        if !self.preview.is_live() {
            return false;
        }
        self.toggle_preview();
        true
    }

    pub(crate) fn mirrored(&self) -> bool {
        self.mirrored
    }
    pub(crate) fn snapshot(&self) -> Option<Vec<u8>> {
        self.cam.as_ref()?.snapshot()
    }

    #[cfg(windows)]
    pub(crate) fn resize_preview(&self, target: camera::PreviewTarget) {
        if self.preview.is_live()
            && let Some(camera) = &self.cam
        {
            camera.rect(target);
        }
    }

    pub(crate) fn flip(&mut self) {
        let next = !self.mirrored;
        if self.preview.is_live() && self.cam.as_ref().is_some_and(|c| !c.set_mirrored(next)) {
            self.status = "Horizontal flip unavailable for this preview".into();
            return;
        }
        self.mirrored = next;
    }
    /// Returns true when the view should request a native preview target.
    pub(crate) fn toggle_preview(&mut self) -> bool {
        if self.demo {
            self.status = "Demo mode · Live preview requires a camera".into();
            return false;
        }
        if self.cam.is_none() {
            self.connect();
        }
        let Some(camera) = &self.cam else {
            return false;
        };
        match self.preview {
            Preview::Closed => {
                self.preview = Preview::Opening;
                self.status = "Opening preview…".into();
                true
            }
            Preview::Opening => false,
            Preview::Live(_) => {
                if camera.recording() && !camera.stop_recording() {
                    self.status = "Recording failed".into();
                    return false;
                }
                camera.stop();
                self.preview = Preview::Closed;
                self.status = "Preview closed".into();
                false
            }
        }
    }

    pub(crate) fn preview_result(&mut self, result: Result<camera::PreviewTarget, i32>) {
        if self.preview != Preview::Opening {
            return;
        }
        self.preview = Preview::Closed;
        let Some(c) = &self.cam else { return };
        self.status = match result.map_or_else(|e| e, |target| c.preview(target)) {
            0 => {
                self.preview = Preview::Live(c.preview_size());
                let initial = c.initial_mirror();
                let failed = self.mirrored != initial && !c.set_mirrored(self.mirrored);
                self.refresh_after_preview();
                if failed {
                    self.mirrored = initial;
                    "Horizontal flip unavailable for this preview"
                } else {
                    "Preview on"
                }
            }
            4 => "Preview format unavailable",
            2 => "Allow camera access, then click Preview again",
            3 => "Camera access denied in System Settings",
            _ => "Preview unavailable. Check access or close other camera apps.",
        }
        .into();
    }
}
#[test]
fn format_selection_does_not_open_preview_or_change_an_inflight_request() {
    let mut app = Open360::new(true);
    assert_eq!(app.preview_format(), (1080, 30));
    assert!(!app.select_format((720, 25)));
    assert_eq!(app.preview, Preview::Closed);
    assert_eq!(app.preview_format(), (720, 25));
    app.preview = Preview::Opening;
    assert!(!app.select_format((2160, 24)));
    assert_eq!(app.preview_format(), (720, 25));
}

#[test]
fn demo_preview_stays_closed_without_connecting() {
    let mut app = Open360::new(true);
    assert!(!app.toggle_preview());
    assert_eq!(app.preview, Preview::Closed);
    assert!(app.cam.is_none());
}

fn capture_path(directory: &std::path::Path, extension: &str) -> Option<std::path::PathBuf> {
    use std::time::{SystemTime, UNIX_EPOCH};
    if !matches!(extension, "png" | "mp4" | "mov") || !directory.is_dir() {
        return None;
    }
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let file = directory.join(format!("Open360-{timestamp}.{extension}"));
    (!file.exists()).then_some(file)
}

fn save_png(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    #[cfg(windows)]
    let png_bytes = {
        let mut png = std::io::Cursor::new(Vec::new());
        image::load_from_memory(bytes)
            .and_then(|image| {
                image
                    .into_rgb8()
                    .write_to(&mut png, image::ImageFormat::Png)
            })
            .map_err(std::io::Error::other)?;
        png.into_inner()
    };
    #[cfg(windows)]
    let bytes = png_bytes.as_slice();
    let mut file = std::fs::File::create_new(path)?;
    if let Err(error) = file.write_all(bytes) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

impl Open360 {
    pub(crate) fn recording(&self) -> bool {
        self.cam.as_ref().is_some_and(camera::Camera::recording)
    }
    pub(crate) fn paused(&self) -> bool {
        self.cam.as_ref().is_some_and(camera::Camera::paused)
    }
    pub(crate) fn elapsed_seconds(&self) -> u64 {
        self.cam.as_ref().map_or(0, camera::Camera::elapsed_seconds)
    }
    pub(crate) fn toggle_pause(&mut self) {
        if let Some(camera) = self.cam.as_ref().filter(|c| c.recording()) {
            camera.toggle_pause();
            self.status = if camera.paused() {
                "Recording paused"
            } else {
                "Recording…"
            }
            .into();
        }
    }
    pub(crate) fn mic_enabled(&self) -> bool {
        self.mic_enabled
    }
    pub(crate) fn toggle_mic(&mut self) {
        self.mic_enabled = !self.mic_enabled;
        self.sync_mic();
    }
    pub(crate) fn select_mic(&mut self, id: String) {
        crate::preferences::update(|p| p.microphone = id);
        if self.mic_enabled {
            self.sync_mic();
        }
    }
    // Changing the preferred device never opens it outside a recording.
    fn sync_mic(&mut self) {
        let Some(camera) = self.cam.as_ref().filter(|c| c.recording()) else {
            return;
        };
        let id = self
            .mic_enabled
            .then(|| crate::preferences::get().microphone);
        match camera.set_mic(id.as_deref()) {
            Ok(()) => {
                self.status = if camera.paused() {
                    "Recording paused"
                } else {
                    "Recording…"
                }
                .into()
            }
            Err(error) => {
                // Never fall back to another live input without the user's choice.
                self.mic_enabled = false;
                let _ = camera.set_mic(None);
                self.status = match error {
                    camera::MicError::PermissionRequested => {
                        "Allow microphone access, then unmute again."
                    }
                    camera::MicError::Unavailable => "Microphone unavailable. Recording muted.",
                }
                .into();
            }
        }
    }
    pub(crate) fn screenshot(&mut self) {
        if !self.preview.is_live() {
            self.status = "Start preview first".into();
            return;
        }
        let path = capture_path(&crate::preferences::get().screenshots, "png");
        self.status = if path.is_some_and(|file| {
            self.cam
                .as_ref()
                .and_then(|camera| camera.frame(true))
                .is_some_and(|bytes| save_png(&file, &bytes).is_ok())
        }) {
            "Screenshot saved"
        } else {
            "Screenshot failed"
        }
        .into();
    }
    pub(crate) fn toggle_recording(&mut self) {
        let Some(camera) = self.cam.as_ref().filter(|_| self.preview.is_live()) else {
            self.status = "Start preview first".into();
            return;
        };
        self.status = if camera.recording() {
            if camera.stop_recording() {
                "Recording saved"
            } else {
                "Recording failed"
            }
        } else {
            let prefs = crate::preferences::get();
            if capture_path(&prefs.recordings, &prefs.format)
                .is_some_and(|path| camera.start_recording(&path))
            {
                "Recording…"
            } else {
                "Recording failed"
            }
        }
        .into();
        if self.recording() && self.mic_enabled {
            self.sync_mic();
        }
    }
}

#[test]
fn mic_starts_muted_and_needs_no_preview_to_arm() {
    let mut app = Open360::new(true);
    assert!(!app.mic_enabled());
    app.toggle_mic();
    assert!(app.mic_enabled());
    app.toggle_pause();
    assert!(!app.recording() && !app.paused());
    assert_eq!(app.elapsed_seconds(), 0);
    app.toggle_mic();
    assert!(!app.mic_enabled());
}

#[test]
fn capture_requires_preview() {
    let mut app = Open360::new(true);
    app.toggle_recording();
    assert!(!app.recording());
    assert_eq!(app.status, "Start preview first");
    app.screenshot();
    assert_eq!(app.status, "Start preview first");
}
#[test]
fn capture_files_do_not_overwrite() {
    let directory = std::env::temp_dir();
    assert!(capture_path(&directory, "../../x").is_none());
    let file = capture_path(&directory, "png").unwrap();
    let mut data = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(5, 3)
        .write_to(&mut data, image::ImageFormat::Png)
        .unwrap();
    save_png(&file, data.get_ref()).unwrap();
    assert!(save_png(&file, data.get_ref()).is_err());
    assert_eq!(image::image_dimensions(&file).unwrap(), (5, 3));
    std::fs::remove_file(file).unwrap();
}
