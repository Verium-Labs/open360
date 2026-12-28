use super::{Open360, Preview};
use crate::camera::{
    Camera,
    tracking::{Change, Feature, Tracking},
};
use crate::settings::{Availability, COUNT, NAMES, Values, active};
use std::time::Duration;

#[derive(Default, Clone, Copy)]
pub(super) struct Revisions {
    pub(super) modes: u64,
    pub(super) tracking: u64,
    pub(super) position: u64,
}

pub(crate) struct ControlReader {
    #[cfg(windows)]
    camera: Camera,
    #[cfg(target_os = "macos")]
    port: u32,
    revisions: Revisions,
    request: Request,
    recovery: bool,
}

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Request {
    Delayed,
    Refresh,
    Features,
    Change(Change),
}

pub(crate) enum Response {
    Disconnected,
    Controls(ControlRead),
    Features(Tracking, bool),
}

pub(crate) struct Readback {
    request: Request,
    device: u32,
    recovery: bool,
    generation: u64,
    write: Option<Write>,
}

#[derive(Default)]
pub(crate) struct ReadbackQueue {
    running: bool,
    queue: std::collections::VecDeque<Readback>,
}

impl ReadbackQueue {
    pub(crate) fn push(&mut self, job: Readback) {
        self.queue.retain(|older| !job.supersedes(older));
        self.queue.push_back(job);
    }

    pub(crate) fn start(&mut self, app: &Open360) -> bool {
        if self.running || self.queue.is_empty() || app.adjusting() {
            return false;
        }
        self.running = true;
        true
    }

    pub(crate) fn next_job(&mut self, app: &Open360) -> Option<Readback> {
        // Check at dispatch too: the previous worker may have finished
        // after a drag began. Keep queued work asleep until release.
        if app.adjusting() || self.queue.is_empty() {
            self.running = false;
            return None;
        }
        self.queue.pop_front()
    }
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

impl ControlReader {
    pub(crate) fn run(self) -> Option<Response> {
        // Keep the native preview on its owning thread. The macOS USB handle
        // is opened and released entirely inside this blocking task.
        #[cfg(target_os = "macos")]
        let Some(camera) = Camera::open_device(self.port) else {
            return (!Camera::devices().contains(&self.port)).then_some(Response::Disconnected);
        };
        #[cfg(target_os = "macos")]
        let reader = &camera;
        #[cfg(windows)]
        let reader = &self.camera;
        if matches!(self.request, Request::Features | Request::Change(_)) {
            let mut state = Tracking::default();
            let ok = match self.request {
                Request::Change(change) => state.apply(Some(reader), change),
                _ => state.refresh_features(reader),
            };
            return Some(Response::Features(state, ok));
        }
        let (values, available) = reader.read();
        if !available.iter().any(|&ok| ok) && !Camera::devices().contains(&reader.id) {
            return Some(Response::Disconnected);
        }
        Some(Response::Controls(ControlRead {
            revisions: self.revisions,
            values,
            available,
            mode: reader.mode(),
            framing: reader.framing(),
            tracking: (self.recovery || self.request == Request::Refresh)
                .then(|| Tracking::read(reader)),
            #[cfg(windows)]
            timed_out: reader.controls_timed_out(),
            #[cfg(target_os = "macos")]
            timed_out: false,
        }))
    }
}

impl Readback {
    fn supersedes(&self, older: &Self) -> bool {
        self.device == older.device
            && self.generation == older.generation
            && matches!(
                (self.request, older.request),
                (Request::Refresh, Request::Refresh | Request::Features)
                    | (Request::Features | Request::Change(_), Request::Features)
            )
    }

