use super::*;
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};
#[derive(Default)]
pub struct Stick {
    pub origin: Rc<Cell<Point<Pixels>>>,
    pub hover: Option<usize>,
    pub offset: (f32, f32),
    pub drag: Option<Point<Pixels>>,
    // A directional press moves immediately, then repeats after a short delay.
    held: Option<(Instant, Instant)>,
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
    pub fn hit(&self, p: Point<Pixels>) -> Option<usize> {
        let d = p - self.origin.get();
        sector(f32::from(d.x) - 64., f32::from(d.y) - 64.)
    }
    pub fn stop(&mut self) {
        self.drag = None;
        self.held = None;
        self.offset = (0., 0.);
    }
    pub fn active(&self) -> bool {
        self.held.is_some()
    }
}
impl Open360 {
    pub fn press_pad(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(dir) = self.stick.hit(p) else { return };
        if !self.ok[0] || !self.ok[1] {
            return;
        }
        self.sync_position();
        if self.v[1] < -260000 {
            self.status = "Open preview to wake the Link".into();
            cx.notify();
            return;
        }
        let t = Instant::now();
        if dir == 4 {
            self.stick.drag = Some(p);
            self.stick.held = Some((t, t))
        } else {
            self.stick.offset = [(24., 0.), (0., 24.), (-24., 0.), (0., -24.)][dir];
            self.stick.held = Some((t, t + Duration::from_millis(320)));
            self.nudge(cx)
        }
        cx.notify()
    }
    pub fn move_pad(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) && self.stick.active() {
            self.stick.stop();
            cx.notify()
        }
        if let Some(from) = self.stick.drag {
            let d = e.position - from;
            let (x, y) = (f32::from(d.x), f32::from(d.y));
            let r = x.hypot(y);
            let scale = 1f32.min(38. / r.max(1.));
            self.stick.offset = (x * scale, y * scale);
            cx.notify();
        }
        let next = if self.view {
            self.stick.hit(e.position)
        } else {
            None
        };
        if self.stick.hover != next {
            self.stick.hover = next;
            cx.notify()
        }
    }
    fn nudge(&mut self, cx: &mut Context<Self>) {
        let (x, y) = self.stick.offset;
        if x.hypot(y) < 4. {
            return;
        }
        let old = self.v;
        for (i, d) in [x, -y].into_iter().enumerate() {
            self.v[i] = (self.v[i] + (d * 300.).round() as i32)
                .clamp(if i == 1 { -252000 } else { LIMITS[i].0 }, LIMITS[i].1);
        }
        if self.v == old {
            return;
        }
        self.send(cx);
    }
    pub fn tick_pad(&mut self, w: &Window, cx: &mut Context<Self>) {
        if let Some((start, next)) = self.stick.held {
            let now = Instant::now();
            if !self.view
                || !w.is_window_active()
                || now.duration_since(start) > Duration::from_secs(8)
            {
                self.stick.stop();
                return;
            }
            if now >= next {
                self.stick.held = Some((start, now + Duration::from_millis(85)));
                self.nudge(cx)
            }
            w.request_animation_frame();
        }
    }
}
#[::core::prelude::v1::test]
fn directions() {
    assert_eq!(sector(0., 0.), Some(4));
    assert_eq!(sector(45., 9.), Some(0));
    assert_eq!(sector(14., -41.), Some(3));
    assert_eq!(sector(50., 50.), None)
}
