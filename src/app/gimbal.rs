use super::{Open360, Panel};
use crate::settings::LIMITS;
use std::time::{Duration, Instant};
#[derive(Default)]
pub struct Stick {
    held: Option<Instant>,
    direction: Option<usize>,
    offset: (f32, f32),
}

impl Stick {
    const MAX_DRAG: f32 = 38.;

    pub fn stop(&mut self) {
        *self = Self::default();
    }
    pub fn dragging(&self) -> bool {
        self.direction == Some(4)
    }
    pub fn deflection(&self) -> (f32, f32) {
        if self.dragging() {
            (
                self.offset.0 / Self::MAX_DRAG,
                self.offset.1 / Self::MAX_DRAG,
            )
        } else {
            (0., 0.)
        }
    }
    pub fn held_arrow(&self) -> Option<usize> {
        self.direction.filter(|&dir| dir < 4)
    }
    pub fn drag(&mut self, x: f32, y: f32) {
        if self.dragging() {
            let scale = 1f32.min(Self::MAX_DRAG / x.hypot(y).max(1.));
            self.offset = (x * scale, y * scale);
        }
    }
}

impl Open360 {
    fn nudge(&mut self) {
        let (x, y) = self.stick.offset;
        if x.hypot(y) < 4. {
            return;
        }
        let old = self.v;
        let min_tilt = if self.live_overhead() {
            LIMITS[1].0
        } else {
            -252000
        };
        let gain = if self.stick.dragging() {
            super::DRAG_SENSITIVITY
        } else {
            1.
        };
        // Keep the stick in screen coordinates and map pan to the camera here.
        let pan = if self.mirrored() { x } else { -x };
        for (i, d) in [pan, -y].into_iter().enumerate() {
            self.v[i] = (self.v[i] + (d * 150. * gain).round() as i32)
                .clamp(if i == 1 { min_tilt } else { LIMITS[i].0 }, LIMITS[i].1);
        }
        if self.v != old {
            self.send();
        }
    }

    pub(crate) fn begin_hold(&mut self, dir: usize) -> Option<Instant> {
        self.stick.stop();
        if !self.ok[0] || !self.ok[1] || self.panel != Some(Panel::Framing) {
            return None;
        }
        self.sync_position();
        if crate::settings::parked(&self.v, self.live_overhead()) {
            self.status = "Open preview to wake the Link".into();
            return None;
        }
        let start = Instant::now();
        self.stick.held = Some(start);
        self.stick.direction = Some(dir);
        if dir != 4 {
            self.stick.offset = [(24., 0.), (0., 24.), (-24., 0.), (0., -24.)][dir];
            self.nudge();
        }

        Some(start)
    }
    pub(crate) fn continue_hold(&mut self, start: Instant) -> bool {
        if self.stick.held != Some(start) {
            return false;
        }
        if self.panel != Some(Panel::Framing)
            || crate::settings::parked(&self.v, self.live_overhead())
            || !self.ok[0]
            || !self.ok[1]
            || start.elapsed() >= Duration::from_secs(8)
        {
            self.stick.stop();
            return false;
        }
        self.nudge();

        self.stick.held == Some(start)
    }
}
#[test]
fn grip_travel_and_release() {
    let mut stick = Stick {
        direction: Some(4),
        ..Default::default()
    };
    stick.drag(-19., 0.);
    assert_eq!(stick.deflection(), (-0.5, 0.));
    stick.drag(60., 80.);
    let (x, y) = stick.deflection();
    assert!((x.hypot(y) - 1.).abs() < 0.01);
    assert!((stick.offset.0.hypot(stick.offset.1) - 38.).abs() < 0.01);
    stick.stop();
    stick.drag(10., 10.);
    assert_eq!(stick.deflection(), (0., 0.));
}

#[test]
fn nudges_respect_dead_zone_and_keep_tilt_above_park() {
    let mut s = Open360::new(true);
    let initial = s.v;
    s.stick.offset = (2., 2.);
    s.nudge();
    assert_eq!(s.v, initial);
    s.stick.offset = (24., -24.);
    s.nudge();
    assert_eq!(&s.v[..2], &[-3600, 3600]);
    s.v[0] = LIMITS[0].1 - 1;
    s.v[1] = -251999;
    s.stick.offset = (-24., 24.);
    s.nudge();
    assert_eq!(&s.v[..2], &[LIMITS[0].1, -252000]);
    assert_eq!(&s.v[2..], &initial[2..]);
}

#[test]
fn arrow_feedback_only_during_button_hold() {
    let mut s = Open360::new(true);
    for dir in 0..4 {
        s.begin_hold(dir).unwrap();
        assert_eq!(s.stick.held_arrow(), Some(dir));
        assert_eq!(s.stick.deflection(), (0., 0.));
        s.stick.stop();
        assert_eq!(s.stick.held_arrow(), None);
    }
    s.begin_hold(4).unwrap();
    s.stick.drag(12., 0.);
    assert_eq!(s.stick.held_arrow(), None);
}

#[test]
fn overhead_pan_preserves_tilt_and_stops_when_preview_closes() {
    let mut s = Open360::new(true);
    s.v[1] = -315720;
    s.preview = super::Preview::Live(None);
    assert!(s.begin_hold(0).is_none());
    s.mode = Some(crate::camera::Mode::Overhead);
    let hold = s.begin_hold(0).unwrap();
    assert_eq!(&s.v[..2], &[-3600, -315720]);
    s.preview = super::Preview::Closed;
    assert!(!s.continue_hold(hold));
    assert!(s.begin_hold(0).is_none());
}

#[test]
fn pan_follows_mirror_setting_for_both_arrows() {
    let mut s = Open360::new(true);
    for (mirrored, right) in [(false, -3600), (true, 3600)] {
        assert_eq!(s.mirrored(), mirrored);
        s.begin_hold(0).unwrap();
        assert_eq!(s.v[0], right);
        s.begin_hold(2).unwrap();
        assert_eq!(s.v[0], 0);
        s.stick.stop();
        s.flip();
    }
}

#[test]
fn drag_gain_leaves_arrow_steps_unchanged() {
    let mut s = Open360::new(true);
    s.begin_hold(0).unwrap();
    assert_eq!(s.v[0], -3600);
    s.begin_hold(4).unwrap();
    s.stick.drag(24., -24.);
    s.nudge();
    let step = (3600. * super::DRAG_SENSITIVITY).round() as i32;
    assert_eq!(&s.v[..2], &[-3600 - step, step]);
    s.stick.stop();
    s.flip();
    s.begin_hold(4).unwrap();
    s.stick.drag(24., -24.);
    s.nudge();
    assert_eq!(&s.v[..2], &[-3600, 2 * step]);
}
