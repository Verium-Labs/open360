use super::buttons::button;
use super::{Open360, Ui, photos};
use crate::presets::MAX_NAME_CHARS;
use nsh_base::input;
use nsh_core::{
    element::desktop::{MenuItem, popup_menu},
    prelude::*,
};

const MINT: u32 = 0x00e897;
const MUTED: u32 = 0x878a8e;
const LIGHT: u32 = 0xffffff;
const SURFACE: u32 = 0x36393c;
const RED: u32 = 0xff9898;

fn menu(ui: Ui, i: usize) {
    let (connected, live, photo) = ui.read(|s| {
        (
            s.has_camera() || s.demo(),
            s.preview().is_live(),
            s.presets()[i].thumbnail.is_some(),
        )
    });
    let mut items = vec![
        MenuItem::new("Apply preset")
            .disabled(!connected)
            .on_select(move || ui.update(|s| s.recall(i))),
        MenuItem::new("Rename").on_select(move || ui.update(|s| s.rename(i))),
        MenuItem::new("Update from camera")
            .disabled(!connected)
            .on_select(move || ui.update(|s| s.update_camera(i))),
        MenuItem::separator(),
        MenuItem::new("Use preview frame")
            .disabled(!live)
            .on_select(move || {
                ui.update(|s| {
                    if let Some(pic) = s.snapshot().and_then(photos::shrink) {
                        s.assign(i, Some(pic))
                    } else {
                        s.status = "No preview frame available. Try again.".into()
                    }
                })
            }),
        MenuItem::new("Choose image").on_select(move || photos::choose(ui, i)),
    ];
    if photo {
        items.push(
            MenuItem::new("Remove image").on_select(move || ui.update(|s| s.assign(i, None))),
        );
    }
    items.push(MenuItem::separator());
    items
        .push(MenuItem::new("Delete preset").on_select(move || ui.update(|s| s.request_delete(i))));
    drop(popup_menu(items));
}

fn action(label: &'static str, color: u32, callback: impl Fn() + 'static) -> impl IntoElement {
    button(20. + label.len() as f32 * 7.)
        .px(px(10.))
        .h(px(26.))
        .rounded(px(7.))
        .justify_center()
        .items_center()
        .bg(rgb(SURFACE))
        .on_press(callback)
        .child(text(label).text_color(rgb(color)).text_size(px(13.)))
}

fn edit(ui: Ui) -> impl IntoElement {
    view()
        .gap(px(8.))
        .child(
            input()
                .w_full()
                .h(px(34.))
                .px(px(10.))
                .bg(rgb(SURFACE))
                .rounded(px(7.))
                .text_size(px(14.))
                .text_color(rgb(LIGHT))
                .placeholder("Preset name…")
                .auto_focus(true)
                .max_length(MAX_NAME_CHARS as u32)
                .value(move || ui.read(|s| s.editing_name().unwrap_or_default().to_owned()))
                .on_change(move |name: &str| ui.update(|s| s.change_name(name)))
                .on_submit(move |_: &str| ui.update(Open360::save)),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.))
                .child(action("Save", MINT, move || ui.update(Open360::save)))
                .child(action("Cancel", LIGHT, move || ui.update(Open360::cancel))),
        )
}

