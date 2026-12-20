//! Window-independent controller. The UI schedules the requested readbacks.
mod controls;
mod gimbal;
mod modes;
mod preview;
mod readback;
mod scenes;

use crate::camera::tracking::{Change, Tracking};
use crate::{
    camera::Camera,
    presets::{self, Preset},
    settings::{Availability, COUNT, DEFAULT, Values},
};
pub(crate) use controls::Panel;
pub(crate) use preview::Preview;
pub(crate) use readback::Readback;
use scenes::preset_error;

pub(crate) struct Open360 {
    pending: Option<Readback>,
    pub(crate) stick: gimbal::Stick,
    renaming: bool,
    presets_revision: u64,
    cam: Option<Camera>,
    pub(crate) mode: Option<crate::camera::Mode>,
    pub(crate) tracking: Tracking,
    pub(crate) framing: Option<u8>,
    switching: Option<crate::camera::Mode>,
    v: Values,
    base: Values,
    ok: Availability,
    preview: Preview,
    preview_format: (u32, u32),
    mirrored: bool,
    mic_enabled: bool,
    panel: Option<Panel>,
    presets: Vec<Preset>,
    selected: Option<usize>,
    edit: Option<String>,
    remove: bool,
    drag: Option<usize>,
    generation: u64,
    pub(crate) status: String,
    demo: bool,
}
impl Open360 {
    pub(crate) fn demo(&self) -> bool {
        self.demo
    }

    pub(crate) fn values(&self) -> &Values {
        &self.v
    }
    pub(crate) fn available(&self, index: usize) -> bool {
        self.ok[index]
    }
    pub(crate) fn connected(&self) -> bool {
        self.cam.is_some() && self.ok.iter().any(|ok| *ok)
    }
    pub(crate) fn has_camera(&self) -> bool {
        self.cam.is_some()
    }
    pub(crate) fn reconnect(&mut self) {
        if self.connected() {
            self.refresh()
        } else {
            self.connect()
        }
    }

    pub(crate) fn new(demo: bool) -> Self {
        let presets = if demo {
            let mut meeting = DEFAULT;
            meeting[2] = 155;
            Ok(vec![
                Preset::new("Stand", DEFAULT),
                Preset::new("Meeting", meeting),
            ])
        } else {
            presets::load()
        };
        let load_error = presets.as_ref().err().map(preset_error);
        let mut s = Self {
            pending: None,
            stick: Default::default(),
            renaming: false,
            presets_revision: 0,
            cam: None,
            mode: demo.then_some(crate::camera::Mode::Normal),
            tracking: if demo {
                Tracking::demo()
            } else {
                Tracking::default()
            },
            framing: demo.then_some(1),
            switching: None,
            v: DEFAULT,
            base: DEFAULT,
            ok: [demo; COUNT],
            preview: Preview::Closed,
            preview_format: (1080, 30),
            panel: Some(Panel::Framing),
            mirrored: false,
            mic_enabled: false,
            presets: presets.unwrap_or_default(),
            selected: None,
            edit: None,
            remove: false,
            drag: None,
            generation: 0,
            status: "Select Connect to read camera controls".into(),
            demo,
        };

        if demo {
            s.status = "Demo  ·  No camera access".into()
        } else if cfg!(target_os = "macos") {
            s.connect()
        }
        if let Some(message) = load_error {
            s.status = message;
        }
        s
    }
    fn connect(&mut self) {
        if self.demo {
            return;
        }
        self.preview = Preview::Closed;
        self.cam = None;
        self.cam = Camera::open();
        self.refresh()
    }
    pub(crate) fn device_id(&self) -> u32 {
        self.cam.as_ref().map_or(0, |c| c.id)
    }

    /// Keep a working session if a stored slot points to an unplugged Link.
    /// The caller resumes a previously live preview after a successful switch.
    pub(crate) fn select_device(&mut self, id: u32) -> bool {
        if self.demo || self.preview == Preview::Opening || self.switching.is_some() {
            return false;
        }
        if self.recording() {
            self.status = "Stop recording before switching cameras".into();
            return false;
        }
        if id != 0 && id == self.device_id() {
            self.refresh();
            return false;
        }
        let Some(camera) = Camera::open_device(id) else {
            self.status = "Camera unavailable".into();
            return false;
        };
        let resume = self.preview.is_live();
        self.preview = Preview::Closed;
        self.cam = Some(camera);
        self.refresh();
        resume
    }

    pub(crate) fn change_tracking(&mut self, change: Change) -> bool {
        (self.demo || self.cam.is_some()) && self.tracking.apply(self.cam.as_ref(), change)
    }

    fn refresh(&mut self) {
        self.generation += 1;
        self.selected = None;
        self.stop_input();
        self.cancel();
        self.read_modes();
        self.tracking = self.cam.as_ref().map(Tracking::read).unwrap_or_default();
        if let Some(c) = &self.cam {
            (self.v, self.ok) = c.read();
            self.base = self.v;
            self.status = if self.ok.iter().all(|x| *x) {
                "Connected"
            } else {
                "Some controls unavailable"
            }
            .into()
        } else {
            self.ok = [false; COUNT];
            self.status = "Connect your original Insta360 Link".into()
        }
    }
    fn sync_position(&mut self) {
        if let Some(c) = &self.cam {
            let (v, ok) = c.read();
            for i in 0..3 {
                if ok[i] {
                    self.base[i] = v[i];
                    self.v[i] = v[i];
                }
            }
        }
    }
    fn send(&mut self) {
        if self.demo {
            self.base = self.v;
            return;
        }
        let Some(c) = &self.cam else { return };
        match c.apply(self.v, self.base, self.ok) {
            Ok(_) => {
                self.verify_write();
                self.base = self.v;
                self.status = if self.ok.iter().all(|x| *x) {
                    "Connected"
                } else {
                    "Available controls only"
                }
                .into()
            }
            Err(name) => {
                self.refresh();
                self.status = crate::i18n::message(
                    "%{value} failed. Check the camera.",
                    crate::i18n::tr(name),
                )
            }
        }
    }
}
