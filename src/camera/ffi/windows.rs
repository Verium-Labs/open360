//! A preview owns a separate DirectShow source for the selected device.
//! Both COM filters stay on their owning threads. Only owned data crosses channels.
use super::{MicError, PreviewError, frames::Frames, lease::Lease, worker};
use ::windows::{
    Win32::{
        Foundation::*,
        Media::{DirectShow::*, MediaFoundation::*},
        System::Com::*,
    },
    core::{BSTR, GUID, IUnknown, Interface, w},
};
use std::time::Instant;
mod device;
mod graph;
mod microphone;
mod recording;
pub(super) use device::{Device, devices, open};
pub(super) use graph::Session;
pub(crate) use microphone::microphones;
use std::{
    io::Write,
    sync::{Mutex, mpsc},
    time::Duration,
};

// The Windows shell calls process::exit. Keep its root alive until every
// published session has run Drop (including the recording writer's Finalize).
static ACTIVE: Mutex<std::collections::BTreeSet<u32>> =
    Mutex::new(std::collections::BTreeSet::new());
static QUITTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn quitting() -> bool {
    QUITTING.load(std::sync::atomic::Ordering::Acquire)
}
pub(crate) async fn shutdown() {
    QUITTING.store(true, std::sync::atomic::Ordering::Release);
    let _ = nsh_core::prelude::blocking(|| {
        let deadline = Instant::now() + Duration::from_secs(10);
        if !Lease::wait_for_release(&ACTIVE, deadline) {
            log("Timed out waiting for preview shutdown");
        }
    })
    .await;
}
type Command = Box<dyn FnOnce(&mut Session) + Send>;
pub(crate) enum Action {
    Start(std::path::PathBuf),
    Stop,
    Pause,
    Mirror(bool),
    Mic(Option<String>),
}
pub struct PreviewTarget {
    commands: mpsc::Sender<Command>,
    pub(super) frames: Frames,
    pub(super) gate: recording::CaptureGate,
    pub(super) mirrored: bool,
    pending: Option<worker::Pending<(Action, bool)>>,
}
impl Drop for PreviewTarget {
    fn drop(&mut self) {
        self.gate.stop();
    }
}
impl PreviewTarget {
    #[cfg(test)]
    pub(super) fn pending_action(action: Action) -> Self {
        let (commands, _) = mpsc::channel();
        let frames = Frames::new(1, 1, 32).unwrap();
        frames.publish(&[0; 4]);
        let (tx, pending) = worker::Pending::new(Instant::now() + Duration::from_secs(2));
        tx.complete((action, true));
        let gate = recording::CaptureGate::default();
        gate.start();
        Self {
            commands,
            gate,
            frames,
            mirrored: false,
            pending: Some(pending),
        }
    }
    pub(super) fn size(&self) -> Option<(u32, u32)> {
        Some(self.frames.size)
    }
    pub(super) fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn submit(&mut self, action: Action, paused: bool) {
        if self.busy() {
            return;
        }
        match action {
            Action::Start(_) => self.gate.start(),
            Action::Stop => self.gate.stop(),
            Action::Mic(_) => self.gate.mute(),
            _ => {}
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        let (tx, pending) = worker::Pending::new(deadline);
        self.pending = Some(pending);
        let _ = self.commands.send(Box::new(move |session| {
            if Instant::now() < deadline {
                let ok = match &action {
                    Action::Start(path) => session.start(path),
                    Action::Stop => session.stop(),
                    Action::Pause => {
                        session.pause(!paused);
                        true
                    }
                    Action::Mirror(value) => session.mirror(*value),
                    Action::Mic(id) => session.set_mic(id.as_deref()).is_ok(),
                };
                tx.complete((action, ok));
            }
        }));
    }
    pub(super) fn poll(&mut self) -> Option<Result<(Action, bool), ()>> {
        if !self.frames.ready() {
            return Some(Err(()));
        }
        if self.pending.is_none() && self.gate.take_mic_failure() {
            return Some(Ok((Action::Mic(None), false)));
        }
        let result = self.pending.as_ref()?.poll()?;
        if matches!(result, Ok((Action::Start(_), false))) {
            self.gate.stop();
        }
        self.pending = None;
        Some(result)
    }
}

fn log(stage: &str) {
    let dir = crate::preferences::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("preview.log"))
    {
        let _ = writeln!(file, "{:?} {stage}", std::time::SystemTime::now());
    }
}

