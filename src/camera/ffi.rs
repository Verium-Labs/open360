//! Safe camera interface. Platform objects stay inside their owning backend.
use super::clock::RecordingClock;
use std::{
    cell::{Cell, RefCell},
    time::Instant,
};

mod lease;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as backend;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use self::windows as backend;
#[cfg(any(windows, test))]
mod frames;
#[cfg(any(windows, test))]
mod worker;
#[cfg(windows)]
pub(crate) use backend::Action;
pub(crate) use backend::microphones;
pub(crate) use backend::shutdown;
#[cfg(windows)]
pub(crate) use worker::PreviewWorker;

#[cfg(windows)]
pub(crate) async fn connect<T: Send + 'static>(
    deadline: Instant,
    read: impl FnOnce() -> Option<T> + Send + 'static,
) -> Result<T, PreviewError> {
    nsh_core::prelude::blocking(move || {
        worker::start(deadline, move |ready| {
            if let Some(connection) = read() {
                let _ = ready.send(connection);
            }
        })
        .map_err(|e| match e {
            std::sync::mpsc::RecvTimeoutError::Timeout => PreviewError::TimedOut,
            _ => PreviewError::Unavailable,
        })
    })
    .await
    .map_err(|_| PreviewError::Unavailable)?
}
pub use backend::{PreviewTarget, preview_target};

#[derive(Debug, PartialEq, Eq)]
pub enum PreviewError {
    Unavailable,
    TimedOut,
    #[cfg(target_os = "macos")]
    PermissionRequested,
    #[cfg(target_os = "macos")]
    PermissionDenied,
    #[cfg(target_os = "macos")]
    FormatUnavailable,
}

#[derive(Debug)]
pub(crate) enum MicError {
    #[cfg(target_os = "macos")]
    PermissionRequested,
    Unavailable,
}

