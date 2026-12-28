use super::Ui;
use nsh_core::element::set_timeout;
use std::time::{Duration, Instant};

pub fn sector(x: f32, y: f32) -> Option<usize> {
    let r = x.hypot(y);
    if r > 64. {
        None
    } else if r < 34. {
        Some(4)
    } else if x.abs() > y.abs() {
        Some(if x > 0. { 0 } else { 2 })
    } else {
        Some(if y > 0. { 1 } else { 3 })
    }
}

pub fn press(ui: Ui, x: f32, y: f32) {
    let Some(dir) = sector(x - 64., y - 64.) else {
        return;
    };
    if let Some(start) = ui.update(|s| s.begin_hold(dir)) {
        repeat(ui, start, if dir == 4 { 85 } else { 320 });
    }
}

// One owner-scoped timeout per tick. A previous hold must never resume on a new press.
fn repeat(ui: Ui, start: Instant, delay: u64) {
    set_timeout(Duration::from_millis(delay), move || {
        if ui.update(|s| s.continue_hold(start)) {
            repeat(ui, start, 85);
        }
    });
}

#[test]
fn directions() {
    assert_eq!(sector(0., 0.), Some(4));
    assert_eq!(sector(29., 0.), Some(4));
    assert_eq!(sector(34., 0.), Some(0));
    assert_eq!(sector(45., 9.), Some(0));
    assert_eq!(sector(14., -41.), Some(3));
    assert_eq!(sector(50., 50.), None)
}
