use super::{
    Ui,
    buttons::{button, checkable, hint},
    palette, tr,
};
use crate::camera::tracking::{Change, FINE_LIMIT, Feature, Tracking};
use nsh_base::{SliderValue, slider};
use nsh_core::prelude::*;

#[derive(Clone, Copy)]
struct Pane {
    ui: Ui,
}

impl Pane {
    fn state(self) -> Tracking {
        self.ui.read(|app| app.tracking)
    }

    fn send(self, change: Change) {
        self.ui.update(|app| app.change_tracking(change));
    }

    fn speed(self, value: u8, name: &'static str) -> impl IntoElement {
        let p = palette();
        let checked = move || self.state().speed == Some(value);
        let disabled =
            move || self.ui.read(|app| app.tracking_pending) || self.state().speed.is_none();
        checkable(AccessibilityRole::Radio, tr(name), checked)
            .h(px(26.))
            .gap(px(7.))
            .flex_row()
            .items_center()
            .disabled(disabled)
            .on_press(move |_: &()| self.send(Change::Speed(value)))
            .child(
                view()
                    .size(px(16.))
                    .rounded_full()
                    .border_1()
                    .transition()
                    .duration(140.)
                    .border_color(move || rgb(if checked() { p.accent } else { p.border }))
                    .bg(move || rgb(if checked() { p.accent } else { p.control }))
                    .items_center()
                    .justify_center()
                    .child(
                        super::buttons::indicator(checked)
                            .size(px(8.))
                            .rounded_full()
                            .bg(rgb(p.panel)),
                    ),
            )
            .child(
                text(tr(name))
                    .text_size(px(13.))
                    .text_color(move || rgb(if disabled() { p.subtle } else { p.text })),
            )
    }

    fn toggle(self, feature: Feature, name: &'static str, help: &'static str) -> impl IntoElement {
        let p = palette();
        let checked = move || self.state().enabled(feature) == Some(true);
        let disabled = move || {
            self.ui.read(|app| app.tracking_pending) || self.state().enabled(feature).is_none()
        };
        view()
            .gap(px(5.))
            .child(
                checkable(AccessibilityRole::Checkbox, tr(name), checked)
                    .min_h(px(21.))
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .disabled(disabled)
                    .on_press(move |_: &()| self.send(Change::Enable(feature, !checked())))
                    .child(
                        view()
                            .size(px(15.))
                            .rounded(px(3.))
                            .border_1()
                            .transition()
                            .duration(140.)
                            .border_color(move || rgb(if checked() { p.accent } else { p.border }))
                            .bg(move || rgb(if checked() { p.accent } else { p.control }))
                            .items_center()
                            .justify_center()
                            .child(
                                super::buttons::indicator(checked).child(
                                    text("✓")
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(p.panel))
                                        .text_size(px(12.)),
                                ),
                            ),
                    )
                    .child(
                        text(tr(name))
                            .flex_1()
                            .whitespace_normal()
                            .text_size(px(13.))
                            .text_color(move || rgb(if disabled() { p.subtle } else { p.text })),
                    ),
            )
            .child(
                view()
                    .flex_row()
                    .gap(px(8.))
                    .child(view().w(px(15.)))
                    .child(
                        text(tr(help))
                            .flex_1()
                            .whitespace_normal()
                            .text_size(px(12.))
                            .text_color(rgb(p.subtle)),
                    ),
            )
    }

    fn adjustment(self) -> impl IntoElement {
        let p = palette();
        let draft = signal(None::<i16>);
        let disabled =
            move || self.ui.read(|app| app.tracking_pending) || self.state().horizontal().is_none();
        let current = move || {
            if self.ui.read(|app| app.tracking_drag()) {
                draft.get()
            } else {
                self.state().horizontal()
            }
        };
        let bar = slider()
            .min(-f64::from(FINE_LIMIT))
            .max(f64::from(FINE_LIMIT))
            .step(1.)
            .disabled(disabled)
            .value(move || {
                SliderValue::Single(f64::from(
                    current().unwrap_or_default().clamp(-FINE_LIMIT, FINE_LIMIT),
                ))
            })
            .accessibility_label(tr("Horizontal fine-tuning"))
            .track_style(|s| s.h(px(24.)).w_full().justify_center())
            .indicator_style(move |s| s.h(px(2.)).rounded_full().bg(rgb(p.border)))
            .thumb_style(move |s| {
                s.size(px(12.))
                    .rounded_full()
                    .bg(move || rgb(if disabled() { p.border } else { p.text }))
            })
            .on_change(move |v: &SliderValue| {
                if let SliderValue::Single(value) = *v {
                    draft.set(Some(value as i16));
                    self.ui.update(|app| app.begin_tracking_drag());
                }
            })
            .on_change_end(move |v: &SliderValue| {
                if let SliderValue::Single(value) = *v {
                    draft.set(None);
                    self.ui.update(|app| app.finish_tracking_drag(value as i16));
                }
            });
        view()
            .mt(px(6.))
            .gap(px(6.))
            .child(
                view()
                    .flex_row()
                    .gap(px(12.))
                    .items_center()
                    .child(
                        text(tr("Horizontal fine-tuning"))
                            .flex_1()
                            .text_size(px(13.))
                            .text_color(rgb(p.muted)),
                    )
                    .child(
                        text(move || current().map_or_else(|| "—".into(), |v| v.to_string()))
                            .text_size(px(12.))
                            .text_color(rgb(p.subtle)),
                    )
                    .child(view().w(px(1.)).h(px(10.)).bg(rgb(p.border)))
                    .child(
                        button(28.)
                            .size(px(28.))
                            .justify_center()
                            .items_center()
                            .disabled(disabled)
                            .accessibility_label(tr("Reset horizontal fine-tuning"))
                            .tooltip(hint("Reset horizontal fine-tuning"))
                            .on_press(move || self.send(Change::Horizontal(0)))
                            .child(text("↺").text_size(px(18.)).text_color(rgb(p.muted))),
                    ),
            )
            .child(bar)
    }
}

