use crate::{
    Ui,
    camera::{DEFAULT, LIMITS, NAMES, active},
    gimbal,
};
use nsh_base::{SliderValue, button, slider};
use nsh_core::{element::desktop::current_window, prelude::*};

const RULE: u32 = 0x323538;
const TEXT: u32 = 0xc8c9ca;
const DIM: u32 = 0x85888c;
const TRACK: u32 = 0x44484c;

fn value(i: usize, v: i32) -> String {
    match i {
        2 => format!("{:.1} x", v as f32 / 100.),
        6 => format!("{:.1}EV", v as f32 / 100.),
        8 => format!("{v}K"),
        9..=12 | 16 => format!("{v}%"),
        _ => v.to_string(),
    }
}

fn adjustment(ui: Ui, i: usize) -> impl IntoElement {
    let (min, max) = match i {
        4 => (50, 6400),
        5 => (1, 1000),
        _ => LIMITS[i],
    };
    let step = match i {
        6 => 10.,
        8 => 50.,
        _ => 1.,
    };
    let enabled = move || ui.read(|s| s.ok[i]);
    // Preview the draft locally so unrelated camera writes cannot commit it mid-drag.
    let draft = signal(None::<i32>);
    let current = move || {
        ui.read(|s| {
            if s.drag == Some(i) {
                draft.get().unwrap_or(s.v[i])
            } else {
                s.v[i]
            }
        })
    };
    let bar = slider()
        .min(min as f64)
        .max(max as f64)
        .step(step)
        .value(move || SliderValue::Single(current() as f64))
        .accessibility_label(NAMES[i])
        .disabled(move || !enabled())
        .track_style(|s| s.h(px(24.)).w_full().justify_center())
        .indicator_style(|s| s.h(px(2.)).rounded_full().bg(rgb(TRACK)))
        .thumb_style(move |s| {
            s.size(px(12.))
                .rounded_full()
                .bg(move || rgb(if enabled() { 0xffffff } else { TRACK }))
        })
        .on_change(move |next: &SliderValue| {
            if let SliderValue::Single(v) = *next {
                draft.set(Some(v as i32));
                ui.update(move |s| s.drag = Some(i));
            }
        })
        .on_change_end(move |next: &SliderValue| {
            if let SliderValue::Single(v) = *next {
                ui.update(move |s| {
                    if s.drag != Some(i) {
                        return;
                    }
                    s.drag = None;
                    if s.ok[i] && active(i, &s.v) {
                        s.v[i] = (v as i32).clamp(min, max);
                        s.send();
                    }
                });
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
                    text(NAMES[i])
                        .text_size(px(13.))
                        .text_color(move || rgb(if enabled() { TEXT } else { DIM })),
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
                    .text_color(rgb(DIM)),
                ),
        )
        .child(bar)
}

fn setting(ui: Ui, i: usize) -> impl IntoElement {
    let enabled = move || ui.read(|s| s.ok[i]);
    let (lo, hi) = LIMITS[i];
    let on = move || ui.read(|s| s.v[i] == hi);
    button()
        .h(px(44.))
        .flex_row()
        .items_center()
        .justify_between()
        .disabled(move || !enabled())
        .on_press(move || {
            ui.update(move |s| {
                if !s.ok[i] {
                    return;
                }
                s.v[i] = if i == 14 {
                    (s.v[i] + 1) % 4
                } else if s.v[i] == hi {
                    lo
                } else {
                    hi
                };
                s.send();
            })
        })
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(5.))
                .child(text(NAMES[i]).text_size(px(13.)).text_color(rgb(TEXT)))
                .child(when(
                    move || i == 15,
                    || {
                        text("ⓘ")
                            .text_size(px(12.))
                            .text_color(rgb(DIM))
                            .tooltip(text("High dynamic range"))
                    },
                )),
        )
        .child(when(
            move || !enabled(),
            || text("Unavailable").text_size(px(11.)).text_color(rgb(DIM)),
        ))
        .child(when(
            move || enabled() && i == 14,
            move || {
                text(move || ui.read(|s| ["Off", "50Hz", "60Hz", "Auto"][s.v[14] as usize]))
                    .text_size(px(13.))
                    .text_color(rgb(TEXT))
            },
        ))
        .child(when(
            move || enabled() && i != 14,
            move || {
                view()
                    .w(px(32.))
                    .h(px(18.))
                    .rounded_full()
                    .bg_linear_to_r()
                    .gradient_from(move || rgb(if on() { 0x02dfbc } else { 0x404346 }))
                    .gradient_to(move || rgb(if on() { 0x23e66a } else { 0x404346 }))
                    .child(
                        view()
                            .absolute()
                            .top(px(2.))
                            .left(move || px(if on() { 16. } else { 2. }))
                            .size(px(14.))
                            .rounded_full()
                            .bg(rgb(0xffffff)),
                    )
            },
        ))
}

fn chevron(angle: f32, tint: u32) -> impl IntoElement {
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
                .bg(rgb(tint))
                .rotate(deg(a))
        }))
}

