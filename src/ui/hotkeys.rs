//! Window shortcuts are scoped to each control surface. System registrations
//! belong to the controller, so closing Settings never unbinds them.
use super::{Ui, buttons::button, palette, tr};
use crate::{
    app::Panel,
    camera::{Camera, Mode},
    preferences,
};
use nsh_core::{desktop::Shortcut, element::desktop, keymap::Keystroke, platform::Os, prelude::*};
use serde::{Deserialize, Serialize};

const ACTIONS: [(&str, &str); 16] = [
    ("Device", "ctrl+alt+1"),
    ("Device", "ctrl+alt+2"),
    ("Device", "ctrl+alt+3"),
    ("Device", "ctrl+alt+4"),
    ("AI Tracking", "alt+t"),
    ("Whiteboard", "alt+w"),
    ("Overhead", "alt+o"),
    ("DeskView", "alt+d"),
    ("Gimbal up", "alt+up"),
    ("Gimbal down", "alt+down"),
    ("Gimbal left", "alt+left"),
    ("Gimbal right", "alt+right"),
    ("Zoom in", "alt+="),
    ("Zoom out", "alt+-"),
    ("Screenshot", "ctrl+alt+s"),
    ("Start / stop recording", "ctrl+alt+r"),
];
const OS: Os = if cfg!(target_os = "macos") {
    Os::MacOs
} else {
    Os::Windows
};

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Binding {
    key: String,
    global: bool,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Bindings {
    keys: [Binding; ACTIONS.len()],
    devices: [Option<u32>; 4],
}
impl Default for Bindings {
    fn default() -> Self {
        Self {
            keys: ACTIONS.map(|(_, key)| Binding {
                key: key.into(),
                global: false,
            }),
            devices: [None; 4],
        }
    }
}

fn valid_key(key: &str, index: usize, keys: &[Binding]) -> bool {
    let Ok(k) = Keystroke::parse(key, OS) else {
        return false;
    };
    let m = k.modifiers;
    (m.ctrl || m.alt || m.cmd)
        && k.reserved(OS).is_none()
        && Shortcut::parse(key, cfg!(target_os = "macos")).is_ok()
        && !["mod+w", "mod+,"]
            .iter()
            .any(|s| Keystroke::parse(s, OS).ok() == Some(k))
        && !keys
            .iter()
            .enumerate()
            .any(|(i, b)| i != index && Keystroke::parse(&b.key, OS).ok() == Some(k))
}

fn label(key: &str) -> String {
    let Ok(shortcut) = Shortcut::parse(key, cfg!(target_os = "macos")) else {
        return key.into();
    };
    let mut name = shortcut.label();
    if cfg!(target_os = "macos") {
        name = name
            .replace("Alt+", "Option+")
            .replace("Ctrl+", "Control+")
            .replace("Win+", "Command+");
    }
    name.replace('+', " + ")
}

fn chord(e: &KeyEvent) -> Option<String> {
    let m = e.modifiers;
    if e.repeat || e.is_composing || m.alt_graph {
        return None;
    }
    let code = e.code.as_str();
    // AppKit reports the Option-produced character as the logical key.
    let key = code
        .strip_prefix("Key")
        .or_else(|| code.strip_prefix("Digit"))
        .or_else(|| code.strip_prefix("Arrow"))
        .unwrap_or(match code {
            "Minus" => "-",
            "Equal" => "=",
            "Space" => "space",
            "ControlLeft" | "ControlRight" | "AltLeft" | "AltRight" | "MetaLeft" | "MetaRight"
            | "ShiftLeft" | "ShiftRight" => return None,
            _ => e.key.as_str(),
        });
    let mut key = key.to_ascii_lowercase();
    for (enabled, prefix) in [
        (m.cmd, "cmd+"),
        (m.shift, "shift+"),
        (m.alt, "alt+"),
        (m.ctrl, "ctrl+"),
    ] {
        if enabled {
            key.insert_str(0, prefix)
        }
    }
    Some(key)
}

#[derive(Clone, Copy)]
pub(super) struct Runtime {
    bindings: Signal<Bindings>,
    host: Stored<Option<ElementRef>>,
    message: Signal<Option<(usize, &'static str)>>,
    editing: Signal<Option<usize>>,
}
impl Runtime {
    pub(super) fn new() -> Self {
        let mut b = preferences::get().hotkeys;
        // NSH's on_key panics for reserved or malformed chords.
        if !b
            .keys
            .iter()
            .enumerate()
            .all(|(i, k)| valid_key(&k.key, i, &b.keys))
        {
            b.keys = Bindings::default().keys;
        }
        Self {
            bindings: signal(b),
            host: stored(None),
            message: signal(None),
            editing: signal(None),
        }
    }
    fn save(self, f: impl FnOnce(&mut Bindings)) {
        self.bindings.update(f);
        preferences::update(|p| p.hotkeys = self.bindings.get_untracked());
    }
    fn dispatch(self, ui: Ui, i: usize) {
        match i {
            0..=3 => {
                if ui.read(|s| s.demo()) {
                    return;
                }
                #[cfg(windows)]
                {
                    let Some(previous) = ui.update(super::Open360::begin_selection) else {
                        return;
                    };
                    let stored = self.bindings.get_untracked().devices[i];
                    ui.owner.run(|| {
                        spawn(async move {
                            let deadline =
                                std::time::Instant::now() + std::time::Duration::from_secs(10);
                            let result = crate::camera::connect(deadline, move || {
                                let id = stored.or_else(|| Camera::devices().get(i).copied())?;
                                if id == previous {
                                    return Some(None);
                                }
                                Camera::open_device(id)
                                    .map(super::Open360::read_connection)
                                    .map(Some)
                            })
                            .await;
                            if ui.update(|s| s.finish_selection(previous, result))
                                && let Some(host) = self.host.get()
                            {
                                super::view::toggle(ui, host);
                            }
                        })
                    });
                }
                #[cfg(target_os = "macos")]
                {
                    let id = self.bindings.get_untracked().devices[i]
                        .or_else(|| Camera::devices().get(i).copied());
                    if let Some(id) = id {
                        if ui.update(|s| s.select_device(id))
                            && let Some(host) = self.host.get()
                        {
                            super::view::toggle(ui, host);
                        }
                    } else {
                        ui.update(|s| s.status = "Camera unavailable".into());
                    }
                }
            }
            4..=7 => super::modes::toggle(
                ui,
                [
                    Mode::Tracking,
                    Mode::Whiteboard,
                    Mode::Overhead,
                    Mode::DeskView,
                ][i - 4],
            ),
            8..=11 => ui.update(|s| {
                if s.panel() != Some(Panel::Framing) {
                    s.toggle_panel(Panel::Framing);
                }
                s.begin_hold([3, 1, 2, 0][i - 8]);
                s.stick.stop();
            }),
            12 | 13 => ui.update(|s| s.zoom(if i == 12 { 10 } else { -10 })),
            14 => ui.update(|s| s.screenshot()),
            15 => ui.update(|s| s.toggle_recording()),
            _ => unreachable!(),
        }
    }
}

pub(super) fn install(ui: Ui, host: ElementRef) {
    let r = ui.hotkeys;
    r.host.replace(Some(host));
    local(ui);
    effect(move || {
        if r.editing.get().is_some() {
            return;
        }
        for (i, b) in r.bindings.get().keys.into_iter().enumerate() {
            if !b.global {
                continue;
            }
            let answer = desktop::register_global_shortcut(&b.key, move || r.dispatch(ui, i));
            spawn(async move {
                if !answer.await && r.bindings.get_untracked().keys[i] == b {
                    r.message.set(Some((i, "System shortcut unavailable")));
                    r.save(|p| p.keys[i].global = false);
                }
            });
        }
    });
}

pub(super) fn local(ui: Ui) {
    let r = ui.hotkeys;
    effect(move || {
        for (i, b) in r.bindings.get().keys.into_iter().enumerate() {
            if !b.global {
                on_key(&b.key, move |_| r.dispatch(ui, i));
            }
        }
    });
}

fn device_picker(ui: Ui, index: usize, picker: Signal<Option<usize>>) -> impl IntoElement {
    let r = ui.hotkeys;
    let ids = if ui.read(|s| s.demo()) {
        vec![]
    } else {
        Camera::devices()
    };
    view().bg(rgb(palette().selected)).p(px(6.)).children(
        std::iter::once(None)
            .chain(ids.into_iter().map(Some))
            .map(move |id| {
                let name =
                    id.map_or_else(|| tr("Automatic"), |n| format!("Insta360 Link ({n:08X})"));
                button(32.)
                    .h(px(32.))
                    .items_center()
                    .justify_center()
                    .child(
                        text(name)
                            .text_size(px(12.))
                            .text_color(rgb(palette().text)),
                    )
                    .on_press(move || {
                        r.save(|p| p.devices[index] = id);
                        picker.set(None);
                    })
            }),
    )
}

fn row(
    ui: Ui,
    i: usize,
    picker: Signal<Option<usize>>,
    automatic: Option<u32>,
) -> impl IntoElement {
    let p = palette();
    let r = ui.hotkeys;
    let edit = element_ref();
    let name = move || {
        let name = tr(ACTIONS[i].0);
        if i >= 4 {
            return name;
        }
        let id = r.bindings.with(|b| b.devices[i]).or(automatic);
        let suffix = id.map_or_else(String::new, |id| format!(" ({id:08X})"));
        format!("{name} {}{suffix}", i + 1)
    };
    let global = move || r.bindings.with(|p| p.keys[i].global);
    view()
        .child(
            view()
                .flex_row()
                .items_center()
                .min_h(px(40.))
                .border_t_1()
                .border_t_color(rgb(p.border))
                .px(px(10.))
                .child(
                    view()
                        .flex_1()
                        .flex_row()
                        .items_center()
                        .child(
                            text(name)
                                .text_size(px(12.))
                                .text_color(rgb(p.text))
                                .flex_1(),
                        )
                        .child(when(
                            move || i < 4,
                            move || {
                                button(26.)
                                    .size(px(26.))
                                    .items_center()
                                    .justify_center()
                                    .accessibility_label(tr("Choose camera"))
                                    .on_press(move || {
                                        picker.update(|v| *v = (*v != Some(i)).then_some(i))
                                    })
                                    .child(text("✎").text_color(rgb(p.muted)).text_size(px(16.)))
                            },
                        )),
                )
                .child(
                    view()
                        .focusable(true)
                        .rounded(px(7.))
                        .hover(super::buttons::hover)
                        .flex_1()
                        .min_h(px(32.))
                        .justify_center()
                        .px(px(4.))
                        .element_ref(&edit)
                        .on_press(move || {
                            r.message.set(None);
                            r.editing.update(|v| *v = (*v != Some(i)).then_some(i));
                            edit.focus();
                        })
                        .on_blur(move || {
                            if r.editing.get_untracked() == Some(i) {
                                r.editing.set(None)
                            }
                        })
                        .child(
                            text(move || {
                                if r.editing.get() == Some(i) {
                                    tr("Press shortcut…")
                                } else {
                                    r.bindings.with(|b| label(&b.keys[i].key))
                                }
                            })
                            .text_color(move || {
                                rgb(if r.editing.get() == Some(i) {
                                    p.accent
                                } else {
                                    p.text
                                })
                            })
                            .text_size(px(12.)),
                        ),
                )
                .child(
                    view().w(px(130.)).items_center().child(
                        super::buttons::checkable(
                            AccessibilityRole::Checkbox,
                            format!("{} · {}", name(), tr("Global Shortcuts")),
                            global,
                        )
                        .size(px(32.))
                        .items_center()
                        .justify_center()
                        .on_press(move |_: &()| {
                            r.message.set(None);
                            r.save(|b| b.keys[i].global = !b.keys[i].global)
                        })
                        .child(
                            view()
                                .size(px(15.))
                                .rounded(px(3.))
                                .transition()
                                .duration(140.)
                                .border_1()
                                .border_color(move || {
                                    rgb(if global() { p.accent } else { p.border })
                                })
                                .bg(move || rgb(if global() { p.accent } else { p.selected }))
                                .items_center()
                                .justify_center()
                                .child(super::buttons::indicator(global).child(
                                    text("✓").text_size(px(12.)).text_color(rgb(p.background)),
                                )),
                        ),
                    ),
                ),
        )
        .child(when(
            move || r.message.get().is_some_and(|(index, _)| i == index),
            move || {
                text(move || {
                    r.message
                        .get()
                        .map_or_else(String::new, |(_, message)| tr(message))
                })
                .text_color(rgb(p.danger))
                .text_size(px(12.))
                .px(px(10.))
                .pb(px(6.))
            },
        ))
        .child(when(
            move || picker.get() == Some(i),
            move || device_picker(ui, i, picker),
        ))
}

pub(super) fn pane(ui: Ui) -> impl IntoElement {
    let r = ui.hotkeys;
    let p = palette();
    let picker = signal(None);
    let devices = if ui.read(|s| s.demo()) {
        vec![]
    } else {
        Camera::devices()
    };
    cleanup(move || r.editing.set(None));
    let heading = |s| text(tr(s)).text_color(rgb(p.muted)).text_size(px(12.));
    view()
        .gap(px(8.))
        .on_key_down(move |e: &KeyEvent| {
            let Some(i) = r.editing.get_untracked() else {
                return;
            };
            if e.key.as_str() == "Escape" {
                r.editing.set(None);
                r.message.set(None);
                return;
            }
            let Some(key) = chord(e) else { return };
            if !valid_key(&key, i, &r.bindings.get_untracked().keys) {
                r.message.set(Some((i,"Shortcut in use or invalid")));
                return;
            }
            r.save(|b| b.keys[i].key = key);
            r.message.set(None);
            r.editing.set(None);
        })
        .child(
            view()
                .rounded(px(9.))
                .overflow_hidden()
                .border_1()
                .border_color(rgb(p.border))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .min_h(px(40.))
                        .px(px(10.))
                        .bg(rgb(p.selected))
                        .child(view().flex_1().child(heading("Function")))
                        .child(view().flex_1().child(heading("Shortcut Key")))
                        .child(
                            view()
                                .w(px(130.))
                                .items_center()
                                .flex_row().justify_center().gap(px(4.))
                                .child(view().flex_1().items_center().child(heading("Global Shortcuts")))
                                .child(view().size(px(13.)).rounded_full().border_1().border_color(rgb(p.muted))
                                .items_center().justify_center()
                                .tooltip(super::buttons::hint("Global shortcuts also work when another app is active."))
                                .child(text("?").text_size(px(10.)).text_color(rgb(p.muted)))),
                        ),
                )
                .children((0..ACTIONS.len()).map(move |i| row(ui, i, picker, devices.get(i).copied()))),
        )

        .child(
            button(32.)
                .min_h(px(32.))
                .justify_center()
                .items_center()
                .on_press(move || {
                    r.save(|b| b.keys = Bindings::default().keys);
                    r.message.set(None)
                })
                .child(
                    text(tr("Reset shortcuts"))
                        .text_size(px(12.))
                        .text_color(rgb(p.text)),
                ),
        )
}

#[test]
fn shortcuts_are_distinct_and_reject_reserved_or_duplicate_keys() {
    let b = Bindings::default();
    for (i, k) in b.keys.iter().enumerate() {
        assert!(valid_key(&k.key, i, &b.keys), "{}", k.key);
    }
    for key in [
        "a",
        "mod+w",
        "mod+q",
        "ctrl+ctrl+s",
        "option+t",
        "alt+wrong",
    ] {
        assert!(!valid_key(key, 0, &b.keys), "{key}");
    }
}

#[test]
fn shortcuts_capture_option_and_keep_device_slots() {
    let mut event = KeyEvent::default();
    event.code = "KeyS".into();
    event.key = "ß".into();
    event.modifiers.alt = true;
    assert_eq!(chord(&event).as_deref(), Some("alt+s"));
    event.modifiers.alt_graph = true;
    assert!(chord(&event).is_none());
    let mut bindings = Bindings::default();
    bindings.devices[2] = Some(987654);
    bindings.keys[1].key = "ctrl+shift+j".into();
    bindings.keys[1].global = true;
    let decoded: Bindings =
        serde_json::from_slice(&serde_json::to_vec(&bindings).unwrap()).unwrap();
    assert!(decoded == bindings);
}
