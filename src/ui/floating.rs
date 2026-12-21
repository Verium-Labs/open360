use super::{
    Ui,
    buttons::{button, fixed_button, hint, press_content},
    controls, modes,
};
use crate::app::Panel;
use nsh_core::{
    desktop::{WindowAttributes, WindowFrameStyle, WindowLevel, WindowPosition},
    element::{ImageSrc, desktop},
    prelude::*,
};

const WIDTH: f32 = 657.;
const PRESETS_WIDTH: f32 = 136.;
const HEIGHT: f32 = 64.;
const RESET: &str = "M4 4v5h5M4 9a8.5 8.5 0 1 1 0 6";

fn icon(path: &str, size: f32) -> impl IntoElement {
    let tint = super::palette().muted;
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#{tint:06x}" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"##
    );
    svg(ImageSrc::svg_markup(&markup)).size(px(size))
}

fn action(label: &'static str, path: &str, size: f32) -> nsh_base::ButtonElement {
    let artwork = icon(path, if size < 40. { 16. } else { 24. });
    let control = if size < 40. {
        fixed_button().child(press_content(size).child(artwork))
    } else {
        button(size).child(artwork)
    };
    control
        .size(px(size))
        .items_center()
        .justify_center()
        .accessibility_label(crate::ui::tr(label))
        .tooltip(hint(label))
}

pub fn launcher(compact: Signal<bool>) -> impl IntoElement {
    let main = desktop::current_window();
    action("Toolbar mode", "M3 5h18v14H3zM6 14h12v2H6z", 32.)
        .rounded(px(7.))
        .on_press(move || {
            compact.set(true);
            main.hide();
        })
}

fn can_restore(
    screens: &[nsh_core::desktop::Display],
    (id, x, y): (u64, f32, f32),
    width: f32,
) -> bool {
    screens.iter().any(|d| {
        let b = d.visible_bounds;
        d.id.0 == id
            && x >= b.origin.x.0
            && y >= b.origin.y.0
            && x + width <= b.origin.x.0 + b.size.width.0
            && y + HEIGHT <= b.origin.y.0 + b.size.height.0
    })
}

#[test]
fn restore_requires_the_same_display_and_room_for_the_entire_toolbar() {
    use nsh_core::{
        Bounds, Point, Size,
        desktop::{Display, DisplayId},
    };
    let b = Bounds::new(
        Point::new(px(-1200.), px(24.)),
        Size::new(px(1200.), px(900.)),
    );
    let screens = [Display::new(DisplayId(7), b, b, false)];
    assert!(can_restore(&screens, (7, -WIDTH, 860.), WIDTH));
    assert!(!can_restore(&screens, (8, -WIDTH, 860.), WIDTH));
    assert!(!can_restore(
        &screens,
        (7, -WIDTH, 860.),
        WIDTH + PRESETS_WIDTH + 1.
    ));
    assert!(!can_restore(&screens, (7, -WIDTH, 861.), WIDTH));
    assert!(!can_restore(&screens, (7, -WIDTH, 0.), WIDTH));
}