pub struct Camera {
    pub(crate) id: u32,
    recording: Cell<Option<RecordingClock>>,
    device: backend::Device,
    #[cfg(windows)]
    pub(crate) worker: PreviewWorker,
    preview: RefCell<Option<PreviewTarget>>,
}
impl Drop for Camera {
    fn drop(&mut self) {
        self.stop();
    }
}
impl Camera {
    pub fn open() -> Option<Self> {
        Self::open_device(0)
    }
    pub fn devices() -> Vec<u32> {
        backend::devices()
    }
    pub fn open_device(wanted: u32) -> Option<Self> {
        let (id, device) = backend::open(wanted)?;
        Some(Self {
            id,
            device,
            #[cfg(windows)]
            worker: PreviewWorker::default(),
            recording: Cell::new(None),
            preview: RefCell::new(None),
        })
    }
    pub(super) fn transfer(
        &self,
        write: bool,
        (unit, sel, len): (i32, i32, usize),
        bytes: &mut [u8],
    ) -> bool {
        bytes
            .get_mut(..len)
            .is_some_and(|buf| self.device.transfer(write, unit, sel, buf))
    }
    #[cfg(target_os = "macos")]
    fn with_preview<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut backend::Session) -> T + Send + 'static,
    ) -> Option<T> {
        self.preview.borrow_mut().as_mut()?.call(f)
    }
    pub fn preview_size(&self) -> Option<(u32, u32)> {
        self.preview.borrow().as_ref()?.size()
    }
    pub fn apply_initial_mirror(&self, desired: bool) -> bool {
        #[cfg(windows)]
        return self
            .preview
            .borrow()
            .as_ref()
            .is_some_and(|p| p.mirrored == desired);
        #[cfg(target_os = "macos")]
        {
            !desired || self.set_mirrored(desired)
        }
    }
    #[cfg(target_os = "macos")]
    pub fn set_mirrored(&self, enabled: bool) -> bool {
        self.with_preview(move |p| p.mirror(enabled))
            .unwrap_or(false)
    }
    pub fn recording(&self) -> bool {
        // Start opens the sample gate before the worker can acknowledge it.
        // Expose Stop immediately, even while the clock is still pending.
        #[cfg(windows)]
        if self
            .preview
            .borrow()
            .as_ref()
            .is_some_and(|p| p.gate.video())
        {
            return true;
        }
        self.recording.get().is_some()
    }
    pub(crate) fn paused(&self) -> bool {
        self.recording.get().is_some_and(RecordingClock::paused)
    }
    pub(crate) fn elapsed_seconds(&self) -> u64 {
        self.recording
            .get()
            .map_or(0, |clock| clock.elapsed(Instant::now()).as_secs())
    }
    #[cfg(target_os = "macos")]
    pub(crate) fn toggle_pause(&self) {
        if let Some(mut clock) = self.recording.get()
            && self
                .with_preview(move |p| p.pause(!clock.paused()))
                .is_some()
        {
            clock.toggle(Instant::now());
            self.recording.set(Some(clock));
        }
    }
    #[cfg(target_os = "macos")]
    pub(crate) fn set_mic(&self, id: Option<&str>) -> Result<(), MicError> {
        if !self.recording() {
            return Err(MicError::Unavailable);
        }
        let id = id.map(str::to_owned);
        self.with_preview(move |p| p.set_mic(id.as_deref()))
            .unwrap_or(Err(MicError::Unavailable))
    }
    #[cfg(target_os = "macos")]
    pub fn start_recording(&self, path: &std::path::Path) -> bool {
        let path = path.to_owned();
        if self.recording() || !self.with_preview(move |p| p.start(&path)).unwrap_or(false) {
            return false;
        }
        self.recording
            .set(Some(RecordingClock::start(Instant::now())));
        true
    }
    #[cfg(target_os = "macos")]
    pub fn stop_recording(&self) -> Option<std::sync::mpsc::Receiver<bool>> {
        self.recording.take()?;
        self.with_preview(|p| p.stop()).flatten()
    }
    pub fn snapshot(&self) -> Option<Vec<u8>> {
        self.frame(false)
    }
    pub fn frame(&self, full: bool) -> Option<Vec<u8>> {
        #[cfg(windows)]
        {
            let _ = full;
            self.preview.borrow().as_ref()?.frames.bmp()
        }
        #[cfg(target_os = "macos")]
        self.with_preview(move |p| p.frame(full)).flatten()
    }
    pub fn preview(&self, target: PreviewTarget) {
        self.preview.replace(Some(target));
    }
    pub fn stop(&self) {
        #[cfg(target_os = "macos")]
        drop(self.stop_recording());
        #[cfg(windows)]
        self.recording.set(None);
        self.preview.take();
    }
    #[cfg(windows)]
    pub(crate) fn live_image(&self) -> Option<nsh_core::element::ImageSrc> {
        let (w, h, rgba) = self.preview.borrow().as_ref()?.frames.display()?;
        Some(nsh_core::element::ImageSrc::rgba(w, h, rgba))
    }
}
#[cfg(windows)]
impl Camera {
    #[cfg(test)]
    pub(crate) fn recording_with_pending_mic() -> Self {
        Self::pending_for_test(Action::Mic(Some(String::new())))
    }
    #[cfg(test)]
    pub(crate) fn pending_for_test(action: Action) -> Self {
        let started = !matches!(action, Action::Start(_));
        Self {
            id: 42,
            device: backend::Device::disconnected(),
            worker: Default::default(),
            preview: RefCell::new(Some(PreviewTarget::pending_action(action))),
            recording: Cell::new(started.then(|| RecordingClock::start(Instant::now()))),
        }
    }
    pub(crate) fn controls_timed_out(&self) -> bool {
        self.device.cooling_down(Instant::now())
    }
    // A background read shares only the request channel, never the preview.
    pub(crate) fn reader(&self) -> Self {
        Self {
            id: self.id,
            device: self.device.clone(),
            worker: self.worker.clone(),
            recording: Cell::new(None),
            preview: RefCell::new(None),
        }
    }
    pub(crate) fn busy(&self) -> bool {
        self.preview
            .borrow()
            .as_ref()
            .is_some_and(PreviewTarget::busy)
    }
    pub(crate) fn silence(&self) {
        if let Some(t) = self.preview.borrow().as_ref() {
            t.gate.mute();
        }
    }
    pub(crate) fn allow_audio(&self) {
        if let Some(t) = self.preview.borrow().as_ref() {
            t.gate.allow_audio();
        }
    }
    pub(crate) fn halt_capture(&self) {
        if let Some(t) = self.preview.borrow().as_ref() {
            t.gate.stop();
        }
    }
    pub(crate) fn command(&self, action: Action) {
        if let Some(target) = self.preview.borrow_mut().as_mut() {
            target.submit(action, self.paused());
        }
    }
    pub(crate) fn poll(&self) -> Option<Result<(Action, bool), ()>> {
        let result = self.preview.borrow_mut().as_mut()?.poll()?;
        if let Ok((ref action, ok)) = result {
            match action {
                Action::Start(_) if ok => self
                    .recording
                    .set(Some(RecordingClock::start(Instant::now()))),
                Action::Stop => self.recording.set(None),
                Action::Pause if ok => {
                    if let Some(mut clock) = self.recording.get() {
                        clock.toggle(Instant::now());
                        self.recording.set(Some(clock));
                    }
                }
                _ => {}
            }
        }
        Some(result)
    }
}
