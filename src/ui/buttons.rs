use nsh_base::ButtonElement;
use nsh_core::{element::StyleRefinement, prelude::*};

pub fn hover(style: StyleRefinement) -> StyleRefinement {
    style.bg(rgb(crate::ui::palette().hover))
}

// Scale around the center without changing layout or distorting the contents.
pub fn pressed(span: f32) -> impl FnOnce(StyleRefinement) -> StyleRefinement {
    move |style| {
        style
            .bg(rgb(crate::ui::palette().pressed))
            .scale(1. - 4. / span.max(20.))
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
            text(crate::ui::tr(label))
                .text_size(px(12.))
                .text_color(rgb(crate::ui::palette().text)),
        )
}
