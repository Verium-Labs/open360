use crate::{Open360, Ui, camera::LIMITS};
use nsh_core::element::set_timeout;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Stick {
    held: Option<Instant>,
    dragging: bool,
    offset: (f32, f32),
}

pub fn sector(x: f32, y: f32) -> Option<usize> {
    let r = x.hypot(y);
    if r > 64. {
        None
    } else if r <= 22. {
        Some(4)
    } else if x.abs() > y.abs() {
        Some(if x > 0. { 0 } else { 2 })
    } else {
        Some(if y > 0. { 1 } else { 3 })
    }
}

impl Stick {
    pub fn stop(&mut self) {
        *self = Self::default();
    }
    pub fn grip(&self) -> (f32, f32) {
        if self.dragging { self.offset } else { (0., 0.) }
    }
    pub fn drag(&mut self, x: f32, y: f32) {
        if self.dragging {
            let scale = 1f32.min(38. / x.hypot(y).max(1.));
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
        for (i, d) in [x, -y].into_iter().enumerate() {
            self.v[i] = (self.v[i] + (d * 300.).round() as i32)
                .clamp(if i == 1 { -252000 } else { LIMITS[i].0 }, LIMITS[i].1);
        }
        if self.v != old {
            self.send();
        }
    }
}

pub fn press(ui: Ui, x: f32, y: f32) {
    let Some(dir) = sector(x - 64., y - 64.) else {
        return;
    };
    ui.update(move |s| {
        s.stick.stop();
        if !s.ok[0] || !s.ok[1] || !s.view {
            return;
        }
        s.sync_position();
        if s.v[1] < -260000 {
            s.status = "Open preview to wake the Link".into();
            return;
        }
        let start = Instant::now();
        s.stick.held = Some(start);
        s.stick.dragging = dir == 4;
        if dir != 4 {
            s.stick.offset = [(24., 0.), (0., 24.), (-24., 0.), (0., -24.)][dir];
            s.nudge();
        }
        repeat(ui, start, if dir == 4 { 85 } else { 320 });
    });
}

// One owner-scoped timeout per tick. A previous hold must never resume on a new press.
fn repeat(ui: Ui, start: Instant, delay: u64) {
    set_timeout(Duration::from_millis(delay), move || {
        ui.update(move |s| {
            if s.stick.held != Some(start) {
                return;
            }
            if !s.view || !s.ok[0] || !s.ok[1] || start.elapsed() >= Duration::from_secs(8) {
                s.stick.stop();
                return;
            }
            s.nudge();
            if s.stick.held == Some(start) {
                repeat(ui, start, 85);
            }
        });
    });
}

#[test]
fn directions() {
    assert_eq!(sector(0., 0.), Some(4));
    assert_eq!(sector(45., 9.), Some(0));
    assert_eq!(sector(14., -41.), Some(3));
    assert_eq!(sector(50., 50.), None)
}
#[test]
fn grip_travel_and_release() {
    let mut stick = Stick {
        dragging: true,
        ..Default::default()
    };
    stick.drag(60., 80.);
    let (x, y) = stick.grip();
    assert!((x.hypot(y) - 38.).abs() < 0.01);
    stick.stop();
    stick.drag(10., 10.);
    assert_eq!(stick.grip(), (0., 0.));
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
    assert_eq!(&s.v[..2], &[7200, 7200]);
    s.v[0] = LIMITS[0].1 - 1;
    s.v[1] = -251999;
    s.stick.offset = (24., 24.);
    s.nudge();
    assert_eq!(&s.v[..2], &[LIMITS[0].1, -252000]);
    assert_eq!(&s.v[2..], &initial[2..]);
}