pub(super) fn pane(ui: Ui) -> impl IntoElement {
    let p = palette();
    let pane = Pane { ui };
    let title = move |name: &str| {
        text(tr(name))
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(14.))
            .text_color(rgb(p.text))
    };
    view()
        .gap(px(16.))
        .child(title("Tracking Settings"))
        .child(when(
            move || ui.read(|app| app.tracking_failed),
            move || {
                text(tr("Camera did not confirm the change."))
                    .text_color(rgb(p.danger))
                    .text_size(px(12.))
            },
        ))
        .child(when(
            move || pane.state() == Tracking::default(),
            move || {
                text(tr("Connect a supported camera to adjust tracking."))
                    .text_color(rgb(p.subtle))
                    .text_size(px(12.))
            },
        ))
        .child(
            view()
                .gap(px(3.))
                .child(
                    text(tr("Tracking Speed"))
                        .text_size(px(13.))
                        .text_color(rgb(p.text)),
                )
                .child(
                    view()
                        .role(AccessibilityRole::Radiogroup)
                        .label(tr("Tracking Speed"))
                        .flex_row()
                        .gap(px(28.))
                        .child(pane.speed(0, "Quick"))
                        .child(pane.speed(1, "Ordinary"))
                        .child(pane.speed(2, "Slow")),
                ),
        )
        .child(pane.toggle(
            Feature::AutoTracking,
            "Enable Auto Tracking",
            "Tracking starts when you manually turn the gimbal to face you.",
        ))
        .child(pane.toggle(
            Feature::SingleTap,
            "Single tap for AI Tracking",
            "Tap the touch key once to start or stop AI Tracking.",
        ))
        .child(view().my(px(14.)).h(px(1.)).bg(rgb(p.border)))
        .child(title("Framing Settings"))
        .child(pane.toggle(
            Feature::SmartAdjustment,
            "Smart Adjustment",
            "The camera detects your head position and adjusts the framing to keep you centered.",
        ))
        .child(pane.adjustment())
}
