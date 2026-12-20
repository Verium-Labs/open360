//! Owns the native camera and preview handles. Raw pointers stay in this module.
use super::clock::RecordingClock;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    ptr::NonNull,
    time::Instant,
};

#[derive(Debug)]
pub(crate) enum MicError {
    PermissionRequested,
    Unavailable,
}

type EmitMic = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char);
type Inputs = Vec<(String, String)>;

pub(crate) fn microphones() -> Inputs {
    unsafe extern "C" fn collect(context: *mut c_void, id: *const c_char, name: *const c_char) {
        // Both platforms lend UTF-8 strings only for the duration of this callback.
        if id.is_null() || name.is_null() {
            return;
        }
        unsafe {
            let inputs = &mut *context.cast::<Inputs>();
            inputs.push((
                CStr::from_ptr(id).to_string_lossy().into_owned(),
                CStr::from_ptr(name).to_string_lossy().into_owned(),
            ));
        }
    }
    let mut inputs = Inputs::new();
    // Synchronous enumeration never retains the pointer or opens an input.
    unsafe { list_microphones((&raw mut inputs).cast(), collect) };
    inputs
}

unsafe extern "C" {
    fn thumbnail(h: *mut c_void, dest: *mut u8, cap: i32, full: i32) -> i32;
    fn recording_start(h: *mut c_void, path: *const std::ffi::c_char) -> i32;
    #[link_name = "microphones"]
    fn list_microphones(context: *mut c_void, emit: EmitMic);
    fn recording_mic(h: *mut c_void, id: *const c_char) -> i32;
    fn recording_pause(h: *mut c_void, paused: i32);
    fn recording_stop(h: *mut c_void) -> i32;
    #[cfg(target_os = "macos")]
    fn preview_start(
        view: *mut c_void,
        token: *mut *mut c_void,
        port: u32,
        height: u32,
        fps: u32,
    ) -> i32;
    #[cfg(target_os = "macos")]
    fn preview_wait(token: *mut c_void) -> i32;
    fn preview_size(h: *mut c_void, width: *mut i32, height: *mut i32);
    #[cfg(windows)]
    fn preview_initial_mirror(h: *mut c_void) -> i32;
    fn preview_mirror(h: *mut c_void, enabled: i32) -> i32;
    fn preview_stop(h: *mut c_void);
    #[cfg(windows)]
    fn preview_start(h: *mut c_void, w: *mut c_void, height: u32, fps: u32) -> i32;
    #[cfg(windows)]
    fn preview_rect(h: *mut c_void, x: i32, y: i32, w: i32, height: i32);
    fn camera_ids(ids: *mut u32, capacity: i32);
    fn camera_open(wanted: u32, actual: *mut u32) -> *mut c_void;
    fn transfer(h: *mut c_void, write: i32, unit: i32, sel: i32, data: *mut u8, len: i32) -> i32;
    fn camera_close(h: *mut c_void);
}
// Native Shell mounts on a UI thread distinct from the camera controller.
#[cfg(target_os = "macos")]
pub struct PreviewTarget(std::ptr::NonNull<c_void>);

// SAFETY: this is an owned opaque token, not a view reference. Only the
// session is used off-main for snapshots. preview_stop dispatches UI cleanup.
#[cfg(target_os = "macos")]
unsafe impl Send for PreviewTarget {}

#[cfg(target_os = "macos")]
impl Drop for PreviewTarget {
    fn drop(&mut self) {
        unsafe { preview_stop(self.0.as_ptr()) }
    }
}

#[cfg(windows)]
pub struct PreviewTarget {
    format: (u32, u32),
    owner: usize,
    rect: [i32; 4],
}

