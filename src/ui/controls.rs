use super::buttons::{button, checkable, fixed_button, press_content, switch};
use super::{ImageSrc, Ui, gimbal};
use crate::app::Panel;
use crate::preferences::StickStyle;
use crate::settings::{LIMITS, NAMES, active};
use nsh_base::{SliderValue, slider};
use nsh_core::{element::desktop::current_window, prelude::*};

pub(super) fn value(i: usize, v: i32) -> String {
    match i {
        2 => format!("{:.2}x", v as f32 / 100.),
        6 => format!("{:.2}EV", v as f32 / 100.),
        8 => format!("{v}K"),
        9..=12 | 16 => format!("{v}%"),
        _ => v.to_string(),
    }
}

fn exposure_step(ui: Ui, delta: i32) -> impl IntoElement {
    let sign = if delta < 0 { "−" } else { "+" };
    let disabled = move || {
        ui.read(|s| {
            let (min, max) = LIMITS[6];
            !s.available(6) || s.dragging(6) || !(min..=max).contains(&(s.values()[6] + delta))
        })
    };
    button(24.)
        .size(px(24.))
        .items_center()
        .justify_center()
        .disabled(disabled)
        .accessibility_label(move || {
            Some(format!("{} {sign}0.01 EV", crate::ui::tr(NAMES[6])).into())
        })
        .on_press(move || ui.update(|s| s.step_exposure(delta)))
        .child(text(sign).text_size(px(16.)).text_color(move || {
            rgb(if disabled() {
                crate::ui::palette().border
            } else {
                crate::ui::palette().text
            })
        }))
}

fn adjustment(ui: Ui, i: usize) -> impl IntoElement {
    let (min, max) = match i {
        4 => (50, 6400),
        5 => (1, 1000),
        _ => LIMITS[i],
    };
    let step = if i == 8 { 50. } else { 1. };
    let enabled = move || ui.read(|s| s.available(i));
    // Preview the draft locally so unrelated camera writes cannot commit it mid-drag.
    let draft = signal(None::<i32>);
    let current = move || {
        ui.read(|s| {
            if s.dragging(i) {
                draft.get().unwrap_or(s.values()[i])
            } else {
                s.values()[i]
            }
        })
    };
    let bar = slider()
        .min(min as f64)
        .max(max as f64)
        .step(step)
        .value(move || SliderValue::Single(current() as f64))
        .accessibility_label(crate::ui::tr(NAMES[i]))
        .disabled(move || !enabled())
        .track_style(|s| s.h(px(24.)).w_full().justify_center())
        .indicator_style(|s| {
            s.h(px(2.))
                .rounded_full()
                .bg(rgb(crate::ui::palette().border))
        })
        .thumb_style(move |s| {
            s.size(px(12.)).rounded_full().bg(move || {
                rgb(if enabled() {
                    crate::ui::palette().text
                } else {
                    crate::ui::palette().border
                })
            })
        })
        .on_change(move |next: &SliderValue| {
            if let SliderValue::Single(v) = *next {
                draft.set(Some(v as i32));
                ui.update(move |s| s.begin_drag(i));
            }
        })
        .on_change_end(move |next: &SliderValue| {
            if let SliderValue::Single(v) = *next {
                ui.update(move |s| s.finish_drag(i, (v as i32).clamp(min, max)));
                draft.set(None);
            }
        });
    view()
        .h(px(64.))
        .gap(px(10.))
        .justify_center()
        .child(
            view()
                .flex_row()
                .justify_between()
                .child(
                    text(crate::ui::tr(NAMES[i]))
                        .text_size(px(13.))
                        .text_color(move || {
                            rgb(if enabled() {
                                crate::ui::palette().muted
                            } else {
                                crate::ui::palette().subtle
                            })
                        }),
                )
                .child(
                    text(move || {
                        if enabled() {
                            value(i, current())
                        } else {
                            "—".to_owned()
                        }
                    })
                    .text_size(px(12.))
                    .text_color(rgb(crate::ui::palette().subtle)),
                ),
        )
        .child(if i == 6 {
            view()
                .flex_row()
                .items_center()
                .gap(px(4.))
                .child(exposure_step(ui, -1))
                .child(view().flex_1().child(bar))
                .child(exposure_step(ui, 1))
                .into_element()
        } else {
            bar.into_element()
        })
}

