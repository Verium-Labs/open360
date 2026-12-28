use nsh_base::ButtonElement;
use nsh_core::{element::StyleRefinement, prelude::*};

pub fn hover(style: StyleRefinement) -> StyleRefinement {
    style.bg(rgb(crate::ui::palette().hover))
}

// Scale around the center without changing layout or distorting the contents.
pub fn press_scale(span: f32) -> f32 {
    1. - 4. / span.max(20.)
}

// Apply feedback only to the artwork. Filtering the whole tile can shift its pixels.
pub fn tile_artwork(width: f32, height: f32, background: u32) -> View {
    let fill = |factor: f32| {
        let mut color = rgb(background);
        color.r = (color.r * factor).min(1.);
        color.g = (color.g * factor).min(1.);
        color.b = (color.b * factor).min(1.);
        color
    };
    view()
        .w(px(width))
        .h(px(height))
        .transition()
        .duration(90.)
        .bg(fill(1.))
        .group_hover(|s| s.bg(fill(1.05)))
        .group_active(|s| s.bg(fill(0.95)).scale(press_scale(width)))
}

// Photos and multi-color previews need feedback over the entire image.
pub fn tile_overlay(radius: f32) -> View {
    view()
        .absolute()
        .inset_0()
        .rounded(px(radius))
        .pointer_events(PointerEvents::None)
        .transition()
        .duration(90.)
        .bg(rgba(0x00000000))
        .group_hover(|s| s.bg(rgba(0xffffff0d)))
        .group_active(|s| s.bg(rgba(0x0000000d)))
}

pub fn pressed(span: f32) -> impl FnOnce(StyleRefinement) -> StyleRefinement {
    move |style| {
        style
            .bg(rgb(crate::ui::palette().pressed))
            .scale(press_scale(span))
    }
}

pub fn button(span: f32) -> ButtonElement {
    nsh_base::button()
        .rounded(px(7.))
        .transition()
        .duration(90.)
        .hover(hover)
        .active(pressed(span))
}

// Native Shell paints element hints itself. Keep their contrast independent
// of the trigger's text color and of the video behind the popup.
pub fn hint(label: &'static str) -> nsh_base::TooltipElement {
    named_hint(move || crate::ui::tr(label))
}

pub fn named_hint(label: impl Fn() -> String + 'static) -> nsh_base::TooltipElement {
    nsh_base::tooltip()
        .offset(px(6.))
        .max_w(px(260.))
        .px(px(9.))
        .py(px(5.))
        .rounded(px(7.))
        .bg(rgb(crate::ui::palette().selected))
        .border_1()
        .border_color(rgb(crate::ui::palette().border))
        .child(
            text(label)
                .text_size(px(12.))
                .text_color(rgb(crate::ui::palette().text)),
        )
}

pub fn info(label: &'static str) -> impl IntoElement {
    text("ⓘ")
        .text_size(px(12.))
        .text_color(rgb(crate::ui::palette().subtle))
        .label(crate::ui::tr(label))
        .tooltip(hint(label))
}

pub fn checkable(
    role: AccessibilityRole,
    label: String,
    checked: impl Fn() -> bool + 'static,
) -> View {
    view()
        .focusable(true)
        .role(role)
        .label(label)
        .accessibility_state(move || nsh_core::AccessibilityState {
            checked: Some(if checked() {
                nsh_core::Checked::True
            } else {
                nsh_core::Checked::False
            }),
            ..Default::default()
        })
}

pub fn fixed_button() -> ButtonElement {
    nsh_base::button()
        .group()
        .transition()
        .duration(90.)
        .hover(hover)
        .active(press_fill)
}

pub fn press_fill(style: StyleRefinement) -> StyleRefinement {
    style.bg(rgb(crate::ui::palette().pressed))
}

pub fn press_content(span: f32) -> View {
    view()
        .items_center()
        .justify_center()
        .transition()
        .duration(90.)
        .group_active(move |s| s.scale(press_scale(span)))
}

pub fn indicator(checked: impl Fn() -> bool + Copy + 'static) -> View {
    view()
        .transition()
        .duration(140.)
        .opacity(move || if checked() { 1f32 } else { 0. })
        .scale(move || if checked() { 1f32 } else { 0.45 })
}

pub fn switch(on: impl Fn() -> bool + Copy + 'static) -> impl IntoElement {
    let p = crate::ui::palette();
    view()
        .w(px(32.))
        .h(px(18.))
        .rounded_full()
        .bg(rgb(p.border))
        .child(
            view()
                .absolute()
                .inset_0()
                .rounded_full()
                .bg_linear_to_r()
                .gradient_from(rgb(p.accent_start))
                .gradient_to(rgb(p.accent_end))
                .transition()
                .duration(160.)
                .opacity(move || if on() { 1f32 } else { 0. }),
        )
        .child(
            view()
                .absolute()
                .top(px(2.))
                .left(px(2.))
                .transition()
                .duration(160.)
                .translate_x(move || px(if on() { 14. } else { 0. }))
                .size(px(14.))
                .rounded_full()
                .bg(rgb(p.text)),
        )
}
