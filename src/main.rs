#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod camera;
mod gimbal;
mod motion;
mod photos;
mod view;
use camera::*;
use gpui::{prelude::*, *};
use std::{fs, path::PathBuf};
type Presets = Vec<(String, Values, Option<String>)>;
fn file() -> Option<PathBuf> {
    let mut p = std::env::current_exe().ok()?.parent()?.to_path_buf();
    if cfg!(target_os = "macos") && p.ends_with("Contents/MacOS") {
        p = p.parent()?.parent()?.parent()?.to_path_buf();
    }
    let current = p.join("Open 360.presets.json");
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
    motion: motion::Motion,
    stick: gimbal::Stick,
    menu: Option<(usize, f32)>,
    renaming: bool,
    thumbs: Vec<Option<std::sync::Arc<gpui::Image>>>,
    cam: Option<Camera>,
    v: Values,
    base: Values,
    ok: [bool; 17],
    preview: bool,
    view: bool,
    image: bool,
    presets: Presets,
    selected: Option<usize>,
    edit: Option<String>,
    remove: bool,
    focus: FocusHandle,
    drag: Option<usize>,
    generation: u64,
    status: String,
    demo: bool,
}
impl Open360 {
    fn new(cx: &mut Context<Self>, demo: bool) -> Self {
        let mut s = Self {
            motion: Default::default(),
            stick: Default::default(),
            menu: None,
            renaming: false,
            thumbs: vec![],
            cam: None,
            v: DEFAULT,
            base: DEFAULT,
            ok: [demo; 17],
            preview: false,
            view: false,
            image: true,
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
            focus: cx.focus_handle(),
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
    fn read_later(&mut self, verify: bool, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let old = self.base;
        let target = self.v;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(if verify {
                    800
                } else {
                    1700
                }))
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.generation != generation || s.drag.is_some() {
                    return;
                }
                let Some(c) = &s.cam else { return };
                let (actual, ok) = c.read();
                let mismatch = (0..17).find(|&i| {
                    verify
                        && s.ok[i]
                        && active(i, &target)
                        && old[i] != target[i]
                        && (!ok[i] || (actual[i] - target[i]).abs() > if i < 2 { 3600 } else { 0 })
                });
                if let Some(i) = mismatch {
                    s.status = format!("{} wasn’t applied. Check the preview and retry.", NAMES[i]);
                    s.selected = None;
                }
                s.v = actual;
                s.base = actual;
                s.ok = ok;
                cx.notify()
            });
        })
        .detach();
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
    fn send(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            self.base = self.v;
            return;
        }
        let Some(c) = &self.cam else { return };
        match c.apply(self.v, self.base, self.ok) {
            Ok(_) => {
                self.read_later(true, cx);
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
    fn toggle_preview(&mut self, w: &Window, cx: &mut Context<Self>) {
        if self.demo {
            return;
        }
        let Some(c) = &self.cam else { return };
        if self.preview {
            c.stop();
            self.preview = false;
            self.status = "Preview closed".into();
            return;
        }
        self.status = match c.preview(w) {
            0 => {
                self.preview = true;
                c.rect(w);
                self.read_later(false, cx);
                "Preview on"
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
    fn recall(&mut self, i: usize, cx: &mut Context<Self>) {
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
        for j in 0..17 {
            if self.ok[j] {
                self.v[j] = target[j]
            }
        }
        self.send(cx)
    }
    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.key == "escape" {
            self.menu = None;
            self.remove = false;
            self.stick.stop();
            cx.notify();
        }
        if e.keystroke.modifiers.platform && matches!(e.keystroke.key.as_str(), "q" | "w") {
            if e.keystroke.key == "w" {
                window.remove_window()
            } else {
                cx.quit()
            }
            return;
        }
        if let Some(t) = self.edit.as_mut() {
            let k = &e.keystroke;
            match k.key.as_str() {
                "escape" => self.edit = None,
                "enter" => self.save(),
                "backspace" => {
                    t.pop();
                }
                _ => {
                    if !k.modifiers.platform && !k.modifiers.control && t.chars().count() < 18 {
                        if k.key == "space" {
                            t.push(' ')
                        } else if let Some(ch) = k
                            .key_char
                            .as_ref()
                            .or_else(|| (k.key.chars().count() == 1).then_some(&k.key))
                            .and_then(|v| v.chars().next())
                            .filter(|c| !c.is_control())
                        {
                            t.push(ch)
                        }
                    }
                }
            }
            cx.notify();
        }
    }
    fn slide(&mut self, i: usize, x: Pixels, w: &Window) {
        let t = ((f32::from(x) - f32::from(w.viewport_size().width) + 250.) / 220.).clamp(0., 1.);
        let (a, b) = match i {
            4 => (50, 6400),
            5 => (1, 1000),
            _ => LIMITS[i],
        };
        let mut n = a + ((b - a) as f32 * t).round() as i32;
        if i == 6 {
            n = (n as f32 / 10.).round() as i32 * 10;
        }
        if i == 8 {
            n = n / 50 * 50;
        }
        self.v[i] = n;
    }
}
fn main() {
    let demo = std::env::args().any(|v| v == "--demo");
    let app = gpui_platform::application().with_assets(view::Icons);
    #[cfg(target_os = "macos")]
    let app = app
        .with_windowing(WindowingRequest::Headless)
        .with_quit_mode(QuitMode::Explicit);
    #[cfg(target_os = "macos")]
    app.on_reopen(move |cx| show_controller(cx, demo));
    #[cfg(not(target_os = "macos"))]
    let app = app.with_quit_mode(QuitMode::LastWindowClosed);
    app.run(move |cx| {
        #[cfg(target_os = "macos")]
        {
            // AppKit runs menu actions on the main thread. Retain only a weak app handle.
            MENU_APP.with(|state| {
                let _ = state.set((cx.to_async(), demo));
            });
            unsafe {
                install_menu(menu_action);
            }
        }
        show_controller(cx, demo);
    })
}

#[cfg(target_os = "macos")]
thread_local! {
    static MENU_APP: std::cell::OnceCell<(AsyncApp,bool)> = const { std::cell::OnceCell::new() };
}
#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn install_menu(action: extern "C" fn(bool));
}
#[cfg(target_os = "macos")]
extern "C" fn menu_action(quit: bool) {
    MENU_APP.with(|state| {
        if let Some((app, demo)) = state.get() {
            app.update(|cx| {
                if quit {
                    cx.quit()
                } else {
                    show_controller(cx, *demo)
                }
            });
        }
    });
}

fn show_controller(cx: &mut App, demo: bool) {
    if let Some(handle) = cx.windows().first() {
        cx.activate(true);
        let _ = handle.update(cx, |_, window, _| window.activate_window());
        return;
    }
    let size0 = cx
        .primary_display()
        .map(|d| d.bounds().size)
        .unwrap_or(size(px(1150.), px(840.)));
    let bounds = Bounds::centered(
        None,
        size(
            (size0.width - px(64.)).min(px(1160.)),
            (size0.height - px(100.)).min(px(870.)),
        ),
        cx,
    );
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(780.), px(540.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Open 360".into()),
                appears_transparent: cfg!(target_os = "macos"),
                traffic_light_position: if cfg!(target_os = "macos") {
                    Some(point(px(15.), px(15.)))
                } else {
                    None
                },
            }),
            ..Default::default()
        },
        move |window, cx| {
            cx.new(|cx| {
                let s = Open360::new(cx, demo);
                window.focus(&s.focus, cx);
                s
            })
        },
    )
    .detach_and_log_err(cx);
    cx.activate(true);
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
