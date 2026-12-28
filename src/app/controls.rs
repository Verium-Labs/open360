use super::Open360;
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
        self.drag = None;
    }

    pub(crate) fn begin_drag(&mut self, index: usize) {
        self.drag = Some(index);
    }

    pub(crate) fn dragging(&self, index: usize) -> bool {
        self.drag == Some(index)
    }

    pub(crate) fn finish_drag(&mut self, i: usize, value: i32) {
        if self.drag != Some(i) {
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
        if !self.ok[i] {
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
    pub(crate) fn zoom(&mut self, delta: i32) {
        if self.ok[2] {
            self.sync_position();
            let zoom = (self.v[2] + delta).clamp(LIMITS[2].0, LIMITS[2].1);
            if zoom != self.v[2] {
                self.v[2] = zoom;
                self.send();
            }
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
