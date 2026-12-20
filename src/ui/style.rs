use crate::preferences::{self, Theme};
use nsh_core::element::{LayoutDirection, dark};
pub fn direction() -> LayoutDirection {
    if preferences::language() == "ar" {
        LayoutDirection::Rtl
    } else {
        LayoutDirection::Ltr
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub background: u32,
    pub panel: u32,
    pub selected: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub accent_start: u32,
    pub accent_end: u32,
    pub subtle: u32,
    pub hover: u32,
    pub pressed: u32,
    pub danger: u32,
    pub recording: u32,
    pub tinted: u32,
    pub control: u32,
}

pub const DARK: Palette = Palette {
    background: 0x1a1d1f,
    panel: 0x222528,
    selected: 0x34383b,
    border: 0x44484c,
    text: 0xffffff,
    muted: 0xc7c9cb,
    accent: 0x0dd78a,
    accent_start: 0x02dfbc,
    accent_end: 0x23e66a,
    subtle: 0x999fa5,
    hover: 0x42474b,
    pressed: 0x50595e,
    danger: 0xff9898,
    recording: 0xff2828,
    tinted: 0x173b38,
    control: 0x2d3033,
};
pub const LIGHT: Palette = Palette {
    background: 0xeff1f4,
    panel: 0xffffff,
    selected: 0xe3e7ec,
    border: 0xc2c9d0,
    text: 0x191d21,
    muted: 0x41494f,
    accent: 0x007e55,
    accent_start: 0x00bca2,
    accent_end: 0x17c761,
    subtle: 0x606a75,
    hover: 0xd9e1e7,
    pressed: 0xc7d2dc,
    danger: 0xb32b3b,
    recording: 0xd11926,
    tinted: 0xd8f6ea,
    control: 0xf0f3f6,
};
pub fn palette() -> Palette {
    match preferences::theme() {
        Theme::Dark => DARK,
        Theme::Light => LIGHT,
        Theme::Auto if dark() => DARK,
        Theme::Auto => LIGHT,
    }
}
