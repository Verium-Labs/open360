use nsh_core::{element::ImageSrc, prelude::*};

const CIRCLE: u32 = 0x24282b;
use super::{Ui, buttons::button};
use crate::camera::Mode;
mod composition;

const SIZE: f32 = 50.;
const GAP: f32 = 12.;
pub const WIDTH: f32 = 4. * SIZE + 3. * GAP;

fn toggle(ui: Ui, mode: Mode) {
    if ui.update(|s| s.toggle_mode(mode)) {
        ui.owner.run(|| {
            set_timeout(std::time::Duration::from_millis(1700), move || {
                ui.update(super::Open360::verify_mode)
            })
        });
    }
}

const FRAME: &str =
    r#"<path d="M3 8V5q0-2 2-2h3 M16 3h3q2 0 2 2v3 M21 16v3q0 2-2 2h-3 M8 21H5q-2 0-2-2v-3"/>"#;

fn icon(body: &str, size: f32) -> impl IntoElement {
    let source = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#afb1b4" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"##
    );
    svg(ImageSrc::svg_markup(&source)).size(px(size))
}

pub fn modes(ui: Ui) -> impl IntoElement {
    mode_row(ui, false)
}

pub fn mode_row(ui: Ui, compact: bool) -> impl IntoElement {
    let size = if compact { 40. } else { SIZE };
    let background = if compact { 0x171a1d } else { CIRCLE };
    let tracking = r##"<circle cx="12" cy="9" r="2.5" fill="#afb1b4" stroke="none"/><path d="M7 17v-2c0-4 10-4 10 0v2Z" fill="#afb1b4" stroke="none"/>"##;
    let board = r##"<rect x="6" y="7.5" width="12" height="9" rx="1.5" fill="#afb1b4" stroke="none"/><path d="M9 13l1.5-2 2.5 2 2-2.5" stroke="#24282b"/>"##;
    let overhead = r##"<path d="M8 3h8v2H8zM11 5h2v1h-2zM11 6.5h2a2 2 0 0 1 2 2v4a3 3 0 0 1-6 0v-4a2 2 0 0 1 2-2" stroke="none" fill="#afb1b4"/><circle cx="12" cy="9.5" r="1" stroke="none" fill="#24282b"/><path d="M9 16l-3 3m9-3 3 3" stroke-dasharray="1 2"/><path d="M5 21h14"/>"##;
    let desk = r##"<defs><linearGradient id="light" x1="0" x2="0" y1="0" y2="1"><stop stop-color="#afb1b4"/><stop offset="1" stop-color="#afb1b4" stop-opacity="0"/></linearGradient></defs><path d="M9 14l6-1 6 8H5z" fill="url(#light)" stroke="none"/><g transform="rotate(-12 11 8)" fill="#afb1b4" stroke="none"><rect x="6" y="2" width="9" height="8" rx="2"/><path d="M8 9h5l2 4H7z"/></g><path d="M3 21h18"/>"##;
    let open = signal(false);
    let anchor = element_ref();
    view()
        .flex_row()
        .gap(px(if compact { 8. } else { GAP }))
        .children(
            [
                (Mode::Tracking, "AI Tracking", tracking),
                (Mode::Whiteboard, "Whiteboard", board),
                (Mode::Overhead, "Overhead", overhead),
                (Mode::DeskView, "DeskView", desk),
            ]
            .map(|(mode, title, shape)| {
                let frame = if matches!(mode, Mode::Tracking | Mode::Whiteboard) {
                    FRAME
                } else {
                    ""
                };
                let selected = move || ui.read(|s| s.mode == Some(mode));
                let help = if mode == Mode::Tracking {
                    "AI Tracking · Right-click for framing"
                } else {
                    title
                };
                let control = button(size)
                    .size(px(size))
                    .rounded(px(if compact { 8. } else { size / 2. }))
                    .bg(rgb(background))
                    .border_2()
                    .border_color(move || rgb(if selected() { 0x00e897 } else { background }))
                    .items_center()
                    .justify_center()
                    .accessibility_label(move || Some(title.into()))
                    .tooltip(super::buttons::hint(help))
                    .on_context_menu(move |_: &ContextMenuEvent| {
                        if mode == Mode::Tracking {
                            open.set(true);
                        }
                    })
                    .on_press(move || {
                        toggle(ui, mode);
                    })
                    .child(icon(&format!("{frame}{shape}"), 24.));
                if mode == Mode::Tracking {
                    view()
                        .size(px(size))
                        .element_ref(&anchor)
                        .child(control)
                        .child(composition::popover(ui, anchor, open))
                        .into_element()
                } else {
                    control.into_element()
                }
            }),
        )
}

pub fn tools() -> impl IntoElement {
    let filters = r##"<path d="M4 5v13m5-15v18m5-10v8m5-8v5"/><path d="M19 1q0 5-5 5 5 0 5 5 0-5 5-5-5 0-5-5" fill="#afb1b4" stroke="none"/>"##;
    let photo = r##"<rect x="3" y="3" width="17" height="17" rx="4" stroke-dasharray="2 3"/><path d="M9 13h3l1-2h4l1 2h3v8H9z" fill="#afb1b4" stroke="none"/><circle cx="15" cy="17" r="2" stroke="#24282b"/>"##;
    let video = r##"<rect x="3" y="3" width="17" height="17" rx="4" stroke-dasharray="2 3"/><path d="M9 12h8v3l5-3v9l-5-3v3H9z" fill="#afb1b4" stroke="none"/>"##;
    let captions = r#"<path d="M4 3h16q2 0 2 2v11q0 2-2 2H10l-6 4v-4q-2 0-2-2V5q0-2 2-2zM6 7h6m-3 0v7m5-5h4m-2 0v5"/>"#;
    view()
        .flex_row()
        .gap(px(12.))
        .pointer_events(PointerEvents::None)
        .children(
            [filters, photo, video, captions]
                .into_iter()
                .enumerate()
                .map(|(i, shape)| {
                    view()
                        .w(px(if i == 0 { 62. } else { 36. }))
                        .h(px(36.))
                        .rounded(px(10.))
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .bg(rgb(CIRCLE))
                        .child(
                            view()
                                .opacity(if matches!(i, 1 | 2) { 0.65 } else { 1. })
                                .child(icon(shape, 16.)),
                        )
                        .child(when(
                            move || i == 0,
                            || {
                                view()
                                    .flex_row()
                                    .items_center()
                                    .child(view().w(px(1.)).h(px(12.)).mx(px(7.)).bg(rgb(0x36393c)))
                                    .child(icon(r#"<path d="M2 16l10-9 10 9"/>"#, 12.))
                            },
                        ))
                }),
        )
}
