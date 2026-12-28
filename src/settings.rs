//! Control order is shared by the device protocol and portable presets.
pub const HDR: usize = 15;
pub const COUNT: usize = 17;
pub type Availability = [bool; COUNT];
pub type Values = [i32; COUNT];
pub const DEFAULT: Values = [
    0, 0, 100, 2, 400, 33, 0, 1, 5500, 50, 50, 50, 50, 1, 1, 0, 0,
];
pub const NAMES: [&str; COUNT] = [
    "Pan",
    "Tilt",
    "Zoom",
    "Exposure",
    "ISO",
    "Shutter",
    "Exposure Compensation",
    "White balance",
    "Temperature",
    "Brightness",
    "Contrast",
    "Saturation",
    "Sharpness",
    "Auto Focus",
    "Anti-Flicker",
    "HDR",
    "Focus",
];
pub const LIMITS: [(i32, i32); COUNT] = [
    (-522000, 522000),
    (-324000, 360000),
    (100, 400),
    (1, 2),
    (1, 65535),
    (1, 65535),
    (-300, 300),
    (0, 1),
    (2800, 10000),
    (0, 100),
    (0, 100),
    (0, 100),
    (0, 100),
    (0, 1),
    (0, 3),
    (0, 1),
    (0, 100),
];
pub fn active(i: usize, v: &Values) -> bool {
    match i {
        4 | 5 => v[3] == 1,
        8 => v[7] == 0,
        16 => v[13] == 0,
        _ => true,
    }
}
pub fn valid(v: &Values) -> bool {
    v.iter().zip(LIMITS).all(|(n, (a, b))| (a..=b).contains(n))
}
// Live Overhead overlaps the privacy tilt range.
pub fn parked(values: &Values, live_overhead: bool) -> bool {
    !live_overhead && values[1] < -260_000
}

pub fn merge_camera(
    old: Values,
    camera: Values,
    ok: Availability,
    live_overhead: bool,
) -> (Values, bool) {
    let framing = ok[0] && ok[1] && ok[2] && !parked(&camera, live_overhead);
    let mut merged = old;
    for i in 0..COUNT {
        if ok[i] && (i >= 3 || framing) {
            merged[i] = camera[i]
        }
    }
    (merged, framing)
}
#[test]
fn ranges() {
    assert!(valid(&DEFAULT));
    let mut v = DEFAULT;
    v[2] = 401;
    assert!(!valid(&v));
    assert!(!active(4, &v));
    assert!(!active(8, &v));
}
#[test]
fn update_from_camera_preserves_unreadable_controls_and_parked_position() {
    let mut original = DEFAULT;
    original[2] = 180;
    original[9] = 42;
    let mut actual = DEFAULT;
    actual[0] = 7200;
    actual[1] = -292680;
    actual[10] = 70;
    let mut ok = [true; COUNT];
    ok[9] = false;
    let (merged, framed) = merge_camera(original, actual, ok, false);
    assert!(!framed);
    assert_eq!(&merged[0..3], &original[0..3]);
    assert_eq!(merged[9], 42);
    assert_eq!(merged[10], 70);
    actual[1] = 3600;
    let (merged, framed) = merge_camera(original, actual, ok, false);
    assert!(framed);
    assert_eq!(&merged[0..3], &actual[0..3]);
}
