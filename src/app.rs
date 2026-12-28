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
pub(crate) use readback::{Readback, ReadbackQueue};
use scenes::preset_error;

// Shared camera speed for joystick and zoom drags. 1.0 is full speed.
// Button steps and visual travel are independent of this multiplier.
const DRAG_SENSITIVITY: f32 = 0.65;

pub(crate) struct Open360 {
    pending: Option<Readback>,
    pending_zoom: Option<readback::PendingZoom>,
    pub(crate) stick: gimbal::Stick,
    zoom_hold: Option<controls::ZoomHold>,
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
    #[cfg(windows)]
    closing: bool,
    #[cfg(windows)]
    stop_requested: bool,
    #[cfg(windows)]
    retry_device: u32,
    #[cfg(windows)]
    selecting: bool,
    preview: Preview,
    preview_format: (u32, u32),
    #[cfg(target_os = "macos")]
    saving: Option<(std::sync::mpsc::Receiver<bool>, std::time::Instant)>,
    mic_enabled: bool,
    #[cfg(windows)]
    mic_dirty: bool,
    #[cfg(windows)]
    mic_pending: bool,
    panel: Option<Panel>,
    presets: Vec<Preset>,
    selected: Option<usize>,
    edit: Option<String>,
    remove: bool,
    drag: Option<controls::Drag>,
    pub(crate) tracking_pending: bool,
    pub(crate) tracking_failed: bool,
    revisions: readback::Revisions,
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
        self.ok[index] && !(index == crate::settings::HDR && self.tracking_pending)
    }
    pub(crate) fn connected(&self) -> bool {
        self.cam.is_some() && self.ok.iter().any(|ok| *ok)
    }
    pub(crate) fn has_camera(&self) -> bool {
        self.cam.is_some()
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
            pending_zoom: None,
            stick: Default::default(),
            zoom_hold: None,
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
            #[cfg(windows)]
            closing: false,
            #[cfg(windows)]
            stop_requested: false,
            #[cfg(windows)]
            retry_device: 0,
            #[cfg(windows)]
            selecting: false,
            preview: Preview::Closed,
            preview_format: (1080, 30),
            panel: Some(Panel::Framing),
            #[cfg(target_os = "macos")]
            saving: None,
            mic_enabled: false,
            #[cfg(windows)]
            mic_dirty: false,
            #[cfg(windows)]
            mic_pending: false,
            presets: presets.unwrap_or_default(),
            selected: None,
            edit: None,
            remove: false,
            drag: None,
            tracking_pending: false,
            tracking_failed: false,
            revisions: Default::default(),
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
        self.initialize_controls()
    }

    fn initialize_controls(&mut self) {
        self.generation += 1;
        self.pending_zoom = None;
        self.selected = None;
        self.stop_input();
        self.cancel();
        self.ok = [false; COUNT];
        self.tracking_failed = false;
        self.tracking = Tracking::default();
        self.mode = None;
        self.framing = None;
        if self.cam.is_some() {
            self.status = "Connected".into();
            self.request_refresh();
        } else {
            self.status = "Connect your original Insta360 Link".into();
        }
    }
    pub(crate) fn device_id(&self) -> u32 {
        self.cam.as_ref().map_or(0, |c| c.id)
    }

    /// Keep a working session if a stored slot points to an unplugged Link.
    /// The caller resumes a previously live preview after a successful switch.
    fn can_select_device(&mut self) -> bool {
        if self.tracking_pending
            || self.preview_busy()
            || self.demo
            || self.preview == Preview::Opening
            || self.switching.is_some()
        {
            return false;
        }
        if self.recording() {
            self.status = "Stop recording before switching cameras".into();
            return false;
        }
        true
    }
    #[cfg(target_os = "macos")]
    pub(crate) fn select_device(&mut self, id: u32) -> bool {
        if !self.can_select_device() {
            return false;
        }
        if id != 0 && id == self.device_id() {
            self.request_refresh();
            return false;
        }
        let Some(camera) = Camera::open_device(id) else {
            self.status = "Camera unavailable".into();
            return false;
        };
        let resume = self.preview.is_live();
        self.preview = Preview::Closed;
        self.cam = Some(camera);
        self.initialize_controls();
        resume
    }

    pub(crate) fn change_tracking(&mut self, change: Change) -> bool {
        if self.tracking_pending {
            return false;
        }
        self.revisions.tracking += 1;
        if self.demo {
            self.tracking_failed = !self.tracking.apply(None, change);
            return !self.tracking_failed;
        }
        if self.cam.is_none() {
            return false;
        }
        self.tracking_failed = false;
        self.tracking_pending = true;
        self.request_change(change);
        true
    }

    fn refresh(&mut self) {
        self.generation += 1;
        self.pending_zoom = None;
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
            .into();
            #[cfg(windows)]
            self.recover_controls();
        } else {
            self.ok = [false; COUNT];
            self.status = "Connect your original Insta360 Link".into()
        }
    }
    fn live_overhead(&self) -> bool {
        self.preview.is_live()
            && self.switching.is_none()
            && self.mode == Some(crate::camera::Mode::Overhead)
    }

    fn sync_position(&mut self) {
        self.revisions.position += 1;
        if let Some(c) = &self.cam {
            let (v, ok) = c.read();
            // The camera can change modes outside the app. Confirm Overhead
            // before allowing a deep tilt to bypass the privacy guard.
            if self.preview.is_live()
                && (self.live_overhead() || crate::settings::parked(&v, false))
            {
                self.read_modes();
            }
            self.merge_position(&v, &ok);
        }
    }

    fn merge_position(&mut self, v: &Values, ok: &Availability) {
        // Only delayed verification can reject a pending zoom. Immediate
        // reads from buttons, presets and the joystick can lag the motor.
        for i in 0..3 {
            if ok[i] && (i != 2 || self.pending_zoom.is_none()) {
                self.base[i] = v[i];
                self.v[i] = v[i];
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

#[cfg(windows)]
pub(crate) struct Connection {
    camera: Camera,
    mode: Option<crate::camera::Mode>,
    framing: Option<u8>,
    tracking: Tracking,
    values: Values,
    available: Availability,
}
#[cfg(windows)]
impl Open360 {
    pub(crate) fn retry_device(&self) -> u32 {
        self.retry_device
    }
    pub(crate) fn begin_selection(&mut self) -> Option<u32> {
        if self.selecting || !self.can_select_device() {
            return None;
        }
        self.selecting = true;
        Some(self.device_id())
    }
    pub(crate) fn finish_selection(
        &mut self,
        previous: u32,
        result: Result<Option<Connection>, crate::camera::PreviewError>,
    ) -> bool {
        self.selecting = false;
        if previous != self.device_id() || !self.can_select_device() {
            return false;
        }
        match result {
            Ok(Some(connection)) => {
                let resume = self.preview.is_live();
                self.preview = Preview::Closed;
                self.install_connection(connection);
                resume
            }
            Ok(None) => {
                self.request_refresh();
                false
            }
            Err(_) => {
                self.status = "Camera unavailable".into();
                false
            }
        }
    }
    pub(crate) fn read_connection(camera: Camera) -> Connection {
        let mode = camera.mode();
        let framing = camera.framing();
        let tracking = Tracking::read(&camera);
        let (values, available) = camera.read();
        Connection {
            camera,
            mode,
            framing,
            tracking,
            values,
            available,
        }
    }
    pub(crate) fn install_connection(&mut self, c: Connection) {
        self.generation += 1;
        self.pending_zoom = None;
        self.selected = None;
        self.stop_input();
        self.cancel();
        self.retry_device = c.camera.id;
        self.tracking_failed = false;
        self.cam = Some(c.camera);
        self.mode = c.mode;
        self.framing = c.framing;
        self.tracking = c.tracking;
        self.v = c.values;
        self.base = c.values;
        self.ok = c.available;
        self.recover_controls();
        self.status = if self.ok.iter().all(|x| *x) {
            "Connected"
        } else {
            "Some controls unavailable"
        }
        .into();
    }
}