fn setting(ui: Ui, i: usize) -> impl IntoElement {
    let enabled = move || ui.read(|s| s.available(i));
    let (_, hi) = LIMITS[i];
    let on = move || ui.read(|s| s.values()[i] == hi);
    let row = if i == 14 {
        view().focusable(true).role(AccessibilityRole::Button)
    } else {
        checkable(AccessibilityRole::Switch, crate::ui::tr(NAMES[i]), on)
    };
    row.h(px(44.))
        .flex_row()
        .items_center()
        .justify_between()
        .disabled(move || !enabled())
        .on_press(move |_: &()| ui.update(move |s| s.toggle_setting(i)))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(5.))
                .child(
                    text(crate::ui::tr(NAMES[i]))
                        .text_size(px(13.))
                        .text_color(rgb(crate::ui::palette().muted)),
                )
                .child(when(
                    move || i == 15,
                    || super::buttons::info("High dynamic range"),
                )),
        )
        .child(when(
            move || !enabled(),
            || {
                text(crate::ui::tr("Unavailable"))
                    .text_size(px(11.))
                    .text_color(rgb(crate::ui::palette().subtle))
            },
        ))
        .child(when(
            move || enabled() && i == 14,
            move || {
                text(move || {
                    ui.read(|s| {
                        crate::ui::tr(["Off", "50Hz", "60Hz", "Auto"][s.values()[14] as usize])
                    })
                })
                .text_size(px(13.))
                .text_color(rgb(crate::ui::palette().muted))
            },
        ))
        .child(when(move || enabled() && i != 14, move || switch(on)))
}

fn chevron(angle: f32, tint: impl Fn() -> u32 + Copy + 'static) -> impl IntoElement {
    view()
        .size(px(12.))
        .rotate(deg(angle))
        .pointer_events(PointerEvents::None)
        .children([(-45., 0.), (45., 5.)].map(|(a, x)| {
            view()
                .absolute()
                .left(px(x))
                .top(px(5.5))
                .w(px(7.))
                .h(px(0.85))
                .rounded_full()
                .bg(move || rgb(tint()))
                .rotate(deg(a))
        }))
}

fn header(ui: Ui, panel: Panel) -> impl IntoElement {
    const CHEVRON_WIDTH: f32 = 20.;
    const RESET_GAP: f32 = 8.;
    const RESET_SIZE: f32 = 32.;
    let framing = panel == Panel::Framing;
    let open = move || ui.read(|s| s.panel() == Some(panel));
    let label = crate::ui::tr(if framing { "View" } else { "Image" });
    view()
        .w_full()
        .h(px(64.))
        .justify_center()
        .child(
            view()
                .w_full()
                .h_full()
                .flex_row()
                .items_center()
                .focusable(true)
                .role(AccessibilityRole::Button)
                .label(label.clone())
                .accessibility_state(move || nsh_core::AccessibilityState {
                    expanded: Some(open()),
                    ..Default::default()
                })
                .on_press(move |_: &()| {
                    ui.update(move |s| {
                        s.toggle_panel(panel);
                        if s.panel() == Some(panel) {
                            s.request_refresh();
                        }
                    })
                })
                .child(
                    text(label)
                        .flex_1()
                        .text_size(px(14.))
                        .text_color(rgb(crate::ui::palette().text)),
                )
                .child(
                    view()
                        .w(px(CHEVRON_WIDTH))
                        .items_center()
                        .pointer_events(PointerEvents::None)
                        .rotate(move || deg(if open() { 0. } else { 180. }))
                        .child(chevron(0., || crate::ui::palette().subtle)),
                ),
        )
        // Keep Reset outside the toggle's event path.
        .child(when(open, move || {
            button(RESET_SIZE)
                .absolute()
                .right(px(CHEVRON_WIDTH + RESET_GAP))
                .size(px(RESET_SIZE))
                .items_center()
                .justify_center()
                .accessibility_label(crate::ui::tr("Reset"))
                .tooltip(super::buttons::hint("Reset"))
                .on_press(move || ui.update(move |s| s.reset_controls(panel)))
                .child(svg(nsh_core::element::ImageSrc::svg_markup(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#85888c" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 2.5v3h3 M2.5 5.5a5.5 5.5 0 1 1 0 5"/></svg>"##
                )).size(px(16.)))
        }))
}

const SOCKET_SIZE: f32 = 74.;
const ZOOM_WIDTH: f32 = 48.;
const ZOOM_HEIGHT: f32 = 112.;

fn socket(width: f32, height: f32, radius: f32) -> View {
    let p = crate::ui::palette();
    view()
        .absolute()
        .w(px(width))
        .h(px(height))
        .rounded(px(radius))
        .pointer_events(PointerEvents::None)
        .bg(rgb(if p.text == super::style::LIGHT.text {
            p.border
        } else {
            p.background
        }))
}

