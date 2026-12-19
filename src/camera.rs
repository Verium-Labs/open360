use std::ffi::c_void;
unsafe extern "C" {
    fn thumbnail(h: *mut c_void, dest: *mut u8, cap: i32) -> i32;
    #[cfg(target_os = "macos")]
    fn preview_start(view: *mut c_void, token: *mut *mut c_void) -> i32;
    #[cfg(target_os = "macos")]
    fn preview_wait(token: *mut c_void) -> i32;
    fn preview_size(h: *mut c_void, width: *mut i32, height: *mut i32);
    #[cfg(windows)]
    fn preview_initial_mirror(h: *mut c_void) -> i32;
    fn preview_mirror(h: *mut c_void, enabled: i32) -> i32;
    fn preview_stop(h: *mut c_void);
    #[cfg(windows)]
    fn preview_start(h: *mut c_void, w: *mut c_void) -> i32;
    #[cfg(windows)]
    fn preview_rect(h: *mut c_void, x: i32, y: i32, w: i32, height: i32);
    fn camera_open() -> *mut c_void;
    fn transfer(h: *mut c_void, write: i32, unit: i32, sel: i32, data: *mut u8, len: i32) -> i32;
    fn camera_close(h: *mut c_void);
}
pub type Values = [i32; 17];
pub const DEFAULT: Values = [
    0, 0, 100, 2, 400, 33, 0, 1, 5500, 50, 50, 50, 50, 1, 1, 0, 0,
];
pub const NAMES: [&str; 17] = [
    "Pan",
    "Tilt",
    "Zoom",
    "Exposure",
    "ISO",
    "Shutter",
    "Exposure Compensation",
    "White balance",
    "Temperature",
    "Brightness",
    "Contrast",
    "Saturation",
    "Sharpness",
    "Auto Focus",
    "Anti-Flicker",
    "HDR",
    "Focus",
];
pub const LIMITS: [(i32, i32); 17] = [
    (-522000, 522000),
    (-324000, 360000),
    (100, 400),
    (1, 2),
    (1, 65535),
    (1, 65535),
    (-300, 300),
    (0, 1),
    (2800, 10000),
    (0, 100),
    (0, 100),
    (0, 100),
    (0, 100),
    (0, 1),
    (0, 3),
    (0, 1),
    (0, 100),
];
const REGS: [(i32, i32, i32); 17] = [
    (9, 26, 8),
    (0, 0, 0),
    (1, 11, 2),
    (9, 30, 1),
    (9, 25, 2),
    (9, 29, 2),
    (9, 9, 2),
    (5, 11, 1),
    (5, 10, 2),
    (5, 2, 1),
    (5, 3, 1),
    (5, 7, 2),
    (5, 8, 2),
    (1, 8, 1),
    (5, 5, 1),
    (9, 27, 2),
    (1, 6, 2),
];
pub fn active(i: usize, v: &Values) -> bool {
    match i {
        4 | 5 => v[3] == 1,
        8 => v[7] == 0,
        16 => v[13] == 0,
        _ => true,
    }
}
pub fn valid(v: &Values) -> bool {
    v.iter().zip(LIMITS).all(|(n, (a, b))| (a..=b).contains(n))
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
    owner: usize,
    rect: [i32; 4],
}