pub fn window(ui: Ui, compact: Signal<bool>) -> impl IntoElement {
    let main = desktop::current_window();
    let mut attributes = WindowAttributes::default();
    attributes.frame = Some(WindowFrameStyle::None);
    attributes.level = Some(WindowLevel::Floating);
    attributes.resizable = Some(false);
    attributes.transparent = Some(true);
    let width = if ui.read(|s| s.presets().is_empty()) {
        WIDTH
    } else {
        WIDTH + PRESETS_WIDTH + 1.
    };
    let mut bar = desktop::window()
        .id("toolbar")
        .title(move || {
            ui.style.get();
            crate::ui::tr("Open360 Link Toolbar")
        })
        .attributes(attributes)
        .default_size(nsh_core::Size::new(px(width), px(HEIGHT)))
        .open(compact);
    let display = main.state().and_then(|state| state.display);
    let screens = desktop::displays();
    let saved = crate::preferences::get().toolbar_position;
    if let Some((_, x, y)) = saved.filter(|&pos| can_restore(&screens, pos, width)) {
        bar = bar.default_position(WindowPosition::At(nsh_core::Point::new(px(x), px(y))));
    } else if let Some(screen) = screens
        .iter()
        .find(|d| Some(d.id) == display)
        .or_else(|| screens.iter().find(|d| d.primary))
    {
        let b = screen.visible_bounds;
        bar = bar.default_position(WindowPosition::At(nsh_core::Point::new(
            px(b.origin.x.0 + (b.size.width.0 - width) / 2.),
            px(b.origin.y.0 + b.size.height.0 - 102.),
        )));
    }
    let close = main.clone();
    bar.on_open_change(move |e| {
        if !e.open {
            compact.set(false);
            close.close();
        }
    })
    .content(move || {
        super::hotkeys::local(ui);
        let main = main.clone();
        ui.styled(move || {
            let main = main.clone();
            let restore = move || {
                ui.update(|s| s.stop_input());
                compact.set(false);
                main.focus();
            };
            let win = desktop::current_window();
            win.on_focus_change(move |focused| {
                if !focused {
                    ui.update(|s| s.stop_input())
                }
            });
            let drag = win.clone();
            let released = win.clone();
            let key = win.clone();
            on_key("mod+w", move |_| key.close());
            view()
                .direction(super::style::direction())
                .flex_row()
                .items_center()
                // Leave clicks to the buttons until the pointer moves beyond click slop.
                .claim_touches(TouchClaim::on_move().capture().ask(|r: &ClaimRequest| {
                    let d = r.event.gesture.delta;
                    if d.x.0.hypot(d.y.0) > 4. {
                        r.claim();
                    }
                }))
                .keep_touches(true)
                .on_responder_move(move |e: &ResponderEvent| {
                    if let Some(state) = drag.state() {
                        let p = state.bounds.origin;
                        let delta = e.gesture.delta;
                        drag.set_bounds(nsh_core::desktop::WindowFrame {
                            x: Some(p.x + delta.x),
                            y: Some(p.y + delta.y),
                            ..Default::default()
                        });
                    }
                })
                .on_responder_release(move |_: &ResponderEvent| {
                    if let Some(state) = released.state()
                        && let Some(id) = state.display
                    {
                        let p = state.bounds.origin;
                        crate::preferences::update(|prefs| {
                            prefs.toolbar_position = Some((id.0, p.x.0, p.y.0))
                        });
                    }
                })
                .size_full()
                .rounded(px(13.))
                .overflow_hidden()
                .bg(rgb(crate::ui::palette().background))
                .child(
                    view()
                        .bg(rgb(crate::ui::palette().background))
                        .child(
                            action("Close", "M5 5l14 14M19 5L5 19", 32.)
                                .rounded(px(0.))
                                .on_press(move || win.close()),
                        )
                        .child(
                            action("Show controller", RESTORE, 32.)
                                .rounded(px(0.))
                                .on_press(restore),
                        ),
                )
                .child(framing(ui))
                .child(divider())
                .child(when(
                    move || ui.read(|s| !s.presets().is_empty()),
                    move || presets(ui),
                ))
                .child(when(move || ui.read(|s| !s.presets().is_empty()), divider))
                .child(
                    view()
                        .w(px(208.))
                        .items_center()
                        .child(modes::mode_row(ui, true)),
                )
                .child(divider())
                .child(
                    view()
                        .w(px(160.))
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .gap(px(8.))
                        .child(unavailable("Gesture control unavailable", HAND))
                        .child(unavailable("Remote control unavailable", REMOTE))
                        .child(color(ui)),
                )
        })
    })
}

fn divider() -> impl IntoElement {
    view()
        .w(px(1.))
        .h(px(32.))
        .bg(rgb(crate::ui::palette().control))
}

fn unavailable(label: &'static str, path: &str) -> impl IntoElement {
    view()
        .size(px(40.))
        .items_center()
        .justify_center()
        .tooltip(hint(label))
        .child(icon(path, 24.))
}

