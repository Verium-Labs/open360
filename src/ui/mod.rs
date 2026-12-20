mod buttons;
mod controls;
mod device;
mod floating;
mod gimbal;
mod modes;
mod photos;
mod scenes;
mod toolbar;
mod view;
use crate::{
    app::{Open360, Preview, Readback},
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
}

// A window owns the camera and its timers. Signals hold only copyable handles,
// so callbacks cannot keep a closed controller or a USB session alive.
#[derive(Clone, Copy)]
struct Ui {
    state: Stored<WindowState>,
    revision: Signal<u64>,
    owner: Owner,
}
impl Ui {
    fn new(demo: bool) -> Self {
        let app = Open360::new(demo);
        Self {
            state: stored(WindowState {
                thumbs: photos::thumbnails(&app),
                app,
            }),
            revision: signal(0),
            owner: Owner::current(),
        }
    }
    fn read<T>(self, f: impl FnOnce(&Open360) -> T) -> T {
        self.revision.get();
        self.state.with(|s| f(&s.app))
    }
    fn thumbnail(self, index: usize) -> Option<ImageSrc> {
        self.revision.get();
        self.state.with(|s| s.thumbs.get(index).cloned().flatten())
    }
    fn update<T>(self, f: impl FnOnce(&mut Open360) -> T) -> T {
        let (output, pending) = self.state.with(|WindowState { app: s, thumbs }| {
            let revision = s.presets_revision();
            let output = f(s);
            if revision != s.presets_revision() {
                *thumbs = photos::thumbnails(s);
            }
            (output, s.take_readback())
        });
        self.revision.update(|n| *n += 1);
        if let Some(job) = pending {
            self.schedule(job);
        }
        output
    }
    fn schedule(self, job: Readback) {
        let delay = job.delay();
        self.owner
            .run(|| set_timeout(delay, move || self.update(|s| s.verify(job))));
    }
}
