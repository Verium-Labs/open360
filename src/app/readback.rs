use super::{Open360, Preview};
use crate::settings::{Availability, COUNT, NAMES, Values, active};
use std::time::Duration;

#[cfg(windows)]
#[derive(Default, Clone, Copy)]
pub(super) struct Revisions {
    pub(super) modes: u64,
    pub(super) tracking: u64,
    pub(super) position: u64,
}

#[cfg(windows)]
pub(crate) struct ControlReader {
    camera: crate::camera::Camera,
    revisions: Revisions,
}

#[cfg(windows)]
pub(crate) struct ControlRead {
    revisions: Revisions,
    values: Values,
    available: Availability,
    mode: Option<crate::camera::Mode>,
    framing: Option<u8>,
    tracking: Option<super::Tracking>,
    timed_out: bool,
}

pub(crate) struct Readback {
    #[cfg(windows)]
    recovery: bool,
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
    #[cfg(windows)]
    pub(crate) fn read(&self, source: &ControlReader) -> ControlRead {
        let reader = &source.camera;
        let (values, available) = reader.read();
        ControlRead {
            revisions: source.revisions,
            values,
            available,
            mode: reader.mode(),
            framing: reader.framing(),
            tracking: self.recovery.then(|| super::Tracking::read(reader)),
            timed_out: reader.controls_timed_out(),
        }
    }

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
            #[cfg(windows)]
            recovery: false,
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
            #[cfg(windows)]
            recovery: false,
            generation: self.generation,
            write: None,
        });
    }

    #[cfg(windows)]
    pub(super) fn recover_controls(&mut self) {
        if self
            .cam
            .as_ref()
            .is_some_and(crate::camera::Camera::controls_timed_out)
        {
            self.pending = Some(Readback {
                generation: self.generation,
                write: None,
                recovery: true,
            });
        }
    }

    #[cfg(windows)]
    pub(crate) fn reader(&self, job: &Readback) -> Option<ControlReader> {
        if self.generation != job.generation || self.drag.is_some() {
            return None;
        }
        // Snapshot at dispatch, after the firmware settling delay. Independent
        // settings can change while the camera worker is still reading registers.
        Some(ControlReader {
            camera: self.cam.as_ref()?.reader(),
            revisions: self.revisions,
        })
    }
    pub(crate) fn verify(&mut self, job: Readback, #[cfg(windows)] result: ControlRead) {
        if self.generation != job.generation || self.drag.is_some() {
            return;
        }
        let Some(c) = &self.cam else { return };
        if let Preview::Live(size) = &mut self.preview {
            *size = c.preview_size();
        }
        #[cfg(target_os = "macos")]
        let (actual, ok) = c.read();
        #[cfg(windows)]
        let ControlRead {
            revisions,
            values: mut actual,
            available: ok,
            mode,
            framing,
            tracking,
            timed_out,
        } = result;
        #[cfg(windows)]
        {
            // Retry once after a timeout. Preserve the verification target,
            // but never send a camera write from a readback.
            if timed_out && !job.recovery {
                self.pending = Some(Readback {
                    recovery: true,
                    ..job
                });
                return;
            }
            if self.revisions.position != revisions.position {
                actual[..3].copy_from_slice(&self.v[..3]);
            }
            if self.revisions.tracking == revisions.tracking
                && let Some(tracking) = tracking
            {
                self.tracking = tracking;
            }
        }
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
            #[cfg(target_os = "macos")]
            self.read_modes();
            #[cfg(windows)]
            if self.revisions.modes == revisions.modes {
                self.mode = mode;
                self.framing = framing;
            }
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

#[cfg(windows)]
#[test]
fn refresh_after_control_timeout_schedules_one_read_only_recovery() {
    let mut app = Open360::new(true);
    app.demo = false;
    let c = crate::camera::Camera::recording_with_pending_mic();
    c.stop();
    app.cam = Some(c);
    app.refresh();
    let job = app.take_readback().unwrap();
    assert!(job.recovery && job.write.is_none());
    assert!(job.delay() > Duration::from_millis(500));
    let result = job.read(&app.reader(&job).unwrap());
    app.verify(job, result);
    assert!(app.take_readback().is_none());
}

#[cfg(windows)]
#[test]
fn late_read_does_not_revert_newer_framing_tracking_or_position() {
    let mut app = Open360::new(true);
    app.refresh_after_preview();
    let job = app.take_readback().unwrap();
    let mut stale = ControlRead {
        revisions: app.revisions,
        values: app.v,
        available: app.ok,
        mode: app.mode,
        framing: app.framing,
        tracking: Some(app.tracking),
        timed_out: false,
    };
    stale.values[0] = 3600;
    stale.values[9] += 1;
    app.set_framing(2);
    assert!(app.change_tracking(crate::camera::tracking::Change::Speed(2)));
    app.sync_position();
    app.cam = Some(crate::camera::Camera::recording_with_pending_mic());
    let expected = app.v;
    app.verify(job, stale);
    assert_eq!(app.framing, Some(2));
    assert_eq!(app.tracking.speed, Some(2));
    assert_eq!(app.v[0], expected[0]);
    assert_eq!(app.v[9], expected[9] + 1);
}
