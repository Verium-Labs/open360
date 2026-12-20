use super::{Mode, Ui, button, icon, toggle};
use crate::ui::buttons::{hint, hover, pressed};
use nsh_core::{element::ImageSrc, prelude::*};

const HELP: &str = "Smart Composition automatically zooms during tracking. Enable it in Insta360 Link Controller, then choose framing here.";

fn silhouette(frame: u8) -> impl IntoElement {
    let path = match frame {
        1 => {
            r#"<path d="M13 48C14 37 28 41 28 27H36C36 41 50 37 51 48Z"/><ellipse cx="32" cy="18.5" rx="10" ry="11.5"/>"#
        }
        2 => {
            r#"<path d="M19 46L20 33C20 26 29 30 30 21H34C35 30 44 26 44 33L45 46Z"/><ellipse cx="32" cy="15" rx="6" ry="7"/>"#
        }
        _ => {
            r#"<ellipse cx="32" cy="7" rx="3" ry="3.5"/><path d="M31 10H33C33 13 38 11 38 17L39.5 27Q38 29 37 27L35.5 20L36 42L38 44V46H33L32 27L31 46H26V44L28 42L28.5 20L27 27Q26 29 24.5 27L26 17C26 11 31 13 31 10Z"/>"#
        }
    };
    let svg_src = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48" viewBox="0 0 64 48" fill="#d0d1d2">{path}</svg>"##
    );
    svg(ImageSrc::svg_markup(&svg_src)).w(px(64.)).h(px(48.))
}

fn choices(ui: Ui) -> impl IntoElement {
    view()
        .flex_row()
        .gap(px(12.))
        .mt(px(12.))
        .mb(px(20.))
        .children(
            [(1, "Head"), (2, "Half Body"), (3, "Whole Body")].map(|(frame, label)| {
                let selected = move || ui.read(|s| s.framing == Some(frame));
                button(64.)
                    .w(px(64.))
                    .gap(px(5.))
                    .items_center()
                    .accessibility_label(move || Some(crate::ui::tr(label).into()))
                    .disabled(move || ui.read(|s| s.framing.is_none()))
                    .on_press(move || ui.update(|s| s.set_framing(frame)))
                    .child(
                        view()
                            .w(px(64.))
                            .h(px(48.))
                            .rounded(px(11.))
                            .overflow_hidden()
                            .bg(rgb(crate::ui::palette().border))
                            .items_center()
                            .justify_center()
                            .child(silhouette(frame))
                            .child(
                                view()
                                    .absolute()
                                    .inset_0()
                                    .rounded(px(11.))
                                    .border_1()
                                    .border_color(move || {
                                        rgb(if selected() {
                                            crate::ui::palette().text
                                        } else {
                                            crate::ui::palette().border
                                        })
                                    }),
                            ),
                    )
                    .child(
                        text(crate::ui::tr(label))
                            .text_size(px(11.))
                            .text_color(move || {
                                rgb(if selected() {
                                    crate::ui::palette().text
                                } else {
                                    crate::ui::palette().subtle
                                })
                            }),
                    )
            }),
        )
}

fn switch(on: impl Fn() -> bool + Copy + 'static) -> impl IntoElement {
    view()
        .w(px(32.))
        .h(px(18.))
        .rounded_full()
        .bg_linear_to_r()
        .gradient_from(move || {
            rgb(if on() {
                crate::ui::palette().accent_start
            } else {
                crate::ui::palette().border
            })
        })
        .gradient_to(move || {
            rgb(if on() {
                crate::ui::palette().accent_end
            } else {
                crate::ui::palette().border
            })
        })
        .child(
            view()
                .absolute()
                .top(px(2.))
                .left(move || px(if on() { 16. } else { 2. }))
                .size(px(14.))
                .rounded_full()
                .bg(rgb(crate::ui::palette().text)),
        )
}

