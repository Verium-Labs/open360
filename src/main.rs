#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod camera;
mod controls;
mod device;
mod gimbal;
mod modes;
mod photos;
mod scenes;
mod toolbar;
mod view;
use camera::*;
use nsh_core::{
    element::ImageSrc,
    prelude::{Owner, Signal, Stored, set_timeout, signal, stored},
};
use std::{fs, path::PathBuf};
type Presets = Vec<(String, Values, Option<String>)>;
fn file() -> Option<PathBuf> {
    let mut p = std::env::current_exe().ok()?.parent()?.to_path_buf();
    if cfg!(target_os = "macos") && p.ends_with("Contents/MacOS") {
        p = p.parent()?.parent()?.parent()?.to_path_buf();
    }
    let current = p.join("open360.presets.json");
    let previous = p.join("Open 360.presets.json");
    if !current.exists() && previous.is_file() {
        return Some(previous);
    }
    let old = p.join("Frame.presets.json");
    Some(if !current.exists() && old.is_file() {
        old
    } else {
        current
    })
}
fn parse(b: &[u8]) -> Option<Presets> {
    let mut doc: serde_json::Value = serde_json::from_slice(b).ok()?;
    for entry in doc.as_array_mut()? {
        let a = entry.as_array_mut()?;
        if a.len() == 2 {
            a.push(serde_json::Value::Null)
        }
    }
    let list: Presets = serde_json::from_value(doc).ok()?;
    (list.len() <= 12
        && list.iter().all(|(n, v, pic)| {
            pic.as_ref().is_none_or(|b| b.len() < 150000)
                && valid(v)
                && !n.trim().is_empty()
                && n.chars().count() <= 18
        }))
    .then_some(list)
}
fn load() -> Option<Presets> {
    match fs::read(file()?) {
        Ok(b) => parse(&b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(vec![]),
        _ => None,
    }
}
// A parked Link reports privacy tilt and 1x zoom. Never save those as framing.
fn merge_camera(old: Values, camera: Values, ok: [bool; 17]) -> (Values, bool) {
    let framing = ok[0] && ok[1] && ok[2] && camera[1] >= -260000;
    let mut merged = old;
    for i in 0..17 {
        if ok[i] && (i >= 3 || framing) {
            merged[i] = camera[i]
        }
    }
    (merged, framing)
}
struct Open360 {
    pending: Option<Readback>,
    starting: bool,
    stick: gimbal::Stick,
    renaming: bool,
    thumbs: Vec<Option<ImageSrc>>,
    cam: Option<Camera>,
    v: Values,
    base: Values,
    ok: [bool; 17],
    preview: bool,
    mirrored: bool,
    resolution: Option<(u32, u32)>,
    view: bool,
    image: bool,
    presets: Presets,
    selected: Option<usize>,
    edit: Option<String>,
    remove: bool,
    drag: Option<usize>,
    generation: u64,
    status: String,
    demo: bool,
}
impl Open360 {
    fn new(demo: bool) -> Self {
        let mut s = Self {
            pending: None,
            starting: false,
            stick: Default::default(),
            renaming: false,
            thumbs: vec![],
            cam: None,
            v: DEFAULT,
            base: DEFAULT,
            ok: [demo; 17],
            preview: false,
            view: true,
            image: false,
            mirrored: false,
            resolution: None,
            presets: if demo {
                let mut b = DEFAULT;
                b[2] = 155;
                vec![("Stand".into(), DEFAULT, None), ("Meeting".into(), b, None)]
            } else {
                load().unwrap_or_default()
            },
            selected: None,
            edit: None,
            remove: false,
            drag: None,
            generation: 0,
            status: "Select Connect to read camera controls".into(),
            demo,
        };
        s.rebuild_thumbs();
        if demo {
            s.status = "Demo  ·  No camera access".into()
        } else if cfg!(target_os = "macos") {
            s.connect()
        }
        s
    }
    fn connect(&mut self) {
        if self.demo {
            return;
        }
        self.preview = false;
        self.resolution = None;
        self.starting = false;
        self.cam = None;
        self.cam = Camera::open();
        self.refresh()
    }
    fn refresh(&mut self) {
        self.generation += 1;
        self.selected = None;
        self.drag = None;
        self.stick.stop();
        self.edit = None;
        self.remove = false;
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
            self.ok = [false; 17];
            self.status = "Connect your original Insta360 Link".into()
        }
    }
    fn read_later(&mut self, verify: bool) {
        // Only a newer write supersedes verification. Preview startup can
        // finish while a preset's readback is still waiting for the camera.
        if verify {
            self.generation += 1;
        }
        self.pending = Some(Readback {
            generation: self.generation,
            old: self.base,
            target: self.v,
            verify,
        });
    }
    fn verify(&mut self, job: Readback) {
        let Readback {
            generation,
            old,
            target,
            verify,
        } = job;
        if self.generation != generation || self.drag.is_some() {
            return;
        }
        let Some(c) = &self.cam else { return };
        if self.preview {
            self.resolution = c.preview_size();
        }
        let (actual, ok) = c.read();
        let mismatch = (0..17).find(|&i| {
            verify
                && self.ok[i]
                && active(i, &target)
                && old[i] != target[i]
                && (!ok[i] || (actual[i] - target[i]).abs() > if i < 2 { 3600 } else { 0 })
        });
        if let Some(i) = mismatch {
            self.status = format!("{} wasn’t applied. Check the preview and retry.", NAMES[i]);
            self.selected = None;
        }
        self.v = actual;
        self.base = actual;
        self.ok = ok;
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
                self.read_later(true);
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
                self.status = format!("{name} failed. Check the camera.")
            }
        }
    }
    fn flip(&mut self) {
        let next = !self.mirrored;
        if self.preview && self.cam.as_ref().is_some_and(|c| !c.set_mirrored(next)) {
            self.status = "Horizontal flip unavailable for this preview".into();
            return;
        }
        self.mirrored = next;
    }
    fn preview_result(&mut self, result: Result<camera::PreviewTarget, i32>) {
        if !self.starting {
            return;
        }
        self.starting = false;
        let Some(c) = &self.cam else { return };
        self.status = match result.map_or_else(|e| e, |target| c.preview(target)) {
            0 => {
                self.preview = true;
                self.resolution = c.preview_size();
                let initial = c.initial_mirror();
                let failed = self.mirrored != initial && !c.set_mirrored(self.mirrored);
                self.read_later(false);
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
    fn rebuild_thumbs(&mut self) {
        self.thumbs = self
            .presets
            .iter()
            .map(|p| p.2.as_deref().and_then(photos::image))
            .collect();
    }
    fn update_camera(&mut self, i: usize) {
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
        let (values, framing) = merge_camera(next[i].1, self.v, self.ok);
        next[i].1 = values;
        if !self.persist(next) {
            return;
        }
        self.selected = Some(i);
        let name = &self.presets[i].0;
        self.status = if !framing {
            format!("{name} · Image saved. Start preview to update framing.")
        } else if self.ok.iter().any(|ok| !*ok) {
            format!("{name} · Saved available controls")
        } else {
            format!("{name} · Updated from camera")
        };
    }
    fn persist(&mut self, next: Presets) -> bool {
        let success = self.demo
            || (|| {
                if load()? != self.presets {
                    return None;
                }
                let path = file()?;
                let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
                let mut opts = fs::OpenOptions::new();
                opts.create_new(true).write(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    opts.mode(0o600);
                }
                let mut f = opts.open(&tmp).ok()?;
                let res = (|| -> std::io::Result<()> {
                    serde_json::to_writer_pretty(&mut f, &next)?;
                    f.sync_all()?;
                    drop(f);
                    fs::rename(&tmp, path)
                })();
                if res.is_err() {
                    let _ = fs::remove_file(tmp);
                }
                res.ok()?;
                (load()? == next).then_some(())
            })()
            .is_some();
        if success {
            self.presets = next;
            self.rebuild_thumbs();
            self.renaming = false;
            self.edit = None;
            self.remove = false;
            self.selected = None;
            self.status = if self.demo {
                "Demo only"
            } else {
                "Presets saved beside app"
            }
            .into()
        } else {
            self.status = "Cannot save. Check folder permissions or changed preset file.".into()
        }
        success
    }
    fn save(&mut self) {
        self.sync_position();
        if !self.renaming && self.ok[1] && self.v[1] < -260000 {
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
            .any(|(i, (n, _, _))| Some(i) != self.selected && *n == name)
        {
            self.status = "Name already in use".into();
            return;
        }
        if let Some(i) = self.selected {
            next[i].0 = name;
            if !self.renaming {
                next[i].1 = self.v
            }
        } else if next.len() < 12 {
            next.push((name, self.v, None))
        } else {
            return;
        }
        self.persist(next);
    }
    fn recall(&mut self, i: usize) {
        self.sync_position();
        if !self.ok.iter().any(|x| *x) {
            self.status = "Connect the camera first".into();
            return;
        }
        self.edit = None;
        self.selected = Some(i);
        self.remove = false;
        self.renaming = false;
        let target = self.presets[i].1;
        for (j, value) in target.into_iter().enumerate() {
            if self.ok[j] {
                self.v[j] = value
            }
        }
        self.send()
    }
}

struct Readback {
    generation: u64,
    old: Values,
    target: Values,
    verify: bool,
}

// A window owns the camera and its timers. Signals hold only copyable handles,
// so callbacks cannot keep a closed controller or a USB session alive.
#[derive(Clone, Copy)]
struct Ui {
    state: Stored<Open360>,
    revision: Signal<u64>,
    owner: Owner,
}
impl Ui {
    fn new(demo: bool) -> Self {
        Self {
            state: stored(Open360::new(demo)),
            revision: signal(0),
            owner: Owner::current(),
        }
    }
    fn read<T>(self, f: impl FnOnce(&Open360) -> T) -> T {
        self.revision.get();
        self.state.with(|s| f(s))
    }
    fn update<T>(self, f: impl FnOnce(&mut Open360) -> T) -> T {
        let (output, pending) = self.state.with(|s| (f(s), s.pending.take()));
        self.revision.update(|n| *n += 1);
        if let Some(job) = pending {
            self.schedule(job);
        }
        output
    }
    fn schedule(self, job: Readback) {
        let delay = std::time::Duration::from_millis(if job.verify { 800 } else { 1700 });
        self.owner
            .run(|| set_timeout(delay, move || self.update(|s| s.verify(job))));
    }
}
fn main() -> std::process::ExitCode {
    view::run()
}

#[::core::prelude::v1::test]
fn validate_presets() {
    let mut p = vec![("Stand".to_string(), DEFAULT, None)];
    assert_eq!(parse(&serde_json::to_vec(&p).unwrap()).unwrap(), p);
    p[0].1[2] = 401;
    assert!(parse(&serde_json::to_vec(&p).unwrap()).is_none());
    assert!(parse(b"{}").is_none());
}

#[::core::prelude::v1::test]
#[ignore = "Uses a real original Link. Temporarily changes zoom and image controls, then restores them."]
fn hardware_presets() {
    let cam = Camera::open().expect("Original Link");
    let (start, ok) = cam.read();
    println!("Start {start:?} available {ok:?}");
    let mut mask = [false; 17];
    for i in [2, 9, 10, 11, 12] {
        assert!(ok[i]);
        mask[i] = true
    }
    struct Restore<'a>(&'a Camera, Values, [bool; 17]);
    impl Drop for Restore<'_> {
        fn drop(&mut self) {
            let mut fake = self.1;
            for i in [2, 9, 10, 11, 12] {
                fake[i] = -1;
            }
            let ret = self.0.apply(self.1, fake, self.2);
            println!("Restore {ret:?}");
        }
    }
    let guard = Restore(&cam, start, mask);
    let mut one = start;
    let mut two = start;
    for i in [2, 9, 10, 11, 12] {
        let (a, b) = LIMITS[i];
        one[i] = (start[i] + 5).min(b);
        two[i] = (start[i] - 5).max(a);
    }
    let bytes = serde_json::to_vec(&vec![("First", one), ("Second", two)]).unwrap();
    let mut pass = true;
    for (name, target, _) in parse(&bytes).unwrap() {
        let (last, _) = cam.read();
        let result = cam.apply(target, last, mask);
        std::thread::sleep(std::time::Duration::from_millis(450));
        let (actual, readable) = cam.read();
        println!("{name}: {result:?}, read {actual:?}");
        pass &=
            result.is_ok() && (0..17).all(|i| !mask[i] || readable[i] && actual[i] == target[i]);
    }
    drop(guard);
    std::thread::sleep(std::time::Duration::from_millis(450));
    let (actual, readable) = cam.read();
    println!("End {actual:?}");
    assert!(
        (0..17).all(|i| !mask[i] || readable[i] && actual[i] == start[i]),
        "Restore mismatch"
    );
    assert!(pass, "Preset mismatch");
}

#[::core::prelude::v1::test]
fn update_from_camera_preserves_unreadable_controls_and_parked_position() {
    let mut original = DEFAULT;
    original[2] = 180;
    original[9] = 42;
    let mut actual = DEFAULT;
    actual[0] = 7200;
    actual[1] = -292680;
    actual[10] = 70;
    let mut ok = [true; 17];
    ok[9] = false;
    let (merged, framed) = merge_camera(original, actual, ok);
    assert!(!framed);
    assert_eq!(&merged[0..3], &original[0..3]);
    assert_eq!(merged[9], 42);
    assert_eq!(merged[10], 70);
    actual[1] = 3600;
    let (merged, framed) = merge_camera(original, actual, ok);
    assert!(framed);
    assert_eq!(&merged[0..3], &actual[0..3]);
}
#[::core::prelude::v1::test]
fn legacy_preset_with_thumbnail_round_trips() {
    let legacy = serde_json::to_vec(&vec![("Original", DEFAULT)]).unwrap();
    let mut list = parse(&legacy).unwrap();
    assert_eq!(list[0].2, None);
    list[0].2 = photos::shrink(include_bytes!("../assets/Open360.png").to_vec());
    assert_eq!(parse(&serde_json::to_vec(&list).unwrap()), Some(list));
}

#[::core::prelude::v1::test]
fn preview_readback_preserves_pending_write_verification() {
    let mut s = Open360::new(true);
    s.recall(1);
    s.read_later(true);
    let verification = s.pending.take().unwrap();
    s.read_later(false);
    let preview = s.pending.take().unwrap();
    assert_eq!(verification.generation, s.generation);
    assert_eq!(preview.generation, s.generation);
    s.read_later(true);
    assert_ne!(verification.generation, s.generation);
}
