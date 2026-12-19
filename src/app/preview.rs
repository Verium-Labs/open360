use super::Open360;
use crate::camera;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Preview {
    Closed,
    Opening,
    Live(Option<(u32, u32)>),
}

impl Preview {
    pub(crate) fn is_live(self) -> bool {
        matches!(self, Self::Live(_))
    }
}

impl Open360 {
    pub(crate) fn preview(&self) -> Preview {
        self.preview
    }
    pub(crate) fn mirrored(&self) -> bool {
        self.mirrored
    }
    pub(crate) fn snapshot(&self) -> Option<Vec<u8>> {
        self.cam.as_ref()?.snapshot()
    }

    #[cfg(windows)]
    pub(crate) fn resize_preview(&self, target: camera::PreviewTarget) {
        if self.preview.is_live()
            && let Some(camera) = &self.cam
        {
            camera.rect(target);
        }
    }

    pub(crate) fn flip(&mut self) {
        let next = !self.mirrored;
        if self.preview.is_live() && self.cam.as_ref().is_some_and(|c| !c.set_mirrored(next)) {
            self.status = "Horizontal flip unavailable for this preview".into();
            return;
        }
        self.mirrored = next;
    }
    /// Returns true when the view should request a native preview target.
    pub(crate) fn toggle_preview(&mut self) -> bool {
        if self.demo {
            self.status = "Demo mode · Live preview requires a camera".into();
            return false;
        }
        if self.cam.is_none() {
            self.connect();
        }
        let Some(camera) = &self.cam else {
            return false;
        };
        match self.preview {
            Preview::Closed => {
                self.preview = Preview::Opening;
                self.status = "Opening preview…".into();
                true
            }
            Preview::Opening => false,
            Preview::Live(_) => {
                camera.stop();
                self.preview = Preview::Closed;
                self.status = "Preview closed".into();
                false
            }
        }
    }

    pub(crate) fn preview_result(&mut self, result: Result<camera::PreviewTarget, i32>) {
        if self.preview != Preview::Opening {
            return;
        }
        self.preview = Preview::Closed;
        let Some(c) = &self.cam else { return };
        self.status = match result.map_or_else(|e| e, |target| c.preview(target)) {
            0 => {
                self.preview = Preview::Live(c.preview_size());
                let initial = c.initial_mirror();
                let failed = self.mirrored != initial && !c.set_mirrored(self.mirrored);
                self.refresh_after_preview();
                if failed {
                    self.mirrored = initial;
                    "Horizontal flip unavailable for this preview"
                } else {
                    "Preview on"
                }
            }
            2 => "Allow camera access, then click Preview again",
            3 => "Camera access denied in System Settings",
            _ => "Preview unavailable. Check access or close other camera apps.",
        }
        .into();
    }
}
#[test]
fn demo_preview_stays_closed_without_connecting() {
    let mut app = Open360::new(true);
    assert!(!app.toggle_preview());
    assert_eq!(app.preview, Preview::Closed);
    assert!(app.cam.is_none());
}
