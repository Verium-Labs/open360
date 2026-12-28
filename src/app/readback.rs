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

pub(super) struct PendingZoom {
    target: i32,
    retries: u8,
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
        // Unrelated writes supersede the scheduled job, not its zoom target.
        if self.ok[2] && self.v[2] != self.base[2] {
            self.pending_zoom = Some(PendingZoom {
                target: self.v[2],
                retries: 2,
            });
        }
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
        if self.generation != job.generation {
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
        if self.generation != job.generation {
            return;
        }
        // A previous write can finish settling during the next drag. Retry
        // after release unless a newer write supersedes this generation.
        if self.zooming() || self.drag.is_some() {
            self.pending = Some(job);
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
            available: mut ok,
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
                if self.pending_zoom.is_some() {
                    self.pending = Some(job);
                    return;
                }
                actual[..3].copy_from_slice(&self.v[..3]);
                ok[..3].copy_from_slice(&self.ok[..3]);
            }
            if self.revisions.tracking == revisions.tracking
                && let Some(tracking) = tracking
            {
                self.tracking = tracking;
            }
        }
        if !self.accept_readback(job, actual, ok) {
            return;
        }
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

    fn accept_readback(&mut self, job: Readback, actual: Values, ok: Availability) -> bool {
        let mut mismatch = job
            .write
            .as_ref()
            .and_then(|write| write.mismatch(&actual, &ok));
        if let Some(zoom) = &mut self.pending_zoom {
            if !ok[2] || actual[2] != zoom.target {
                // A preview refresh is not a write verification. Leave the
                // retry budget to the latest write's scheduled checks.
                if job.write.is_none() {
                    return false;
                }
                if zoom.retries > 0 {
                    zoom.retries -= 1;
                    self.pending = Some(job);
                    return false;
                }
                mismatch = Some(2);
            }
            // Other Windows readers may still be returning older positions
            // from this same generation (e.g. a parallel preview refresh).
            #[cfg(windows)]
            {
                self.revisions.position += 1;
            }
            self.pending_zoom = None;
        }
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
        true
    }
}
#[cfg(target_os = "macos")]
#[test]
fn zoom_drag_defers_verification_and_discards_superseded_reads() {
    let mut app = Open360::new(true);
    app.zoom(55);
    app.verify_write();
    let job = app.take_readback().unwrap();
    app.begin_zoom().unwrap();
    app.verify(job);
    let retry = app.take_readback().unwrap();
    assert_eq!(retry.write.as_ref().unwrap().target[2], 155);
    app.verify_write();
    let newer = app.take_readback().unwrap();
    app.verify(retry);
    assert!(app.take_readback().is_none());
    app.end_zoom();
    app.verify(newer);
    assert!(app.take_readback().is_none());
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

#[test]
fn stale_zoom_is_ignored_between_drags_until_confirmed() {
    let mut app = Open360::new(true);
    let mut camera = app.v;
    let ok = app.ok;
    app.v[2] = 155;
    app.verify_write();
    app.base = app.v;
    let job = app.take_readback().unwrap();
    assert!(!app.accept_readback(job, camera, app.ok));
    camera[0] = 3600;
    app.merge_position(&camera, &ok);
    app.begin_zoom().unwrap();
    assert_eq!(app.v[0], 3600);
    assert_eq!((app.v[2], app.base[2]), (155, 155));
    app.end_zoom();
    let retry = app.take_readback().unwrap();
    camera[2] = 155;
    assert!(app.accept_readback(retry, camera, app.ok));
    assert!(app.pending_zoom.is_none());
    camera[2] = 200;
    app.merge_position(&camera, &ok);
    app.zoom(1);
    assert_eq!(app.v[2], 201);
}

#[test]
fn failed_zoom_retries_are_bounded_even_after_an_unrelated_write() {
    let mut app = Open360::new(true);
    let camera = app.v;
    app.v[2] = 155;
    app.verify_write();
    app.base = app.v;
    app.v[0] += 1;
    app.verify_write();
    for accepted in [false, false, true] {
        let job = app.take_readback().unwrap();
        assert_eq!(app.accept_readback(job, camera, app.ok), accepted);
    }
    assert!(app.pending_zoom.is_none() && app.take_readback().is_none());
    assert_eq!((app.v[2], app.base[2]), (100, 100));
    assert!(app.status.contains("Zoom"));
}

#[cfg(windows)]
#[test]
fn older_preview_read_cannot_undo_confirmed_zoom() {
    let mut app = Open360::new(true);
    app.cam = Some(crate::camera::Camera::recording_with_pending_mic());
    app.v[2] = 155;
    app.verify_write();
    app.base = app.v;
    let write = app.take_readback().unwrap();
    app.refresh_after_preview();
    let preview = app.take_readback().unwrap();
    let result = || ControlRead {
        revisions: app.revisions,
        values: app.v,
        available: app.ok,
        mode: app.mode,
        framing: app.framing,
        tracking: None,
        timed_out: false,
    };
    let mut stale = result();
    stale.values[2] = 100;
    stale.available[2] = false;
    let confirmed = result();
    app.verify(write, confirmed);
    app.verify(preview, stale);
    assert_eq!((app.v[2], app.base[2]), (155, 155));
    assert!(app.ok[2]);
}
