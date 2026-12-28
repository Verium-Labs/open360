use super::Open360;
use crate::{
    presets::{self, MAX_PRESETS, Preset},
    settings::merge_camera,
};

pub(super) fn preset_error(error: &presets::Error) -> String {
    match error {
        presets::Error::Invalid => {
            "Invalid preset data. Check names, settings and thumbnails.".into()
        }
        presets::Error::Changed => {
            "Preset file changed. Reopen the controller before editing.".into()
        }
        presets::Error::Io(e) => crate::i18n::message("Cannot access presets. %{value}", e),
    }
}

impl Open360 {
    pub(crate) fn selected(&self) -> Option<usize> {
        self.selected
    }
    pub(crate) fn editing_name(&self) -> Option<&str> {
        self.edit.as_deref()
    }
    pub(crate) fn change_name(&mut self, name: &str) {
        if let Some(current) = &mut self.edit {
            name.clone_into(current);
        }
    }
    pub(crate) fn removing(&self) -> bool {
        self.remove && self.selected.is_some()
    }
    pub(crate) fn request_delete(&mut self, index: usize) {
        self.cancel();
        self.selected = Some(index);
        self.remove = true;
    }
    pub(crate) fn assign(&mut self, i: usize, pic: Option<Vec<u8>>) {
        let mut next = self.presets.clone();
        next[i].thumbnail = pic;
        self.persist(next);
    }

    pub(crate) fn presets(&self) -> &[Preset] {
        &self.presets
    }
    pub(crate) fn presets_revision(&self) -> u64 {
        self.presets_revision
    }
    pub(crate) fn rename(&mut self, i: usize) {
        self.selected = Some(i);
        self.renaming = true;
        self.remove = false;
        self.edit = Some(self.presets[i].name.clone());
    }
    pub(crate) fn delete_selected(&mut self) {
        if let Some(i) = self.selected {
            let mut next = self.presets.clone();
            next.remove(i);
            self.persist(next);
        }
    }
    pub(crate) fn cancel(&mut self) {
        self.edit = None;
        self.renaming = false;
        self.remove = false;
    }

    pub(crate) fn start_new(&mut self) {
        if self.presets.len() >= MAX_PRESETS {
            self.status = crate::i18n::message("%{value} preset limit", MAX_PRESETS)
        } else if !self.ok.iter().any(|ok| *ok) {
            self.status = "Connect the camera first".into()
        } else {
            self.cancel();
            self.selected = None;
            self.edit = Some(String::new());
        }
    }

    pub(crate) fn update_camera(&mut self, i: usize) {
        self.edit = None;
        self.renaming = false;
        self.remove = false;
        if !self.demo {
            self.refresh();
        }
        if !self.ok.iter().any(|b| *b) {
            self.status = "Update failed. Reconnect your camera.".into();
            return;
        }
        let mut next = self.presets.clone();
        let (values, framing) = merge_camera(next[i].values, self.v, self.ok, self.live_overhead());
        next[i].values = values;
        if !self.persist(next) {
            return;
        }
        self.selected = Some(i);
        let name = &self.presets[i].name;
        self.status = if !framing {
            crate::i18n::message(
                "%{value} · Image saved. Start preview to update framing.",
                name,
            )
        } else if self.ok.iter().any(|ok| !*ok) {
            crate::i18n::message("%{value} · Saved available controls", name)
        } else {
            crate::i18n::message("%{value} · Updated from camera", name)
        };
    }
    fn persist(&mut self, next: Vec<Preset>) -> bool {
        let result = if self.demo {
            presets::validate(&next)
        } else {
            presets::save(&self.presets, &next)
        };
        if let Err(error) = result {
            self.status = preset_error(&error);
            return false;
        }
        self.presets = next;
        self.presets_revision += 1;
        self.renaming = false;
        self.edit = None;
        self.remove = false;
        self.selected = None;
        self.status = if self.demo {
            "Demo only"
        } else {
            "Presets saved"
        }
        .into();
        true
    }
    pub(crate) fn save(&mut self) {
        self.sync_position();
        if !self.renaming && self.ok[1] && crate::settings::parked(&self.v, self.live_overhead()) {
            self.status = "Open preview before saving a parked camera".into();
            return;
        }

        let Some(name) = self.edit.as_deref() else {
            return;
        };
        let name = name.trim().to_owned();
        if name.is_empty() {
            self.status = "Enter a preset name".into();
            return;
        }
        let mut next = self.presets.clone();
        if next
            .iter()
            .enumerate()
            .any(|(i, preset)| Some(i) != self.selected && preset.name == name)
        {
            self.status = "Name already in use".into();
            return;
        }
        if let Some(i) = self.selected {
            next[i].name = name;
            if !self.renaming {
                next[i].values = self.v
            }
        } else if next.len() < MAX_PRESETS {
            next.push(Preset::new(name, self.v))
        } else {
            return;
        }
        self.persist(next);
    }
    pub(crate) fn recall(&mut self, i: usize) {
        // Presets can write HDR, which shares the flip/tracking register.
        // Reject the whole recall before moving the gimbal or changing values.
        if self.tracking_pending {
            self.status = "Some controls unavailable".into();
            return;
        }
        self.sync_position();
        if !self.ok.iter().any(|x| *x) {
            self.status = "Connect the camera first".into();
            return;
        }
        self.edit = None;
        self.selected = Some(i);
        self.remove = false;
        self.renaming = false;
        let target = self.presets[i].values;
        for (j, value) in target.into_iter().enumerate() {
            if self.ok[j] {
                self.v[j] = value
            }
        }
        self.send()
    }
}

#[test]
fn demo_scene_creation_rename_and_thumbnail() {
    let mut s = Open360::new(true);
    let initial = s.presets.clone();
    s.v[2] = 170;
    s.start_new();
    s.edit = Some(initial[0].name.clone());
    s.save();
    assert_eq!(s.presets, initial);
    s.edit = Some("Desk".into());
    s.save();
    let i = initial.len();
    let saved = s.presets[i].values;
    assert_eq!(saved[2], 170);

    s.v[2] = 200;
    s.rename(i);
    s.edit = Some("Desk closeup".into());
    s.save();
    assert_eq!(s.presets[i].values, saved);
    assert_eq!(s.presets[i].name, "Desk closeup");

    let thumb = presets::test_thumbnail();
    s.assign(i, Some(thumb));
    assert!(s.presets[i].thumbnail.is_some());
    s.assign(i, None);
    assert!(s.presets[i].thumbnail.is_none());
    s.recall(i);
    assert_eq!(s.v, saved);
    s.cancel();
    assert!(!s.renaming && !s.remove && s.edit.is_none());
}

#[test]
fn deep_tilt_is_saved_and_updated_only_in_live_overhead() {
    let mut s = Open360::new(true);
    s.mode = Some(crate::camera::Mode::Overhead);
    s.preview = super::Preview::Closed;
    s.v[1] = -315720;
    let index = s.presets.len();
    s.start_new();
    s.change_name("Overhead");
    s.save();
    assert_eq!(s.presets.len(), index);
    s.preview = super::Preview::Live(None);
    s.save();
    assert_eq!(s.presets[index].values[1], -315720);
    s.v[1] = -312120;
    s.update_camera(index);
    assert_eq!(s.presets[index].values[1], -312120);
    s.preview = super::Preview::Closed;
    s.v[1] = -292680;
    s.update_camera(index);
    assert_eq!(s.presets[index].values[1], -312120);
}
