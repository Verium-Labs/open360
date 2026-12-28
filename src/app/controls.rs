use super::Open360;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Drag {
    Image(usize),
    Tracking,
}

pub(super) struct ZoomHold {
    start: Instant,
    last: Instant,
    rate: f32,
    remainder: f32,
}

impl ZoomHold {
    fn step(&mut self, now: Instant) -> i32 {
        let elapsed = now.duration_since(self.last).as_secs_f32().min(0.1);
        self.last = now;
        self.remainder += self.rate * elapsed;
        let steps = self.remainder.round();
        self.remainder -= steps;
        steps as i32
    }
}

use crate::settings::{COUNT, DEFAULT, LIMITS, active};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Panel {
    Framing,
    Image,
}

impl Open360 {
    pub(crate) fn panel(&self) -> Option<Panel> {
        self.panel
    }

    pub(crate) fn toggle_panel(&mut self, panel: Panel) {
        self.stop_input();
        self.panel = (self.panel != Some(panel)).then_some(panel);
    }

    pub(crate) fn stop_input(&mut self) {
        self.stick.stop();
        self.end_zoom();
        self.drag = None;
    }

    pub(crate) fn adjusting(&self) -> bool {
        self.drag.is_some() || self.zooming()
    }

    pub(crate) fn begin_tracking_drag(&mut self) {
        self.drag = Some(Drag::Tracking);
    }

    pub(crate) fn tracking_drag(&self) -> bool {
        self.drag == Some(Drag::Tracking)
    }

    pub(crate) fn finish_tracking_drag(&mut self, value: i16) {
        if self.tracking_drag() {
            self.drag = None;
            self.change_tracking(super::Change::Horizontal(value));
        }
    }

    pub(crate) fn begin_drag(&mut self, index: usize) {
        self.drag = Some(Drag::Image(index));
    }

    pub(crate) fn dragging(&self, index: usize) -> bool {
        self.drag == Some(Drag::Image(index))
    }

    pub(crate) fn finish_drag(&mut self, i: usize, value: i32) {
        if !self.dragging(i) {
            return;
        }
        self.drag = None;
        if self.ok[i] && active(i, &self.v) {
            self.v[i] = value.clamp(LIMITS[i].0, LIMITS[i].1);
            self.send();
        }
    }

    pub(crate) fn step_exposure(&mut self, delta: i32) {
        let (min, max) = LIMITS[6];
        if self.ok[6] && self.drag.is_none() && (min..=max).contains(&(self.v[6] + delta)) {
            self.v[6] += delta;
            self.send();
        }
    }

    pub(crate) fn toggle_setting(&mut self, i: usize) {
        let (lo, hi) = LIMITS[i];
        if !self.available(i) {
            return;
        }
        self.v[i] = if i == 14 {
            (self.v[i] + 1) % 4
        } else if self.v[i] == hi {
            lo
        } else {
            hi
        };
        self.send();
    }
    pub(crate) fn reset_controls(&mut self, panel: Panel) {
        if panel == Panel::Image && self.tracking_pending {
            self.status = "Some controls unavailable".into();
            return;
        }
        self.stop_input();
        let indices = match panel {
            Panel::Framing => 0..3,
            Panel::Image => 3..COUNT,
        };
        for i in indices {
            if self.ok[i] {
                self.v[i] = DEFAULT[i];
            }
        }
        self.send();
    }
    pub(crate) fn begin_zoom(&mut self) -> Option<Instant> {
        if !self.ok[2] {
            return None;
        }
        // Pick up external changes, but continue a recently requested zoom
        // until the camera has had time to confirm it.
        if self.pending_zoom.is_none() {
            self.sync_position();
        }
        let start = Instant::now();
        self.zoom_hold = Some(ZoomHold {
            start,
            last: start,
            rate: 0.,
            remainder: 0.,
        });
        Some(start)
    }

    pub(crate) fn zooming(&self) -> bool {
        self.zoom_hold.is_some()
    }

    pub(crate) fn end_zoom(&mut self) {
        self.zoom_hold = None;
    }

    pub(crate) fn steer_zoom(&mut self, dy: f32) -> f32 {
        let Some(hold) = &mut self.zoom_hold else {
            return 0.;
        };
        let offset = (dy / 28.).clamp(-1., 1.);
        // Base speed is 120 hundredths per second at full travel.
        let rate = -offset.signum()
            * ((offset.abs() - 0.1).max(0.) / 0.9).powf(1.4)
            * 120.
            * super::DRAG_SENSITIVITY;
        if rate * hold.rate <= 0. {
            hold.remainder = 0.;
            hold.last = Instant::now();
        }
        hold.rate = rate;
        offset
    }

    pub(crate) fn repeat_zoom(&mut self, start: Instant) -> bool {
        self.tick_zoom(start, Instant::now())
    }

    fn tick_zoom(&mut self, start: Instant, now: Instant) -> bool {
        let Some(hold) = &mut self.zoom_hold else {
            return false;
        };
        if hold.start != start {
            return false;
        }
        if !self.ok[2] || now.duration_since(start) >= Duration::from_secs(8) {
            self.end_zoom();
            return false;
        }
        let delta = hold.step(now);
        if delta != 0 {
            self.apply_zoom(delta);
        }
        self.zooming()
    }

    pub(crate) fn zoom(&mut self, delta: i32) {
        if self.ok[2] {
            self.sync_position();
            self.apply_zoom(delta);
        }
    }

    fn apply_zoom(&mut self, delta: i32) {
        let zoom = (self.v[2] + delta).clamp(LIMITS[2].0, LIMITS[2].1);
        if zoom != self.v[2] {
            self.v[2] = zoom;
            self.send();
        }
    }
}

