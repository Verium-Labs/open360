use crate::Ui;
use nsh_core::{element::ImageSrc, prelude::*};

// The Link's offset gimbal, rotating head and hinged monitor mount.
const LINK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="82" height="100" viewBox="0 0 82 100">
<defs>
<linearGradient id="base"><stop stop-color="#161719"/><stop offset=".08" stop-color="#353638"/><stop offset=".43" stop-color="#252629"/><stop offset=".77" stop-color="#191a1c"/><stop offset="1" stop-color="#343537"/></linearGradient>
<linearGradient id="head" x2="0" y2="1"><stop stop-color="#626367"/><stop offset=".15" stop-color="#343538"/><stop offset=".51" stop-color="#191a1d"/><stop offset=".85" stop-color="#303134"/><stop offset="1" stop-color="#17181a"/></linearGradient>
<radialGradient id="lens"><stop stop-color="#151b29"/><stop offset=".48" stop-color="#244255"/><stop offset=".65" stop-color="#090e11"/><stop offset=".87" stop-color="#1f252b"/><stop offset="1" stop-color="#07080a"/></radialGradient>
</defs>
<rect x="3" y="61" width="76" height="34" rx="5" fill="url(#base)" stroke="#4a4b4d"/>
<path d="M5 63Q41 58 77 63" fill="none" stroke="#adaeae" stroke-width="2"/>
<path d="M4 86Q42 82 78 86" fill="none" stroke="#0f1011"/>
<path d="M7 64v27" stroke="#67686a" stroke-width="1"/>
<path d="M23 63V50Q23 43 31 43H51Q59 43 59 50V63Z" fill="url(#base)"/>
<ellipse cx="41" cy="50" rx="18" ry="4" fill="url(#head)"/>
<path d="M40 43H51Q58 43 58 35V20" stroke="#1b1b1d" stroke-width="15" fill="none"/>
<path d="M34 41H48Q55 41 55 31V21" stroke="#38393b" stroke-width="4" fill="none"/>
<rect x="12" y="4" width="58" height="31" rx="11" fill="url(#head)"/>
<ellipse cx="59" cy="20" rx="11" ry="15" fill="#121315" stroke="#47484b"/>
<ellipse cx="58" cy="20" rx="8" ry="12" fill="#222326"/>
<rect x="11" y="5" width="37" height="30" rx="10" fill="url(#head)" stroke="#525457"/>
<rect x="14" y="9" width="30" height="22" rx="7" fill="#121315"/>
<circle cx="25" cy="20" r="9" fill="url(#lens)" stroke="#414446"/>
<circle cx="23" cy="17" r="1.5" fill="#d0e7f2"/>
<circle cx="39" cy="19" r="1.4" fill="#76d2c3"/>
</svg>"##;
const REFRESH: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 18 18"><path d="M3 7a6.3 6.3 0 1 1 0 4M3 3v4h4" stroke="#95999d" fill="none" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

pub fn device(ui: Ui) -> impl IntoElement {
    let connected = move || ui.read(|s| s.cam.is_some() && s.ok.iter().any(|ok| *ok));
    view()
        .flex_none()
        .flex_row()
        .items_center()
        .h(px(92.))
        .px(px(24.))
        .bg(rgb(0x222528))
        .border_b_1()
        .border_b_color(rgb(0x333638))
        .child(svg(ImageSrc::svg_markup(LINK)).w(px(40.)).h(px(49.)))
        .child(
            view()
                .ml(px(24.))
                .flex_1()
                .gap(px(10.))
                .child(
                    text("Insta360 Link")
                        .text_color(rgb(0xc3c7cd))
                        .text_size(px(13.)),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.))
                        .child(view().size(px(6.)).rounded_full().bg(move || {
                            rgb(if connected() || ui.read(|s| s.demo) {
                                0x00e897
                            } else {
                                0x868a8f
                            })
                        }))
                        .child(
                            text(move || {
                                if ui.read(|s| s.demo) {
                                    "Demo"
                                } else if connected() {
                                    "Connected"
                                } else {
                                    "Offline"
                                }
                            })
                            .text_size(px(11.))
                            .text_color(rgb(0x989ea4)),
                        ),
                ),
        )
        .child(
            view()
                .size(px(24.))
                .items_center()
                .justify_center()
                .label("Refresh")
                .tooltip(text("Refresh"))
                .on_press(move || {
                    ui.update(|s| {
                        if s.cam.is_some() && s.ok.iter().any(|ok| *ok) {
                            s.refresh()
                        } else {
                            s.connect()
                        }
                    })
                })
                .child(svg(ImageSrc::svg_markup(REFRESH)).size(px(16.))),
        )
}
