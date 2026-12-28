use super::Ui;
use super::buttons::{button, checkable, fixed_button, hover, press_content, press_fill, switch};
use nsh_base::popover;
use nsh_core::{element::ImageSrc, prelude::*};

fn icon(path: &str, muted: bool) -> impl IntoElement {
    let tint = if muted {
        super::palette().recording
    } else {
        super::palette().muted
    };
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#{tint:06x}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"##
    );
    svg(ImageSrc::svg_markup(&markup)).size(px(16.))
}

fn divider() -> impl IntoElement {
    // Overlay the seam so the two hit areas meet and either hover hides the line.
    view()
        .w(px(0.))
        .h(px(12.))
        .pointer_events(PointerEvents::None)
        .child(
            view()
                .absolute()
                .w(px(1.))
                .h_full()
                .bg(rgb(crate::ui::palette().selected))
                .transition()
                .duration(90.)
                .group_hover(|s| s.opacity(0.)),
        )
}

fn arrow() -> impl IntoElement {
    view()
        .w(px(26.))
        .h(px(36.))
        .items_center()
        .justify_center()
        .child(icon("M6 15l6-6 6 6", false))
}

fn resolution(height: u32) -> String {
    if height == 2160 {
        "4K".into()
    } else {
        format!("{height}p")
    }
}

#[derive(Clone, Copy)]
enum Column {
    Resolution,
    Frame,
}

fn column(ui: Ui, host: ElementRef, column: Column) -> impl IntoElement {
    let p = super::palette();
    let (heading, values) = match column {
        Column::Resolution => ("Resolution", [2160, 1080, 720]),
        Column::Frame => ("Frame", [30, 25, 24]),
    };
    let mut list = view().w(px(96.)).items_center().gap(px(4.)).child(
        text(super::tr(heading))
            .text_size(px(11.))
            .text_color(rgb(p.subtle)),
    );
    for value in values {
        let label = match column {
            Column::Resolution => resolution(value),
            Column::Frame => value.to_string(),
        };
        let choice = move |(height, fps)| match column {
            Column::Resolution => (value, fps),
            Column::Frame => (height, value),
        };
        let selected = move || {
            ui.read(|s| {
                let current = s.preview_format();
                current == choice(current)
            })
        };
        list = list.child(
            button(64.)
                .w(px(64.))
                .h(px(32.))
                .items_center()
                .justify_center()
                .disabled(move || !ui.read(super::Open360::can_change_format))
                .bg(move || rgb(if selected() { p.tinted } else { p.selected }))
                .on_press(move || {
                    if ui.update(|s| s.select_format(choice(s.preview_format()))) {
                        super::view::toggle(ui, host);
                    }
                })
                .child(
                    text(label)
                        .text_size(px(13.))
                        .text_color(move || rgb(if selected() { p.accent } else { p.muted })),
                ),
        );
    }
    list
}

fn settings(ui: Ui, host: ElementRef) -> impl IntoElement {
    let on = move || ui.read(|s| s.mirrored());
    popover()
        .on_open_change(move |event: &nsh_base::PopoverEvent| {
            if matches!(event, nsh_base::PopoverEvent::OpenChange(true, _)) {
                ui.update(super::Open360::request_features);
            }
        })
        .placement(Placement::Top)
        .offset(px(4.))
        .trigger(
            view()
                .focusable(true)
                .rounded_e(px(10.))
                .transition()
                .duration(90.)
                .hover(hover)
                .active(press_fill)
                .group()
                .w(px(93.))
                .h_full()
                .items_center()
                .justify_center()
                .child(
                    press_content(92.)
                        .flex_row()
                        .items_center()
                        .child(
                            view().w(px(66.)).items_center().justify_center().child(
                                text(move || {
                                    ui.read(|s| {
                                        let (height, fps) = s.preview_format();
                                        format!("{}{fps}", resolution(height))
                                    })
                                })
                                .text_size(px(12.))
                                .text_color(rgb(super::palette().muted)),
                            ),
                        )
                        .child(arrow()),
                ),
        )
        .child(
            view()
                .w(px(194.))
                .pt(px(16.))
                .items_center()
                .rounded(px(12.))
                .bg(rgb(super::palette().selected))
                .child(
                    view()
                        .flex_row()
                        .child(column(ui, host, Column::Resolution))
                        .child(
                            view()
                                .w(px(1.))
                                .h(px(120.))
                                .bg(rgb(super::palette().border)),
                        )
                        .child(column(ui, host, Column::Frame)),
                )
                .child(
                    view()
                        .mt(px(10.))
                        .w(px(162.))
                        .h(px(1.))
                        .bg(rgb(super::palette().border)),
                )
                .child(flip_button(ui, on)),
        )
}

