#[test]
#[ignore = "Uses a real original Link. Temporarily changes zoom and image controls, then restores them."]
fn hardware_presets() {
    use crate::settings::{Availability, COUNT, LIMITS, Values};
    use crate::{camera::Camera, presets};
    let cam = Camera::open().expect("Original Link");
    let (start, ok) = cam.read();
    println!("Start {start:?} available {ok:?}");
    let mut mask = [false; COUNT];
    for i in [2, 9, 10, 11, 12] {
        assert!(ok[i]);
        mask[i] = true
    }
    struct Restore<'a>(&'a Camera, Values, Availability);
    impl Drop for Restore<'_> {
        fn drop(&mut self) {
            let mut fake = self.1;
            for i in [2, 9, 10, 11, 12] {
                fake[i] = -1;
            }
            let ret = self.0.apply(self.1, fake, self.2);
            println!("Restore {ret:?}");
        }
    }
    let guard = Restore(&cam, start, mask);
    let mut one = start;
    let mut two = start;
    for i in [2, 9, 10, 11, 12] {
        let (a, b) = LIMITS[i];
        one[i] = (start[i] + 5).min(b);
        two[i] = (start[i] - 5).max(a);
    }
    let bytes = serde_json::to_vec(&vec![("First", one), ("Second", two)]).unwrap();
    let mut pass = true;
    for presets::Preset {
        name,
        values: target,
        ..
    } in presets::parse(&bytes).unwrap()
    {
        let (last, _) = cam.read();
        let result = cam.apply(target, last, mask);
        std::thread::sleep(std::time::Duration::from_millis(450));
        let (actual, readable) = cam.read();
        println!("{name}: {result:?}, read {actual:?}");
        pass &=
            result.is_ok() && (0..COUNT).all(|i| !mask[i] || readable[i] && actual[i] == target[i]);
    }
    drop(guard);
    std::thread::sleep(std::time::Duration::from_millis(450));
    let (actual, readable) = cam.read();
    println!("End {actual:?}");
    assert!(
        (0..COUNT).all(|i| !mask[i] || readable[i] && actual[i] == start[i]),
        "Restore mismatch"
    );
    assert!(pass, "Preset mismatch");
}
