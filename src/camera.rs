use std::ffi::c_void;
unsafe extern "C" {
    fn thumbnail(h: *mut c_void, dest: *mut u8, cap: i32) -> i32;
    fn preview_stop(h: *mut c_void);
    fn preview_start(h: *mut c_void, w: *mut c_void) -> i32;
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
pub struct Camera(*mut c_void);
impl Drop for Camera {
    fn drop(&mut self) {
        unsafe {
            preview_stop(self.0);
            camera_close(self.0)
        }
    }
}
impl Camera {
    pub fn snapshot(&self) -> Option<Vec<u8>> {
        let mut b = vec![0u8; if cfg!(windows) { 36 << 20 } else { 256 << 10 }];
        let n = unsafe { thumbnail(self.0, b.as_mut_ptr(), b.len() as i32) };
        if n <= 0 {
            return None;
        }
        b.truncate(n as usize);
        Some(b)
    }
    pub fn preview(&self, window: &gpui::Window) -> i32 {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(win) = HasWindowHandle::window_handle(window) else {
            return 1;
        };
        let p = match win.as_raw() {
            RawWindowHandle::AppKit(h) => h.ns_view.as_ptr(),
            RawWindowHandle::Win32(h) => h.hwnd.get() as *mut c_void,
            _ => return 1,
        };
        unsafe { preview_start(self.0, p) }
    }
    pub fn stop(&self) {
        unsafe { preview_stop(self.0) }
    }
    pub fn rect(&self, w: &gpui::Window) {
        let s = if cfg!(windows) { w.scale_factor() } else { 1. };
        let size = w.viewport_size();
        let top = if cfg!(windows) { 20. } else { 44. };
        unsafe {
            preview_rect(
                self.0,
                (32. * s) as i32,
                (top * s) as i32,
                ((f32::from(size.width) - 344.) * s) as i32,
                ((f32::from(size.height) - top - 100.) * s) as i32,
            )
        }
    }
    pub fn open() -> Option<Self> {
        let h = unsafe { camera_open() };
        if h.is_null() { None } else { Some(Self(h)) }
    }
    fn io(&self, i: usize, write: bool, v: &mut Values) -> bool {
        let (unit, sel, len) = if i == 0 && write { (1, 13, 8) } else { REGS[i] };
        let mut b = [0u8; 8];
        if write && i == 15 {
            if unsafe { transfer(self.0, 0, 9, 27, b.as_mut_ptr(), 2) } != 0 {
                return false;
            }
            b[0] = (b[0] & !4) | ((v[i] as u8) << 2);
        } else if write {
            b[..4].copy_from_slice(&v[i].to_le_bytes());
            if i == 0 {
                b[4..].copy_from_slice(&v[1].to_le_bytes())
            }
        }
        if unsafe { transfer(self.0, write as i32, unit, sel, b.as_mut_ptr(), len) } != 0 {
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