fn header(ui: Ui, framing: bool) -> impl IntoElement {
    let open = move || ui.read(|s| if framing { s.view } else { s.image });
    let toggle = move || {
        ui.update(move |s| {
            s.stick.stop();
            s.drag = None;
            if framing {
                s.view = !s.view;
                if s.view {
                    s.image = false;
                }
            } else {
                s.image = !s.image;
                if s.image {
                    s.view = false;
                }
            }
        })
    };
    view()
        .flex_row()
        .items_center()
        .h(px(64.))
        .child(
            button()
                .flex_1()
                .h_full()
                .items_start()
                .justify_center()
                .on_press(toggle)
                .child(
                    text(if framing { "View" } else { "Image" })
                        .text_size(px(14.))
                        .text_color(rgb(0xffffff)),
                ),
        )
        .child(when(open, move || {
            view()
                .flex_row()
                .items_center()
                .child(
                    button()
                        .size(px(28.))
                        .items_center()
                        .justify_center()
                        .accessibility_label("Reset")
                        .on_press(move || {
                            ui.update(move |s| {
                                s.stick.stop();
                                s.drag = None;
                                for i in if framing { 0..3 } else { 3..17 } {
                                    if s.ok[i] {
                                        s.v[i] = DEFAULT[i];
                                    }
                                }
                                s.send();
                            })
                        })
                        .child(svg(nsh_core::element::ImageSrc::svg_markup(
                            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#85888c" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 2.5v3h3 M2.5 5.5a5.5 5.5 0 1 1 0 5"/></svg>"##
                        )).size(px(16.))),
                )
                .child(view().w(px(1.)).h(px(12.)).mx(px(14.)).bg(rgb(RULE)))
        }))
        .child(
            button()
                .w(px(20.))
                .h_full()
                .items_center()
                .justify_center()
                .on_press(toggle)
                .child(
                    view()
                        .rotate(move || deg(if open() { 0. } else { 180. }))
                        .child(chevron(0., DIM)),
                ),
        )
}

fn framing(ui: Ui) -> impl IntoElement {
    let enabled = move || ui.read(|s| s.ok[0] && s.ok[1]);
    let mut pad = view()
        .size(px(128.))
        .rounded_full()
        .bg(rgb(0x2d3033))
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

    for (angle, x, y) in [
        (0., 64., 22.),
        (90., 106., 64.),
        (180., 64., 106.),
        (270., 22., 64.),
    ] {
        pad = pad.child(
            view()
                .absolute()
                .left(px(x - 6.))
                .top(px(y - 6.))
                .pointer_events(PointerEvents::None)
                .child(chevron(angle, 0xa3a5a7)),
        );
    }
    pad = pad.child(
        view()
            .absolute()
            .pointer_events(PointerEvents::None)
            .size(px(44.))
            .rounded_full()
            .left(move || px(42. + ui.read(|s| s.stick.grip().0)))
            .top(move || px(42. + ui.read(|s| s.stick.grip().1)))
            .items_center()
            .justify_center()
            .bg(rgb(TRACK))
            .gap(px(3.))
            .children((0..3).map(|_| {
                view()
                    .flex_row()
                    .gap(px(3.))
                    .children((0..3).map(|_| view().size(px(2.)).rounded_full().bg(rgb(0xffffff))))
            })),
    );
    let zoom = move |delta: i32| {
        // An external stream can wake a parked camera at a different zoom.
        // Check the limit only after reading its current position.
        let disabled = move || ui.read(|s| !s.ok[2]);
        let tint = move || rgb(if disabled() { 0x505458 } else { TEXT });
        button()
            .size(px(40.))
            .items_center()
            .justify_center()
            .disabled(disabled)
            .on_press(move || {
                ui.update(move |s| {
                    if s.ok[2] {
                        s.sync_position();
                        let zoom = (s.v[2] + delta).clamp(LIMITS[2].0, LIMITS[2].1);
                        if zoom != s.v[2] {
                            s.v[2] = zoom;
                            s.send();
                        }
                    }
                })
            })
            .child(
                view()
                    .size(px(14.))
                    .rounded_full()
                    .border_1()
                    .border_color(tint)
                    .items_center()
                    .justify_center()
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
        .child(pad)
        .child(
            view()
                .w(px(40.))
                .h(px(120.))
                .rounded_full()
                .bg(rgb(0x2d3033))
                .items_center()
                .justify_between()
                .child(zoom(10))
                .child(
                    text(move || {
                        ui.read(|s| {
                            if s.ok[2] {
                                value(2, s.v[2])
                            } else {
                                "—".into()
                            }
                        })
                    })
                    .text_size(px(12.))
                    .text_color(rgb(TEXT)),
                )
                .child(zoom(-10)),
        )
}

fn image_controls(ui: Ui) -> impl IntoElement {
    let mut panel = view();
    for i in [15, 7, 8, 3, 4, 5, 6, 13, 16, 9, 10, 11, 12, 14] {
        if matches!(i, 15 | 7 | 3 | 13 | 14) {
            panel = panel.child(setting(ui, i));
        } else {
            panel = panel.child(when(
                move || ui.read(|s| active(i, &s.v)),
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
            .tooltip(text("Saving startup settings to the camera is unavailable"))
            .child(
                text("Set as startup")
                    .text_size(px(13.))
                    .text_color(rgb(TEXT)),
            )
            .child(
                view()
                    .rounded_full()
                    .bg(rgb(0x404346))
                    .w(px(32.))
                    .h(px(18.))
                    .p(px(2.))
                    .child(view().size(px(14.)).rounded_full().bg(rgb(0xffffff))),
            ),
    )
}

pub fn controls(ui: Ui) -> impl IntoElement {
    current_window().on_focus_change(move |focused| {
        if !focused {
            ui.update(|s| {
                s.stick.stop();
                s.drag = None;
            });
        }
    });
    view()
        .pl(px(24.))
        .pr(px(16.))
        .child(header(ui, true))
        .child(when(move || ui.read(|s| s.view), move || framing(ui)))
        .child(view().h(px(1.)).bg(rgb(RULE)))
        .child(header(ui, false))
        .child(when(
            move || ui.read(|s| s.image),
            move || view().pr(px(4.)).pb(px(16.)).child(image_controls(ui)),
        ))
        .child(view().h(px(1.)).bg(rgb(RULE)))
}