fn panel(ui: Ui, enabled: Signal<bool>, more: Signal<bool>) -> impl IntoElement {
    let demo = ui.read(|s| s.demo());
    let control = if demo {
        button(32.)
            .rounded_full()
            .accessibility_label(|| Some(crate::ui::tr("Smart Composition").into()))
            .on_press(move || enabled.set(!enabled.get()))
            .child(switch(move || enabled.get()))
            .into_element()
    } else {
        // The framing register is independent of the auto-zoom switch.
        text(crate::ui::tr("External"))
            .text_size(px(11.))
            .text_color(rgb(crate::ui::palette().muted))
            .tooltip(hint(HELP))
            .into_element()
    };
    let question =
        r#"<circle cx="12" cy="12" r="10"/><path d="M9 9a3 3 0 1 1 5 2l-2 2v1m0 3v.2"/>"#;
    let header = view()
        .flex_row()
        .items_center()
        .h(px(18.))
        .mb(px(2.))
        .child(
            text(crate::ui::tr("Smart Composition"))
                .text_size(px(13.))
                .text_color(rgb(crate::ui::palette().text)),
        )
        .child(
            view()
                .ml(px(5.))
                .tooltip(hint(HELP))
                .child(icon(question, 13.)),
        )
        .child(view().flex_1())
        .child(control);
    let details = button(232.)
        .mx(px(-8.))
        .mt(px(6.))
        .h(px(40.))
        .px(px(8.))
        .justify_center()
        .items_start()
        .on_press(move || more.set(!more.get()))
        .child(
            text(move || {
                if more.get() {
                    crate::ui::tr("Hide Tracking Settings")
                } else {
                    crate::ui::tr("More Tracking Settings")
                }
            })
            .text_size(px(13.))
            .text_color(rgb(crate::ui::palette().text)),
        );
    view()
        .w(px(248.))
        .rounded(px(12.))
        .bg(rgb(crate::ui::palette().selected))
        .px(px(16.))
        .pt(px(16.))
        .pb(px(8.))
        .child(header)
        .child(when(move || enabled.get(), move || choices(ui)))
        .child(when(move || !enabled.get(), || view().h(px(16.))))
        .child(view().h(px(1.)).bg(rgb(crate::ui::palette().border)))
        .child(details)
        .child(when(move || more.get(), move || tracking_settings(ui)))
}

fn tracking_settings(ui: Ui) -> impl IntoElement {
    let tracking = move || ui.read(|s| s.mode == Some(Mode::Tracking));
    view()
        .gap(px(8.))
        .pb(px(8.))
        .child(
            button(216.)
                .h(px(32.))
                .flex_row()
                .items_center()
                .justify_between()
                .on_press(move || toggle(ui, Mode::Tracking))
                .child(
                    text(crate::ui::tr("AI Tracking"))
                        .text_size(px(13.))
                        .text_color(rgb(crate::ui::palette().text)),
                )
                .child(switch(tracking)),
        )
        .child(
            text(crate::ui::tr(HELP))
                .text_size(px(12.))
                .text_color(rgb(crate::ui::palette().muted)),
        )
}

pub(super) fn popover(ui: Ui, anchor: ElementRef, open: Signal<bool>) -> impl IntoElement {
    let enabled = signal(true);
    let more = signal(false);
    view().absolute().top(px(50.)).left(px(10.)).child(
        nsh_base::popover()
            .placement(Placement::Top)
            .offset(px(6.))
            .anchor(anchor)
            .open(move || Some(open.get()))
            .on_open_change(move |e: &nsh_base::PopoverEvent| {
                if let nsh_base::PopoverEvent::OpenChange(next, _) = e {
                    open.set(*next)
                }
            })
            .on_close(move || more.set(false))
            .trigger(
                view()
                    .focusable(true)
                    .w(px(30.))
                    .h(px(18.))
                    .rounded(px(6.))
                    .items_center()
                    .justify_center()
                    .transition()
                    .duration(90.)
                    .hover(hover)
                    .active(pressed(30.))
                    .tooltip(hint("Smart Composition"))
                    .child(icon(" <path d=\"M5 15l7-7 7 7\"/>", 14.)),
            )
            .child(panel(ui, enabled, more)),
    )
}
