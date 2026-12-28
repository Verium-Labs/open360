use super::{Ui, buttons::button, palette, style, tr};
use crate::i18n::LANGUAGES;
use crate::preferences::{self, StickStyle, Theme};
use nsh_core::{
    desktop::WindowAttributes,
    element::{ImageSrc, desktop},
    file_dialog::OpenDialog,
    prelude::*,
};

const GEAR: &str = "M12 2l9 5v10l-9 5-9-5V7z M16 12a4 4 0 1 1-8 0 4 4 0 1 1 8 0";
const VIDEO: &str = "M4 5h11q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2M17 9l5-3v12l-5-3M6 9h1";
const KEYS: &str = "M4 5h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2M6 10h1m4 0h1m4 0h1M8 15h8";
const FOLDER: &str = "M2 6q0-2 2-2h5l3 3h8q2 0 2 2v9q0 2-2 2H4q-2 0-2-2z";
const DOWN: &str = "M6 9l6 6 6-6";

fn icon(path: &str, size: f32) -> impl IntoElement {
    let line = palette().muted;
    let svg_text = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#{line:06x}" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"##
    );
    svg(ImageSrc::svg_markup(&svg_text))
        .size(px(size))
        .flex_none()
}

pub fn show(ui: Ui) {
    if let Some(win) = ui.settings_window.get() {
        win.show();
        win.focus();
    } else {
        ui.settings_open.set(true);
    }
}

pub fn launcher(ui: Ui) -> impl IntoElement {
    button(32.)
        .size(px(32.))
        .items_center()
        .justify_center()
        .accessibility_label(tr("Settings"))
        .tooltip(super::buttons::hint("Settings"))
        .on_press(move || show(ui))
        .child(icon(GEAR, 18.))
}

pub fn window(ui: Ui) -> impl IntoElement {
    let mut attrs = WindowAttributes::default();
    let mut bar = nsh_core::desktop::TitleBarOptions::default();
    bar.style = nsh_core::desktop::TitleBarStyle::Hidden;
    bar.height = Some(px(46.));
    attrs.title_bar = Some(bar);
    attrs.min_size = Some(Some(nsh_core::Size::new(px(790.), px(480.))));
    desktop::window()
        .id("settings")
        .title(move || {
            ui.style.get();
            tr("Settings")
        })
        .default_size(nsh_core::Size::new(px(840.), px(580.)))
        .attributes(attrs)
        .open(ui.settings_open)
        .on_open_change(move |e| {
            if !e.open {
                ui.update(super::Open360::stop_input);
                ui.settings_window.replace(None);
            }
            ui.settings_open.set(e.open);
        })
        .content(move || {
            let win = desktop::current_window();
            ui.settings_window.replace(Some(win.clone()));
            win.on_focus_change(move |focused| {
                if focused {
                    ui.update(super::Open360::request_refresh);
                } else {
                    ui.update(super::Open360::stop_input);
                }
            });
            on_key("mod+w", move |_| win.close());
            let tab = signal(0usize);
            dynamic(move || {
                ui.style.get();
                dark();
                let index = tab.get();
                untracked(|| content(ui, tab, index))
            })
        })
}

fn content(ui: Ui, tab: Signal<usize>, index: usize) -> impl IntoElement {
    let p = palette();
    let nav = view().w(px(184.)).gap(px(2.)).children(
        [("General", GEAR), ("Camera", VIDEO), ("Hotkeys", KEYS)]
            .into_iter()
            .enumerate()
            .map(move |(i, (key, symbol))| {
                button(184.)
                    .h(px(44.))
                    .rounded(px(11.))
                    .px(px(13.))
                    .gap(px(11.))
                    .flex_row()
                    .items_center()
                    .bg(rgb(if i == index { p.control } else { p.panel }))
                    .on_press(move || {
                        ui.update(super::Open360::stop_input);
                        tab.set(i);
                    })
                    .child(icon(symbol, 19.))
                    .child(
                        text(tr(key))
                            .text_color(rgb(if i == index { p.text } else { p.muted }))
                            .text_size(px(14.)),
                    )
            }),
    );
    let body = view().px(px(24.)).py(px(28.));
    let body = match index {
        1 => body.child(super::camera_settings::pane(ui)),
        2 => body.child(super::hotkeys::pane(ui)),
        _ => body.child(general(ui)),
    };
    view()
        .direction(style::direction())
        .flex_1()
        .bg(rgb(p.panel))
        .child(
            view()
                .window_drag(true)
                .h(px(46.))
                .flex_none()
                .border_b_1()
                .border_b_color(rgb(p.border))
                .items_center()
                .justify_center()
                .child(
                    text(tr("Settings"))
                        .text_color(rgb(p.text))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(16.)),
                ),
        )
        .child(
            view()
                .flex_1()
                .flex_row()
                .child(view().p(px(16.)).child(nav))
                .child(scroll().flex_1().child(body)),
        )
}

