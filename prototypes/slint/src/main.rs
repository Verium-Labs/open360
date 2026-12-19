#[path = "../../scene.rs"]
mod scene;
use slint::{ComponentHandle, Image, SharedPixelBuffer};

slint::slint! {
#[edition = "1.19"]
component Action inherits Rectangle {
    in property<string> label;
    in property<bool> selected;
    callback activate();
    height: 40px;
    border-radius: 8px;
    background: selected ? #63e1bc : area.has-hover ? #374957 : #24313f;
    Text { text: root.label; font-size: 14px; color: root.selected ? #0d141b : white;
        horizontal-alignment: center; vertical-alignment: center; }
    area := TouchArea { mouse-cursor: pointer; clicked => { root.activate(); } }
}
component Control inherits Rectangle {
    in property<string> label;
    in property<int> value;
    in property<int> low;
    in property<int> high;
    callback adjust(int);
    height: 48px;
    Text { x: 0px; y: 0px; text: root.label; color: white; font-size: 15px; height: 20px; }
    Text { x: 0px; y: 0px; width: parent.width; text: root.low == 100 ? (root.value / 100) + "×" : (root.value > 0 ? "+" : "") + root.value;
        color: #63e1bc; font-size: 14px; horizontal-alignment: right; height: 20px; }
    track := Rectangle {
        x: 7px; y: 35px; width: parent.width - 14px; height: 4px;
        background: #394857; border-radius: 2px;
        fill := Rectangle { x: 0px; width: parent.width * (root.value - root.low) / (root.high - root.low);
            background: #63e1bc; border-radius: 2px; }
        Rectangle { width: 14px; height: 14px; x: fill.width - 7px; y: -5px;
            border-radius: 7px; background: #63e1bc; }
    }
    TouchArea {
        x: 0px; width: parent.width; y: 24px; height: 24px; mouse-cursor: pointer;
        function apply() { root.adjust(round(root.low + clamp((self.mouse-x - 7px) / track.width, 0, 1) * (root.high - root.low))); }
        pointer-event(event) => { if event.kind == PointerEventKind.down { self.apply(); } }
        moved => { if self.pressed { self.apply(); } }
    }
}
export component Panel inherits Window {
    title: "Open 360 — Slint"; background: #0d141b;
    preferred-width: 990px; preferred-height: 660px;
    min-width: 780px; min-height: 500px;
    in property<image> frame;
    in property<bool> active;
    in property<int> shot;
    in property<[int]> values;
    callback change(int,int);
    VerticalLayout {
        padding: 24px; spacing: 20px;
        HorizontalLayout {
            spacing: 20px; height: 40px;
            Text { text: "Open 360"; color: white; font-size: 25px; vertical-alignment: center; }
            Text { text: "SLINT   /   SOFTWARE"; color: #63e1bc; font-size: 12px; vertical-alignment: center; }
            Rectangle { horizontal-stretch: 1; }
            Action { width: 140px; label: root.active ? "Stop preview" : "Start preview";
                selected: !root.active; activate => { root.change(5,0); } }
        }
        HorizontalLayout {
            spacing: 20px;
            VerticalLayout {
                spacing: 13px;
                Rectangle { background: #080e14; border-radius: 10px; vertical-stretch: 1;
                    if !root.active: Text { text: "Ready to frame your shot"; color: #a2b4c3; font-size: 21px; horizontal-alignment: center; vertical-alignment: center; }
                    if root.active: Image { width: parent.width; height: parent.height; source: root.frame; image-fit: contain; } }
                HorizontalLayout {
                    Text { text: "SCENES"; font-size: 12px; color: #a2b4c3; }
                    Text { text: root.active ? "Simulated preview" : "Preview off"; font-size: 13px;
                        color: #a2b4c3; horizontal-alignment: right; }
                }
                HorizontalLayout {
                    spacing: 10px;
                    for name[i] in ["01   Wide", "02   Sunset", "03   Ridge"]: Action {
                        label: name; selected: root.shot == i; activate => { root.change(4,i); }
                    }
                }
            }
            Rectangle {
                width: 264px; background: #17222d; border-radius: 12px;
                VerticalLayout {
                    padding: 20px; spacing: 20px;
                    Text { text: "Camera controls"; font-size: 20px; color: white; height: 24px; }
                    for name[i] in ["Zoom", "Pan", "Tilt", "Exposure"]: Control {
                        label: name; low: i == 0 ? 100 : i == 3 ? -50 : -100;
                        high: i == 0 ? 300 : i == 3 ? 50 : 100;
                        value: root.values[i]; adjust(v) => { root.change(i,v); }
                    }
                    Rectangle { vertical-stretch: 1; }
                    Action { label: "Reset controls"; activate => { root.change(4,0); } }
                }
            }
        }
    }
}
}
fn main() -> Result<(), slint::PlatformError> {
    let panel = Panel::new()?;
    let weak = panel.as_weak();
    let mut values = scene::SHOTS[0];
    let mut on = !std::env::args().any(|a| a == "--paused");
    panel.on_change(move |i, v| {
        let p = weak.unwrap();
        match i {
            0..=3 => values[i as usize] = v,
            4 => values = scene::SHOTS[v as usize],
            5 => on = !on,
            _ => {}
        }
        p.set_values(std::rc::Rc::new(slint::VecModel::from(values.to_vec())).into());
        p.set_shot(
            scene::SHOTS
                .iter()
                .position(|s| *s == values)
                .map_or(-1, |i| i as i32),
        );
        p.set_active(on);
        if on {
            p.set_frame(Image::from_rgba8(SharedPixelBuffer::clone_from_slice(
                &scene::render(values),
                scene::WIDTH,
                scene::HEIGHT,
            )));
        } else {
            p.set_frame(Image::default());
        }
    });
    panel.invoke_change(6, 0);
    if std::env::args().any(|a| a == "--bench") {
        let weak = panel.as_weak();
        panel.window().on_close_requested(move || {
            weak.unwrap().set_frame(Image::default());
            slint::Timer::single_shot(std::time::Duration::from_secs(5), || {
                let _ = slint::quit_event_loop();
            });
            slint::CloseRequestResponse::HideWindow
        });
        panel.show()?;
        slint::run_event_loop_until_quit()
    } else {
        panel.run()
    }
}
