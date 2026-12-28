mod buttons;
mod settings_window;
mod style;
use crate::i18n::tr;
use style::palette;
mod camera_settings;
mod capture;
mod controls;
mod device;
mod floating;
mod gimbal;
pub(crate) mod hotkeys;
mod modes;
mod photos;
mod scenes;
mod toolbar;
mod view;
use crate::{
    app::{Open360, Readback},
    camera,
};
use nsh_core::{
    element::ImageSrc,
    prelude::{Owner, Signal, Stored, set_timeout, signal, stored},
};
pub use view::run;

struct WindowState {
    app: Open360,
    thumbs: Vec<Option<ImageSrc>>,
    queue: crate::app::ReadbackQueue,
}

// A window owns the camera and its timers. Signals hold only copyable handles,
// so callbacks cannot keep a closed controller or a USB session alive.
#[derive(Clone, Copy)]
struct Ui {
    state: Stored<WindowState>,
    revision: Signal<u64>,
    owner: Owner,
    hotkeys: hotkeys::Runtime,
    style: Signal<u64>,
    stick_offset: Signal<(f32, f32)>,
    settings_open: Signal<bool>,
    settings_window: Stored<Option<nsh_core::element::desktop::WindowRef>>,
}
impl Ui {
    fn new(demo: bool, style: Signal<u64>) -> Self {
        let mut app = Open360::new(demo);
        let initial = app.take_readback();
        let ui = Self {
            state: stored(WindowState {
                queue: Default::default(),
                thumbs: photos::thumbnails(&app),
                app,
            }),
            revision: signal(0),
            owner: Owner::current(),
            hotkeys: hotkeys::Runtime::new(),
            style,
            stick_offset: signal((0., 0.)),
            settings_open: signal(false),
            settings_window: stored(None),
        };
        if let Some(job) = initial {
            ui.schedule(job);
        }
        ui
    }
    // Rebuild presentation only, keeping the native camera host and session alive.
    fn styled<E: nsh_core::element::IntoElement>(
        self,
        render: impl Fn() -> E + 'static,
    ) -> impl nsh_core::element::IntoElement {
        nsh_core::element::dynamic(move || {
            self.style.get();
            nsh_core::element::dark();
            nsh_core::element::untracked(&render)
        })
    }
    fn read<T>(self, f: impl FnOnce(&Open360) -> T) -> T {
        self.revision.get();
        self.state.with(|s| f(&s.app))
    }
    fn thumbnail(self, index: usize) -> Option<ImageSrc> {
        self.revision.get();
        self.state.with(|s| s.thumbs.get(index).cloned().flatten())
    }
    // Pointer movement only affects the stick. Camera ticks still use the full update path.
    fn drag_stick(self, x: f32, y: f32) {
        let offset = self.state.with(|s| {
            s.app.stick.drag(x, y);
            s.app.stick.deflection()
        });
        if self.stick_offset.get_untracked() != offset {
            self.stick_offset.set(offset);
        }
    }
    fn update<T>(self, f: impl FnOnce(&mut Open360) -> T) -> T {
        let (output, pending, dragging, released) =
            self.state.with(|WindowState { app: s, thumbs, .. }| {
                let adjusting = s.adjusting();
                let revision = s.presets_revision();
                let output = f(s);
                if revision != s.presets_revision() {
                    *thumbs = photos::thumbnails(s);
                }
                (
                    output,
                    s.take_readback(),
                    s.stick.dragging(),
                    adjusting && !s.adjusting(),
                )
            });
        self.revision.update(|n| *n += 1);
        // Release, cancellation and the safety timeout all end the drag.
        if !dragging && self.stick_offset.get_untracked() != (0., 0.) {
            self.stick_offset.set((0., 0.));
        }
        if let Some(job) = pending {
            self.schedule(job);
        }
        if released {
            self.resume_queue();
        }
        output
    }
    fn schedule(self, job: Readback) {
        let delay = job.delay();
        if delay.is_zero() {
            self.enqueue(job);
        } else {
            self.owner
                .run(|| set_timeout(delay, move || self.enqueue(job)));
        }
    }

    fn enqueue(self, job: Readback) {
        self.state.with(|s| s.queue.push(job));
        self.resume_queue();
    }

    fn resume_queue(self) {
        if !self.state.with(|s| s.queue.start(&s.app)) {
            return;
        }
        self.owner.run(|| {
            nsh_core::prelude::spawn(async move {
                while let Some(job) = self.state.with(|s| s.queue.next_job(&s.app)) {
                    let source = self.state.with(|s| s.app.reader(&job));
                    let result = match source {
                        Some(source) => nsh_core::prelude::blocking(move || source.run())
                            .await
                            .ok()
                            .flatten(),
                        None => {
                            self.state.with(|s| s.app.discard(&job));
                            continue;
                        }
                    };
                    self.update(|s| s.complete(job, result));
                }
            })
        });
    }
}
