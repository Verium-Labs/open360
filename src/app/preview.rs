use super::Open360;
use crate::camera;
#[cfg(windows)]
use camera::Action;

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
        self.preview != Preview::Opening && !self.recording() && !self.preview_busy()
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
    pub(crate) fn preview_worker(&self) -> Option<camera::PreviewWorker> {
        Some(self.cam.as_ref()?.worker.clone())
    }
    #[cfg(windows)]
    pub(crate) fn live_image(&self) -> Option<nsh_core::element::ImageSrc> {
        self.cam.as_ref()?.live_image()
    }
    pub(crate) fn preview_busy(&self) -> bool {
        #[cfg(windows)]
        return self.closing || self.cam.as_ref().is_some_and(camera::Camera::busy);
        #[cfg(target_os = "macos")]
        self.saving.is_some()
    }
    #[cfg(target_os = "macos")]
    fn save_recording(&mut self) {
        self.saving = self
            .cam
            .as_ref()
            .and_then(camera::Camera::stop_recording)
            .map(|rx| (rx, std::time::Instant::now()));
        self.status = if self.saving.is_some() {
            "Saving recording…"
        } else {
            "Recording failed"
        }
        .into();
    }
    #[cfg(target_os = "macos")]
    pub(crate) fn poll_save(&mut self) -> bool {
        let Some((rx, start)) = &self.saving else {
            return false;
        };
        self.status = match rx.try_recv() {
            Ok(true) => "Recording saved",
            Err(std::sync::mpsc::TryRecvError::Empty)
                if start.elapsed() < std::time::Duration::from_secs(10) =>
            {
                return false;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                "Recording save timed out. Check the file."
            }
            _ => "Recording failed",
        }
        .into();
        self.saving = None;
        true
    }
    #[cfg(windows)]
    pub(crate) fn poll_preview(&mut self) -> bool {
        let Some(camera) = &self.cam else {
            return false;
        };
        let Some(result) = camera.poll() else {
            return false;
        };
        let Ok((action, ok)) = result else {
            self.mic_dirty = false;
            self.mic_pending = false;
            self.mic_enabled = false;
            self.cam = None;
            self.preview = Preview::Closed;
            self.closing = false;
            self.stop_requested = false;
            self.switching = None;
            self.pending = None;
            self.refresh();
            self.status = "Preview timed out. Check the camera and try again.".into();
            return true;
        };
        let interrupted = self.closing || self.stop_requested;
        if matches!(action, Action::Stop) || interrupted {
            self.mic_pending = false;
            self.mic_dirty = false;
        } else if let Action::Mic(ref id) = action {
            self.mic_pending = false;
            if ok && id.is_some() && self.mic_enabled && !self.mic_dirty {
                camera.allow_audio();
            }
        }
        self.status = match action {
            Action::Mirror(value) if ok => {
                self.mirrored = value;
                "Preview on"
            }
            Action::Mirror(_) => "Horizontal flip unavailable for this preview",
            Action::Stop if ok => "Recording saved",
            Action::Mic(_) if !ok && !self.mic_dirty => {
                self.mic_enabled = false;
                "Microphone unavailable. Recording muted."
            }
            _ if !ok => "Recording failed",
            _ if camera.paused() => "Recording paused",
            _ => "Recording…",
        }
        .into();
        if self.closing || self.stop_requested {
            self.stop_requested = false;
            if camera.recording() {
                camera.command(Action::Stop);
            } else if self.closing {
                camera.stop();
                self.preview = Preview::Closed;
                self.closing = false;
                if ok {
                    self.status = "Preview closed".into();
                }
            }
        } else if self.mic_dirty || (matches!(action, Action::Start(_)) && ok && self.mic_enabled) {
            self.sync_mic();
        }
        true
    }

    pub(crate) fn can_flip(&self) -> bool {
        #[cfg(windows)]
        return self.preview != Preview::Opening && !self.preview_busy();
        #[cfg(target_os = "macos")]
        true
    }
    pub(crate) fn flip(&mut self) {
        if !self.can_flip() {
            return;
        }
        let next = !self.mirrored;
        #[cfg(windows)]
        if self.preview.is_live() {
            if let Some(camera) = &self.cam {
                camera.command(Action::Mirror(next));
            }
            return;
        }
        #[cfg(target_os = "macos")]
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
        #[cfg(target_os = "macos")]
        if self.cam.is_none() {
            self.connect();
        }
        #[cfg(target_os = "macos")]
        if self.cam.is_none() {
            return false;
        }
        match self.preview {
            Preview::Closed => {
                self.preview = Preview::Opening;
                self.status = "Opening preview…".into();
                true
            }
            Preview::Opening => false,
            Preview::Live(_) => {
                let Some(camera) = &self.cam else {
                    return false;
                };
                #[cfg(windows)]
                if camera.busy() || camera.recording() {
                    self.closing = true;
                    camera.halt_capture();
                    if !camera.busy() {
                        camera.command(Action::Stop);
                    }
                    return false;
                }
                #[cfg(target_os = "macos")]
                if camera.recording() {
                    self.save_recording();
                    if let Some(camera) = &self.cam {
                        camera.stop();
                    }
                    self.preview = Preview::Closed;
                    return false;
                }
                camera.stop();
                self.preview = Preview::Closed;
                self.status = "Preview closed".into();
                false
            }
        }
    }

    pub(crate) fn preview_result(
        &mut self,
        result: Result<camera::PreviewTarget, camera::PreviewError>,
    ) {
        if self.preview != Preview::Opening {
            return;
        }
        self.preview = Preview::Closed;
        use camera::PreviewError;
        self.status = match result {
            Ok(target) => {
                let Some(c) = &self.cam else { return };
                c.preview(target);
                self.preview = Preview::Live(c.preview_size());
                let failed = !c.apply_initial_mirror(self.mirrored);
                self.refresh_after_preview();
                if failed {
                    self.mirrored = !self.mirrored;
                    "Horizontal flip unavailable for this preview"
                } else {
                    "Preview on"
                }
            }
            Err(PreviewError::TimedOut) => "Preview timed out. Check the camera and try again.",
            #[cfg(target_os = "macos")]
            Err(PreviewError::FormatUnavailable) => "Preview format unavailable",
            #[cfg(target_os = "macos")]
            Err(PreviewError::PermissionRequested) => {
                "Allow camera access, then click Preview again"
            }
            #[cfg(target_os = "macos")]
            Err(PreviewError::PermissionDenied) => "Camera access denied in System Settings",
            Err(PreviewError::Unavailable) => {
                "Preview unavailable. Check access or close other camera apps."
            }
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
    pub(crate) fn can_pause(&self) -> bool {
        self.recording() && !self.preview_busy()
    }
    pub(crate) fn toggle_pause(&mut self) {
        if !self.can_pause() {
            return;
        }
        if let Some(camera) = self.cam.as_ref().filter(|c| c.recording()) {
            #[cfg(windows)]
            {
                camera.command(Action::Pause);
            }
            #[cfg(target_os = "macos")]
            {
                camera.toggle_pause();
                self.status = if camera.paused() {
                    "Recording paused"
                } else {
                    "Recording…"
                }
                .into();
            }
        }
    }
    pub(crate) fn mic_enabled(&self) -> bool {
        self.mic_enabled
    }
    #[cfg(windows)]
    pub(crate) fn mic_pending(&self) -> bool {
        self.mic_dirty || self.mic_pending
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
        #[cfg(windows)]
        {
            self.mic_dirty = false;
            if let Some(camera) = &self.cam {
                camera.silence();
                if camera.busy() && camera.recording() {
                    // Keep the most recent choice until the outstanding command returns.
                    self.mic_dirty = true;
                    return;
                }
            }
        }

        let Some(camera) = self.cam.as_ref().filter(|c| c.recording()) else {
            return;
        };
        let id = self
            .mic_enabled
            .then(|| crate::preferences::get().microphone);
        #[cfg(windows)]
        {
            self.mic_pending = true;
            camera.command(Action::Mic(id));
        }
        #[cfg(target_os = "macos")]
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
                    #[cfg(target_os = "macos")]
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
        // Reserve the recorder before dispatching Start to the camera worker.
        #[cfg(updater)]
        if !self.recording()
            && !self.preview_busy()
            && self.preview.is_live()
            && !crate::updates::recording(true)
        {
            return;
        }
        let Some(camera) = self.cam.as_ref().filter(|_| self.preview.is_live()) else {
            self.status = "Start preview first".into();
            return;
        };
        #[cfg(windows)]
        {
            if self.preview_busy() {
                // A stop click during microphone setup or pause must outlive
                // the pending command. Duplicate stops are idempotent.
                self.stop_requested |= camera.recording();
                if self.stop_requested {
                    camera.halt_capture();
                }
                return;
            }
            if camera.recording() {
                camera.command(Action::Stop);
            } else {
                let prefs = crate::preferences::get();
                if let Some(path) = capture_path(&prefs.recordings, &prefs.format) {
                    camera.command(Action::Start(path));
                } else {
                    self.status = "Recording failed".into();
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            if self.saving.is_some() {
                return;
            }
            if camera.recording() {
                self.save_recording();
                return;
            }
            self.status = {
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

#[cfg(windows)]
#[test]
fn first_click_needs_no_device_and_rgb_failure_never_goes_live() {
    let mut app = Open360::new(true);
    app.demo = false;
    app.retry_device = 42;
    assert!(app.toggle_preview());
    assert!(app.cam.is_none());
    assert_eq!(app.preview, Preview::Opening);
    app.preview_result(Err(camera::PreviewError::Unavailable));
    assert_eq!(app.preview, Preview::Closed);
    assert!(!app.connected());
    assert_eq!(app.retry_device(), 42);
    assert!(app.toggle_preview());
    app.preview_result(Err(camera::PreviewError::TimedOut));
    assert_eq!(app.preview, Preview::Closed);
}

#[cfg(windows)]
#[test]
fn stop_waits_for_mic_then_submits_without_a_second_click() {
    let mut app = Open360::new(true);
    app.cam = Some(camera::Camera::recording_with_pending_mic());
    app.preview = Preview::Live(None);
    app.toggle_recording();
    assert!(app.stop_requested);
    assert!(app.poll_preview());
    assert!(!app.stop_requested);
    assert!(app.preview_busy());
}
#[cfg(windows)]
#[test]
fn format_failure_keeps_the_selected_control_connection() {
    let mut app = Open360::new(true);
    let camera = camera::Camera::recording_with_pending_mic();
    camera.stop();
    app.cam = Some(camera);
    app.preview = Preview::Opening;
    app.preview_result(Err(camera::PreviewError::Unavailable));
    assert_eq!(app.device_id(), 42);
    assert_eq!(app.preview, Preview::Closed);
}

#[cfg(windows)]
#[test]
fn mute_overrides_an_unacknowledged_unmute() {
    let mut app = Open360::new(true);
    app.cam = Some(camera::Camera::recording_with_pending_mic());
    app.preview = Preview::Live(None);
    app.mic_enabled = true;
    app.mic_pending = true;
    app.toggle_mic();
    assert!(!app.mic_enabled() && app.mic_pending());
    assert!(app.poll_preview());
    assert!(!app.mic_enabled() && app.mic_pending() && app.preview_busy());
    assert!(!app.mic_dirty);
}

#[cfg(target_os = "macos")]
#[test]
fn save_completion_is_polled_and_timeout_is_bounded() {
    let mut app = Open360::new(true);
    let (tx, rx) = std::sync::mpsc::channel();
    app.saving = Some((rx, std::time::Instant::now()));
    assert!(!app.poll_save());
    tx.send(true).unwrap();
    assert!(app.poll_save());
    assert_eq!(app.status, "Recording saved");
    let (_tx, rx) = std::sync::mpsc::channel();
    app.saving = Some((
        rx,
        std::time::Instant::now() - std::time::Duration::from_secs(11),
    ));
    assert!(app.poll_save());
    assert!(app.status.contains("timed out"));
}

#[cfg(windows)]
#[test]
fn stop_during_start_cancels_capture_before_ack_and_skips_armed_mic() {
    let mut app = Open360::new(true);
    app.cam = Some(camera::Camera::pending_for_test(Action::Start(
        "test.mp4".into(),
    )));
    app.preview = Preview::Live(None);
    app.mic_enabled = true;
    assert!(app.recording());
    assert!(!app.can_pause());
    app.toggle_recording();
    assert!(app.stop_requested && !app.recording());
    assert!(app.poll_preview());
    assert!(app.preview_busy() && !app.stop_requested && !app.mic_pending());
}

#[cfg(windows)]
#[test]
fn mirror_choice_stays_fixed_during_graph_start_and_commands() {
    let mut app = Open360::new(true);
    app.flip();
    assert!(app.mirrored());
    app.preview = Preview::Opening;
    assert!(!app.can_flip());
    app.flip();
    assert!(app.mirrored());
    app.preview = Preview::Live(None);
    app.cam = Some(camera::Camera::recording_with_pending_mic());
    assert!(!app.can_flip());
    assert!(app.poll_preview());
    assert!(app.can_flip());
}