fn heading(key: &str) -> impl IntoElement {
    text(tr(key))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(palette().text))
        .text_size(px(14.))
}

fn field(
    key: &'static str,
    value: String,
    symbol: &str,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    let p = palette();
    view().gap(px(10.)).child(heading(key)).child(
        button(400.)
            .h(px(37.))
            .border_1()
            .border_color(rgb(p.border))
            .rounded(px(8.))
            .flex_row()
            .items_center()
            .px(px(12.))
            .gap(px(8.))
            .accessibility_label(tr(key))
            .on_press(action)
            .child(
                text(value)
                    .text_size(px(13.))
                    .text_color(rgb(p.text))
                    .flex_1()
                    .truncate(),
            )
            .child(icon(symbol, 16.)),
    )
}

fn folder(key: &'static str, photo: bool, revision: Signal<u64>) -> impl IntoElement {
    let prefs = preferences::get();
    let path = if photo {
        prefs.screenshots
    } else {
        prefs.recordings
    };
    field(key, path.display().to_string(), FOLDER, move || {
        let picker = nsh_core::element::pick_paths(
            OpenDialog::folders().title(tr(key)).directory(path.clone()),
        );
        drop(spawn(async move {
            if let Ok(Some(mut paths)) = picker.await
                && let Some(path) = paths.pop()
            {
                preferences::update(|p| {
                    if photo {
                        p.screenshots = path
                    } else {
                        p.recordings = path
                    }
                });
                revision.update(|n| *n += 1);
            }
        }));
    })
}