fn tile(ui: Ui, i: usize) -> impl IntoElement {
    let selected = move || ui.read(|s| s.selected() == Some(i));
    let thumb = move || ui.thumbnail(i);
    let thumbnail = view()
        .size(px(49.))
        .bg(rgb(0x173b38))
        .rounded(px(10.))
        .overflow_hidden()
        .border_1()
        .border_color(move || rgb(if selected() { MINT } else { 0x30504e }))
        .items_center()
        .justify_center()
        .child(when(
            move || thumb().is_none(),
            move || {
                text((i + 1).to_string())
                    .text_size(px(23.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || rgb(if selected() { MINT } else { 0xbce0d9 }))
            },
        ))
        .child(when(
            move || thumb().is_some(),
            move || {
                image(move || thumb().unwrap_or_else(|| "".into()))
                    .size_full()
                    .rounded(px(9.))
            },
        ));
    button(68.)
        .w(px(57.))
        .flex_none()
        .gap(px(4.))
        .items_center()
        .on_press(move || ui.update(|s| s.recall(i)))
        .on_context_menu(move |_: &ContextMenuEvent| menu(ui, i))
        .child(thumbnail)
        .child(
            text(move || {
                ui.read(|s| {
                    s.presets()
                        .get(i)
                        .map(|p| p.name.clone())
                        .unwrap_or_default()
                })
            })
            .text_color(move || rgb(if selected() { LIGHT } else { MUTED }))
            .text_size(px(12.))
            .truncate()
            .text_center()
            .w_full(),
        )
}

pub fn scenes(ui: Ui) -> impl IntoElement {
    let removing = move || ui.read(|s| s.removing());
    let editing = move || ui.read(|s| s.editing_name().is_some());
    let normal = move || !editing() && !removing();
    let help = "Use + to save a scene. Click to apply or right-click for more options.";
    let heading = view()
        .flex_row()
        .items_center()
        .h(px(24.))
        .gap(px(5.))
        .child(
            text("Scene presets")
                .text_size(px(14.))
                .text_color(rgb(LIGHT)),
        )
        .child(
            button(11.)
                .size(px(11.))
                .rounded_full()
                .border_1()
                .border_color(rgb(0x9ba5ad))
                .items_center()
                .justify_center()
                .accessibility_label("Scene preset help")
                .tooltip(super::buttons::hint(help))
                .on_press(move || ui.update(|s| s.status = help.into()))
                .child(text("?").text_size(px(9.)).text_color(rgb(0xb9c0c6))),
        )
        .child(view().flex_1())
        .child(when(normal, move || {
            button(20.)
                .size(px(20.))
                .items_center()
                .justify_center()
                .accessibility_label("Add scene")
                .tooltip(super::buttons::hint("Add scene"))
                .on_press(move || ui.update(Open360::start_new))
                .child(view().w(px(13.)).h(px(1.)).bg(rgb(MUTED)))
                .child(view().absolute().h(px(13.)).w(px(1.)).bg(rgb(MUTED)))
        }));
    let confirm = move || {
        view()
            .gap(px(8.))
            .child(
                text(move || {
                    ui.read(|s| {
                        format!(
                            "Delete “{}”?",
                            s.selected()
                                .and_then(|i| s.presets().get(i))
                                .map(|p| p.name.as_str())
                                .unwrap_or_default()
                        )
                    })
                })
                .truncate()
                .text_color(rgb(LIGHT)),
            )
            .child(
                view()
                    .flex_row()
                    .gap(px(8.))
                    .child(action("Confirm delete", RED, move || {
                        ui.update(Open360::delete_selected)
                    }))
                    .child(action("Cancel", LIGHT, move || ui.update(Open360::cancel))),
            )
    };
    let tiles = move || {
        scroll().horizontal().h(px(74.)).scrollbar(false).child(
            view().flex_row().gap(px(4.)).child(each(
                move || ui.read(|s| (0..s.presets().len()).collect::<Vec<_>>()),
                |i| *i,
                move |id, _| tile(ui, id.get_untracked()),
            )),
        )
    };
    view()
        .flex_none()
        .h(px(154.))
        .bg(rgb(0x222528))
        .border_b_1()
        .border_b_color(rgb(0x333638))
        .pt(px(24.))
        .gap(px(10.))
        .child(view().px(px(24.)).child(heading))
        .child(when(editing, move || view().px(px(24.)).child(edit(ui))))
        .child(when(removing, move || view().px(px(24.)).child(confirm())))
        .child(when(
            move || !editing() && !removing() && ui.read(|s| s.presets().is_empty()),
            || {
                text("Use + to save this view and image.")
                    .mx(px(24.))
                    .text_color(rgb(MUTED))
                    .text_size(px(13.))
            },
        ))
        .child(when(
            move || !editing() && !removing() && ui.read(|s| !s.presets().is_empty()),
            move || view().px(px(20.)).child(tiles()),
        ))
}
