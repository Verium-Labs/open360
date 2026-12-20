use super::buttons::{button, hover, pressed};
use super::{Preview, Ui};
use nsh_base::popover;
use nsh_core::{element::ImageSrc, prelude::*};

fn icon(path: &str, muted: bool) -> impl IntoElement {
    let tint = if muted { "#ff2828" } else { "#c7c9cb" };
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="{tint}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"#
    );
    svg(ImageSrc::svg_markup(&markup)).size(px(16.))
}

fn divider() -> impl IntoElement {
    view().w(px(1.)).h(px(12.)).bg(rgb(0x36393c))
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
                .bg(rgb(0x36393c))
                .on_press(move || ui.update(|s| s.flip()))
                .child(
                    text("Horizontal Flip")
                        .text_size(px(13.))
                        .text_color(rgb(0xffffff)),
                )
                .child(
                    view()
                        .w(px(32.))
                        .h(px(18.))
                        .rounded_full()
                        .bg_linear_to_r()
                        .gradient_from(move || rgb(if on() { 0x02dfbc } else { 0x525558 }))
                        .gradient_to(move || rgb(if on() { 0x23e66a } else { 0x525558 }))
                        .child(
                            view()
                                .absolute()
                                .top(px(2.))
                                .left(move || px(if on() { 16. } else { 2. }))
                                .size(px(14.))
                                .rounded_full()
                                .bg(rgb(0xffffff)),
                        ),
                ),
        )
}

pub const WIDTH: f32 = 199.;

pub fn camera_buttons(ui: Ui, host: ElementRef) -> impl IntoElement {
    let muted_mic = "M4 4l16 16M9 4a4 4 0 0 1 7 2v5M8 8v3a4 4 0 0 0 6 3M5 11a7 7 0 0 0 11 6M19 11l-.5 2M12 18v4m-3 0h6";
    let mic = view()
        .w(px(62.))
        .h(px(36.))
        .rounded(px(10.))
        .bg(rgb(0x24282b))
        .flex_row()
        .items_center()
        .pointer_events(PointerEvents::None)
        .child(
            view()
                .w(px(35.))
                .items_center()
                .child(icon(muted_mic, true)),
        )
        .child(divider())
        .child(arrow());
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
        .child(mic)
        .child(
            view()
                .w(px(129.))
                .h(px(36.))
                .rounded(px(10.))
                .bg(rgb(0x24282b))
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
                                    Some("Stop preview".into())
                                } else {
                                    Some("Start preview".into())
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
                                        Preview::Opening => "Opening…".to_string(),
                                        Preview::Live(Some((_, height))) => format!("{height}p"),
                                        Preview::Closed | Preview::Live(None) => {
                                            "Preview".to_string()
                                        }
                                    })
                                })
                                .text_color(rgb(0xc7c9cb))
                                .text_size(px(12.)),
                            ),
                        ),
                )
                .child(divider())
                .child(settings(ui)),
        )
}
