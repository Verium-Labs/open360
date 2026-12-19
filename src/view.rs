use crate::{Ui, camera, controls, scenes};
use crate::{device, modes, toolbar};
use nsh_core::{
    desktop::{QuitMode, WindowAttributes},
    element::{ImageSrc, desktop},
    prelude::*,
};
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(windows)]
use nsh_platform_windows as platform;

#[cfg(target_os = "macos")]
fn logo(size: u32) -> ImageSrc {
    let pixels = ::image::load_from_memory(include_bytes!("../assets/Open360.png"))
        .expect("embedded app icon")
        .thumbnail(size, size)
        .into_rgba8();
    ImageSrc::rgba(pixels.width(), pixels.height(), pixels.into_raw())
}

pub(crate) fn toggle(ui: Ui, host: ElementRef) {
    let start = ui.update(|s| {
        if s.demo {
            s.status = "Demo mode · Live preview requires a camera".into();
            return false;
        }
        if s.cam.is_none() {
            s.connect();
            if s.cam.is_none() {
                return false;
            }
        }
        if s.preview {
            s.cam.as_ref().unwrap().stop();
            s.preview = false;
            s.resolution = None;
            s.status = "Preview closed".into();
        } else if !s.starting {
            s.starting = true;
            s.status = "Opening preview…".into();
            return true;
        }
        false
    });
    if start {
        // Keep the request tied to the controller window.
        ui.owner.run(|| {
            spawn(async move {
                let result = match host.node() {
                    Some(node) => camera::preview_target(node).await,
                    None => Err(1),
                };
                ui.update(|s| s.preview_result(result));
            })
        });
    }
}

fn preview(ui: Ui, host: ElementRef) -> impl IntoElement {
    let artwork = ::image::load_from_memory(include_bytes!("../assets/preview.png"))
        .expect("preview artwork")
        .thumbnail(1024, 384)
        .into_rgba8();
    let src = ImageSrc::rgba(artwork.width(), artwork.height(), artwork.into_raw());
    let offset = signal(60f32);
    let placeholder = move || {
        view()
        .absolute()
        .inset_0()
        .bg(rgb(0x060606))
        .child(
            image(src.clone())
                .absolute()
                .bottom(px(0.))
                .w_full()
                .aspect_ratio(8. / 3.),
        )
        .child(
            view()
                .mt(move || px(offset.get()))
                .items_center()
                .gap(px(5.))
                .child(
                    text("Preview closed")
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xffffff)),
                )
                .child(
                    text(
                        "You can select Insta360 Link in third-party applications to stream video.",
                    )
                    .px(px(20.))
                    .text_center()
                    .text_color(rgb(0xa0a1a3))
                    .text_size(px(12.)),
                ),
        )
    };
    // Keep the native parent mounted during preview. Only hide its empty state.
    view()
        .flex_1()
        .element_ref(&host)
        .bg(rgb(0x080e14))
        .overflow_hidden()
        .rounded(px(12.))
        .on_layout(move |b: &nsh_core::Bounds<nsh_core::Points>| {
            offset.set(b.size.height.0 * 0.092);
            #[cfg(windows)]
            if ui.read(|s| s.preview)
                && let Some(node) = host.node()
            {
                spawn(async move {
                    if let Ok(target) = camera::preview_target(node).await {
                        ui.read(|s| {
                            if s.preview
                                && let Some(c) = &s.cam
                            {
                                c.rect(target)
                            }
                        });
                    }
                });
            }
        })
        .child(when(move || ui.read(|s| !s.preview), placeholder))
}