// Keep the lighting consistent while giving zoom a shorter, rectangular face.
fn control_cap(style: StickStyle, zoom: bool, active: impl Fn() -> bool + Copy + 'static) -> View {
    let p = crate::ui::palette();
    let light = p.text == super::style::LIGHT.text;
    let cap = view()
        .items_center()
        .justify_center()
        .transition_transform()
        .ease_out();
    let cap = if zoom {
        cap.w(px(40.)).h(px(32.)).rounded(px(9.))
    } else {
        cap.size(px(if style == StickStyle::Matte { 58. } else { 54. }))
            .rounded_full()
    };
    match style {
        StickStyle::Soft => cap
            .bg(rgb(if light { p.panel } else { p.hover }))
            .shadow_sm(),
        StickStyle::Matte => {
            let face = cap
                .bg_linear_to_b()
                .gradient_from(rgb(if light { p.panel } else { p.pressed }))
                .gradient_to(rgb(p.selected));
            if zoom {
                return face.shadow_xs();
            }
            face.shadow_md().child(
                view()
                    .absolute()
                    .left(px(11.))
                    .top(px(11.))
                    .size(px(36.))
                    .pointer_events(PointerEvents::None)
                    .rounded_full()
                    .border_1()
                    .border_color(move || rgb(if active() { 0xffffff } else { p.border }))
                    .bg(move || rgba(if light && active() { 0x00000036 } else { 0 })),
            )
        }
    }
}

fn thumbstick(ui: Ui, style: StickStyle) -> View {
    let p = crate::ui::palette();
    let travel = match style {
        StickStyle::Matte => 12.,
        StickStyle::Soft => 19.,
    };
    let offset = move || ui.stick_offset.get();
    let active = move || offset() != (0., 0.);
    let mut base = view()
        .absolute()
        .size(px(128.))
        .items_center()
        .justify_center()
        .pointer_events(PointerEvents::None);
    let mut cap = control_cap(style, false, active)
        .duration(move || {
            if ui.read(|s| s.stick.dragging()) {
                0.
            } else {
                180_f32
            }
        })
        .translate_x(move || px(offset().0 * travel))
        .translate_y(move || px(offset().1 * travel));
    match style {
        StickStyle::Matte => {
            let inset = px((128. - SOCKET_SIZE) / 2.);
            base = base.child(
                socket(SOCKET_SIZE, SOCKET_SIZE, SOCKET_SIZE / 2.)
                    .left(inset)
                    .top(inset),
            );
        }
        StickStyle::Soft => {
            cap = cap.child(
                view()
                    .size(px(6.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(p.muted))
                    .bg(move || rgb(if active() { 0xffffff } else { p.muted })),
            );
        }
    }
    base.child(cap)
}

pub fn joystick(ui: Ui) -> View {
    let enabled = move || ui.read(|s| s.available(0) && s.available(1));
    let hover = signal(None::<usize>);
    let update_hover = move |e: &MouseEvent| {
        let p = e.position;
        let next = gimbal::sector(p.x.0 - 64., p.y.0 - 64.).filter(|&dir| dir < 4);
        if next != hover.get_untracked() {
            hover.set(next);
        }
    };
    // Arrow hit testing and motor directions use physical coordinates in every locale.
    let mut pad = view()
        .direction(nsh_core::element::LayoutDirection::Ltr)
        .size(px(128.))
        .rounded_full()
        .bg(rgb(crate::ui::palette().control))
        .on_mouse_enter(update_hover)
        .on_mouse_move(update_hover)
        .on_mouse_leave(move |_: &MouseEvent| hover.set(None))
        .claim_touches(TouchClaim::on_start().ask(move |r: &ClaimRequest| {
            if enabled() {
                r.claim();
            }
        }))
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            gimbal::press(ui, e.location.x.0, e.location.y.0)
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let d = e.gesture.delta;
            ui.drag_stick(d.x.0, d.y.0);
        })
        .on_responder_release(move |_: &ResponderEvent| ui.update(|s| s.stick.stop()))
        .on_responder_terminate(move |_: &ResponderEvent| ui.update(|s| s.stick.stop()));

    let held = move || ui.read(|s| s.stick.held_arrow());
    let highlighted = move || {
        if enabled() && !ui.read(|s| s.stick.dragging()) {
            held().or_else(|| hover.get())
        } else {
            None
        }
    };
    const SECTOR: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128">
        <path d="M64 64L109.255 18.745A64 64 0 0 1 109.255 109.255Z" fill="#3e4349"/>
    </svg>"##;
    pad = pad.child(
        svg(ImageSrc::svg_markup(SECTOR))
            .absolute()
            .size(px(128.))
            .pointer_events(PointerEvents::None)
            .opacity(move || {
                if held().is_some() {
                    1f32
                } else if highlighted().is_some() {
                    0.46
                } else {
                    0.
                }
            })
            .rotate(move || deg(highlighted().unwrap_or_default() as f32 * 90.)),
    );
    for (dir, (x, y)) in [(113., 64.), (64., 113.), (15., 64.), (64., 15.)]
        .into_iter()
        .enumerate()
    {
        let light = crate::ui::palette().text == super::style::LIGHT.text;
        let points_here = move || {
            let (dx, dy) = ui.stick_offset.get();
            [dx, dy, -dx, -dy][dir] > 0.32
        };
        pad = pad.child(
            view()
                .absolute()
                .left(px(x - 10.))
                .top(px(y - 10.))
                .size(px(20.))
                .rounded_full()
                .items_center()
                .justify_center()
                .bg(move || {
                    rgba(if light && points_here() {
                        0x525b64ff
                    } else {
                        0
                    })
                })
                .pointer_events(PointerEvents::None)
                .child(chevron(90. + dir as f32 * 90., move || {
                    if held() == Some(dir) || points_here() {
                        0xffffff
                    } else if highlighted() == Some(dir) {
                        crate::ui::palette().muted
                    } else {
                        crate::ui::palette().subtle
                    }
                })),
        );
    }
    pad.child(thumbstick(ui, crate::preferences::get().stick_style))
}

