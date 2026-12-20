use super::{Ui, camera, controls, scenes};
use super::{capture, device, modes, toolbar};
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
#[allow(unsafe_code)]
fn dock_visible(visible: bool) {
    unsafe extern "C" {
        fn controller_set_dock_visible(visible: bool);
    }
    // The native bridge queues the policy change on AppKit's main thread.
    unsafe { controller_set_dock_visible(visible) }
}

pub(crate) fn toggle(ui: Ui, host: ElementRef) {
    if ui.update(super::Open360::toggle_preview) {
        // Keep the request tied to the controller window.
        ui.owner.run(|| {
            spawn(async move {
                let result = match host.node() {
                    Some(node) => {
                        camera::preview_target(
                            node,
                            ui.read(|s| s.device_id()),
                            ui.read(|s| s.preview_format()),
                        )
                        .await
                    }
                    None => Err(1),
                };
                ui.update(|s| s.preview_result(result));
            })
        });
    }
}

fn preview(ui: Ui, host: ElementRef) -> impl IntoElement {
    let artwork = ::image::load_from_memory(include_bytes!("../../assets/preview.png"))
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
                    text(move || {ui.style.get();crate::ui::tr("Preview closed")})
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xffffff)),
                )
                .child(
                    text(
                        move || {ui.style.get();crate::ui::tr("You can select Insta360 Link in third-party applications to stream video.")},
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
            if ui.read(|s| s.preview().is_live())
                && let Some(node) = host.node()
            {
                spawn(async move {
                    if let Ok(target) = camera::preview_target(
                        node,
                        ui.read(|s| s.device_id()),
                        ui.read(|s| s.preview_format()),
                    )
                    .await
                    {
                        ui.read(|s| s.resize_preview(target));
                    }
                });
            }
        })
        .child(when(
            move || ui.read(|s| !s.preview().is_live()),
            placeholder,
        ))
}

const PANEL: f32 = 276.;
const PADDING: f32 = 32.;
const MIN_BAR: f32 = modes::WIDTH + 2. * (toolbar::WIDTH + 12.);
const MIN_WIDTH: f32 = PANEL + 2. * PADDING + MIN_BAR;

fn controller(compact: Signal<bool>, style: Signal<u64>) -> impl IntoElement {
    let ui = Ui::new(std::env::args().any(|a| a == "--demo"), style);
    let host = element_ref();
    super::hotkeys::install(ui, host);
    on_key("mod+,", move |_| super::settings_window::show(ui));
    on_key("escape", move |_| {
        ui.update(|s| {
            s.cancel();
            s.stick.stop();
        })
    });
    let window = desktop::current_window();
    on_key("mod+w", move |_| window.close());
    // The expanded capture controls fit within the same width as the preview controls.
    let side = px(toolbar::WIDTH);
    let bar = ui.styled(move || {
        view()
            .h(px(90.))
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .child(
                view()
                    .w(side)
                    .items_start()
                    .child(toolbar::camera_buttons(ui, host)),
            )
            .child(view().flex_1().items_center().child(modes::modes(ui)))
            .child(view().w(side).items_end().child(capture::tools(ui)))
    });
    let left = view()
        .flex_1()
        .px(px(PADDING))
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
                            _ => {
                                ui.style.get();
                                crate::ui::tr(&s.status)
                            }
                        })
                    })
                    .text_size(px(12.))
                    .text_color(move || {
                        ui.style.get();
                        rgb(crate::ui::palette().muted)
                    })
                    .truncate(),
                )
                .child(ui.styled(move || super::settings_window::launcher(ui)))
                .child(ui.styled(move || super::floating::launcher(compact))),
        )
        .child(preview(ui, host))
        .child(bar);
    let panel = ui.styled(move || {
        view()
            .w(px(PANEL))
            .flex_shrink_0()
            .bg(rgb(crate::ui::palette().panel))
            // Windows draws the system caption buttons over the top right of the client area.
            .child(when(
                || cfg!(windows),
                || view().h(px(38.)).flex_none().window_drag(true),
            ))
            .child(device::device(ui))
            .child(
                scroll().flex_1().child(
                    view()
                        .child(scenes::scenes(ui))
                        .child(controls::controls(ui)),
                ),
            )
    });
    view()
        .direction(move || {
            ui.style.get();
            super::style::direction()
        })
        .flex_row()
        .flex_1()
        .bg(move || {
            ui.style.get();
            rgb(crate::ui::palette().background)
        })
        .child(left)
        .child(panel)
        .child(super::settings_window::window(ui))
        .child(when(
            move || compact.get(),
            move || super::floating::window(ui, compact),
        ))
}

#[component]
pub fn App() -> impl IntoElement {
    let style = signal(0u64);
    let open = signal(true);
    let compact = signal(false);
    let current = stored(None::<desktop::WindowRef>);
    #[cfg(target_os = "macos")]
    {
        desktop::set_quit_mode(QuitMode::Explicit);
        let show = move || {
            if let Some(window) = current.get() {
                compact.set(false);
                window.show();
                window.focus()
            } else {
                dock_visible(true);
                open.set(true)
            }
        };
        desktop::on_reopen(show);
        effect(move || {
            style.get();
            desktop::set_tray(
                desktop::tray()
                    .icon(ImageSrc::svg_markup(include_str!(
                        "../../assets/MenuBar.svg"
                    )))
                    .tooltip("Open360 Link")
                    .menu([
                        desktop::MenuItem::new(crate::ui::tr("Show Open360 Link")).on_select(show),
                        desktop::MenuItem::separator(),
                        desktop::MenuItem::new(crate::ui::tr("Quit Open360 Link"))
                            .on_select(desktop::quit),
                    ]),
            )
        });
    }
    #[cfg(windows)]
    desktop::set_quit_mode(QuitMode::LastWindowClosed);
    let mut attributes = WindowAttributes::default();
    let mut title_bar = nsh_core::desktop::TitleBarOptions::default();
    title_bar.style = nsh_core::desktop::TitleBarStyle::Hidden;
    title_bar.height = Some(px(38.));
    attributes.title_bar = Some(title_bar);
    attributes.min_size = Some(Some(nsh_core::Size::new(px(MIN_WIDTH), px(540.))));
    desktop::window()
        .id("controller")
        .title(crate::ui::tr("Open360 Link"))
        .attributes(attributes)
        .default_size(nsh_core::Size::new(px(1340.), px(840.)))
        .open(open)
        .on_open_change(move |e| {
            if !e.open {
                compact.set(false);
                current.replace(None);
                #[cfg(target_os = "macos")]
                dock_visible(false);
            }
            open.set(e.open);
        })
        .content(move || {
            current.replace(Some(desktop::current_window()));
            controller(compact, style)
        })
}

pub fn run() -> std::process::ExitCode {
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<App>()),
        platform::AppOptions {
            title: "Open360 Link".into(),
            size: (1340, 840),
            #[cfg(windows)]
            app_id: "local.frame.link".into(),
            ..Default::default()
        },
    )
}