#[test]
fn switching_panels_cancels_stale_slider_commits() {
    let mut app = Open360::new(true);
    app.toggle_panel(Panel::Image);
    app.begin_drag(9);
    app.toggle_panel(Panel::Framing);
    app.finish_drag(9, 80);
    assert_eq!(app.values()[9], DEFAULT[9]);
    app.toggle_panel(Panel::Framing);
    assert!(app.panel().is_none());
}

#[test]
fn hundredth_steps_survive_zoom_and_slider_commits() {
    let mut app = Open360::new(true);
    app.zoom(1);
    assert_eq!(app.values()[2], 101);
    app.begin_drag(6);
    app.finish_drag(6, -1);
    assert_eq!(app.values()[6], -1);
    app.zoom(-1);
    assert_eq!(app.values()[2], 100);
}

#[test]
fn exposure_buttons_respect_drag_and_limits() {
    let mut s = Open360::new(true);
    s.step_exposure(-1);
    assert_eq!(s.v[6], -1);
    s.begin_drag(6);
    s.step_exposure(1);
    assert_eq!(s.v[6], -1);
    s.finish_drag(6, LIMITS[6].1);
    s.step_exposure(1);
    assert_eq!(s.v[6], LIMITS[6].1);
    s.step_exposure(-1);
    assert_eq!(s.v[6], LIMITS[6].1 - 1);
}

#[test]
fn consecutive_zoom_drags_continue_from_the_last_release() {
    let mut app = Open360::new(true);
    app.zoom(55);
    for level in [155, 156, 157] {
        let start = app.begin_zoom().unwrap();
        assert_eq!(app.values()[2], level);
        app.steer_zoom(-10.);
        let hold = app.zoom_hold.as_ref().unwrap();
        let tick = hold.last + Duration::from_secs_f32(1. / hold.rate);
        assert!(app.tick_zoom(start, tick));
        app.end_zoom();
        assert_eq!(app.values()[2], level + 1);
    }
}

#[test]
fn gentle_rocker_drag_moves_one_hundredth_in_either_direction() {
    let mut app = Open360::new(true);
    for (dy, expected) in [(-10., 101), (10., 100)] {
        let start = app.begin_zoom().unwrap();
        app.steer_zoom(dy);
        let hold = app.zoom_hold.as_ref().unwrap();
        let tick = hold.last + Duration::from_secs_f32(1. / hold.rate.abs());
        assert!(app.tick_zoom(start, tick));
        app.end_zoom();
        assert_eq!(app.values()[2], expected);
    }
}

#[test]
fn rocker_speed_direction_limits_and_cancellation() {
    let mut app = Open360::new(true);
    let start = app.begin_zoom().unwrap();
    app.steer_zoom(2.);
    assert_eq!(app.zoom_hold.as_ref().unwrap().rate, 0.);
    app.steer_zoom(-14.);
    assert!((0.0..60.0).contains(&app.zoom_hold.as_ref().unwrap().rate));
    assert_eq!(app.steer_zoom(-90.), -1.);
    let tick = app.zoom_hold.as_ref().unwrap().last + Duration::from_millis(85);
    assert!(app.tick_zoom(start, tick));
    app.end_zoom();
    assert!(!app.repeat_zoom(start));
    let step = (120. * super::DRAG_SENSITIVITY * 0.085).round() as i32;
    assert_eq!(app.v[2], 100 + step);
    let next = app.begin_zoom().unwrap();
    assert!(!app.repeat_zoom(start));
    app.steer_zoom(28.);
    let tick = app.zoom_hold.as_ref().unwrap().last + Duration::from_millis(85);
    assert!(app.tick_zoom(next, tick));
    assert_eq!(app.v[2], 100);
    app.apply_zoom(-50);
    assert_eq!(app.v[2], 100);
    app.apply_zoom(500);
    assert_eq!(app.v[2], 400);
    app.stop_input();
    assert!(!app.repeat_zoom(next));
}

#[test]
fn rocker_reverses_and_stops_on_timeout_or_disconnect() {
    let mut app = Open360::new(true);
    app.zoom(100);
    let start = app.begin_zoom().unwrap();
    let step = (120. * super::DRAG_SENSITIVITY * 0.085).round() as i32;
    for (dy, expected) in [(-28., 200 + step), (28., 200), (0., 200)] {
        app.steer_zoom(dy);
        let tick = app.zoom_hold.as_ref().unwrap().last + Duration::from_millis(85);
        assert!(app.tick_zoom(start, tick));
        assert_eq!(app.v[2], expected);
    }
    app.steer_zoom(-28.);
    assert!(!app.tick_zoom(start, start + Duration::from_secs(8)));
    assert!(!app.zooming());
    let start = app.begin_zoom().unwrap();
    app.steer_zoom(-28.);
    app.ok[2] = false;
    assert!(!app.repeat_zoom(start));
    assert!(app.begin_zoom().is_none());
    assert_eq!(app.v[2], 200);
}

#[test]
fn shared_feature_write_blocks_hdr_and_partial_presets() {
    let mut app = Open360::new(true);
    app.tracking_pending = true;
    app.v[9] += 1;
    let before = app.v;
    assert!(!app.available(crate::settings::HDR));
    app.toggle_setting(crate::settings::HDR);
    app.reset_controls(Panel::Image);
    app.recall(1);
    assert_eq!(app.v, before);
    app.tracking_pending = false;
    assert!(app.available(crate::settings::HDR));
    app.toggle_setting(crate::settings::HDR);
    assert_ne!(app.v, before);
}
