use super::{
    Ui,
    buttons::{button, fixed_button, hint, press_content},
    controls, modes,
    scenes::TOOLBAR_TILE,
};
use crate::app::Panel;
use nsh_core::{
    desktop::{WindowAttributes, WindowFrameStyle, WindowLevel, WindowPosition},
    element::{ImageSrc, desktop},
    prelude::*,
};

const WIDTH: f32 = 657.;
const PRESET_GAP: f32 = 12.;
const PRESET_PADDING: f32 = 16.;

fn row_width(count: usize, available: f32) -> f32 {
    if count == 0 {
        return WIDTH;
    }
    // Reserve both margins and the divider, then fit as many whole tiles as possible.
    let first = WIDTH + 2. * PRESET_PADDING + TOOLBAR_TILE + 1.;
    let pitch = TOOLBAR_TILE + PRESET_GAP;
    let extra = ((available - first) / pitch).floor().max(0.);
    first + ((count - 1) as f32).min(extra) * pitch
}

// Keep at least one preset visible. Scale the entire row only when even
// the minimum layout would extend beyond the display.
fn toolbar_width(count: usize, available: f32) -> f32 {
    row_width(count, available).min(available)
}

fn fitted_origin(
    b: nsh_core::Bounds<nsh_core::Points>,
    origin: nsh_core::Point<nsh_core::Points>,
    width: f32,
) -> (f32, f32) {
    let x = origin.x.0.clamp(
        b.origin.x.0,
        b.origin.x.0 + (b.size.width.0 - width).max(0.),
    );
    let y = origin.y.0.clamp(
        b.origin.y.0,
        b.origin.y.0 + (b.size.height.0 - HEIGHT).max(0.),
    );
    (x, y)
}

fn fit_toolbar(
    win: &desktop::WindowRef,
    id: nsh_core::desktop::DisplayId,
    count: usize,
    space: Signal<f32>,
) -> Option<(u64, f32, f32)> {
    let state = win.state()?;
    let display = desktop::displays().into_iter().find(|d| d.id == id)?;
    let b = display.visible_bounds;
    let available = b.size.width.0;
    let width = toolbar_width(count, available);
    let (x, y) = fitted_origin(b, state.bounds.origin, width);
    if space.get_untracked() != available {
        space.set(available);
    }
    if state.bounds.size.width.0 != width
        || state.bounds.origin.x.0 != x
        || state.bounds.origin.y.0 != y
    {
        win.set_bounds(nsh_core::desktop::WindowFrame {
            x: Some(px(x)),
            y: Some(px(y)),
            width: Some(px(width)),
            ..Default::default()
        });
    }
    Some((id.0, x, y))
}

#[test]
fn toolbar_grows_one_tile_at_a_time_and_scrolls_when_full() {
    assert_eq!(toolbar_width(0, 1440.), WIDTH);
    assert_eq!(toolbar_width(0, 600.), 600.);
    assert_eq!(toolbar_width(1, 684.), 684.);
    assert_eq!(toolbar_width(12, 640.), 640.);
    assert_eq!(row_width(12, 640.), row_width(1, 1440.));
    assert_eq!(toolbar_width(2, 1440.), WIDTH + 105.);
    assert_eq!(toolbar_width(3, 1440.), WIDTH + 147.);
    assert_eq!(toolbar_width(4, 1440.), WIDTH + 189.);
    assert_eq!(toolbar_width(12, 820.), toolbar_width(3, 820.));
}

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
    let (x, y) = fitted_origin(b, Point::new(px(-1250.), px(-20.)), WIDTH);
    assert_eq!((x, y), (-1200., 24.));
    assert!(can_restore(&screens, (7, x, y), WIDTH));
    assert_eq!(
        fitted_origin(b, Point::new(px(-10.), px(900.)), WIDTH),
        (-WIDTH, 860.)
    );
    assert!(can_restore(&screens, (7, -WIDTH, 860.), WIDTH));
    assert!(!can_restore(&screens, (8, -WIDTH, 860.), WIDTH));
    assert!(!can_restore(
        &screens,
        (7, -WIDTH, 860.),
        toolbar_width(2, 1200.)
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
    // Presets are edited in the controller. Recalculate on every toolbar launch.
    let display = main.state().and_then(|state| state.display);
    let screens = desktop::displays();
    let saved = crate::preferences::get().toolbar_position;
    let screen = screens
        .iter()
        .find(|d| saved.is_some_and(|(id, _, _)| id == d.id.0))
        .or_else(|| screens.iter().find(|d| Some(d.id) == display))
        .or_else(|| screens.iter().find(|d| d.primary));
    let available = screen.map_or(f32::INFINITY, |d| d.visible_bounds.size.width.0);
    let count = ui.read(|s| s.presets().len());
    let width = toolbar_width(count, available);
    let space = signal(available);
    let row = move || row_width(count, space.get());
    let mut bar = desktop::window()
        .id("toolbar")
        .title(move || {
            ui.style.get();
            crate::ui::tr("Open360 Link Toolbar")
        })
        .attributes(attributes)
        .default_size(nsh_core::Size::new(px(width), px(HEIGHT)))
        .open(compact);
    let saved = saved.map(|(id, x, y)| {
        let x = if let Some(d) = screen.filter(|d| d.id.0 == id) {
            let b = d.visible_bounds;
            x.min(b.origin.x.0 + b.size.width.0 - width)
        } else {
            x
        };
        (id, x, y)
    });
    if let Some((_, x, y)) = saved.filter(|&pos| can_restore(&screens, pos, width)) {
        bar = bar.default_position(WindowPosition::At(nsh_core::Point::new(px(x), px(y))));
    } else if let Some(screen) = screen {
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
                if focused {
                    ui.update(super::Open360::request_refresh);
                } else {
                    ui.update(|s| s.stop_input())
                }
            });
            let moved = win.clone();
            win.on_display_change(move |id| {
                fit_toolbar(&moved, id, count, space);
            });
            let drag = win.clone();
            let released = win.clone();
            let key = win.clone();
            on_key("mod+w", move |_| key.close());
            let content = view()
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
                        && let Some(position) = fit_toolbar(&released, id, count, space)
                    {
                        crate::preferences::update(|prefs| prefs.toolbar_position = Some(position));
                    }
                })
                .w(move || px(row()))
                .h(px(HEIGHT))
                .flex_none()
                .scale(move || (space.get() / row()).min(1.))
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
                    move || presets(ui, move || row() - WIDTH - 1.),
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
                );
            view()
                .size_full()
                .items_center()
                .justify_center()
                .child(content)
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
    let offset = signal(0_f32);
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
        .child(controls::zoom_button(ui, -1, true, offset))
        .child(controls::zoom_rocker(ui, true, offset))
        .child(controls::zoom_button(ui, 1, true, offset))
        .child(
            view().ml(px(8.)).child(
                action("Reset view", RESET, 40.)
                    .on_press(move || ui.update(|s| s.reset_controls(Panel::Framing))),
            ),
        )
}

fn presets(ui: Ui, width: impl Fn() -> f32 + Copy + 'static) -> impl IntoElement {
    view().w(move || px(width())).items_center().child(
        scroll()
            .horizontal()
            .scrollbar(false)
            .w(move || px(width() - 2. * PRESET_PADDING))
            .h(px(TOOLBAR_TILE))
            .child(view().flex_row().gap(px(PRESET_GAP)).child(each(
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