/// Call after the preview element is mounted. On macOS this also creates
/// the video session. Dropping an unclaimed result releases it.
pub async fn preview_target(
    node: nsh_core::NodeId,
    _port: u32,
    format: (u32, u32),
) -> Result<PreviewTarget, i32> {
    let target = nsh_core::element::run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        {
            use nsh_platform_macos::objc2::{MainThreadMarker, rc::Retained};
            let mtm = MainThreadMarker::new().ok_or(1)?;
            let view = nsh_platform_macos::native_view(mtm, node).ok_or(1)?;
            let mut token = std::ptr::null_mut();
            let status = unsafe {
                preview_start(
                    Retained::as_ptr(&view).cast_mut().cast(),
                    &mut token,
                    _port,
                    format.0,
                    format.1,
                )
            };
            if status != 0 {
                return Err(status);
            }
            std::ptr::NonNull::new(token).map(PreviewTarget).ok_or(1)
        }
        #[cfg(windows)]
        {
            let frame = nsh_platform_windows::element_bounds(node).ok_or(1)?;
            let px = |value: nsh_core::Points| (value.0 * frame.scale_factor).round() as i32;
            let b = frame.bounds;
            Ok::<_, i32>(PreviewTarget {
                format,
                owner: frame.window.0 as usize,
                rect: [
                    px(b.origin.x),
                    px(b.origin.y),
                    px(b.size.width),
                    px(b.size.height),
                ],
            })
        }
    })
    .await
    .map_err(|_| 1)??;
    #[cfg(target_os = "macos")]
    let target = nsh_core::prelude::blocking(move || {
        // Keep ownership until startup finishes, even if the window closes.
        if unsafe { preview_wait(target.0.as_ptr()) } != 0 {
            Ok(target)
        } else {
            Err(1)
        }
    })
    .await
    .map_err(|_| 1)??;
    Ok(target)
}