fn general(ui: Ui) -> impl IntoElement {
    let revision = signal(0u64);
    let prefs = preferences::get();
    let language = LANGUAGES
        .iter()
        .find(|(code, _)| *code == prefs.language)
        .unwrap_or(&LANGUAGES[0])
        .1;
    let body = view()
        .gap(px(25.))
        .child(
            view().gap(px(12.)).child(heading("Appearance")).child(
                view().flex_row().gap(px(12.)).children(
                    [
                        (Theme::Dark, "Dark"),
                        (Theme::Light, "Light"),
                        (Theme::Auto, "Auto"),
                    ]
                    .map(|(theme, label)| {
                        let p = palette();
                        let selected = prefs.theme == theme;
                        const WIDTH: f32 = 125.;
                        nsh_base::button()
                            .group()
                            .w(px(WIDTH))
                            .items_center()
                            .gap(px(7.))
                            .accessibility_label(tr(label))
                            .on_press(move || {
                                preferences::update(|p| p.theme = theme);
                                ui.style.update(|n| *n += 1);
                            })
                            .child(
                                view()
                                    .w_full()
                                    .h(px(94.))
                                    .transition()
                                    .duration(90.)
                                    .group_active(|s| s.scale(super::buttons::press_scale(WIDTH)))
                                    .direction(nsh_core::element::LayoutDirection::Ltr)
                                    .flex_row()
                                    .rounded(px(10.))
                                    .overflow_hidden()
                                    .border_2()
                                    .border_color(rgb(if selected { p.accent } else { p.panel }))
                                    .children([false, true].map(|right| {
                                        let light = theme == Theme::Light
                                            || (theme == Theme::Auto && right);
                                        let sample = if light { style::LIGHT } else { style::DARK };
                                        let outer = view().flex_1().py(px(14.)).bg(rgb(if light {
                                            0xdde4ef
                                        } else {
                                            0x364358
                                        }));
                                        let inner =
                                            view().flex_1().bg(rgb(sample.background)).py(px(5.));
                                        if right {
                                            outer.pr(px(14.)).child(
                                                inner
                                                    .rounded_r(px(4.))
                                                    .flex_row()
                                                    .child(view().flex_1().bg(rgb(sample.panel)))
                                                    .child(
                                                        view()
                                                            .w(px(21.))
                                                            .bg(rgb(sample.panel))
                                                            .ml(px(4.)),
                                                    ),
                                            )
                                        } else {
                                            outer.pl(px(14.)).child(
                                                inner
                                                    .rounded_l(px(4.))
                                                    .pl(px(5.))
                                                    .child(view().flex_1().bg(rgb(sample.panel))),
                                            )
                                        }
                                    }))
                                    .child(super::buttons::tile_overlay(8.)),
                            )
                            .child(
                                text(tr(label))
                                    .text_size(px(13.))
                                    .text_color(rgb(if selected { p.text } else { p.muted })),
                            )
                    }),
                ),
            ),
        )
        .child(field(
            "Joystick style",
            tr(match prefs.stick_style {
                StickStyle::Matte => "Matte thumbstick",
                StickStyle::Soft => "Soft puck",
            }),
            DOWN,
            move || {
                drop(desktop::popup_menu(
                    [
                        (StickStyle::Matte, "Matte thumbstick"),
                        (StickStyle::Soft, "Soft puck"),
                    ]
                    .map(|(style, label)| {
                        desktop::MenuItem::new(tr(label))
                            .checked(style == prefs.stick_style)
                            .on_select(move || {
                                preferences::update(|p| p.stick_style = style);
                                ui.style.update(|n| *n += 1);
                            })
                    })
                    .to_vec(),
                ));
            },
        ))
        .child(field("Language", language.into(), DOWN, move || {
            drop(desktop::popup_menu(
                LANGUAGES
                    .map(|(code, name)| {
                        desktop::MenuItem::new(name)
                            .checked(name == language)
                            .on_select(move || {
                                preferences::update(|p| p.language = code.into());
                                ui.style.update(|n| *n += 1);
                            })
                    })
                    .to_vec(),
            ));
        }))
        .child(dynamic(move || {
            revision.get();
            view()
                .gap(px(25.))
                .child(folder("Screenshot Save Location", true, revision))
                .child(folder("Recording Save Location", false, revision))
                .child(field(
                    "Recording Format",
                    preferences::get().format,
                    DOWN,
                    move || {
                        let formats = if cfg!(windows) {
                            vec!["mp4"]
                        } else {
                            vec!["mp4", "mov"]
                        };
                        drop(desktop::popup_menu(
                            formats
                                .into_iter()
                                .map(|fmt| {
                                    desktop::MenuItem::new(fmt)
                                        .checked(preferences::get().format == fmt)
                                        .on_select(move || {
                                            preferences::update(|p| p.format = fmt.into());
                                            revision.update(|n| *n += 1);
                                        })
                                })
                                .collect::<Vec<_>>(),
                        ));
                    },
                ))
        }))
        .child(heading(concat!("Open360 Link ", env!("CARGO_PKG_VERSION"))));
    #[cfg(updater)]
    if crate::updates::ready() {
        use crate::updates;
        return body.child(dynamic(move || {
            revision.get();
            let p = palette();
            view().gap(px(12.)).children(
                [
                    ("Check for Updates…", false),
                    ("Automatically check for updates", true),
                ]
                .map(|(key, toggle)| {
                    let label = tr(key);
                    let value = if toggle && updates::automatic() {
                        format!("✓  {label}")
                    } else {
                        label
                    };
                    button(400.)
                        .h(px(37.))
                        .rounded(px(8.))
                        .bg(rgb(p.control))
                        .accessibility_label(value.clone())
                        .on_press(move || {
                            if toggle {
                                updates::toggle();
                                revision.update(|n| *n += 1);
                            } else {
                                updates::check();
                            }
                        })
                        .child(text(value).text_size(px(13.)).text_color(rgb(p.text)))
                }),
            )
        }));
    }
    body
}
