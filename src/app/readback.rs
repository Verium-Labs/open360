use super::{Open360, Preview};
use crate::settings::{Availability, COUNT, NAMES, Values, active};
use std::time::Duration;

pub(crate) struct Readback {
    generation: u64,
    write: Option<Write>,
}

struct Write {
    old: Values,
    target: Values,
    available: Availability,
}

impl Write {
    fn mismatch(&self, actual: &Values, readable: &Availability) -> Option<usize> {
        (0..COUNT).find(|&i| {
            self.available[i]
                && active(i, &self.target)
                && self.old[i] != self.target[i]
                && (!readable[i]
                    || actual[i].abs_diff(self.target[i]) > if i < 2 { 3600 } else { 0 })
        })
    }
}

impl Readback {
    pub(crate) fn delay(&self) -> Duration {
        Duration::from_millis(if self.write.is_some() { 800 } else { 1700 })
    }
}

impl Open360 {
    pub(crate) fn take_readback(&mut self) -> Option<Readback> {
        self.pending.take()
    }

    pub(super) fn verify_write(&mut self) {
        self.generation += 1;
        self.pending = Some(Readback {
            generation: self.generation,
            write: Some(Write {
                old: self.base,
                target: self.v,
                available: self.ok,
            }),
        });
    }

    pub(super) fn refresh_after_preview(&mut self) {
        // Opening a preview must not invalidate a scheduled write check.
        self.pending = Some(Readback {
            generation: self.generation,
            write: None,
        });
    }

    pub(crate) fn verify(&mut self, job: Readback) {
        if self.generation != job.generation || self.drag.is_some() {
            return;
        }
        let Some(c) = &self.cam else { return };
        if let Preview::Live(size) = &mut self.preview {
            *size = c.preview_size();
        }
        let (actual, ok) = c.read();
        let mismatch = job.write.and_then(|write| write.mismatch(&actual, &ok));
        if let Some(i) = mismatch {
            self.status = crate::i18n::message(
                "%{value} wasn’t applied. Check the preview and retry.",
                crate::i18n::tr(NAMES[i]),
            );
            self.selected = None;
        }
        self.v = actual;
        self.base = actual;
        self.ok = ok;
        if self.switching.is_none() {
            self.read_modes();
        }
    }
}
#[test]
fn preview_readback_preserves_pending_write_verification() {
    let mut s = Open360::new(true);
    s.recall(1);
    s.verify_write();
    let verification = s.pending.take().unwrap();
    s.refresh_after_preview();
    let preview = s.pending.take().unwrap();
    assert_eq!(verification.generation, s.generation);
    assert_eq!(preview.generation, s.generation);
    s.verify_write();
    assert_ne!(verification.generation, s.generation);
}

#[test]
fn verification_tolerates_one_degree_but_requires_exact_zoom() {
    let target = crate::settings::DEFAULT;
    let mut write = Write {
        old: target,
        target,
        available: [true; COUNT],
    };
    write.old[0] = 7200;
    write.old[2] = 150;
    let mut actual = target;
    actual[0] += 3600;
    let mut readable = [true; COUNT];
    assert_eq!(write.mismatch(&actual, &readable), None);
    actual[0] += 1;
    assert_eq!(write.mismatch(&actual, &readable), Some(0));
    actual[0] = target[0];
    actual[2] += 1;
    assert_eq!(write.mismatch(&actual, &readable), Some(2));
    actual[2] = target[2];
    readable[2] = false;
    assert_eq!(write.mismatch(&actual, &readable), Some(2));
    write.available[2] = false;
    assert_eq!(write.mismatch(&actual, &readable), None);
}