fn stage(deadline: Instant, name: &str) -> Option<()> {
    log(name);
    (Instant::now() < deadline).then_some(())
}

pub async fn preview_target(
    deadline: Instant,
    worker: worker::PreviewWorker,
    id: u32,
    (height, fps): (u32, u32),
    mirror: bool,
) -> Result<PreviewTarget, PreviewError> {
    nsh_core::prelude::blocking(move || {
        let result = worker.start(deadline, move |tx| {
            // Allow a closing graph to release the device on a format change.
            // A stuck driver must not accumulate more open sessions on retries.
            let Some(_lease) = Lease::acquire(&ACTIVE, id, deadline) else {
                return;
            };
            if quitting() {
                return;
            }
            log(&format!("Opening {height}p {fps} fps"));
            let Some(mut session) = Session::open(id, height, fps, deadline) else {
                return;
            };
            if stage(deadline, "Mirror").is_none() {
                return;
            }
            let mirrored = if session.mirror(mirror) {
                mirror
            } else {
                session.initial_mirror()
            };
            if !session.recorder.frames.ready() {
                return;
            }
            let (commands, queue) = mpsc::channel::<Command>();
            if tx
                .send(PreviewTarget {
                    commands,
                    frames: session.recorder.frames.clone(),
                    gate: session.recorder.gate.clone(),
                    pending: None,
                    mirrored,
                })
                .is_ok()
            {
                while !quitting() {
                    match queue.recv_timeout(Duration::from_millis(100)) {
                        Ok(command) if !quitting() => command(&mut session),
                        Ok(_) => break,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                    if session.device_lost() {
                        session.recorder.frames.disconnect();
                        log("Camera disconnected");
                        break;
                    }
                }
            }
            // Dropping the target (including after a timeout) closes the queue.
            // Release every COM interface here, before uninitializing COM.
        });
        match result {
            Ok(target) => {
                log("Ready");
                Ok(target)
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                log("Timed out");
                Err(PreviewError::TimedOut)
            }
            Err(_) => {
                log("Failed");
                Err(PreviewError::Unavailable)
            }
        }
    })
    .await
    .map_err(|_| PreviewError::Unavailable)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stalled_finalization_does_not_block_the_ui_or_replacement_session() {
        let (commands, queue) = mpsc::channel::<Command>();
        let frames = Frames::new(1, 1, 32).unwrap();
        frames.publish(&[1; 4]);
        let mut target = PreviewTarget {
            commands,
            gate: Default::default(),
            frames: frames.clone(),
            pending: None,
            mirrored: false,
        };
        target.gate.start();
        target.gate.allow_audio();
        let callback_gate = target.gate.clone();
        assert!(callback_gate.video());
        target.submit(Action::Mirror(true), false);
        assert!(target.busy());
        assert!(target.poll().is_none());
        frames.disconnect();
        assert!(matches!(target.poll(), Some(Err(()))));
        drop(target);
        assert!(!callback_gate.video());
        callback_gate.allow_audio();
        assert!(!callback_gate.video());
        drop(queue);
        let (commands, queue) = mpsc::channel::<Command>();
        let frames = Frames::new(1, 1, 32).unwrap();
        frames.publish(&[2; 4]);
        let mut target = PreviewTarget {
            commands,
            gate: Default::default(),
            frames,
            pending: None,
            mirrored: false,
        };
        assert!(target.poll().is_none());
        drop(queue);
        target.submit(Action::Pause, false);
        assert!(matches!(target.poll(), Some(Err(()))));
    }
}
