#[path = "../../scene.rs"]
mod scene;
use nsh_base::{SliderValue, button, slider};
use nsh_core::{
    element::{ImageSrc, desktop::window},
    prelude::*,
};
use nsh_platform_macos as platform;
const MINT: u32 = 0x63e1bc;
const MUTED: u32 = 0xa2b4c3;
const INK: u32 = 0x0d141b;

fn content() -> impl IntoElement {
    let on = signal(!std::env::args().any(|a| a == "--paused"));
    let values = signal(scene::SHOTS[0]);
    let header = view()
        .flex_row()
        .items_center()
        .gap(px(20.))
        .child(
            text("Open 360")
                .text_size(px(25.))
                .text_color(rgb(0xffffff)),
        )
        .child(
            text("NATIVE SHELL   /   MACOS")
                .text_size(px(12.))
                .text_color(rgb(MINT)),
        )
        .child(view().flex_1())
        .child(
            button()
                .w(px(140.))
                .h(px(40.))
                .rounded(px(8.))
                .items_center()
                .justify_center()
                .bg(move || rgb(if on.get() { 0x24313f } else { MINT }))
                .on_press(move || on.set(!on.get()))
                .child(
                    text(move || {
                        if on.get() {
                            "Stop preview"
                        } else {
                            "Start preview"
                        }
                    })
                    .text_size(px(14.))
                    .text_color(move || rgb(if on.get() { 0xffffff } else { INK })),
                ),
        );
    let mut controls = view()
        .w(px(264.))
        .p(px(20.))
        .gap(px(20.))
        .bg(rgb(0x17222d))
        .rounded(px(12.))
        .child(
            text("Camera controls")
                .text_size(px(20.))
                .text_color(rgb(0xffffff)),
        );
    for (i, (name, min, max)) in [
        ("Zoom", 100, 300),
        ("Pan", -100, 100),
        ("Tilt", -100, 100),
        ("Exposure", -50, 50),
    ]
    .into_iter()
    .enumerate()
    {
        let bar = slider()
            .min(min as f64)
            .max(max as f64)
            .step(1.)
            .value(move || SliderValue::Single(values.get()[i] as f64))
            .track_style(|s| s.h(px(24.)).w_full().justify_center())
            .indicator_style(|s| s.h(px(4.)).rounded_full().bg(rgb(0x394857)))
            .range_style(|s| s.rounded_full().bg(rgb(MINT)))
            .thumb_style(|s| s.size(px(14.)).rounded_full().bg(rgb(MINT)))
            .on_change(move |next: &SliderValue| {
                if let SliderValue::Single(v) = *next {
                    values.update(|a| a[i] = v as i32)
                }
            });
        controls = controls.child(
            view()
                .gap(px(6.))
                .child(
                    view()
                        .flex_row()
                        .justify_between()
                        .child(text(name).text_size(px(15.)).text_color(rgb(0xffffff)))
                        .child(
                            text(move || {
                                let v = values.get()[i];
                                if i == 0 {
                                    format!("{:.2}×", v as f32 / 100.)
                                } else {
                                    format!("{v:+}")
                                }
                            })
                            .text_size(px(14.))
                            .text_color(rgb(MINT)),
                        ),
                )
                .child(bar),
        );
    }
    controls = controls.child(view().flex_1()).child(
        button()
            .h(px(40.))
            .rounded(px(8.))
            .items_center()
            .justify_center()
            .bg(rgb(0x24313f))
            .on_press(move || values.set(scene::SHOTS[0]))
            .child(
                text("Reset controls")
                    .text_size(px(14.))
                    .text_color(rgb(0xffffff)),
            ),
    );
    let mut shots = view().flex_row().gap(px(10.));
    for (i, name) in ["01   Wide", "02   Sunset", "03   Ridge"]
        .into_iter()
        .enumerate()
    {
        let active = move || values.get() == scene::SHOTS[i];
        shots = shots.child(
            button()
                .flex_1()
                .h(px(40.))
                .rounded(px(8.))
                .items_center()
                .justify_center()
                .bg(move || rgb(if active() { MINT } else { 0x24313f }))
                .on_press(move || values.set(scene::SHOTS[i]))
                .child(
                    text(name)
                        .text_size(px(14.))
                        .text_color(move || rgb(if active() { INK } else { 0xffffff })),
                ),
        );
    }
    let preview = view()
        .flex_1()
        .rounded(px(10.))
        .items_center()
        .justify_center()
        .bg(rgb(0x080e14))
        .child(when(
            move || on.get(),
            move || {
                image(move || {
                    ImageSrc::rgba(scene::WIDTH, scene::HEIGHT, scene::render(values.get()))
                })
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ResizeMode::Contain)
            },
        ))
        .child(when(
            move || !on.get(),
            || {
                text("Ready to frame your shot")
                    .text_color(rgb(MUTED))
                    .text_size(px(21.))
            },
        ));
    let left = view()
        .flex_1()
        .gap(px(13.))
        .child(preview)
        .child(
            view()
                .flex_row()
                .justify_between()
                .child(text("SCENES").text_size(px(12.)).text_color(rgb(MUTED)))
                .child(
                    text(move || {
                        if on.get() {
                            "Simulated preview"
                        } else {
                            "Preview off"
                        }
                    })
                    .text_size(px(13.))
                    .text_color(rgb(MUTED)),
                ),
        )
        .child(shots);
    view()
        .flex_1()
        .bg(rgb(INK))
        .p(px(24.))
        .gap(px(20.))
        .child(header)
        .child(
            view()
                .flex_1()
                .flex_row()
                .gap(px(20.))
                .child(left)
                .child(controls),
        )
}

#[component]
pub fn Panel() -> impl IntoElement {
    nsh_core::element::desktop::set_quit_mode(nsh_core::desktop::QuitMode::LastWindowClosed);
    let mut attributes = nsh_core::desktop::WindowAttributes::default();
    attributes.min_size = Some(Some(nsh_core::Size::new(px(780.), px(500.))));
    window()
        .id("main")
        .attributes(attributes)
        .title("Open 360 — Native Shell")
        .content(content)
}
fn main() -> std::process::ExitCode {
    let code = platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<Panel>()),
        platform::AppOptions {
            title: "Open 360 — Native Shell".into(),
            size: (990, 660),
            ..Default::default()
        },
    );
    if std::env::args().any(|a| a == "--bench") {
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
    code
}
