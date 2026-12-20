use std::{sync::mpsc, time::Instant};

/// Record completion on the worker. A delayed UI poll must not turn a
/// successful save into a timeout, or accept a genuinely late reply.
pub(super) struct Reply<T>(mpsc::Sender<(Instant, T)>);
impl<T> Reply<T> {
    pub(super) fn complete(self, value: T) {
        let _ = self.0.send((Instant::now(), value));
    }
}
pub(super) struct Pending<T> {
    rx: mpsc::Receiver<(Instant, T)>,
    deadline: Instant,
}
impl<T> Pending<T> {
    pub(super) fn new(deadline: Instant) -> (Reply<T>, Self) {
        let (tx, rx) = mpsc::channel();
        (Reply(tx), Self { rx, deadline })
    }
    pub(super) fn poll(&self) -> Option<Result<T, ()>> {
        self.poll_at(Instant::now())
    }
    fn poll_at(&self, now: Instant) -> Option<Result<T, ()>> {
        match self.rx.try_recv() {
            Ok((completed, value)) if completed < self.deadline => Some(Ok(value)),
            Err(mpsc::TryRecvError::Empty) if now < self.deadline => None,
            _ => Some(Err(())),
        }
    }
}

/// Wait only for startup. Never join a thread that may be inside a driver.
/// After timeout, send fails and the worker retains ownership of cleanup.
pub(super) fn start<T: Send + 'static>(
    deadline: Instant,
    run: impl FnOnce(mpsc::Sender<T>) + Send + 'static,
) -> Result<T, mpsc::RecvTimeoutError> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("DirectShow preview".into())
        .spawn(move || run(tx))
        .map_err(|_| mpsc::RecvTimeoutError::Disconnected)?;
    wait(rx, deadline)
}

fn wait<T>(rx: mpsc::Receiver<T>, deadline: Instant) -> Result<T, mpsc::RecvTimeoutError> {
    let result = rx.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    if Instant::now() >= deadline {
        Err(mpsc::RecvTimeoutError::Timeout)
    } else {
        result
    }
}

type Job = Box<dyn FnOnce() + Send>;

/// Keep the DirectShow thread for the lifetime of the selected camera, but
/// release the entire graph and its COM apartment between preview cycles.
#[derive(Clone, Default)]
pub(crate) struct PreviewWorker(std::sync::Arc<std::sync::Mutex<Option<mpsc::SyncSender<Job>>>>);
impl PreviewWorker {
    pub(super) fn start<T: Send + 'static>(
        &self,
        deadline: Instant,
        run: impl FnOnce(mpsc::Sender<T>) + Send + 'static,
    ) -> Result<T, mpsc::RecvTimeoutError> {
        use mpsc::RecvTimeoutError::{Disconnected, Timeout};
        let (tx, rx) = mpsc::channel();
        {
            let mut slot = self.0.lock().map_err(|_| Disconnected)?;
            if slot.is_none() {
                let (send, jobs) = mpsc::sync_channel::<Job>(1);
                std::thread::Builder::new()
                    .name("DirectShow preview".into())
                    .spawn(move || {
                        for job in jobs {
                            job();
                        }
                    })
                    .map_err(|_| Disconnected)?;
                *slot = Some(send);
            }
            let job: Job = Box::new(move || {
                if Instant::now() < deadline {
                    run(tx);
                }
            });
            match slot.as_ref().unwrap().try_send(job) {
                Ok(()) => {}
                Err(mpsc::TrySendError::Full(_)) => return Err(Timeout),
                Err(mpsc::TrySendError::Disconnected(_)) => {
                    *slot = None;
                    return Err(Disconnected);
                }
            }
        }
        wait(rx, deadline)
    }
}
#[cfg(test)]
mod tests {
    use super::super::lease::Lease;
    use super::*;
    use std::{collections::BTreeSet, sync::Mutex, time::Duration};

    #[test]
    fn stuck_camera_does_not_block_another_device() {
        static ACTIVE: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());
        let acquire = |id| Lease::acquire(&ACTIVE, id, Instant::now() + Duration::from_millis(50));
        let a = acquire(1).unwrap();
        assert!(acquire(1).is_none());
        assert!(acquire(2).is_some());
        drop(a);
        assert!(acquire(1).is_some());
    }
    #[test]
    fn preview_reuses_one_thread_and_bounds_queued_retries() {
        let worker = PreviewWorker::default();
        let deadline = Instant::now() + Duration::from_secs(2);
        let run = |tx: mpsc::Sender<_>| tx.send(std::thread::current().id()).unwrap();
        let first = worker.start(deadline, run).unwrap();
        assert_eq!(worker.start(deadline, run).unwrap(), first);
        let (resume, rx) = mpsc::channel();
        worker
            .start(deadline, move |tx| {
                tx.send(()).unwrap();
                rx.recv().unwrap();
            })
            .unwrap();
        assert_eq!(
            worker.start(Instant::now() + Duration::from_millis(10), run),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
        assert_eq!(
            worker.start(deadline, run),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
        resume.send(()).unwrap();
    }
    #[test]
    fn delayed_ui_accepts_only_timely_completions() {
        let deadline = Instant::now() + Duration::from_secs(2);
        let late_poll = deadline + Duration::from_secs(10);
        let (reply, pending) = Pending::new(deadline);
        reply.complete(true);
        assert_eq!(pending.poll_at(late_poll), Some(Ok(true)));
        let (_reply, stalled) = Pending::<bool>::new(deadline);
        assert_eq!(stalled.poll_at(late_poll), Some(Err(())));
    }
    #[test]
    fn stalled_commands_and_late_results() {
        let (tx, mut pending) = Pending::new(Instant::now() + Duration::from_secs(2));
        assert_eq!(pending.poll(), None);
        pending.deadline = Instant::now();
        tx.complete(true);
        assert_eq!(pending.poll(), Some(Err(())));
        let (tx, pending) = Pending::<bool>::new(Instant::now() + Duration::from_secs(2));
        drop(tx);
        assert_eq!(pending.poll(), Some(Err(())));
    }
    #[test]
    fn late_startup_cannot_publish_a_session() {
        let (resume, stalled) = mpsc::channel();
        let (done, cleanup) = mpsc::channel();
        let result = start(Instant::now() + Duration::from_millis(10), move |ready| {
            stalled.recv().unwrap();
            done.send(ready.send(42).is_err()).unwrap();
        });
        assert_eq!(result, Err(mpsc::RecvTimeoutError::Timeout));
        resume.send(()).unwrap();
        assert!(cleanup.recv_timeout(Duration::from_secs(2)).unwrap());
    }

    #[test]
    fn startup_reports_success_and_early_failure() {
        let deadline = Instant::now() + Duration::from_secs(2);
        assert_eq!(start(deadline, |ready| ready.send(42).unwrap()), Ok(42));
        assert_eq!(
            start::<()>(deadline, drop),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }
}
