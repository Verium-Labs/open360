use super::buttons::{button, checkable, fixed_button, press_content, switch};
use super::{ImageSrc, Ui, gimbal};
use crate::app::Panel;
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
                .on_press(move |_: &()| ui.update(move |s| s.toggle_panel(panel)))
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

fn thumbstick(ui: Ui) -> impl IntoElement {
    let deflection = move || ui.read(|s| s.stick.deflection());
    // The lower edge travels less than the face, exposing the side of the
    // thumbstick on the trailing edge as it tilts away from the center.
    let angle = move || {
        let (x, y) = deflection();
        y.atan2(x).to_degrees()
    };
    let cap = move |travel: f32, face: View| {
        // Foreshorten along the drag axis, keeping the lighting and dots upright.
        view()
            .absolute()
            .size(px(56.))
            .left(move || px(36. + deflection().0 * travel))
            .top(move || px(36. + deflection().1 * travel))
            .rotate(move || deg(angle()))
            .scale_x(move || {
                let (x, y) = deflection();
                // At full travel the cap tilts 30 degrees (sin = 0.5).
                (1. - 0.25 * (x * x + y * y)).sqrt()
            })
            .child(face.size(px(56.)).rotate(move || deg(-angle())))
    };
    view()
        .absolute()
        .size(px(128.))
        .pointer_events(PointerEvents::None)
        .child(
            svg(ImageSrc::svg_markup(include_str!(
                "../../assets/stick-socket.svg"
            )))
            .absolute()
            .left(px(32.))
            .top(px(32.))
            .size(px(64.)),
        )
        .child(cap(
            10.,
            view().child(
                svg(ImageSrc::svg_markup(include_str!(
                    "../../assets/stick-base.svg"
                )))
                .size(px(56.)),
            ),
        ))
        .child(cap(
            16.,
            view()
                .items_center()
                .justify_center()
                .child(
                    svg(ImageSrc::svg_markup(include_str!(
                        "../../assets/stick-grip.svg"
                    )))
                    .absolute()
                    .size(px(56.)),
                )
                .child(view().gap(px(3.)).children((0..3).map(|_| {
                    view().flex_row().gap(px(3.)).children((0..3).map(|_| {
                        view()
                            .size(px(2.))
                            .rounded_full()
                            .bg(rgb(crate::ui::palette().text))
                    }))
                }))),
        ))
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
            ui.update(move |s| s.stick.drag(d.x.0, d.y.0));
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
        pad = pad.child(
            view()
                .absolute()
                .left(px(x - 6.))
                .top(px(y - 6.))
                .pointer_events(PointerEvents::None)
                .child(chevron(90. + dir as f32 * 90., move || {
                    if held() == Some(dir) {
                        crate::ui::palette().text
                    } else if highlighted() == Some(dir) {
                        crate::ui::palette().muted
                    } else {
                        crate::ui::palette().subtle
                    }
                })),
        );
    }
    pad.child(thumbstick(ui))
}

fn framing(ui: Ui) -> impl IntoElement {
    let zoom = move |delta: i32| {
        // An external stream can wake a parked camera at a different zoom.
        // Check the limit only after reading its current position.
        let disabled = move || ui.read(|s| !s.available(2));
        let tint = move || {
            rgb(if disabled() {
                crate::ui::palette().border
            } else {
                crate::ui::palette().muted
            })
        };
        fixed_button()
            .rounded_full()
            .size(px(40.))
            .items_center()
            .justify_center()
            .disabled(disabled)
            .on_press(move || ui.update(move |s| s.zoom(delta)))
            .child(
                press_content(40.)
                    .size(px(14.))
                    .rounded_full()
                    .border_1()
                    .border_color(tint)
                    .child(view().w(px(7.)).h(px(1.)).bg(tint))
                    .child(when(
                        move || delta > 0,
                        move || view().absolute().w(px(1.)).h(px(7.)).bg(tint),
                    )),
            )
    };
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
                .w(px(40.))
                .h(px(120.))
                .rounded_full()
                .overflow_hidden()
                .bg(rgb(crate::ui::palette().control))
                .items_center()
                .justify_between()
                .child(zoom(1))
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
                    .text_color(rgb(crate::ui::palette().muted)),
                )
                .child(zoom(-1)),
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
        if !focused {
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
