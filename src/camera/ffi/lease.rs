use std::{
    collections::BTreeSet,
    sync::Mutex,
    time::{Duration, Instant},
};
/// Held through native teardown. A stuck filter can only reserve its own device.
pub(super) struct Lease(&'static Mutex<BTreeSet<u32>>, u32);
impl Lease {
    pub(super) fn wait_for_release(active: &Mutex<BTreeSet<u32>>, deadline: Instant) -> bool {
        while Instant::now() < deadline {
            if active.lock().is_ok_and(|set| set.is_empty()) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[cfg(target_os = "macos")]
    pub(super) fn try_acquire(active: &'static Mutex<BTreeSet<u32>>, id: u32) -> Option<Self> {
        if active.lock().ok()?.insert(id) {
            Some(Self(active, id))
        } else {
            None
        }
    }
    pub(super) fn acquire(
        active: &'static Mutex<BTreeSet<u32>>,
        id: u32,
        deadline: Instant,
    ) -> Option<Self> {
        while Instant::now() < deadline {
            if active.lock().ok()?.insert(id) {
                return Some(Self(active, id));
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        None
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        if let Ok(mut active) = self.0.lock() {
            active.remove(&self.1);
        }
    }
}

#[cfg(test)]
#[test]
fn shutdown_requires_teardown_acknowledgement_and_is_bounded() {
    static ACTIVE: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());
    let deadline = Instant::now() + Duration::from_secs(2);
    let alive = Lease::acquire(&ACTIVE, 1, deadline).unwrap();
    assert!(!Lease::wait_for_release(
        &ACTIVE,
        Instant::now() + Duration::from_millis(5)
    ));
    drop(alive);
    assert!(Lease::wait_for_release(&ACTIVE, deadline));
}
