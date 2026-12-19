#[path = "../../scene.rs"]
mod scene;
use iced::widget::{button, column, container, image, row, slider, space, text};
use iced::{Center, Color, Element, Fill, Size, Task, border, color, window};

#[cfg(all(feature = "gpu", feature = "software"))]
compile_error!("Select one renderer per benchmark build");
const GPU: bool = cfg!(feature = "gpu");
const MINT: Color = color!(0x63e1bc);
const INK: Color = color!(0x0d141b);
const MUTED: Color = color!(0xa2b4c3);
#[derive(Debug, Clone)]
enum Msg {
    Set(usize, i32),
    Shot(usize),
    Toggle,
    Reset,
    Open,
    Closed,
    Quit,
}
struct Panel {
    values: [i32; 4],
    on: bool,
    frame: image::Handle,
}
impl Panel {
    fn frame(v: [i32; 4], on: bool) -> image::Handle {
        if !on {
            return image::Handle::from_rgba(1, 1, vec![0; 4]);
        }
        image::Handle::from_rgba(scene::WIDTH, scene::HEIGHT, scene::render(v))
    }
    fn boot() -> (Self, Task<Msg>) {
        let (_, task) = window::open(window::Settings {
            size: Size::new(990., 660.),
            min_size: Some(Size::new(780., 500.)),
            position: window::Position::Centered,
            ..Default::default()
        });
        let values = scene::SHOTS[0];
        let on = !std::env::args().any(|a| a == "--paused");
        (
            Self {
                values,
                on,
                frame: Self::frame(values, on),
            },
            task.map(|_| Msg::Open),
        )
    }
    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Set(i, v) => self.values[i] = v,
            Msg::Shot(i) => self.values = scene::SHOTS[i],
            Msg::Reset => self.values = scene::SHOTS[0],
            Msg::Toggle => self.on = !self.on,
            Msg::Open => return Task::none(),
            Msg::Closed if std::env::args().any(|a| a == "--bench") => {
                self.frame = image::Handle::from_rgba(1, 1, vec![0; 4]);
                return Task::perform(
                    async {
                        std::thread::sleep(std::time::Duration::from_secs(5));
                    },
                    |_| Msg::Quit,
                );
            }
            Msg::Closed | Msg::Quit => return iced::exit(),
        }
        if self.on || matches!(msg, Msg::Toggle) {
            self.frame = Self::frame(self.values, self.on);
        }
        Task::none()
    }
    fn view(&self, _: window::Id) -> Element<'_, Msg> {
        let action = |name: &'static str, selected: bool, msg| {
            button(text(name).size(14).center().width(Fill))
                .padding(11)
                .width(Fill)
                .style(move |_, status| button::Style {
                    background: Some(
                        if selected {
                            MINT
                        } else if matches!(
                            status,
                            button::Status::Hovered | button::Status::Pressed
                        ) {
                            color!(0x374957)
                        } else {
                            color!(0x24313f)
                        }
                        .into(),
                    ),
                    text_color: if selected { INK } else { Color::WHITE },
                    border: border::rounded(8),
                    ..Default::default()
                })
                .on_press(msg)
        };
        let mut controls = column![text("Camera controls").size(20)].spacing(20);
        for (i, (label, min, max)) in [
            ("Zoom", 100, 300),
            ("Pan", -100, 100),
            ("Tilt", -100, 100),
            ("Exposure", -50, 50),
        ]
        .into_iter()
        .enumerate()
        {
            let v = self.values[i];
            let value = if i == 0 {
                format!("{:.2}×", v as f32 / 100.)
            } else {
                format!("{v:+}")
            };
            controls = controls.push(
                column![
                    row![
                        text(label).size(15),
                        space().width(Fill),
                        text(value).size(14).color(MINT)
                    ],
                    slider(min..=max, v, move |v| Msg::Set(i, v))
                        .step(1)
                        .style(|theme, s| {
                            let mut style = slider::default(theme, s).with_circular_handle(7);
                            style.rail.backgrounds = (MINT.into(), color!(0x394857).into());
                            style.handle.background = MINT.into();
                            style
                        })
                ]
                .spacing(7),
            );
        }
        let controls =
            controls
                .push(space().height(Fill))
                .push(action("Reset controls", false, Msg::Reset));
        let mut shots = row![].spacing(10);
        for (i, label) in ["01   Wide", "02   Sunset", "03   Ridge"]
            .into_iter()
            .enumerate()
        {
            shots = shots.push(action(label, self.values == scene::SHOTS[i], Msg::Shot(i)));
        }
        let preview: Element<'_, Msg> = if self.on {
            image(self.frame.clone())
                .content_fit(iced::ContentFit::Contain)
                .width(Fill)
                .height(Fill)
                .into()
        } else {
            text("Ready to frame your shot")
                .size(21)
                .color(MUTED)
                .into()
        };
        let left = column![
            container(preview)
                .center(Fill)
                .style(|_| container::Style::default()
                    .background(color!(0x080e14))
                    .border(border::rounded(10))),
            row![
                text("SCENES").size(12).color(MUTED),
                space().width(Fill),
                text(if self.on {
                    "Simulated preview"
                } else {
                    "Preview off"
                })
                .size(13)
                .color(MUTED)
            ],
            shots
        ]
        .spacing(13)
        .width(Fill);
        let header = row![
            text("Open 360").size(25),
            text(if GPU {
                "ICED   /   WGPU"
            } else {
                "ICED   /   SOFTWARE"
            })
            .color(MINT)
            .size(12),
            space().width(Fill),
            container(action(
                if self.on {
                    "Stop preview"
                } else {
                    "Start preview"
                },
                !self.on,
                Msg::Toggle
            ))
            .width(140)
        ]
        .spacing(20)
        .align_y(Center);
        container(
            column![
                header,
                row![
                    left,
                    container(controls)
                        .width(264)
                        .height(Fill)
                        .padding(20)
                        .style(|_| container::Style::default()
                            .background(color!(0x17222d))
                            .border(border::rounded(12)))
                ]
                .spacing(20)
                .height(Fill)
            ]
            .spacing(20),
        )
        .padding(24)
        .width(Fill)
        .height(Fill)
        .style(|_| {
            container::Style::default()
                .background(INK)
                .color(Color::WHITE)
        })
        .into()
    }
}
fn main() -> iced::Result {
    iced::daemon(Panel::boot, Panel::update, Panel::view)
        .title(if GPU {
            "Open 360 — Iced WGPU"
        } else {
            "Open 360 — Iced"
        })
        .subscription(|_| window::close_events().map(|_| Msg::Closed))
        .run()
}
