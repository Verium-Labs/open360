use super::buttons::button;
use super::{Open360, Ui, photos};
use crate::presets::MAX_NAME_CHARS;
use nsh_base::input;
use nsh_core::{
    element::desktop::{MenuItem, popup_menu},
    prelude::*,
};

fn menu(ui: Ui, i: usize) {
    let (connected, live, photo) = ui.read(|s| {
        (
            s.has_camera() || s.demo(),
            s.preview().is_live(),
            s.presets()[i].thumbnail.is_some(),
        )
    });
    let mut items = vec![
        MenuItem::new(crate::ui::tr("Apply preset"))
            .disabled(!connected)
            .on_select(move || ui.update(|s| s.recall(i))),
        MenuItem::new(crate::ui::tr("Rename")).on_select(move || ui.update(|s| s.rename(i))),
        MenuItem::new(crate::ui::tr("Update from camera"))
            .disabled(!connected)
            .on_select(move || ui.update(|s| s.update_camera(i))),
        MenuItem::separator(),
        MenuItem::new(crate::ui::tr("Use preview frame"))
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
        MenuItem::new(crate::ui::tr("Choose image")).on_select(move || photos::choose(ui, i)),
    ];
    if photo {
        items.push(
            MenuItem::new(crate::ui::tr("Remove image"))
                .on_select(move || ui.update(|s| s.assign(i, None))),
        );
    }
    items.push(MenuItem::separator());
    items.push(
        MenuItem::new(crate::ui::tr("Delete preset"))
            .on_select(move || ui.update(|s| s.request_delete(i))),
    );
    drop(popup_menu(items));
}

fn action(label: &'static str, color: u32, callback: impl Fn() + 'static) -> impl IntoElement {
    button(20. + label.len() as f32 * 7.)
        .px(px(10.))
        .h(px(26.))
        .rounded(px(7.))
        .justify_center()
        .items_center()
        .bg(rgb(crate::ui::palette().selected))
        .on_press(callback)
        .child(
            text(crate::ui::tr(label))
                .text_color(rgb(color))
                .text_size(px(13.)),
        )
}

fn edit(ui: Ui) -> impl IntoElement {
    view()
        .gap(px(8.))
        .child(
            input()
                .w_full()
                .h(px(34.))
                .px(px(10.))
                .bg(rgb(crate::ui::palette().selected))
                .rounded(px(7.))
                .text_size(px(14.))
                .text_color(rgb(crate::ui::palette().text))
                .placeholder(crate::ui::tr("Preset name…"))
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
                .child(action("Save", crate::ui::palette().accent, move || {
                    ui.update(Open360::save)
                }))
                .child(action("Cancel", crate::ui::palette().text, move || {
                    ui.update(Open360::cancel)
                })),
        )
}

fn tile(ui: Ui, i: usize) -> impl IntoElement {
    let selected = move || ui.read(|s| s.selected() == Some(i));
    let thumb = move || ui.thumbnail(i);
    const SIZE: f32 = 49.;
    let colors = crate::ui::palette();
    let thumbnail = super::buttons::tile_artwork(SIZE, SIZE, colors.tinted)
        .rounded(px(10.))
        .overflow_hidden()
        .border_2()
        .border_color(move || {
            rgb(if selected() {
                colors.accent
            } else {
                colors.tinted
            })
        })
        .items_center()
        .justify_center()
        .child(when(
            move || thumb().is_none(),
            move || {
                text((i + 1).to_string())
                    .text_size(px(23.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(colors.muted))
            },
        ))
        .child(when(
            move || thumb().is_some(),
            move || {
                view()
                    .size_full()
                    .child(
                        image(move || thumb().unwrap_or_else(|| "".into()))
                            .size_full()
                            .rounded(px(8.)),
                    )
                    .child(
                        view()
                            .absolute()
                            .size_full()
                            .rounded(px(8.))
                            .pointer_events(PointerEvents::None)
                            .transition()
                            .duration(90.)
                            .bg(rgba(0x00000000))
                            .group_hover(|s| s.bg(rgba(0xffffff0d)))
                            .group_active(|s| s.bg(rgba(0x0000000d))),
                    )
            },
        ));
    nsh_base::button()
        .group()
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
                        .map(|p| {
                            if s.demo() && matches!(p.name.as_str(), "Stand" | "Meeting") {
                                crate::ui::tr(&p.name)
                            } else {
                                p.name.clone()
                            }
                        })
                        .unwrap_or_default()
                })
            })
            .text_color(move || {
                rgb(if selected() {
                    crate::ui::palette().text
                } else {
                    crate::ui::palette().subtle
                })
            })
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
            text(crate::ui::tr("Scene presets"))
                .text_size(px(14.))
                .text_color(rgb(crate::ui::palette().text)),
        )
        .child(
            button(11.)
                .size(px(11.))
                .rounded_full()
                .border_1()
                .border_color(rgb(crate::ui::palette().subtle))
                .items_center()
                .justify_center()
                .accessibility_label(crate::ui::tr("Scene preset help"))
                .tooltip(super::buttons::hint(help))
                .on_press(move || ui.update(|s| s.status = help.into()))
                .child(
                    text("?")
                        .text_size(px(9.))
                        .text_color(rgb(crate::ui::palette().muted)),
                ),
        )
        .child(view().flex_1())
        .child(when(normal, move || {
            button(20.)
                .size(px(20.))
                .items_center()
                .justify_center()
                .accessibility_label(crate::ui::tr("Add scene"))
                .tooltip(super::buttons::hint("Add scene"))
                .on_press(move || ui.update(Open360::start_new))
                .child(
                    view()
                        .w(px(13.))
                        .h(px(1.))
                        .bg(rgb(crate::ui::palette().subtle)),
                )
                .child(
                    view()
                        .absolute()
                        .h(px(13.))
                        .w(px(1.))
                        .bg(rgb(crate::ui::palette().subtle)),
                )
        }));
    let confirm = move || {
        view()
            .gap(px(8.))
            .child(
                text(move || {
                    ui.read(|s| {
                        crate::ui::tr("Delete “{}”?").replace(
                            "{}",
                            s.selected()
                                .and_then(|i| s.presets().get(i))
                                .map(|p| p.name.as_str())
                                .unwrap_or_default(),
                        )
                    })
                })
                .truncate()
                .text_color(rgb(crate::ui::palette().text)),
            )
            .child(
                view()
                    .flex_row()
                    .gap(px(8.))
                    .child(action(
                        "Confirm delete",
                        crate::ui::palette().danger,
                        move || ui.update(Open360::delete_selected),
                    ))
                    .child(action("Cancel", crate::ui::palette().text, move || {
                        ui.update(Open360::cancel)
                    })),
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
        .bg(rgb(crate::ui::palette().panel))
        .border_b_1()
        .border_b_color(rgb(crate::ui::palette().selected))
        .pt(px(24.))
        .gap(px(10.))
        .child(view().px(px(24.)).child(heading))
        .child(when(editing, move || view().px(px(24.)).child(edit(ui))))
        .child(when(removing, move || view().px(px(24.)).child(confirm())))
        .child(when(
            move || !editing() && !removing() && ui.read(|s| s.presets().is_empty()),
            || {
                text(crate::ui::tr("Use + to save this view and image."))
                    .mx(px(24.))
                    .text_color(rgb(crate::ui::palette().subtle))
                    .text_size(px(13.))
            },
        ))
        .child(when(
            move || !editing() && !removing() && ui.read(|s| !s.presets().is_empty()),
            move || view().px(px(20.)).child(tiles()),
        ))
}
