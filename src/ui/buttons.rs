use nsh_base::ButtonElement;
use nsh_core::{element::StyleRefinement, prelude::*};

pub fn hover(style: StyleRefinement) -> StyleRefinement {
    style.bg(rgb(0x42474b))
}

// Scale around the center without changing layout or distorting the contents.
pub fn pressed(span: f32) -> impl FnOnce(StyleRefinement) -> StyleRefinement {
    move |style| style.bg(rgb(0x50595e)).scale(1. - 4. / span.max(20.))
}

pub fn button(span: f32) -> ButtonElement {
    nsh_base::button()
        .rounded(px(7.))
        .transition()
        .duration(90.)
        .hover(hover)
        .active(pressed(span))
}