/// Call after the preview element is mounted. On macOS this also creates
/// the video session. Dropping an unclaimed result releases it.
pub async fn preview_target(node: nsh_core::NodeId) -> Result<PreviewTarget, i32> {
    let target = nsh_core::element::run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        {
            use nsh_platform_macos::objc2::{MainThreadMarker, rc::Retained};
            let mtm = MainThreadMarker::new().ok_or(1)?;
            let view = nsh_platform_macos::native_view(mtm, node).ok_or(1)?;
            let mut token = std::ptr::null_mut();
            let status =
                unsafe { preview_start(Retained::as_ptr(&view).cast_mut().cast(), &mut token) };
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
    handle: *mut c_void,
    #[cfg(target_os = "macos")]
    preview: std::cell::RefCell<Option<PreviewTarget>>,
}
impl Drop for Camera {
    fn drop(&mut self) {
        self.stop();
        unsafe { camera_close(self.handle) }
    }
}
impl Camera {
    fn preview_handle(&self) -> Option<*mut c_void> {
        #[cfg(target_os = "macos")]
        let source = self.preview.borrow().as_ref()?.0.as_ptr();
        #[cfg(windows)]
        let source = self.handle;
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
            preview_initial_mirror(self.handle) != 0
        }
        // AVFoundation starts with automatic mirroring explicitly disabled.
        #[cfg(target_os = "macos")]
        false
    }
    pub fn set_mirrored(&self, enabled: bool) -> bool {
        self.preview_handle()
            .is_some_and(|source| unsafe { preview_mirror(source, enabled as i32) != 0 })
    }
    pub fn snapshot(&self) -> Option<Vec<u8>> {
        let source = self.preview_handle()?;
        let mut b = vec![0u8; if cfg!(windows) { 36 << 20 } else { 256 << 10 }];
        let n = unsafe { thumbnail(source, b.as_mut_ptr(), b.len() as i32) };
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
        let status = unsafe { preview_start(self.handle, target.owner as *mut c_void) };
        if status == 0 {
            self.rect(target);
        }
        status
    }
    pub fn stop(&self) {
        #[cfg(target_os = "macos")]
        self.preview.take();
        #[cfg(windows)]
        unsafe {
            preview_stop(self.handle)
        }
    }
    #[cfg(windows)]
    pub fn rect(&self, target: PreviewTarget) {
        let [x, y, w, h] = target.rect;
        unsafe { preview_rect(self.handle, x, y, w, h) }
    }
    pub fn open() -> Option<Self> {
        let handle = unsafe { camera_open() };
        if handle.is_null() {
            None
        } else {
            Some(Self {
                handle,
                #[cfg(target_os = "macos")]
                preview: Default::default(),
            })
        }
    }
    fn io(&self, i: usize, write: bool, v: &mut Values) -> bool {
        let (unit, sel, len) = if i == 0 && write { (1, 13, 8) } else { REGS[i] };
        let mut b = [0u8; 8];
        if write && i == 15 {
            if unsafe { transfer(self.handle, 0, 9, 27, b.as_mut_ptr(), 2) } != 0 {
                return false;
            }
            b[0] = (b[0] & !4) | ((v[i] as u8) << 2);
        } else if write {
            b[..4].copy_from_slice(&v[i].to_le_bytes());
            if i == 0 {
                b[4..].copy_from_slice(&v[1].to_le_bytes())
            }
        }
        if unsafe { transfer(self.handle, write as i32, unit, sel, b.as_mut_ptr(), len) } != 0 {
            return false;
        }
        if !write {
            if i == 15 {
                v[i] = ((b[0] >> 2) & 1) as i32;
            } else if i == 0 {
                v[1] = i32::from_le_bytes(b[..4].try_into().unwrap());
                v[0] = i32::from_le_bytes(b[4..].try_into().unwrap());
            } else {
                v[i] = if i == 6 {
                    i16::from_le_bytes([b[0], b[1]]) as i32
                } else {
                    u16::from_le_bytes([b[0], b[1]]) as i32
                };
            }
        }
        true
    }
    pub fn read(&self) -> (Values, [bool; 17]) {
        let mut v = DEFAULT;
        let mut ok = [false; 17];
        for i in 0..17 {
            if i == 1 {
                ok[1] = ok[0];
                continue;
            }
            let mut tmp = v;
            if self.io(i, false, &mut tmp) && valid(&tmp) {
                v = tmp;
                ok[i] = true
            }
        }
        ok[4] &= ok[3];
        ok[5] &= ok[3];
        ok[8] &= ok[7];
        ok[16] &= ok[13];
        (v, ok)
    }
    pub fn apply(
        &self,
        mut v: Values,
        base: Values,
        ok: [bool; 17],
    ) -> Result<usize, &'static str> {
        if !valid(&v) {
            return Err("Invalid preset");
        }
        let mut count = 0;
        for i in 0..17 {
            if !ok[i] || i == 1 || !active(i, &v) {
                continue;
            }
            let changed = v[i] != base[i]
                || (i == 0 && v[1] != base[1])
                || (!active(i, &base) && active(i, &v));
            if changed {
                if !self.io(i, true, &mut v) {
                    return Err(NAMES[i]);
                }
                count += 1;
            }
        }
        Ok(count)
    }
}
#[test]
fn ranges() {
    assert!(valid(&DEFAULT));
    let mut v = DEFAULT;
    v[2] = 401;
    assert!(!valid(&v));
    assert!(!active(4, &v));
    assert!(!active(8, &v));
}
