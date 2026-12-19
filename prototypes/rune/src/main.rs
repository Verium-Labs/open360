#[path = "../../scene.rs"]
mod scene;
use rune::{
    App, AppSpec, CpuFirst, Cx, Drag, El, Phase, Pixels, SurfaceFit, TextStyle, col, el, row,
    spacer, text,
};
use std::sync::Once;

const MINT: &str = "#63e1bc";
const INK: &str = "#0d141b";
const MUTED: &str = "#a2b4c3";
struct State {
    v: [i32; 4],
    frame: Option<Pixels>,
}
impl State {
    fn update(&mut self, values: [i32; 4], visible: bool) {
        self.v = values;
        self.frame =
            visible.then(|| Pixels::from_rgba(scene::WIDTH, scene::HEIGHT, scene::render(values)));
    }
}
fn color(s: &str) -> rune::Color {
    rune::color::hex(s).unwrap()
}
fn label(s: impl Into<String>, size: f32, c: &str) -> El {
    text(s.into())
        .font(TextStyle::new(size, 400.))
        .color(color(c))
}
fn action(name: &'static str, selected: bool, f: impl Fn(&mut State) + 'static) -> El {
    el().key(name)
        .role("button")
        .label(name)
        .h(40.)
        .center()
        .radius(8.)
        .fill(color(if selected { MINT } else { "#24313f" }))
        .on_press(f)
        .child(label(name, 14., if selected { INK } else { "#ffffff" }))
}
fn view(s: &State, cx: &mut Cx<State>) -> El {
    let cpu = cx.renderer_kind().is_cpu();
    static LOG: Once = Once::new();
    LOG.call_once(|| eprintln!("Rune renderer {:?}", cx.renderer_kind()));
    let on = s.frame.is_some();
    let header = row()
        .w_full()
        .h(40.)
        .gap(20.)
        .center_y()
        .child(label("Open 360", 25., "#ffffff"))
        .child(label(
            if cpu {
                "RUNE   /   CPU"
            } else {
                "RUNE   /   GPU"
            },
            12.,
            MINT,
        ))
        .child(spacer())
        .child(
            action(
                if on { "Stop preview" } else { "Start preview" },
                !on,
                |s| s.update(s.v, s.frame.is_none()),
            )
            .w(140.),
        );
    let mut controls = col()
        .w(264.)
        .h_full()
        .padding(20.)
        .gap(20.)
        .fill(color("#17222d"))
        .radius(12.)
        .child(label("Camera controls", 20., "#ffffff"));
    for (i, (name, min, max)) in [
        ("Zoom", 100, 300),
        ("Pan", -100, 100),
        ("Tilt", -100, 100),
        ("Exposure", -50, 50),
    ]
    .into_iter()
    .enumerate()
    {
        let v = s.v[i];
        let x = 210. * (v - min) as f32 / (max - min) as f32;
        let value = if i == 0 {
            format!("{:.2}×", v as f32 / 100.)
        } else {
            format!("{v:+}")
        };
        let bar = el()
            .size(224., 24.)
            .role("slider")
            .label(name)
            .on_drag(move |s: &mut State, d: &mut Drag, tx| {
                if matches!(d.phase, Phase::Down | Phase::Move) {
                    let mut values = s.v;
                    values[i] = min
                        + (((d.x - 7.) / 210.).clamp(0., 1.) * (max - min) as f32).round() as i32;
                    if values != s.v {
                        s.update(values, s.frame.is_some());
                    }
                    tx.instant();
                }
            })
            .child(
                el().size(210., 4.)
                    .absolute(7., 10.)
                    .radius(2.)
                    .fill(color("#394857")),
            )
            .child(
                el().size(x, 4.)
                    .absolute(7., 10.)
                    .radius(2.)
                    .fill(color(MINT)),
            )
            .child(
                el().size(14., 14.)
                    .absolute(x, 5.)
                    .radius(7.)
                    .fill(color(MINT)),
            );
        controls = controls.child(
            col()
                .key(name)
                .gap(6.)
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .child(label(name, 15., "#ffffff"))
                        .child(label(value, 14., MINT)),
                )
                .child(bar),
        );
    }
    controls = controls.child(spacer()).child(
        action("Reset controls", false, |s| {
            s.update(scene::SHOTS[0], s.frame.is_some())
        })
        .w_full(),
    );
    // Bound the image by the window, independently of its intrinsic pixel size.
    let (width, height) = cx.window_size();
    let left_width = (width - 332.).max(1.);
    let body_height = (height - 140.).max(1.);
    let preview = el()
        .size(left_width, (body_height - 84.).max(1.))
        .center()
        .fill(color("#080e14"))
        .radius(10.);
    let preview = if let Some(px) = &s.frame {
        preview.pixels_fit(px, SurfaceFit::Fit)
    } else {
        preview.child(label("Ready to frame your shot", 21., MUTED))
    };
    let mut shots = row().w_full().gap(10.);
    for (i, name) in ["01   Wide", "02   Sunset", "03   Ridge"]
        .into_iter()
        .enumerate()
    {
        shots = shots.child(
            action(name, s.v == scene::SHOTS[i], move |s| {
                s.update(scene::SHOTS[i], s.frame.is_some())
            })
            .grow(1.),
        );
    }
    let left = col()
        .size(left_width, body_height)
        .gap(13.)
        .child(preview)
        .child(
            row()
                .w_full()
                .justify_between()
                .child(label("SCENES", 12., MUTED))
                .child(label(
                    if on {
                        "Simulated preview"
                    } else {
                        "Preview off"
                    },
                    13.,
                    MUTED,
                )),
        )
        .child(shots);
    col()
        .w_full()
        .h_full()
        .fill(color(INK))
        .padding(24.)
        .pt(56.)
        .gap(20.)
        .child(header)
        .child(
            row()
                .w_full()
                .h(body_height)
                .gap(20.)
                .child(left)
                .child(controls),
        )
}
fn main() {
    let cpu = std::env::current_exe().unwrap().file_stem().unwrap() == "open360-runecpu";
    let mut app = AppSpec::new(
        if cpu {
            "Open 360 — Rune CPU"
        } else {
            "Open 360 — Rune GPU"
        },
        (990., 660.),
        || {
            let mut s = State {
                v: scene::SHOTS[0],
                frame: None,
            };
            s.update(s.v, !std::env::args().any(|a| a == "--paused"));
            s
        },
        view,
    );
    app.min_size = Some((780., 530.));
    App::new(app)
        .cpu_first(if cpu { CpuFirst::Only } else { CpuFirst::Off })
        .try_run()
        .unwrap();
    if std::env::args().any(|a| a == "--bench") {
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
}