fn framing(ui: Ui) -> impl IntoElement {
    let zoom = move |delta| {
        let (label, path) = if delta > 0 {
            ("Zoom in", "M12 8v8")
        } else {
            ("Zoom out", "")
        };
        action(
            label,
            &format!("M2.5 12a9.5 9.5 0 1 0 19 0 9.5 9.5 0 1 0-19 0M8 12h8{path}"),
            40.,
        )
        .disabled(move || ui.read(|s| !s.available(2)))
        .opacity(move || {
            ui.read(|s| {
                if s.values()[2] == if delta > 0 { 400 } else { 100 } {
                    0.55f32
                } else {
                    1.
                }
            })
        })
        .on_press(move || ui.update(|s| s.zoom(delta)))
    };
    let stick = nsh_base::hover_card()
        .open_delay(60.)
        .close_delay(120.)
        .on_close(move || ui.update(|s| s.stick.stop()))
        .placement(Placement::Top)
        .offset(px(-86.))
        .trigger(
            view().size(px(44.)).items_center().justify_center().child(
                controls::joystick(ui)
                    .flex_none()
                    .scale(44. / 128.)
                    .pointer_events(PointerEvents::None),
            ),
        )
        .child(controls::joystick(ui));
    view()
        .w(px(255.))
        .flex_row()
        .items_center()
        .child(view().mx(px(18.)).child(stick))
        .child(zoom(10))
        .child(
            view()
                .w(px(40.))
                .h(px(64.))
                .items_center()
                .justify_center()
                .child(
                    text(move || {
                        ui.read(|s| {
                            if s.available(2) {
                                format!("{:.1}x", s.values()[2] as f32 / 100.)
                            } else {
                                "—".into()
                            }
                        })
                    })
                    .text_size(px(12.))
                    .text_color(rgb(crate::ui::palette().muted)),
                ),
        )
        .child(zoom(-10))
        .child(
            view().ml(px(8.)).child(
                action("Reset view", RESET, 40.)
                    .on_press(move || ui.update(|s| s.reset_controls(Panel::Framing))),
            ),
        )
}

fn presets(ui: Ui) -> impl IntoElement {
    view().w(px(PRESETS_WIDTH)).items_center().child(
        scroll()
            .horizontal()
            .scrollbar(false)
            .w(px(118.))
            .h(px(58.))
            .child(view().flex_row().gap(px(4.)).child(each(
                move || ui.read(|s| (0..s.presets().len()).collect::<Vec<_>>()),
                |i| *i,
                move |id, _| super::scenes::tile(ui, id.get_untracked(), true),
            ))),
    )
}

fn color(ui: Ui) -> impl IntoElement {
    nsh_base::popover()
        .placement(Placement::Top)
        .offset(px(12.))
        .trigger(
            view()
                .size(px(40.))
                .rounded(px(8.))
                .hover(super::buttons::hover)
                .items_center()
                .justify_center()
                .focusable(true)
                .tooltip(hint("Color"))
                .child(view().flex_row().gap(px(5.)).children((0..3).map(|_| {
                    view()
                        .size(px(5.))
                        .rounded_full()
                        .bg(rgb(crate::ui::palette().muted))
                }))),
        )
        .child(
            view()
                .w(px(280.))
                .h(px(560.))
                .rounded(px(12.))
                .bg(rgb(crate::ui::palette().control))
                .child(
                    view()
                        .h(px(48.))
                        .px(px(20.))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text(crate::ui::tr("Color"))
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(crate::ui::palette().text)),
                        )
                        .child(
                            action("Reset color", RESET, 28.)
                                .on_press(move || ui.update(|s| s.reset_controls(Panel::Image))),
                        ),
                )
                .child(
                    scroll().flex_1().child(
                        view()
                            .px(px(20.))
                            .pb(px(28.))
                            .child(controls::image_controls(ui)),
                    ),
                ),
        )
}

const RESTORE: &str = "M3 10V4h6M3 4l8 8M12 5h7q2 0 2 2v11q0 2-2 2H5q-2 0-2-2v-5M11 13h7v4h-7z";

const HAND: &str = "M6 13V5a1.5 1.5 0 0 1 3 0v6-8a1.5 1.5 0 0 1 3 0v8-7a1.5 1.5 0 0 1 3 0v8-5a1.5 1.5 0 0 1 3 0v9q0 6-6 6-3 0-5-2l-5-6q-1-3 2-2l2 2";

const REMOTE: &str =
    "M5 5q7-6 14 0M8 8q4-4 8 0M5 22v-8q0-2 2-2h10q2 0 2 2v8M10 17a2 2 0 1 0 4 0 2 2 0 1 0-4 0";
