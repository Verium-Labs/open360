use crate::{Open360, Ui, camera::Camera, photos};
use nsh_base::{button, input};
use nsh_core::{
    element::desktop::{MenuItem, popup_menu},
    prelude::*,
};

const MINT: u32 = 0x00e897;
const MUTED: u32 = 0x878a8e;
const LIGHT: u32 = 0xffffff;
const SURFACE: u32 = 0x36393c;
const RED: u32 = 0xff9898;

fn cancel(s: &mut Open360) {
    s.edit = None;
    s.renaming = false;
    s.remove = false;
}

fn start_new(s: &mut Open360) {
    if s.presets.len() >= 12 {
        s.status = "12 preset limit".into()
    } else if !s.ok.iter().any(|ok| *ok) {
        s.status = "Connect the camera first".into()
    } else {
        cancel(s);
        s.selected = None;
        s.edit = Some(String::new());
    }
}

fn menu(ui: Ui, i: usize) {
    let (connected, live, photo) = ui.read(|s| {
        (
            s.cam.is_some() || s.demo,
            s.preview,
            s.presets[i].2.is_some(),
        )
    });
    let mut items = vec![
        MenuItem::new("Apply preset")
            .disabled(!connected)
            .on_select(move || ui.update(|s| s.recall(i))),
        MenuItem::new("Rename…").on_select(move || {
            ui.update(|s| {
                s.selected = Some(i);
                s.renaming = true;
                s.remove = false;
                s.edit = Some(s.presets[i].0.clone());
            })
        }),
        MenuItem::new("Update from camera")
            .disabled(!connected)
            .on_select(move || ui.update(|s| s.update_camera(i))),
        MenuItem::separator(),
        MenuItem::new("Use preview frame")
            .disabled(!live)
            .on_select(move || {
                ui.update(|s| {
                    if let Some(pic) = s
                        .cam
                        .as_ref()
                        .and_then(Camera::snapshot)
                        .and_then(photos::shrink)
                    {
                        s.assign(i, Some(pic))
                    } else {
                        s.status = "No preview frame available. Try again.".into()
                    }
                })
            }),
        MenuItem::new("Choose image…").on_select(move || photos::choose(ui, i)),
    ];
    if photo {
        items.push(
            MenuItem::new("Remove image").on_select(move || ui.update(|s| s.assign(i, None))),
        );
    }
    items.push(MenuItem::separator());
    items.push(MenuItem::new("Delete preset…").on_select(move || {
        ui.update(|s| {
            s.selected = Some(i);
            s.remove = true;
        })
    }));
    drop(popup_menu(items));
}

fn action(label: &'static str, color: u32, callback: impl Fn() + 'static) -> impl IntoElement {
    button()
        .px(px(10.))
        .h(px(26.))
        .rounded(px(7.))
        .justify_center()
        .items_center()
        .bg(rgb(SURFACE))
        .active(|s| s.opacity(0.7))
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
                .max_length(18)
                .value(move || ui.read(|s| s.edit.clone().unwrap_or_default()))
                .on_change(move |name: &str| {
                    ui.update(|s| {
                        if let Some(current) = &mut s.edit {
                            *current = name.to_owned()
                        }
                    })
                })
                .on_submit(move |_: &str| ui.update(Open360::save)),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.))
                .child(action("Save", MINT, move || ui.update(Open360::save)))
                .child(action("Cancel", LIGHT, move || ui.update(cancel))),
        )
}

fn tile(ui: Ui, i: usize) -> impl IntoElement {
    let selected = move || ui.read(|s| s.selected == Some(i));
    let thumb = move || ui.read(|s| s.thumbs.get(i).cloned().flatten());
    let frame = move || {
        ui.read(|s| {
            let v = s
                .presets
                .get(i)
                .map(|p| p.1)
                .unwrap_or(crate::camera::DEFAULT);
            let side = 34. * 100. / v[2] as f32;
            let x = (48. - side) * (0.5 + v[0] as f32 / 1044000.);
            let y = (48. - side) * (0.5 - v[1] as f32 / 720000.);
            (x, y, side)
        })
    };
    let thumbnail = view()
        .size(px(49.))
        .bg(rgb(0x173b38))
        .rounded(px(10.))
        .overflow_hidden()
        .border_1()
        .border_color(move || rgb(if selected() { MINT } else { 0x30504e }))
        .items_center()
        .justify_center()
        .child(
            view()
                .absolute()
                .left(move || px(frame().0))
                .top(move || px(frame().1))
                .size(move || px(frame().2))
                .rounded(px(3.))
                .border_1()
                .border_color(rgb(0x89c9be))
                .items_center()
                .justify_center()
                .child(view().size(px(4.)).rounded_full().bg(rgb(MINT))),
        )
        .child(when(
            move || thumb().is_some(),
            move || {
                image(move || thumb().unwrap_or_else(|| "".into()))
                    .size_full()
                    .rounded(px(9.))
            },
        ));
    view()
        .w(px(57.))
        .flex_none()
        .gap(px(4.))
        .items_center()
        .on_press(move || ui.update(|s| s.recall(i)))
        .on_context_menu(move |_: &ContextMenuEvent| menu(ui, i))
        .child(thumbnail)
        .child(
            text(move || ui.read(|s| s.presets.get(i).map(|p| p.0.clone()).unwrap_or_default()))
                .text_color(move || rgb(if selected() { LIGHT } else { MUTED }))
                .text_size(px(12.))
                .truncate()
                .text_center()
                .w_full(),
        )
}