    pub(crate) fn delay(&self) -> Duration {
        if self.request != Request::Delayed && !self.recovery {
            return Duration::ZERO;
        }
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
            request: Request::Delayed,
            device: self.device_id(),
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
            request: Request::Delayed,
            device: self.device_id(),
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
                request: Request::Delayed,
                device: self.device_id(),
                generation: self.generation,
                write: None,
                recovery: true,
            });
        }
    }

    fn request(&mut self, request: Request) {
        if self.demo || self.cam.is_none() {
            return;
        }
        self.pending = Some(Readback {
            request,
            device: self.device_id(),
            generation: self.generation,
            write: None,
            recovery: false,
        });
    }

    pub(crate) fn request_refresh(&mut self) {
        self.request(Request::Refresh);
    }
    pub(crate) fn request_features(&mut self) {
        self.request(Request::Features);
    }
    pub(super) fn request_change(&mut self, change: Change) {
        self.request(Request::Change(change));
    }

    pub(crate) fn reader(&self, job: &Readback) -> Option<ControlReader> {
        if self.device_id() != job.device
            || (self.generation != job.generation
                && matches!(job.request, Request::Delayed | Request::Refresh))
        {
            return None;
        }
        // Snapshot at dispatch, after the firmware settling delay. Independent
        // settings can change while the camera worker is still reading registers.
        Some(ControlReader {
            #[cfg(windows)]
            camera: self.cam.as_ref()?.reader(),
            #[cfg(target_os = "macos")]
            port: self.cam.as_ref()?.id,
            revisions: self.revisions,
            request: job.request,
            recovery: job.recovery,
        })
    }
    pub(crate) fn discard(&mut self, job: &Readback) {
        if matches!(job.request, Request::Change(_)) {
            self.tracking_pending = false;
        }
    }

    pub(crate) fn complete(&mut self, job: Readback, result: Option<Response>) {
        self.discard(&job);
        let change = matches!(job.request, Request::Change(_));
        if self.device_id() != job.device || self.cam.is_none() {
            return;
        }
        let ok = match result {
            Some(Response::Disconnected) => {
                // Leave teardown of an active stream to its preview/recording path.
                if self.preview == Preview::Closed && self.generation == job.generation {
                    self.cam = None;
                    self.initialize_controls();
                }
                return;
            }
            Some(Response::Controls(result)) => {
                self.verify(job, result);
                return;
            }
            Some(Response::Features(update, ok)) => {
                self.tracking.merge(update);
                ok
            }
            None => false,
        };
        let flip = matches!(
            job.request,
            Request::Change(Change::Enable(Feature::Mirror, _))
        );
        if change && !flip {
            self.tracking_failed = !ok;
            return;
        }
        if !ok {
            self.status = if flip {
                crate::i18n::message(
                    "%{value} wasn’t applied. Check the preview and retry.",
                    crate::i18n::tr("Horizontal Flip"),
                )
            } else {
                "Some controls unavailable".into()
            };
        }
    }

    fn verify(&mut self, job: Readback, result: ControlRead) {
        if self.generation != job.generation {
            return;
        }
        // A drag can start after dispatch. Discard the sample and queue
        // a fresh one for release, subject to the usual generation check.
        if self.adjusting() {
            self.pending = Some(job);
            return;
        }
        let Some(c) = &self.cam else { return };
        if let Preview::Live(size) = &mut self.preview {
            *size = c.preview_size();
        }
        let ControlRead {
            revisions,
            values: mut actual,
            available: mut ok,
            mode,
            framing,
            tracking,
            timed_out,
        } = result;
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
                if job.request != Request::Delayed {
                    return;
                }
                self.pending = Some(job);
                return;
            }
            actual[..3].copy_from_slice(&self.v[..3]);
            ok[..3].copy_from_slice(&self.ok[..3]);
        }
        if self.revisions.tracking == revisions.tracking
            && let Some(tracking) = tracking
        {
            self.tracking.merge(tracking);
        }
        if job.request == Request::Refresh && !ok.iter().any(|&v| v) {
            self.status = "Some controls unavailable".into();
            return;
        }
        if !self.accept_readback(job, actual, ok) {
            return;
        }
        if self.switching.is_none() && self.revisions.modes == revisions.modes {
            self.mode = mode;
            self.framing = framing;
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
            // Invalidate position snapshots taken before this confirmation.
            self.revisions.position += 1;
            self.pending_zoom = None;
        }
        if let Some(i) = mismatch {
            self.status = crate::i18n::message(
                "%{value} wasn’t applied. Check the preview and retry.",
                crate::i18n::tr(NAMES[i]),
            );
            self.selected = None;
        }
        // Never substitute cached values before checking the actual device
        // response. A failed zoom read must not confirm an outstanding write.
        for i in 0..COUNT {
            if ok[i] {
                self.v[i] = actual[i];
                self.base[i] = actual[i];
                self.ok[i] = true;
            }
        }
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
    let result = || ControlRead {
        revisions: Default::default(),
        values: crate::settings::DEFAULT,
        available: [true; COUNT],
        mode: None,
        framing: None,
        tracking: None,
        timed_out: false,
    };
    app.verify(job, result());
    let retry = app.take_readback().unwrap();
    assert_eq!(retry.write.as_ref().unwrap().target[2], 155);
    app.verify_write();
    let newer = app.take_readback().unwrap();
    app.verify(retry, result());
    assert!(app.take_readback().is_none());
    app.end_zoom();
    app.verify(newer, result());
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
    let result = app.reader(&job).unwrap().run();
    app.complete(job, result);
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

#[test]
fn refresh_events_coalesce_without_dropping_writes_or_verification() {
    let job = |request| Readback {
        request,
        device: 42,
        generation: 1,
        recovery: false,
        write: None,
    };
    let refresh = job(Request::Refresh);
    let menu = job(Request::Features);
    let flip = job(Request::Change(Change::Enable(Feature::Mirror, true)));
    assert!(refresh.supersedes(&refresh));
    assert!(refresh.supersedes(&menu));
    assert!(menu.supersedes(&menu));
    assert!(!menu.supersedes(&refresh));
    assert!(!refresh.supersedes(&flip));
    assert!(!refresh.supersedes(&job(Request::Delayed)));
    assert!(refresh.delay().is_zero() && menu.delay().is_zero() && flip.delay().is_zero());
}