fn repeat_zoom(ui: Ui, start: std::time::Instant) {
    set_timeout(std::time::Duration::from_millis(40), move || {
        if ui.update(|s| s.repeat_zoom(start)) {
            repeat_zoom(ui, start);
        }
    });
}

pub(super) fn zoom_rocker(ui: Ui, compact: bool, offset: Signal<f32>) -> View {
    let p = crate::ui::palette();
    let light = p.text == super::style::LIGHT.text;
    let held = move || ui.read(|s| s.zooming());
    let active = move || held() && offset.get() != 0.;
    let enabled = move || ui.read(|s| s.available(2));
    let style = crate::preferences::get().stick_style;
    let cap = control_cap(style, true, active)
        .role(AccessibilityRole::Button)
        .label(super::tr("Zoom"))
        .duration(move || if held() { 0_f32 } else { 180. })
        .translate_y(move || px(if held() { 12. * offset.get() } else { 0. }))
        .claim_touches(TouchClaim::on_start().ask(move |r: &ClaimRequest| {
            if enabled() {
                r.claim();
            }
        }))
        .keep_touches(true)
        .on_responder_grant(move |_: &ResponderEvent| {
            offset.set(0.);
            if let Some(start) = ui.update(|s| s.begin_zoom()) {
                repeat_zoom(ui, start);
            }
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let dy = e.gesture.delta.y.0;
            offset.set(ui.state.with(|s| s.app.steer_zoom(dy)));
        })
        .on_responder_release(move |_: &ResponderEvent| ui.update(|s| s.end_zoom()))
        .on_responder_terminate(move |_: &ResponderEvent| ui.update(|s| s.end_zoom()))
        .child(
            view()
                .w(px(38.))
                .h(px(30.))
                .rounded(px(8.))
                .items_center()
                .justify_center()
                .pointer_events(PointerEvents::None)
                .bg(move || rgba(if light && active() { 0x525b64ff } else { 0 }))
                .child(
                    text(move || {
                        ui.read(|s| {
                            if s.available(2) {
                                value(2, s.values()[2])
                            } else {
                                "—".into()
                            }
                        })
                    })
                    .text_size(px(12.))
                    .text_color(move || rgb(if active() { 0xffffff } else { p.muted })),
                ),
        );
    let base = view().items_center().justify_center();
    if compact {
        base.w(px(40.))
            .h(px(40.))
            .child(socket(44., 40., 12.).left(px(-2.)).top(px(0.)))
            .child(cap)
    } else {
        base.size(px(ZOOM_WIDTH))
            .child(socket(46., 44., 12.).left(px(1.)).top(px(2.)))
            .child(cap)
    }
}

