use super::buttons::{button, hover, pressed};
use super::{Preview, Ui};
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
    view()
        .w(px(1.))
        .h(px(12.))
        .bg(rgb(crate::ui::palette().selected))
}

fn arrow() -> impl IntoElement {
    view()
        .w(px(26.))
        .h(px(36.))
        .items_center()
        .justify_center()
        .child(icon("M6 15l6-6 6 6", false))
}

fn settings(ui: Ui) -> impl IntoElement {
    let on = move || ui.read(|s| s.mirrored());
    popover()
        .placement(Placement::Top)
        .offset(px(4.))
        .trigger(
            view()
                .focusable(true)
                .rounded(px(7.))
                .transition()
                .duration(90.)
                .hover(hover)
                .active(pressed(36.))
                .child(arrow()),
        )
        .child(
            button(160.)
                .w(px(160.))
                .h(px(52.))
                .px(px(16.))
                .flex_row()
                .items_center()
                .justify_between()
                .rounded(px(12.))
                .bg(rgb(crate::ui::palette().selected))
                .on_press(move || ui.update(|s| s.flip()))
                .child(
                    text(crate::ui::tr("Horizontal Flip"))
                        .text_size(px(13.))
                        .text_color(rgb(crate::ui::palette().text)),
                )
                .child(
                    view()
                        .w(px(32.))
                        .h(px(18.))
                        .rounded_full()
                        .bg_linear_to_r()
                        .gradient_from(move || {
                            rgb(if on() {
                                crate::ui::palette().accent_start
                            } else {
                                crate::ui::palette().border
                            })
                        })
                        .gradient_to(move || {
                            rgb(if on() {
                                crate::ui::palette().accent_end
                            } else {
                                crate::ui::palette().border
                            })
                        })
                        .child(
                            view()
                                .absolute()
                                .top(px(2.))
                                .left(move || px(if on() { 16. } else { 2. }))
                                .size(px(14.))
                                .rounded_full()
                                .bg(rgb(crate::ui::palette().text)),
                        ),
                ),
        )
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
    button(35.)
        .w(px(35.))
        .h_full()
        .items_center()
        .justify_center()
        .accessibility_label(super::tr(label))
        .tooltip(super::buttons::hint(label))
        .on_press(move || ui.update(super::Open360::toggle_mic))
        .child(icon(path, !enabled))
}

fn microphone(ui: Ui) -> impl IntoElement {
    let enabled = move || ui.read(super::Open360::mic_enabled);
    view()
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
            button(26.)
                .w(px(26.))
                .h_full()
                .accessibility_label(super::tr("Choose microphone"))
                .tooltip(super::buttons::hint("Choose microphone"))
                .on_press(move || choose_microphone(ui))
                .child(arrow()),
        )
}

pub const WIDTH: f32 = 199.;

pub fn camera_buttons(ui: Ui, host: ElementRef) -> impl IntoElement {
    let camera = view()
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
                .w(px(129.))
                .h(px(36.))
                .rounded(px(10.))
                .bg(rgb(crate::ui::palette().panel))
                .flex_row()
                .items_center()
                .child(
                    button(102.)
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
                        .child(camera)
                        .child(divider())
                        .child(
                            view().w(px(65.)).items_center().child(
                                text(move || {
                                    ui.read(|s| match s.preview() {
                                        Preview::Opening => crate::ui::tr("Opening…"),
                                        Preview::Live(Some((_, height))) => format!("{height}p"),
                                        Preview::Closed | Preview::Live(None) => {
                                            crate::ui::tr("Preview")
                                        }
                                    })
                                })
                                .text_color(rgb(crate::ui::palette().muted))
                                .text_size(px(12.)),
                            ),
                        ),
                )
                .child(divider())
                .child(settings(ui)),
        )
}
