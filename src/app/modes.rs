use super::{Camera, Open360};
use crate::camera::Mode;

impl Open360 {
    pub(super) fn read_modes(&mut self) {
        #[cfg(windows)]
        {
            self.revisions.modes += 1;
        }
        if !self.demo {
            self.mode = self.cam.as_ref().and_then(Camera::mode);
            self.framing = self.cam.as_ref().and_then(Camera::framing);
        }
    }

    // Return true to schedule a read once the firmware has settled.
    pub(crate) fn toggle_mode(&mut self, mode: Mode) -> bool {
        if self.switching.is_some() {
            return false;
        }
        self.read_modes();
        let Some(current) = self.mode else {
            self.status = "Mode unavailable. Start preview and refresh.".into();
            return false;
        };
        let target = if current == mode { Mode::Normal } else { mode };
        self.stop_input();
        if self.demo {
            self.mode = Some(target);
        } else if self.cam.as_ref().is_some_and(|c| c.set_mode(target)) {
            self.switching = Some(target);
            self.status = "Switching camera mode…".into();
        } else {
            self.status = "Camera rejected the mode change".into();
            return false;
        }
        self.selected = None;
        self.switching.is_some()
    }

    // The Link can still report a transitional mode while the gimbal
    // returns from Overhead. Allow one more read without resending the command.
    pub(crate) fn verify_mode(&mut self, allow_retry: bool) -> bool {
        let Some(target) = self.switching else {
            return false;
        };
        self.read_modes();
        if allow_retry
            && (self.mode.is_none() || (target == Mode::Normal && self.mode != Some(target)))
        {
            return true;
        }
        self.switching = None;
        if self.drag.is_none() {
            self.sync_position();
        }
        if target == Mode::Normal && self.mode == Some(Mode::Tracking) {
            // Tracking can also be activated by gesture. Do not silently cancel it.
            self.status = "Tracking is active. Click AI Tracking to turn it off.".into();
        } else if self.mode != Some(target) {
            self.status = "Mode unconfirmed. Check the stream and refresh.".into();
        } else if self.status == "Switching camera mode…" {
            self.status.clear();
        }
        false
    }

    pub(crate) fn set_framing(&mut self, frame: u8) {
        #[cfg(windows)]
        {
            self.revisions.modes += 1;
        }
        if self.demo {
            self.framing = Some(frame);
            return;
        }
        let Some(c) = &self.cam else { return };
        let sent = c.set_framing(frame);
        self.framing = c.framing();
        self.status = if sent && self.framing == Some(frame) {
            "Framing saved. Requires Smart Composition on the camera."
        } else {
            "Camera did not confirm framing"
        }
        .into();
    }
}

#[test]
fn modes_are_exclusive_and_toggle_off_without_changing_scene_values() {
    let mut app = Open360::new(true);
    let initial = app.v;
    for mode in [
        Mode::Tracking,
        Mode::Whiteboard,
        Mode::DeskView,
        Mode::Overhead,
    ] {
        assert!(!app.toggle_mode(mode));
        assert_eq!(app.mode, Some(mode));
    }
    app.toggle_mode(Mode::Overhead);
    assert_eq!(app.mode, Some(Mode::Normal));
    assert_eq!(app.v, initial);
}

#[test]
fn transitional_mode_gets_one_more_read() {
    let mut app = Open360::new(true);
    app.switching = Some(Mode::Normal);
    app.mode = None;
    assert!(app.verify_mode(true));
    assert_eq!(app.switching, Some(Mode::Normal));
    app.mode = Some(Mode::Normal);
    assert!(!app.verify_mode(false));
    assert!(app.switching.is_none());
}

#[test]
fn returning_to_normal_reports_tracking_without_overriding_it() {
    let mut app = Open360::new(true);
    app.switching = Some(Mode::Normal);
    app.mode = None;
    assert!(app.verify_mode(true));
    app.mode = Some(Mode::Tracking);
    assert!(!app.verify_mode(false));
    assert!(app.switching.is_none());
    assert_eq!(app.mode, Some(Mode::Tracking));
    assert!(app.status.contains("Tracking is active"));
    app.toggle_mode(Mode::Tracking);
    assert_eq!(app.mode, Some(Mode::Normal));
}