pub(super) fn zoom_button(
    ui: Ui,
    delta: i32,
    compact: bool,
    offset: Signal<f32>,
) -> nsh_base::ButtonElement {
    let p = crate::ui::palette();
    let disabled = move || ui.read(|s| !s.available(2));
    let label = if delta > 0 { "Zoom in" } else { "Zoom out" };
    let highlighted = move || {
        ui.read(|s| s.zooming())
            && if delta > 0 {
                offset.get() < -0.1
            } else {
                offset.get() > 0.1
            }
    };
    let tint = move || {
        rgb(if disabled() {
            p.border
        } else if highlighted() {
            0xffffff
        } else {
            p.subtle
        })
    };
    let stroke = move || {
        view()
            .bg(tint)
            .group_hover(move |s| s.bg(rgb(p.muted)))
            .group_active(|s| s.bg(rgb(0xffffff)))
    };
    let mut icon = press_content(40.)
        .size(px(if compact { 19. } else { 14. }))
        .rounded_full()
        .border_1()
        .border_color(tint)
        .group_hover(move |s| s.border_color(rgb(p.muted)))
        .group_active(|s| s.border_color(rgb(0xffffff)))
        .child(stroke().w(px(7.)).h(px(1.)));
    if delta > 0 {
        icon = icon.child(stroke().absolute().w(px(1.)).h(px(7.)));
    }
    if p.text == super::style::LIGHT.text {
        icon = icon
            .bg(move || rgba(if highlighted() { 0x525b64ff } else { 0 }))
            .group_active(|s| s.bg(rgb(0x525b64)));
    }
    let button = fixed_button()
        .rounded(px(12.))
        .w(px(if compact { 40. } else { ZOOM_WIDTH }))
        .h(px(if compact { 40. } else { 36. }))
        .accessibility_label(super::tr(label))
        .items_center()
        .justify_center()
        .disabled(disabled)
        .on_press(move || ui.update(move |s| s.zoom(delta)))
        .child(icon);
    if compact {
        button.tooltip(super::buttons::hint(label))
    } else {
        button
    }
}

fn framing(ui: Ui) -> impl IntoElement {
    let offset = signal(0_f32);
    view()
        .flex_row()
        .h(px(192.))
        .pb(px(28.))
        .pr(px(4.))
        .items_center()
        .justify_center()
        .gap(px(32.))
        .child(joystick(ui))
        .child(
            view()
                .w(px(ZOOM_WIDTH))
                .h(px(ZOOM_HEIGHT))
                .rounded(px(15.))
                .bg(rgb(crate::ui::palette().control))
                .items_center()
                .justify_between()
                .child(zoom_button(ui, 1, false, offset))
                .child(zoom_button(ui, -1, false, offset))
                .child(
                    zoom_rocker(ui, false, offset)
                        .absolute()
                        .top(px((ZOOM_HEIGHT - ZOOM_WIDTH) / 2.))
                        .left(px(0.)),
                ),
        )
}

pub fn image_controls(ui: Ui) -> impl IntoElement {
    let mut panel = view();
    for i in [15, 7, 8, 3, 4, 5, 6, 13, 16, 9, 10, 11, 12, 14] {
        if matches!(i, 15 | 7 | 3 | 13 | 14) {
            panel = panel.child(setting(ui, i));
        } else {
            panel = panel.child(when(
                move || ui.read(|s| active(i, s.values())),
                move || adjustment(ui, i),
            ));
        }
    }
    panel.child(
        view()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(36.))
            .opacity(0.65f32)
            .tooltip(super::buttons::hint(
                "Saving startup settings to the camera is unavailable",
            ))
            .child(
                text(crate::ui::tr("Set as startup"))
                    .text_size(px(13.))
                    .text_color(rgb(crate::ui::palette().muted)),
            )
            .child(
                view()
                    .rounded_full()
                    .bg(rgb(crate::ui::palette().border))
                    .w(px(32.))
                    .h(px(18.))
                    .p(px(2.))
                    .child(
                        view()
                            .size(px(14.))
                            .rounded_full()
                            .bg(rgb(crate::ui::palette().text)),
                    ),
            ),
    )
}

pub fn controls(ui: Ui) -> impl IntoElement {
    current_window().on_focus_change(move |focused| {
        if focused {
            ui.update(super::Open360::request_refresh);
        } else {
            ui.update(|s| {
                s.stop_input();
            });
        }
    });
    view()
        .pl(px(24.))
        .pr(px(16.))
        .child(header(ui, Panel::Framing))
        .child(when(
            move || ui.read(|s| s.panel() == Some(Panel::Framing)),
            move || framing(ui),
        ))
        .child(view().h(px(1.)).bg(rgb(crate::ui::palette().selected)))
        .child(header(ui, Panel::Image))
        .child(when(
            move || ui.read(|s| s.panel() == Some(Panel::Image)),
            move || view().pr(px(4.)).pb(px(16.)).child(image_controls(ui)),
        ))
        .child(view().h(px(1.)).bg(rgb(crate::ui::palette().selected)))
}

#[test]
fn fine_adjustments_show_hundredths() {
    assert_eq!(value(2, 101), "1.01x");
    assert_eq!(value(6, -1), "-0.01EV");
}
