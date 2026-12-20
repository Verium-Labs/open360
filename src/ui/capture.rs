use super::{
    Open360, Ui,
    buttons::{button, hint},
    modes::icon,
    palette, tr,
};
use nsh_core::prelude::*;
use std::time::Duration;

fn timestamp(seconds: u64) -> String {
    let minutes = seconds / 60;
    format!("{minutes:02}:{:02}", seconds % 60)
}

fn action(ui: Ui, label: &'static str, shape: &str, handler: fn(&mut Open360)) -> impl IntoElement {
    button(36.)
        .size(px(36.))
        .rounded(px(9.))
        .items_center()
        .justify_center()
        .bg(rgb(palette().panel))
        .tooltip(hint(label))
        .accessibility_label(tr(label))
        .on_press(move || ui.update(handler))
        .child(icon(shape, 18.))
}

fn active(ui: Ui) -> impl IntoElement {
    let p = palette();
    let elapsed = signal(ui.read(Open360::elapsed_seconds));
    // The timer is owned by this branch. Pauses and remounts use the recorder's clock.
    set_interval(Duration::from_millis(200), move || {
        elapsed.set(ui.read(Open360::elapsed_seconds))
    });
    let paused = move || ui.read(Open360::paused);
    let pause = move |resume: bool| {
        let label = if resume {
            "Resume recording"
        } else {
            "Pause recording"
        };
        let shape = if resume {
            r##"<path d="M6 4l13 8-13 8z" fill="#afb1b4" stroke="none"/>"##
        } else {
            r##"<path d="M6 4h4v16H6zM15 4h4v16h-4z" fill="#afb1b4" stroke="none"/>"##
        };
        button(74.)
            .disabled(move || !ui.read(Open360::can_pause))
            .opacity(move || {
                if ui.read(Open360::can_pause) {
                    1.0f32
                } else {
                    0.45f32
                }
            })
            .w(px(74.))
            .h_full()
            .rounded(px(0.))
            .bg(rgb(p.control))
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(5.))
            .accessibility_label(tr(label))
            .tooltip(hint(label))
            .on_press(move || ui.update(Open360::toggle_pause))
            .child(icon(shape, 17.))
            .child(
                text(move || timestamp(elapsed.get()))
                    .text_color(rgb(p.muted))
                    .text_size(px(12.)),
            )
    };
    view()
        .w(px(110.))
        .h(px(36.))
        .rounded(px(9.))
        .overflow_hidden()
        .flex_row()
        .items_center()
        .bg(rgb(p.panel))
        .child(when(paused, move || pause(true)))
        .child(when(move || !paused(), move || pause(false)))
        .child(
            button(36.)
                .size(px(36.))
                .justify_center()
                .items_center()
                .tooltip(hint("Stop recording"))
                .accessibility_label(tr("Stop recording"))
                .on_press(move || ui.update(Open360::toggle_recording))
                .child(
                    view()
                        .size(px(14.))
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(p.recording))
                        .items_center()
                        .justify_center()
                        .child(view().size(px(5.)).bg(rgb(p.recording))),
                ),
        )
}

pub(super) fn tools(ui: Ui) -> impl IntoElement {
    let captions = r#"<path d="M4 3h16q2 0 2 2v11q0 2-2 2H10l-6 4v-4q-2 0-2-2V5q0-2 2-2zM6 7h6m-3 0v7m5-5h4m-2 0v5"/>"#;
    let photo = r##"<rect x="3" y="3" width="17" height="17" rx="4" stroke-dasharray="2 3"/><path d="M9 13h3l1-2h4l1 2h3v8H9z" fill="#afb1b4" stroke="none"/><circle cx="15" cy="17" r="2" stroke="#24282b"/>"##;
    let video = r##"<rect x="3" y="3" width="17" height="17" rx="4" stroke-dasharray="2 3"/><path d="M9 12h8v3l5-3v9l-5-3v3H9z" fill="#afb1b4" stroke="none"/>"##;
    let p = palette();
    let recording = move || ui.read(Open360::recording);
    view()
        .flex_row()
        .gap(px(8.))
        .items_center()
        .child(action(ui, "Take screenshot", photo, Open360::screenshot))
        .child(when(
            move || !recording(),
            move || action(ui, "Start recording", video, Open360::toggle_recording),
        ))
        .child(when(recording, move || active(ui)))
        .child(
            view()
                .size(px(36.))
                .rounded(px(9.))
                .bg(rgb(p.panel))
                .items_center()
                .justify_center()
                .child(icon(captions, 16.)),
        )
}

#[test]
fn timer_keeps_minutes_after_an_hour() {
    assert_eq!(timestamp(0), "00:00");
    assert_eq!(timestamp(21), "00:21");
    assert_eq!(timestamp(3601), "60:01");
}