fn controller() -> impl IntoElement {
    let ui = Ui::new(std::env::args().any(|a| a == "--demo"));
    let host = element_ref();
    on_key("escape", move |_| {
        ui.update(|s| {
            s.edit = None;
            s.renaming = false;
            s.remove = false;
            s.stick.stop();
        })
    });
    let window = desktop::current_window();
    on_key("mod+w", move |_| window.close());
    let width = signal(940f32);
    let bar = view()
        .h(px(117.))
        .flex_shrink_0()
        .on_layout(move |b: &nsh_core::Bounds<nsh_core::Points>| width.set(b.size.width.0))
        .child(
            view()
                .absolute()
                .left(px(0.))
                .top(px(32.))
                .child(toolbar::camera_buttons(ui, host)),
        )
        .child(when(
            move || width.get() >= 810.,
            || {
                view()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .child(modes::modes())
                    .pointer_events(PointerEvents::None)
            },
        ))
        .child(when(
            move || width.get() >= 450.,
            || {
                view()
                    .absolute()
                    .right(px(0.))
                    .top(px(0.))
                    .child(modes::tools())
            },
        ));
    let left = view()
        .flex_1()
        .px(px(32.))
        .child(
            view()
                .h(px(41.))
                .window_drag(true)
                .justify_center()
                .items_center()
                .child(
                    text(move || {
                        ui.read(|s| match s.status.as_str() {
                            "Connected"
                            | "Demo  ·  No camera access"
                            | "Preview on"
                            | "Preview closed" => String::new(),
                            _ => s.status.clone(),
                        })
                    })
                    .text_size(px(12.))
                    .text_color(rgb(0xb9bec1))
                    .truncate(),
                ),
        )
        .child(preview(ui, host))
        .child(bar);
    let panel = view()
        .w(px(276.))
        .flex_shrink_0()
        .bg(rgb(0x222528))
        .child(view().h(px(41.)).window_drag(true))
        .child(device::device(ui))
        .child(
            scroll().flex_1().child(
                view()
                    .child(scenes::scenes(ui))
                    .child(controls::controls(ui)),
            ),
        );
    view()
        .flex_row()
        .flex_1()
        .bg(rgb(0x1a1d1f))
        .child(left)
        .child(panel)
}

#[component]
pub fn App() -> impl IntoElement {
    let open = signal(true);
    let current = stored(None::<desktop::WindowRef>);
    #[cfg(target_os = "macos")]
    {
        desktop::set_quit_mode(QuitMode::Explicit);
        let show = move || {
            if let Some(window) = current.get() {
                window.focus()
            } else {
                open.set(true)
            }
        };
        desktop::on_reopen(show);
        desktop::set_tray(desktop::tray().icon(logo(44)).tooltip("open360").menu([
            desktop::MenuItem::new("Show open360").on_select(show),
            desktop::MenuItem::separator(),
            desktop::MenuItem::new("Quit open360").on_select(desktop::quit),
        ]));
    }
    #[cfg(windows)]
    desktop::set_quit_mode(QuitMode::LastWindowClosed);
    let mut attributes = WindowAttributes::default();
    let mut title_bar = nsh_core::desktop::TitleBarOptions::default();
    title_bar.style = nsh_core::desktop::TitleBarStyle::Hidden;
    title_bar.height = Some(px(38.));
    attributes.title_bar = Some(title_bar);
    attributes.min_size = Some(Some(nsh_core::Size::new(px(780.), px(540.))));
    desktop::window()
        .id("controller")
        .title("open360")
        .attributes(attributes)
        .default_size(nsh_core::Size::new(px(1340.), px(840.)))
        .open(open)
        .on_open_change(move |e| {
            if !e.open {
                current.replace(None);
            }
            open.set(e.open);
        })
        .content(move || {
            current.replace(Some(desktop::current_window()));
            controller()
        })
}

pub fn run() -> std::process::ExitCode {
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<App>()),
        platform::AppOptions {
            title: "open360".into(),
            size: (1340, 840),
            #[cfg(target_os = "macos")]
            activation_policy: platform::ActivationPolicy::Accessory,
            #[cfg(windows)]
            app_id: "local.frame.link".into(),
            ..Default::default()
        },
    )
}