pub fn scenes(ui: Ui) -> impl IntoElement {
    let selected = move || ui.read(|s| s.selected);
    let removing = move || ui.read(|s| s.remove && s.selected.is_some());
    let editing = move || ui.read(|s| s.edit.is_some());
    let normal = move || !editing() && !removing();
    let options = move || selected().is_some() && normal();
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
            view()
                .size(px(11.))
                .rounded_full()
                .border_1()
                .border_color(rgb(0x9ba5ad))
                .items_center()
                .justify_center()
                .label("Scene preset help")
                .tooltip(text(help))
                .on_press(move || ui.update(|s| s.status = help.into()))
                .child(text("?").text_size(px(9.)).text_color(rgb(0xb9c0c6))),
        )
        .child(view().flex_1())
        .child(when(normal, move || {
            view()
                .size(px(20.))
                .items_center()
                .justify_center()
                .label("Add scene")
                .tooltip(text("Add scene"))
                .on_press(move || ui.update(start_new))
                .child(view().w(px(13.)).h(px(1.)).bg(rgb(MUTED)))
                .child(view().absolute().h(px(13.)).w(px(1.)).bg(rgb(MUTED)))
        }));
    let selected_actions = move || {
        view()
            .flex_row()
            .gap(px(6.))
            .child(action("Update", LIGHT, move || {
                ui.update(|s| {
                    if let Some(i) = s.selected {
                        s.update_camera(i)
                    }
                })
            }))
            .child(action("Delete", RED, move || {
                ui.update(|s| s.remove = true)
            }))
            .child(action("•••", LIGHT, move || {
                if let Some(i) = selected() {
                    menu(ui, i)
                }
            }))
    };
    let confirm = move || {
        view()
            .gap(px(8.))
            .child(
                text(move || {
                    ui.read(|s| {
                        format!(
                            "Delete “{}”?",
                            s.selected
                                .and_then(|i| s.presets.get(i))
                                .map(|p| p.0.as_str())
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
                        ui.update(|s| {
                            if let Some(i) = s.selected {
                                let mut next = s.presets.clone();
                                next.remove(i);
                                s.persist(next);
                            }
                        })
                    }))
                    .child(action("Cancel", LIGHT, move || ui.update(cancel))),
            )
    };
    let tiles = move || {
        scroll().horizontal().h(px(74.)).scrollbar(false).child(
            view().flex_row().gap(px(4.)).child(each(
                move || ui.read(|s| (0..s.presets.len()).collect::<Vec<_>>()),
                |i| *i,
                move |id, _| tile(ui, id.get_untracked()),
            )),
        )
    };
    view()
        .flex_none()
        .h(move || px(if options() { 190. } else { 154. }))
        .bg(rgb(0x222528))
        .border_b_1()
        .border_b_color(rgb(0x333638))
        .pt(px(24.))
        .gap(px(10.))
        .child(view().px(px(24.)).child(heading))
        .child(when(editing, move || view().px(px(24.)).child(edit(ui))))
        .child(when(removing, move || view().px(px(24.)).child(confirm())))
        .child(when(
            move || !editing() && !removing() && ui.read(|s| s.presets.is_empty()),
            || {
                text("Use + to save this view and image.")
                    .mx(px(24.))
                    .text_color(rgb(MUTED))
                    .text_size(px(13.))
            },
        ))
        .child(when(
            move || !editing() && !removing() && ui.read(|s| !s.presets.is_empty()),
            move || view().px(px(20.)).child(tiles()),
        ))
        .child(when(options, move || {
            view().px(px(24.)).child(selected_actions())
        }))
}

#[test]
fn demo_scene_creation_rename_and_thumbnail() {
    let mut s = Open360::new(true);
    let initial = s.presets.clone();
    s.v[2] = 170;
    start_new(&mut s);
    s.edit = Some(initial[0].0.clone());
    s.save();
    assert_eq!(s.presets, initial);
    s.edit = Some("Desk".into());
    s.save();
    let i = initial.len();
    let saved = s.presets[i].1;
    assert_eq!(saved[2], 170);

    s.v[2] = 200;
    s.selected = Some(i);
    s.renaming = true;
    s.edit = Some("Desk closeup".into());
    s.save();
    assert_eq!(s.presets[i].1, saved);
    assert_eq!(s.presets[i].0, "Desk closeup");

    let thumb = photos::shrink(include_bytes!("../assets/Open360.png").to_vec()).unwrap();
    s.assign(i, Some(thumb));
    assert!(s.thumbs[i].is_some());
    s.assign(i, None);
    assert!(s.thumbs[i].is_none());
    s.recall(i);
    assert_eq!(s.v, saved);
    cancel(&mut s);
    assert!(!s.renaming && !s.remove && s.edit.is_none());
}
