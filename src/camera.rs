pub(crate) use ffi::shutdown;
#[cfg(windows)]
pub(crate) use ffi::{Action, PreviewWorker, connect};
mod clock;
#[allow(unsafe_code)]
mod ffi;
mod modes;
mod registers;
pub(crate) mod tracking;
pub(crate) use modes::Mode;

use crate::settings::{Availability, COUNT, DEFAULT, NAMES, Values, active, valid};
#[cfg(target_os = "macos")]
pub(crate) use ffi::MicError;
pub(crate) use ffi::microphones;
pub use ffi::{Camera, PreviewError, PreviewTarget, preview_target};

impl Camera {
    pub fn read(&self) -> (Values, Availability) {
        let mut v = DEFAULT;
        let mut ok = [false; COUNT];
        for i in 0..COUNT {
            if i == 1 {
                ok[1] = ok[0];
                continue;
            }
            let mut tmp = v;
            if self.read_control(i, &mut tmp) && valid(&tmp) {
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
    pub fn apply(&self, v: Values, base: Values, ok: Availability) -> Result<usize, &'static str> {
        if !valid(&v) {
            return Err("Invalid preset");
        }
        let mut count = 0;
        for i in 0..COUNT {
            if !ok[i] || i == 1 || !active(i, &v) {
                continue;
            }
            let changed = v[i] != base[i]
                || (i == 0 && v[1] != base[1])
                || (!active(i, &base) && active(i, &v));
            if changed {
                if !self.write_control(i, &v) {
                    return Err(NAMES[i]);
                }
                count += 1;
            }
        }
        Ok(count)
    }
}