#[test]
fn no_usb_requests_in_demo_or_when_disconnected() {
    let mut app = Open360::new(true);
    for demo in [true, false] {
        app.demo = demo;
        app.request_refresh();
        app.request_features();
        app.flip();
        assert!(app.take_readback().is_none());
        assert!(!app.tracking_pending);
    }
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "Reads the connected original Link on a background thread without changing settings"]
fn hardware_background_refresh() {
    let mut app = Open360::new(true);
    app.demo = false;
    app.connect();
    for request in [Request::Refresh, Request::Features] {
        let job = app.take_readback().expect("connected Link");
        assert!(job.request == request);
        let source = app.reader(&job).unwrap();
        let response = std::thread::spawn(move || source.run())
            .join()
            .unwrap()
            .unwrap();
        if request == Request::Features {
            assert!(matches!(response, Response::Features(_, true)));
        }
        app.complete(job, Some(response));
        assert!(app.connected() && app.can_flip());
        assert!(app.take_readback().is_none());
        if request == Request::Refresh {
            app.request_features();
        }
    }
    let cached = app.tracking;
    app.request_features();
    let job = app.take_readback().unwrap();
    app.complete(job, None);
    assert_eq!(app.tracking, cached);
    // Simulate cancellation before dispatch. No camera write is performed.
    app.flip();
    let job = app.take_readback().unwrap();
    assert!(!app.can_flip());
    app.complete(job, None);
    assert!(app.can_flip());
    assert_eq!(app.tracking, cached);
}

#[test]
fn unavailable_zoom_does_not_confirm_a_pending_write_or_clear_cached_values() {
    let mut app = Open360::new(true);
    app.v[2] = 155;
    app.verify_write();
    app.base = app.v;
    let write = app.take_readback().unwrap();
    let mut ok = app.ok;
    ok[2] = false;
    app.refresh_after_preview();
    let refresh = app.take_readback().unwrap();
    assert!(!app.accept_readback(refresh, app.v, ok));
    assert!(app.pending_zoom.is_some());
    assert!(app.accept_readback(write, app.v, app.ok));
    app.refresh_after_preview();
    let refresh = app.take_readback().unwrap();
    let mut actual = app.v;
    actual[2] = 100;
    assert!(app.accept_readback(refresh, actual, ok));
    assert_eq!(app.v[2], 155);
    assert!(app.ok[2]);
}

#[test]
fn queued_verification_waits_for_slider_release_without_retries() {
    let mut app = Open360::new(true);
    let mut queue = ReadbackQueue::default();
    app.verify_write();
    app.begin_drag(9);
    queue.push(app.take_readback().unwrap());
    for _ in 0..10 {
        assert!(!queue.start(&app));
        assert_eq!(queue.queue.len(), 1);
        assert!(app.take_readback().is_none());
    }
    app.finish_drag(9, 60);
    assert!(queue.start(&app));
    assert!(!queue.start(&app));
    assert!(queue.next_job(&app).unwrap().write.is_some());
    assert!(queue.next_job(&app).is_none());
    assert!(!queue.start(&app));
}

#[test]
fn drag_started_during_a_worker_pauses_dispatch_until_cancelled() {
    let mut app = Open360::new(true);
    let mut queue = ReadbackQueue::default();
    app.refresh_after_preview();
    queue.push(app.take_readback().unwrap());
    assert!(queue.start(&app));
    assert!(queue.next_job(&app).is_some());
    app.begin_tracking_drag();
    app.verify_write();
    queue.push(app.take_readback().unwrap());
    assert!(queue.next_job(&app).is_none());
    assert!(!queue.start(&app));
    let before = app.tracking;
    app.stop_input();
    app.finish_tracking_drag(10);
    assert_eq!(app.tracking, before);
    assert!(queue.start(&app));
    assert!(queue.next_job(&app).is_some());
    assert!(queue.next_job(&app).is_none());
}

#[test]
fn zoom_hold_and_tracking_adjustment_resume_on_release() {
    let mut app = Open360::new(true);
    let mut queue = ReadbackQueue::default();
    app.begin_zoom().unwrap();
    app.refresh_after_preview();
    queue.push(app.take_readback().unwrap());
    assert!(!queue.start(&app));
    app.end_zoom();
    assert!(queue.start(&app));
    app.begin_tracking_drag();
    assert!(queue.next_job(&app).is_none());
    assert_eq!(app.tracking.horizontal(), Some(0));
    app.finish_tracking_drag(10);
    assert_eq!(app.tracking.horizontal(), Some(10));
    assert!(queue.start(&app));
    assert!(queue.next_job(&app).is_some());
    assert!(queue.next_job(&app).is_none());
}

#[cfg(windows)]
#[test]
fn confirmed_disconnect_releases_idle_camera_and_keeps_cached_values() {
    let mut app = Open360::new(true);
    app.demo = false;
    let camera = Camera::recording_with_pending_mic();
    camera.stop();
    app.cam = Some(camera);
    let cached = app.v;
    app.request_refresh();
    let job = app.take_readback().unwrap();
    app.complete(job, None);
    assert!(app.connected());
    app.request_refresh();
    let job = app.take_readback().unwrap();
    app.complete(job, Some(Response::Disconnected));
    assert!(!app.connected() && !app.has_camera());
    assert!(!app.can_flip() && !app.available(9));
    assert_eq!(app.v, cached);
}