fn flip_button(ui: Ui, on: impl Fn() -> bool + Copy + 'static) -> impl IntoElement {
    checkable(AccessibilityRole::Switch, super::tr("Horizontal Flip"), on)
        .disabled(move || !ui.read(super::Open360::can_flip))
        .opacity(move || {
            if ui.read(super::Open360::can_flip) {
                1.0f32
            } else {
                0.45f32
            }
        })
        .w(px(194.))
        .h(px(44.))
        .px(px(16.))
        .flex_row()
        .items_center()
        .justify_between()
        .rounded(px(12.))
        .bg(rgb(crate::ui::palette().selected))
        .on_press(move |_: &()| ui.update(|s| s.flip()))
        .child(
            text(crate::ui::tr("Horizontal Flip"))
                .text_size(px(13.))
                .text_color(rgb(crate::ui::palette().text)),
        )
        .child(switch(on))
}

fn choose_microphone(ui: Ui) {
    use nsh_core::element::desktop::{MenuItem, popup_menu};
    let selected = crate::preferences::get().microphone;
    let devices = crate::camera::microphones();
    let mut items = vec![
        MenuItem::new(super::tr("System default"))
            .checked(selected.is_empty())
            .on_select(move || ui.update(|s| s.select_mic(String::new()))),
    ];
    if !devices.is_empty() {
        items.push(MenuItem::separator());
    }
    for (id, name) in devices {
        items.push(
            MenuItem::new(name)
                .checked(id == selected)
                .on_select(move || ui.update(|s| s.select_mic(id.clone()))),
        );
    }
    drop(popup_menu(items));
}

fn mic_button(ui: Ui, enabled: bool) -> impl IntoElement {
    let (label, path) = if enabled {
        (
            "Mute microphone",
            "M9 6a3 3 0 0 1 6 0v5a3 3 0 0 1-6 0zM5 11a7 7 0 0 0 14 0M12 18v4m-3 0h6",
        )
    } else {
        (
            "Unmute microphone",
            "M3 3l18 18M9 4a3 3 0 0 1 6 2v5M9 9v2a3 3 0 0 0 4 3M5 11a7 7 0 0 0 11 6M19 11l-.5 2M12 18v4m-3 0h6",
        )
    };
    fixed_button()
        .rounded(px(0.))
        .rounded_s(px(10.))
        .w(px(36.))
        .h_full()
        .items_center()
        .justify_center()
        .accessibility_label(super::tr(label))
        .tooltip(super::buttons::hint(label))
        .on_press(move || ui.update(super::Open360::toggle_mic))
        .child(press_content(35.).child({
            #[cfg(windows)]
            {
                view()
                    .items_center()
                    .justify_center()
                    .child(when(
                        move || ui.read(super::Open360::mic_pending),
                        || text("…").text_color(rgb(super::palette().muted)),
                    ))
                    .child(when(
                        move || !ui.read(super::Open360::mic_pending),
                        move || icon(path, !enabled),
                    ))
            }
            #[cfg(target_os = "macos")]
            {
                icon(path, !enabled)
            }
        }))
}

fn microphone(ui: Ui) -> impl IntoElement {
    let enabled = move || ui.read(super::Open360::mic_enabled);
    view()
        .group()
        .w(px(62.))
        .h(px(36.))
        .rounded(px(10.))
        .bg(rgb(super::palette().panel))
        .flex_row()
        .items_center()
        .child(when(enabled, move || mic_button(ui, true)))
        .child(when(move || !enabled(), move || mic_button(ui, false)))
        .child(divider())
        .child(
            fixed_button()
                .rounded(px(0.))
                .rounded_e(px(10.))
                .w(px(26.))
                .h_full()
                .accessibility_label(super::tr("Choose microphone"))
                .tooltip(super::buttons::hint("Choose microphone"))
                .on_press(move || choose_microphone(ui))
                .child(press_content(26.).child(arrow())),
        )
}

pub const WIDTH: f32 = 199.;

pub fn camera_buttons(ui: Ui, host: ElementRef) -> impl IntoElement {
    let camera = press_content(36.)
        .size(px(36.))
        .items_center()
        .justify_center()
        .child(when(
            move || ui.read(|s| s.preview().is_live()),
            || {
                icon(
                    "M4 4h11q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2M17 9l5-3v12l-5-3M6 8h1",
                    false,
                )
            },
        ))
        .child(when(
            move || ui.read(|s| !s.preview().is_live()),
            || {
                icon(
                    "M3 3l18 18M8 4h7q2 0 2 2v7M17 9l5-3v12M2 7v11q0 2 2 2h12",
                    true,
                )
            },
        ));
    view()
        .w(px(WIDTH))
        .h(px(36.))
        .flex_row()
        .gap(px(8.))
        .child(microphone(ui))
        .child(
            view()
                .group()
                .w(px(129.))
                .h(px(36.))
                .rounded(px(10.))
                .bg(rgb(crate::ui::palette().panel))
                .flex_row()
                .items_center()
                .child(
                    fixed_button()
                        .rounded(px(0.))
                        .rounded_s(px(10.))
                        .w(px(36.))
                        .h_full()
                        .flex_row()
                        .items_center()
                        .accessibility_label(move || {
                            ui.read(|s| {
                                if s.preview().is_live() {
                                    Some(crate::ui::tr("Stop preview").into())
                                } else {
                                    Some(crate::ui::tr("Start preview").into())
                                }
                            })
                        })
                        .on_press(move || super::view::toggle(ui, host))
                        .child(camera),
                )
                .child(divider())
                .child(settings(ui, host)),
        )
}
