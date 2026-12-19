#[path = "../../scene.rs"]
mod scene;
use eframe::egui::*;
const MINT: Color32 = Color32::from_rgb(99, 225, 188);
const INK: Color32 = Color32::from_rgb(13, 20, 27);
const MUTED: Color32 = Color32::from_rgb(162, 180, 195);
struct Panel {
    values: [i32; 4],
    on: bool,
    frame: Option<TextureHandle>,
}
fn action(ui: &mut Ui, area: Rect, label: &str, active: bool) -> bool {
    ui.put(
        area,
        Button::new(RichText::new(label).size(14.).color(if active {
            INK
        } else {
            Color32::WHITE
        }))
        .fill(if active {
            MINT
        } else {
            Color32::from_rgb(36, 49, 63)
        })
        .stroke(Stroke::NONE)
        .corner_radius(8.),
    )
    .clicked()
}
fn label(ui: &Ui, at: Pos2, align: Align2, name: &str, size: f32, color: Color32) {
    ui.painter()
        .text(at, align, name, FontId::proportional(size), color);
}
impl eframe::App for Panel {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        CentralPanel::default()
            .frame(Frame::new().fill(INK).inner_margin(24))
            .show(ctx, |ui| {
                let old = self.values;
                let area = ui.max_rect();
                let top = area.left_top();
                label(
                    ui,
                    top + vec2(0., 20.),
                    Align2::LEFT_CENTER,
                    "Open 360",
                    25.,
                    Color32::WHITE,
                );
                label(
                    ui,
                    top + vec2(135., 20.),
                    Align2::LEFT_CENTER,
                    "EGUI   /   WGPU",
                    12.,
                    MINT,
                );
                if action(
                    ui,
                    Rect::from_min_size(area.right_top() - vec2(140., 0.), vec2(140., 40.)),
                    if self.on {
                        "Stop preview"
                    } else {
                        "Start preview"
                    },
                    !self.on,
                ) {
                    self.on = !self.on;
                }
                let panel =
                    Rect::from_min_max(area.right_top() + vec2(-264., 60.), area.right_bottom());
                ui.painter()
                    .rect_filled(panel, 12., Color32::from_rgb(23, 34, 45));
                let p = panel.min + vec2(20., 20.);
                label(
                    ui,
                    p,
                    Align2::LEFT_TOP,
                    "Camera controls",
                    20.,
                    Color32::WHITE,
                );
                ui.spacing_mut().slider_width = 224.;
                ui.visuals_mut().selection.bg_fill = MINT;
                ui.visuals_mut().widgets.inactive.bg_fill = Color32::from_rgb(57, 72, 87);
                ui.visuals_mut().widgets.inactive.fg_stroke.color = MINT;
                for (i, (title, range)) in [
                    ("Zoom", 100..=300),
                    ("Pan", -100..=100),
                    ("Tilt", -100..=100),
                    ("Exposure", -50..=50),
                ]
                .into_iter()
                .enumerate()
                {
                    let at = p + vec2(0., 44. + i as f32 * 68.);
                    label(ui, at, Align2::LEFT_TOP, title, 15., Color32::WHITE);
                    let v = self.values[i];
                    let formatted = if i == 0 {
                        format!("{:.2}×", v as f32 / 100.)
                    } else {
                        format!("{v:+}")
                    };
                    label(
                        ui,
                        at + vec2(224., 0.),
                        Align2::RIGHT_TOP,
                        &formatted,
                        14.,
                        MINT,
                    );
                    ui.put(
                        Rect::from_min_size(at + vec2(0., 24.), vec2(224., 22.)),
                        Slider::new(&mut self.values[i], range)
                            .trailing_fill(true)
                            .show_value(false),
                    );
                }
                if action(
                    ui,
                    Rect::from_min_size(panel.left_bottom() + vec2(20., -60.), vec2(224., 40.)),
                    "Reset controls",
                    false,
                ) {
                    self.values = scene::SHOTS[0];
                }
                let preview = Rect::from_min_max(
                    top + vec2(0., 60.),
                    pos2(panel.left() - 20., area.bottom() - 82.),
                );
                let width = (preview.width() - 20.) / 3.;
                label(
                    ui,
                    preview.left_bottom() + vec2(0., 20.),
                    Align2::LEFT_CENTER,
                    "SCENES",
                    12.,
                    MUTED,
                );
                label(
                    ui,
                    preview.right_bottom() + vec2(0., 20.),
                    Align2::RIGHT_CENTER,
                    if self.on {
                        "Simulated preview"
                    } else {
                        "Preview off"
                    },
                    13.,
                    MUTED,
                );
                for (i, name) in ["01   Wide", "02   Sunset", "03   Ridge"]
                    .into_iter()
                    .enumerate()
                {
                    if action(
                        ui,
                        Rect::from_min_size(
                            area.left_bottom() + vec2((width + 10.) * i as f32, -40.),
                            vec2(width, 40.),
                        ),
                        name,
                        self.values == scene::SHOTS[i],
                    ) {
                        self.values = scene::SHOTS[i];
                        ctx.request_repaint();
                    }
                }
                ui.painter()
                    .rect_filled(preview, 10., Color32::from_rgb(8, 14, 20));
                if self.on {
                    if self.frame.is_none() || old != self.values {
                        let pixels = ColorImage::from_rgba_unmultiplied(
                            [scene::WIDTH as usize, scene::HEIGHT as usize],
                            &scene::render(self.values),
                        );
                        self.frame =
                            Some(ctx.load_texture("landscape", pixels, TextureOptions::LINEAR));
                        ctx.request_repaint();
                    }
                    if let Some(frame) = &self.frame {
                        let size = frame.size_vec2();
                        let scale = (preview.width() / size.x).min(preview.height() / size.y);
                        ui.painter().image(
                            frame.id(),
                            Rect::from_center_size(preview.center(), size * scale),
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            Color32::WHITE,
                        );
                    }
                } else {
                    self.frame = None;
                    label(
                        ui,
                        preview.center(),
                        Align2::CENTER_CENTER,
                        "Ready to frame your shot",
                        21.,
                        MUTED,
                    );
                }
            });
    }
}
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([990., 660.])
            .with_min_inner_size([780., 500.]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "Open 360 — egui",
        options,
        Box::new(|cc| {
            let info = cc.wgpu_render_state.as_ref().unwrap().adapter.get_info();
            #[cfg(target_os = "macos")]
            assert_eq!(info.backend, wgpu::Backend::Metal);
            eprintln!("egui on {:?} ({})", info.backend, info.name);
            Ok(Box::new(Panel {
                values: scene::SHOTS[0],
                on: !std::env::args().any(|a| a == "--paused"),
                frame: None,
            }))
        }),
    )?;
    if std::env::args().any(|a| a == "--bench") {
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
    Ok(())
}