pub struct Camera {
    pub(crate) id: u32,
    recording: std::cell::Cell<Option<RecordingClock>>,
    handle: NonNull<c_void>,
    #[cfg(target_os = "macos")]
    preview: std::cell::RefCell<Option<PreviewTarget>>,
}
impl Drop for Camera {
    fn drop(&mut self) {
        self.stop();
        unsafe { camera_close(self.handle.as_ptr()) }
    }
}
impl Camera {
    fn preview_handle(&self) -> Option<*mut c_void> {
        #[cfg(target_os = "macos")]
        let source = self.preview.borrow().as_ref()?.0.as_ptr();
        #[cfg(windows)]
        let source = self.handle.as_ptr();
        Some(source)
    }
    pub fn preview_size(&self) -> Option<(u32, u32)> {
        let source = self.preview_handle()?;
        let (mut width, mut height) = (0, 0);
        unsafe { preview_size(source, &mut width, &mut height) };
        (width > 0 && height > 0).then_some((width as u32, height as u32))
    }
    pub fn initial_mirror(&self) -> bool {
        #[cfg(windows)]
        unsafe {
            preview_initial_mirror(self.handle.as_ptr()) != 0
        }
        // AVFoundation starts with automatic mirroring explicitly disabled.
        #[cfg(target_os = "macos")]
        false
    }
    pub fn set_mirrored(&self, enabled: bool) -> bool {
        self.preview_handle()
            .is_some_and(|source| unsafe { preview_mirror(source, enabled as i32) != 0 })
    }
    pub fn recording(&self) -> bool {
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
    pub(crate) fn toggle_pause(&self) {
        if let (Some(mut clock), Some(handle)) = (self.recording.get(), self.preview_handle()) {
            unsafe { recording_pause(handle, (!clock.paused()).into()) };
            clock.toggle(Instant::now());
            self.recording.set(Some(clock));
        }
    }
    pub(crate) fn set_mic(&self, id: Option<&str>) -> Result<(), MicError> {
        let Some(handle) = self.preview_handle().filter(|_| self.recording()) else {
            return Err(MicError::Unavailable);
        };
        // Null means muted, an empty string requests the system default.
        let id = id
            .map(CString::new)
            .transpose()
            .map_err(|_| MicError::Unavailable)?;
        match unsafe { recording_mic(handle, id.as_ref().map_or(std::ptr::null(), |s| s.as_ptr())) }
        {
            1 => Ok(()),
            2 => Err(MicError::PermissionRequested),
            _ => Err(MicError::Unavailable),
        }
    }
    pub fn start_recording(&self, path: &std::path::Path) -> bool {
        let Some(source) = self.preview_handle() else {
            return false;
        };
        let Some(path) = path.to_str().and_then(|s| std::ffi::CString::new(s).ok()) else {
            return false;
        };
        if self.recording() || unsafe { recording_start(source, path.as_ptr()) } == 0 {
            return false;
        }
        self.recording
            .set(Some(RecordingClock::start(Instant::now())));
        true
    }
    pub fn stop_recording(&self) -> bool {
        self.recording.take().is_some()
            && self
                .preview_handle()
                .is_some_and(|source| unsafe { recording_stop(source) != 0 })
    }
    pub fn snapshot(&self) -> Option<Vec<u8>> {
        self.frame(false)
    }
    pub fn frame(&self, full: bool) -> Option<Vec<u8>> {
        let source = self.preview_handle()?;
        let mut b = vec![
            0u8;
            if full || cfg!(windows) {
                36 << 20
            } else {
                256 << 10
            }
        ];
        let n = unsafe { thumbnail(source, b.as_mut_ptr(), b.len() as i32, full.into()) };
        if n <= 0 {
            return None;
        }
        b.truncate(n as usize);
        Some(b)
    }
    #[cfg(target_os = "macos")]
    pub fn preview(&self, target: PreviewTarget) -> i32 {
        self.preview.replace(Some(target));
        0
    }
    #[cfg(windows)]
    pub fn preview(&self, target: PreviewTarget) -> i32 {
        // Keep DirectShow calls on the engine thread that opened the COM camera.
        let status = unsafe {
            preview_start(
                self.handle.as_ptr(),
                target.owner as *mut c_void,
                target.format.0,
                target.format.1,
            )
        };
        if status == 0 {
            self.rect(target);
        }
        status
    }
    pub fn stop(&self) {
        self.stop_recording();
        #[cfg(target_os = "macos")]
        self.preview.take();
        #[cfg(windows)]
        unsafe {
            preview_stop(self.handle.as_ptr())
        }
    }
    #[cfg(windows)]
    pub fn rect(&self, target: PreviewTarget) {
        let [x, y, w, h] = target.rect;
        unsafe { preview_rect(self.handle.as_ptr(), x, y, w, h) }
    }
    pub fn open() -> Option<Self> {
        Self::open_device(0)
    }
    pub fn devices() -> Vec<u32> {
        let mut ids = [0; 16];
        // SAFETY: both native probes fill at most capacity entries.
        unsafe { camera_ids(ids.as_mut_ptr(), ids.len() as i32) }
        ids.into_iter().filter(|id| *id != 0).collect()
    }
    pub fn open_device(wanted: u32) -> Option<Self> {
        let mut id = 0;
        // A successful open transfers ownership to Camera until Drop.
        let handle = NonNull::new(unsafe { camera_open(wanted, &mut id) })?;
        Some(Self {
            id,
            handle,
            recording: Default::default(),
            #[cfg(target_os = "macos")]
            preview: Default::default(),
        })
    }

    pub(super) fn transfer(
        &self,
        write: bool,
        register: (i32, i32, usize),
        bytes: &mut [u8],
    ) -> bool {
        let (unit, selector, len) = register;
        assert!(len <= bytes.len());
        // SAFETY: the handle is live until Drop. Both backends complete the
        // transfer synchronously and the buffer covers the full register.
        unsafe {
            transfer(
                self.handle.as_ptr(),
                i32::from(write),
                unit,
                selector,
                bytes.as_mut_ptr(),
                len as i32,
            ) == 0
        }
    }
}
