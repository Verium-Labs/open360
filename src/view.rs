use super::*;
use std::borrow::Cow;
pub struct Icons;
impl AssetSource for Icons {
    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(vec![])
    }
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        if path == "Open360.png" {
            return Ok(Some(Cow::Borrowed(include_bytes!("../assets/Open360.png"))));
        }
        if let Some(n) = ["east", "south", "west", "north"]
            .iter()
            .position(|v| *v == path)
        {
            return Ok(Some(Cow::Owned(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128"><path transform="rotate({} 64 64)" fill="white" d="M64 64L109.255 18.745A64 64 0 0 1 109.255 109.255Z"/></svg>"#,n*90).into_bytes())));
        }
        let d = match path {
            "video" => "M3 5h12v14H3z M15 10l6-4v12l-6-4",
            "off" => "M2 2l20 20 M7 5h8v8 M15 10l6-4v12l-3-2 M3 6v13h12",
            "reset" => "M3 4v6h6 M3 10a9 9 0 1 1 1 7",
            "left" => "M15 5l-7 7 7 7",
            "right" => "M9 5l7 7-7 7",
            "minus" => "M3 12h18",
            "down" => "M5 9l7 7 7-7",
            "up" => "M5 15l7-7 7 7",
            "add" => "M12 3v18 M3 12h18",
            "link" => {
                "M6 3h12q4 0 4 4v4q0 4-4 4H6q-4 0-4-4V7q0-4 4-4 M9 15v4h6v-4 M5 21h14 M15 9a3 3 0 1 1-6 0 3 3 0 1 1 6 0"
            }
            "focus" => {
                "M2 8V3h5 M17 3h5v5 M22 16v5h-5 M7 21H2v-5 M16 12a4 4 0 1 1-8 0 4 4 0 1 1 8 0"
            }
            _ => return Ok(None),
        };
        Ok(Some(Cow::Owned(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{d}" fill="none" stroke="white" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>"#).into_bytes())))
    }
}
const BG: u32 = 0x1b1c20;
const SIDE: u32 = 0x242529;
const RULE: u32 = 0x38393d;
const LIGHT: u32 = 0xf5f5f6;
const TEXT: u32 = 0xc6c7cb;
const DIM: u32 = 0x9b9da5;
const GREEN: u32 = 0x28dda0;
fn icon(name: &'static str, size: f32, c: u32) -> Svg {
    svg().path(name).size(px(size)).text_color(rgb(c))
}
fn row() -> Div {
    div().flex().items_center()
}
fn col() -> Div {
    div().flex().flex_col()
}
fn txt(s: impl Into<SharedString>, n: f32, c: u32) -> Div {
    div().text_size(px(n)).text_color(rgb(c)).child(s.into())
}
fn button(name: &'static str) -> Div {
    row()
        .px(px(11.))
        .h(px(30.))
        .rounded(px(7.))
        .bg(rgb(0x34363c))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(0x44464c)))
        .child(txt(name, 12., LIGHT))
}
fn line() -> Div {
    row().justify_between().w_full().h(px(39.)).flex_shrink_0()
}
fn value(i: usize, v: i32) -> String {
    match i {
        0 | 1 => format!("{:.1}°", v as f32 / 3600.),
        2 => format!("{:.2}×", v as f32 / 100.),
        6 => format!("{:.1}EV", v as f32 / 100.),
        8 => format!("{v}K"),
        9..=12 | 16 => format!("{v}%"),
        _ => v.to_string(),
    }
}
impl Open360 {
    fn slider(&self, i: usize, cx: &mut Context<Self>) -> Div {
        let enabled = self.ok[i];
        let n = self.v[i];
        let (a, b) = match i {
            4 => (50, 6400),
            5 => (1, 1000),
            _ => LIMITS[i],
        };
        let left = 220. * ((n - a) as f32 / (b - a) as f32).clamp(0., 1.);
        let track = div().relative().w(px(232.)).h(px(18.)).child(
            div()
                .absolute()
                .top(px(8.))
                .w_full()
                .h(px(2.))
                .bg(rgb(0x48494e))
                .rounded_full(),
        );
        let track = if enabled {
            track
                .cursor_pointer()
                .child(
                    div()
                        .absolute()
                        .top(px(3.))
                        .left(px(left))
                        .size(px(12.))
                        .rounded_full()
                        .bg(rgb(if self.drag == Some(i) { GREEN } else { LIGHT })),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        s.drag = Some(i);
                        s.slide(i, e.position.x, w);
                        cx.notify()
                    }),
                )
        } else {
            track
        };
        col()
            .flex_shrink_0()
            .h(px(51.))
            .justify_center()
            .gap(px(0.))
            .child(
                row()
                    .justify_between()
                    .child(txt(NAMES[i], 13., if enabled { TEXT } else { DIM }))
                    .child(txt(
                        if enabled {
                            value(i, n)
                        } else {
                            "—".to_string()
                        },
                        12.,
                        DIM,
                    )),
            )
            .child(track)
    }
    fn toggle(&self, i: usize, cx: &mut Context<Self>) -> Div {
        let (lo, hi) = LIMITS[i];
        let on = self.v[i] == hi;
        let t = self.motion.fraction[i];
        let mix = |a: f32, b: f32| (a + (b - a) * t).round() as u32;
        let tint = (mix(70., 40.) << 16) | (mix(71., 221.) << 8) | mix(76., 160.);
        let l = line().child(txt(NAMES[i], 13., TEXT));
        if !self.ok[i] {
            return l.child(txt("Unavailable", 11., DIM));
        }
        l.child(
            row()
                .w(px(32.))
                .h(px(18.))
                .px(px(2.))
                .rounded_full()
                .bg(rgb(tint))
                .child(
                    div()
                        .ml(px(14. * t))
                        .size(px(14.))
                        .rounded_full()
                        .bg(rgb(0xffffff)),
                ),
        )
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |s, _, _, cx| {
                s.v[i] = if on { lo } else { hi };
                s.send(cx);
                cx.notify()
            }),
        )
    }
    fn section(&self, view: bool, cx: &mut Context<Self>) -> Div {
        let open = if view { self.view } else { self.image };
        let header = row()
            .h(px(52.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(RULE))
            .gap(px(12.))
            .cursor_pointer()
            .child(txt(if view { "View" } else { "Image" }, 14., LIGHT).flex_1())
            .when(open, |d| {
                d.child(
                    row()
                        .size(px(28.))
                        .justify_center()
                        .rounded_md()
                        .hover(|s| s.bg(rgb(RULE)))
                        .child(icon("reset", 16., DIM))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _, _, cx| {
                                cx.stop_propagation();
                                for i in 0..17 {
                                    if (i < 3) == view && s.ok[i] {
                                        s.v[i] = DEFAULT[i]
                                    }
                                }
                                s.send(cx);
                                cx.notify()
                            }),
                        ),
                )
            })
            .child(icon(if open { "up" } else { "down" }, 16., DIM))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _, _, cx| {
                    if view {
                        s.stick.stop();
                        s.view = !s.view
                    } else {
                        s.image = !s.image
                    }
                    cx.notify()
                }),
            );
        let outer = col().mx(px(24.)).flex_shrink_0().child(header);
        let fraction = self.motion.fraction[if view { 17 } else { 18 }];
        if fraction <= 0. {
            return outer;
        }
        let mut panel = col().flex_shrink_0().w_full();
        if view {
            let stick = &self.stick;
            let origin = stick.origin.clone();
            let mut pad = div()
                .relative()
                .size(px(128.))
                .rounded_full()
                .bg(rgb(0x2d3035))
                .cursor_pointer()
                .child(
                    canvas(move |b, _, _| origin.set(b.origin), |_, _, _, _| {})
                        .absolute()
                        .size_full(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, e: &MouseDownEvent, _, cx| s.press_pad(e.position, cx)),
                );
            let active = if stick.active() && stick.offset != (0., 0.) {
                gimbal::sector(stick.offset.0 * 1.6, stick.offset.1 * 1.6).filter(|n| *n < 4)
            } else {
                stick.hover.filter(|n| *n < 4)
            };
            if let Some(i) = active {
                pad = pad.child(
                    icon(["east", "south", "west", "north"][i], 128., 0x40454b)
                        .absolute()
                        .top_0()
                        .left_0(),
                )
            }
            for (i, (x, y, arrow)) in [
                (106., 64., "right"),
                (64., 106., "down"),
                (22., 64., "left"),
                (64., 22., "up"),
            ]
            .into_iter()
            .enumerate()
            {
                pad = pad.child(
                    icon(arrow, 16., if active == Some(i) { 0xffffff } else { DIM })
                        .absolute()
                        .top(px(y - 8.))
                        .left(px(x - 8.)),
                );
            }
            let (dx, dy) = if stick.drag.is_some() {
                stick.offset
            } else {
                (0., 0.)
            };
            let mut grip = div()
                .absolute()
                .left(px(42. + dx))
                .top(px(42. + dy))
                .size(px(44.))
                .rounded_full()
                .bg(rgb(if stick.drag.is_some() {
                    0x287562
                } else if stick.hover == Some(4) {
                    0x585e65
                } else {
                    0x45494e
                }));
            for n in 0..9 {
                grip = grip.child(
                    div()
                        .absolute()
                        .left(px(16. + 5. * (n % 3) as f32))
                        .top(px(16. + 5. * (n / 3) as f32))
                        .size(px(2.))
                        .rounded_full()
                        .bg(rgb(LIGHT)),
                )
            }
            let zoom_button = |delta: i32| {
                row()
                    .justify_center()
                    .size(px(40.))
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0x40454b)))
                    .child(
                        row()
                            .justify_center()
                            .size(px(14.))
                            .border_1()
                            .border_color(rgb(TEXT))
                            .rounded_full()
                            .child(icon(if delta > 0 { "add" } else { "minus" }, 10., TEXT)),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            if !s.ok[2] {
                                return;
                            }
                            s.sync_position();
                            s.v[2] = (s.v[2] + delta).clamp(100, 400);
                            s.send(cx);
                            cx.notify();
                        }),
                    )
            };
            let zoom = col()
                .w(px(40.))
                .h(px(120.))
                .items_center()
                .justify_between()
                .rounded_full()
                .bg(rgb(0x2d3035))
                .child(zoom_button(10))
                .child(txt(format!("{:.1} x", self.v[2] as f32 / 100.), 12., TEXT))
                .child(zoom_button(-10));
            return outer.child(
                panel.overflow_hidden().h(px(166. * fraction)).child(
                    row()
                        .flex_shrink_0()
                        .h(px(166.))
                        .gap(px(32.))
                        .justify_center()
                        .child(pad.child(grip))
                        .child(zoom),
                ),
            );
        }
        let mut height = 56.;
        for i in [15, 7, 8, 3, 4, 5, 6, 13, 16, 9, 10, 11, 12] {
            if !active(i, &self.v) {
                continue;
            }
            height += if matches!(i, 15 | 7 | 3 | 13) {
                39.
            } else {
                51.
            };
            panel = panel.child(if matches!(i, 15 | 7 | 3 | 13) {
                self.toggle(i, cx)
            } else {
                self.slider(i, cx)
            })
        }
        outer.child(
            panel
                .overflow_hidden()
                .h(px(height * fraction))
                .child(
                    line()
                        .child(txt("Anti-Flicker", 13., TEXT))
                        .child(if self.ok[14] {
                            row()
                                .cursor_pointer()
                                .gap(px(8.))
                                .child(txt(
                                    ["Off", "50Hz", "60Hz", "Auto"][self.v[14] as usize],
                                    13.,
                                    TEXT,
                                ))
                                .child(icon("down", 14., DIM))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|s, _, _, cx| {
                                        s.v[14] = (s.v[14] + 1) % 4;
                                        s.send(cx);
                                        cx.notify()
                                    }),
                                )
                        } else {
                            txt("Unavailable", 11., DIM)
                        }),
                )
                .child(div().flex_shrink_0().h(px(17.))),
        )
    }
    fn context(&self, i: usize, y: f32, cx: &mut Context<Self>) -> Div {
        let mut menu = col()
            .absolute()
            .right(px(18.))
            .top(px(y))
            .w(px(223.))
            .p(px(5.))
            .rounded(px(11.))
            .border_1()
            .border_color(rgb(0x47494d))
            .bg(rgb(0x2a2c31))
            .shadow_lg()
            .occlude();
        for (n, title) in [
            "Apply preset",
            "Rename…",
            "Update from camera",
            "Use preview frame",
            "Choose image…",
            "Remove image",
            "Delete preset…",
        ]
        .into_iter()
        .enumerate()
        {
            if n == 5 && self.presets[i].2.is_none() {
                continue;
            }
            let enabled = match n {
                0 | 2 => self.cam.is_some() || self.demo,
                3 => self.preview,
                _ => true,
            };
            if n == 3 || n == 6 {
                menu = menu.child(div().my(px(4.)).h(px(1.)).bg(rgb(0x44464a)))
            }
            let item = row().h(px(29.)).rounded(px(6.)).px(px(10.)).child(txt(
                title,
                12.,
                if !enabled {
                    0x767a80
                } else if n == 6 {
                    0xff8888
                } else {
                    LIGHT
                },
            ));
            menu = menu.child(if enabled {
                item.cursor_pointer()
                    .hover(|d| d.bg(rgb(0x41444b)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.menu = None;
                            s.remove = false;
                            s.edit = None;
                            match n {
                                0 => s.recall(i, cx),
                                1 => {
                                    s.selected = Some(i);
                                    s.renaming = true;
                                    s.edit = Some(s.presets[i].0.clone());
                                    w.focus(&s.focus, cx)
                                }
                                2 => s.update_camera(i),
                                3 => {
                                    if let Some(pic) = s
                                        .cam
                                        .as_ref()
                                        .and_then(Camera::snapshot)
                                        .and_then(photos::shrink)
                                    {
                                        s.assign(i, Some(pic))
                                    } else {
                                        s.status = "No preview frame available. Try again.".into()
                                    }
                                }
                                4 => s.choose(i, cx),
                                5 => s.assign(i, None),
                                _ => {
                                    s.selected = Some(i);
                                    s.remove = true
                                }
                            }
                            cx.notify()
                        }),
                    )
            } else {
                item
            });
        }
        menu
    }
    fn scenes(&self, cx: &mut Context<Self>) -> Div {
        let mut panel = col()
            .px(px(24.))
            .py(px(17.))
            .gap(px(12.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(RULE))
            .child(
                row()
                    .justify_between()
                    .child(txt("Scene presets", 14., LIGHT))
                    .child(
                        row()
                            .cursor_pointer()
                            .child(icon("add", 18., DIM))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|s, _, w, cx| {
                                    if s.presets.len() >= 12 {
                                        s.status = "12 preset limit".into()
                                    } else if s.ok.iter().all(|v| !*v) {
                                        s.status = "Connect the camera first".into()
                                    } else {
                                        s.selected = None;
                                        s.renaming = false;
                                        s.edit = Some(String::new());
                                        s.remove = false;
                                        w.focus(&s.focus, cx)
                                    }
                                    cx.notify()
                                }),
                            ),
                    ),
            );
        if self.presets.is_empty() && self.edit.is_none() {
            panel = panel.child(txt("Use + to save this view and image.", 12., DIM))
        }
        let mut tiles = row().flex_wrap().gap(px(8.));
        for (i, (name, v, _)) in self.presets.iter().enumerate() {
            let selected = self.selected == Some(i);
            let len = 34. * 100. / v[2] as f32;
            let x = (48. - len) * (0.5 + v[0] as f32 / 1044000.);
            let y = (48. - len) * (0.5 - v[1] as f32 / 720000.);
            let thumbnail = div()
                .relative()
                .size(px(50.))
                .bg(rgb(0x173b38))
                .border_1()
                .border_color(rgb(if selected { GREEN } else { 0x30504e }))
                .rounded(px(10.))
                .child(
                    div()
                        .absolute()
                        .top(px(y))
                        .left(px(x))
                        .size(px(len))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(rgb(0x89c9be)),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(y + len / 2. - 2.))
                        .left(px(x + len / 2. - 2.))
                        .size(px(4.))
                        .rounded_full()
                        .bg(rgb(GREEN)),
                );
            let thumbnail = if let Some(Some(photo)) = self.thumbs.get(i) {
                div()
                    .size(px(50.))
                    .rounded(px(10.))
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgb(if selected { GREEN } else { RULE }))
                    .child(img(photo.clone()).size_full().rounded(px(9.)))
            } else {
                thumbnail
            };
            tiles = tiles.child(
                col()
                    .w(px(52.))
                    .items_center()
                    .gap(px(5.))
                    .cursor_pointer()
                    .child(thumbnail)
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                            s.menu = Some((
                                i,
                                f32::from(e.position.y).clamp(
                                    8.,
                                    (f32::from(w.viewport_size().height) - 245.).max(8.),
                                ),
                            ));
                            cx.notify()
                        }),
                    )
                    .child(
                        txt(name.clone(), 11., if selected { LIGHT } else { DIM })
                            .w_full()
                            .truncate()
                            .text_center(),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            s.recall(i, cx);
                            cx.notify()
                        }),
                    ),
            );
        }
        if !self.presets.is_empty() {
            panel = panel.child(tiles)
        }
        if let Some(t) = &self.edit {
            panel = panel
                .child(
                    row()
                        .h(px(30.))
                        .bg(rgb(BG))
                        .px(px(8.))
                        .rounded_md()
                        .child(txt(
                            if t.is_empty() {
                                "Preset name…".into()
                            } else {
                                format!("{t}│")
                            },
                            13.,
                            LIGHT,
                        )),
                )
                .child(
                    row()
                        .gap(px(8.))
                        .child(button("Save").on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, _, _, cx| {
                                s.save();
                                cx.notify()
                            }),
                        ))
                        .child(button("Cancel").on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, _, _, cx| {
                                s.edit = None;
                                cx.notify()
                            }),
                        )),
                );
        } else if let Some(i) = self.selected {
            panel = panel.child(
                row()
                    .gap(px(8.))
                    .child(button("Update").on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            s.update_camera(i);
                            cx.notify()
                        }),
                    ))
                    .child(
                        button(if self.remove {
                            "Confirm delete"
                        } else {
                            "Delete"
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _, _, cx| {
                                if s.remove {
                                    let mut p = s.presets.clone();
                                    p.remove(i);
                                    s.persist(p);
                                } else {
                                    s.remove = true
                                }
                                cx.notify()
                            }),
                        ),
                    ),
            );
        }
        panel
    }
}
impl Render for Open360 {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tick_pad(w, cx);
        if self
            .motion
            .advance(&self.v, self.view, self.image, std::time::Instant::now())
        {
            w.request_animation_frame()
        }
        if self.preview {
            if let Some(c) = &self.cam {
                c.rect(w)
            }
        }
        let connected = self.cam.is_some() || self.demo;
        let preview = row()
            .relative()
            .overflow_hidden()
            .flex_1()
            .justify_center()
            .bg(rgb(0x0d1217))
            .rounded(px(10.))
            .when(!self.preview, |d| {
                let action = if connected {
                    "Start preview"
                } else {
                    "Connect camera"
                };
                // Draw the lens rings as quads. No full-size image or resize cache.
                let diameter = (w.viewport_size().width - px(344.))
                    .min(w.viewport_size().height - px(144.))
                    * 0.79;
                d.bg(linear_gradient(
                    155.,
                    linear_color_stop(rgb(0x142d30), 0.),
                    linear_color_stop(rgb(0x0b1016), 1.),
                ))
                .children(
                    [
                        (1., 0x53d6b52e),
                        (1.08, 0x53d6b515),
                        (1.19, 0x53d6b52a),
                        (1.43, 0x53d6b515),
                        (1.78, 0x53d6b510),
                    ]
                    .map(|(scale, color)| {
                        row().absolute().size_full().justify_center().child(
                            div()
                                .flex_shrink_0()
                                .size(diameter * scale)
                                .rounded_full()
                                .border_1()
                                .border_color(rgba(color)),
                        )
                    }),
                )
                .child(
                    col()
                        .items_center()
                        .gap(px(10.))
                        .child(img("Open360.png").size(px(82.)))
                        .child(
                            txt(
                                if connected {
                                    "Ready to frame your shot"
                                } else {
                                    "Connect your Insta360 Link"
                                },
                                22.,
                                LIGHT,
                            )
                            .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(txt(
                            if connected {
                                "Preview is off. Start it to adjust your framing."
                            } else {
                                "Plug the camera into a USB port to begin."
                            },
                            13.,
                            TEXT,
                        ))
                        .child(
                            row()
                                .mt(px(12.))
                                .rounded(px(10.))
                                .h(px(40.))
                                .px(px(18.))
                                .gap(px(8.))
                                .bg(rgb(GREEN))
                                .hover(|x| x.bg(rgb(0x60efbf)))
                                .cursor_pointer()
                                .child(icon("video", 18., BG))
                                .child(txt(action, 13., BG).font_weight(FontWeight::SEMIBOLD))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|s, _, w, cx| {
                                        if s.cam.is_none() {
                                            s.connect()
                                        } else {
                                            s.toggle_preview(w, cx)
                                        }
                                        cx.notify()
                                    }),
                                ),
                        ),
                )
            });
        let foot = row()
            .h(px(100.))
            .flex_shrink_0()
            .gap(px(15.))
            .child(
                row()
                    .gap(px(9.))
                    .h(px(36.))
                    .px(px(12.))
                    .bg(rgb(0x282b30))
                    .rounded(px(9.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(RULE)))
                    .child(icon(
                        if self.preview { "video" } else { "off" },
                        17.,
                        if self.preview { GREEN } else { 0xed565d },
                    ))
                    .child(txt(
                        if self.preview {
                            "Close preview"
                        } else if connected {
                            "Preview"
                        } else {
                            "Connect"
                        },
                        12.,
                        LIGHT,
                    ))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, w, cx| {
                            if s.cam.is_none() {
                                s.connect()
                            } else {
                                s.toggle_preview(w, cx)
                            }
                            cx.notify()
                        }),
                    ),
            )
            .child(txt(self.status.clone(), 12., DIM).flex_1());
        let main = col()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(px(32.))
            .child(
                div()
                    .h(px(if cfg!(windows) { 20. } else { 44. }))
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(preview)
            .child(foot);
        let device = row()
            .h(px(if cfg!(windows) { 76. } else { 86. }))
            .flex_shrink_0()
            .px(px(24.))
            .gap(px(14.))
            .child(icon("link", 36., TEXT))
            .child(
                col()
                    .flex_1()
                    .gap(px(6.))
                    .child(txt("Insta360 Link", 14., LIGHT))
                    .child(
                        row()
                            .gap(px(6.))
                            .child(
                                div()
                                    .size(px(6.))
                                    .bg(rgb(if connected { GREEN } else { DIM }))
                                    .rounded_full(),
                            )
                            .child(txt(
                                if self.demo {
                                    "Demo"
                                } else if connected {
                                    "Connected"
                                } else {
                                    "Offline"
                                },
                                11.,
                                DIM,
                            )),
                    ),
            )
            .child(
                row()
                    .size(px(26.))
                    .justify_center()
                    .cursor_pointer()
                    .rounded_md()
                    .hover(|s| s.bg(rgb(RULE)))
                    .child(icon("reset", 16., TEXT))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, _, cx| {
                            if s.cam.is_some() && s.ok.iter().any(|b| *b) {
                                s.refresh()
                            } else {
                                s.connect()
                            }
                            cx.notify()
                        }),
                    ),
            );
        let side = col()
            .w(px(280.))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(SIDE))
            .child(device)
            .child(
                col()
                    .id("settings")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(self.scenes(cx))
                    .child(self.section(true, cx))
                    .child(self.section(false, cx)),
            );
        row()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                s.move_pad(e, cx);
                if let Some(i) = s.drag {
                    if e.pressed_button == Some(MouseButton::Left) {
                        s.slide(i, e.position.x, w)
                    } else {
                        s.drag = None;
                        s.send(cx)
                    }
                    cx.notify()
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if s.stick.active() {
                        s.stick.stop();
                        cx.notify()
                    }
                    if s.drag.take().is_some() {
                        s.send(cx);
                        cx.notify()
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.stick.stop();
                    s.drag = None;
                    cx.notify()
                }),
            )
            .relative()
            .child(main)
            .child(side)
            .when_some(self.menu, |d, (i, y)| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, _, _, cx| {
                                s.menu = None;
                                cx.notify()
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|s, _, _, cx| {
                                s.menu = None;
                                cx.notify()
                            }),
                        ),
                )
                .child(self.context(i, y, cx))
            })
    }
}
