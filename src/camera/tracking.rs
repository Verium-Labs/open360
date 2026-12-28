//! Original Link UVC controls, following the Link SDK's SetTrackSpeed,
//! EnableExtendFuncWork and SetCompositionBias. The flags share a register
//! with HDR. The two signed composition offsets share a second register.
//! Reference: Insta360Develop/Link-SDK @ 2dd2c78, UVCCamera_mac/include/uvc_common.h.
//! For bits 7 and 8, follow the SDK enum identifiers (EnableSingleTapTracking,
//! EnableTracking). Their translated header comments appear transposed.
use super::Camera;

const SPEED: (i32, i32, usize) = (9, 18, 1);
// HDR writes and feature writes share one read-modify-write transaction.
pub(super) static FEATURE_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
const FEATURES: (i32, i32, usize) = (9, 27, 2);
const BIAS: (i32, i32, usize) = (9, 24, 4);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Feature {
    Mirror = 3,
    SingleTap = 7,
    AutoTracking = 8,
    SmartAdjustment = 9,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Speed(u8),
    Enable(Feature, bool),
    Horizontal(i16),
}

// Conservative range in native units. The SDK accepts i16 but does not
// publish per-firmware limits. Keep larger existing values readable.
pub(crate) const FINE_LIMIT: i16 = 100;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tracking {
    pub speed: Option<u8>,
    features: Option<u16>,
    bias: Option<[u8; 4]>,
}

impl Tracking {
    pub(crate) fn demo() -> Self {
        Self {
            speed: Some(1),
            features: Some((1 << Feature::AutoTracking as u8) | (1 << Feature::SingleTap as u8)),
            bias: Some([0; 4]),
        }
    }

    pub(crate) fn enabled(self, feature: Feature) -> Option<bool> {
        self.features.map(|v| v & (1 << feature as u8) != 0)
    }

    pub(crate) fn horizontal(self) -> Option<i16> {
        self.bias.map(|[lo, hi, ..]| i16::from_le_bytes([lo, hi]))
    }

    fn set(&mut self, change: Change) -> Option<()> {
        match change {
            Change::Speed(value @ 0..=2) => *self.speed.as_mut()? = value,
            Change::Enable(feature, on) => {
                let mask = 1 << feature as u8;
                let bits = self.features.as_mut()?;
                *bits = (*bits & !mask) | if on { mask } else { 0 };
            }
            Change::Horizontal(value) if (-FINE_LIMIT..=FINE_LIMIT).contains(&value) => {
                self.bias.as_mut()?[..2].copy_from_slice(&value.to_le_bytes());
            }
            _ => return None,
        }
        Some(())
    }

    pub(crate) fn apply(&mut self, camera: Option<&Camera>, change: Change) -> bool {
        let _guard = if camera.is_some() && matches!(change, Change::Enable(..)) {
            let Ok(guard) = FEATURE_WRITE.try_lock() else {
                return false;
            };
            Some(guard)
        } else {
            None
        };
        if let Some(camera) = camera
            && !self.refresh_change(camera, change)
        {
            return false;
        }
        let mut next = *self;
        if next.set(change).is_none() {
            return false;
        }
        let Some(camera) = camera else {
            *self = next;
            return true;
        };
        let sent = match change {
            Change::Speed(speed) => camera.transfer(true, SPEED, &mut [speed]),
            Change::Enable(..) => {
                camera.transfer(true, FEATURES, &mut next.features.unwrap().to_le_bytes())
            }
            Change::Horizontal(_) => camera.transfer(true, BIAS, &mut next.bias.unwrap()),
        };
        let verified = self.refresh_change(camera, change);
        sent && verified
            && match change {
                Change::Speed(speed) => self.speed == Some(speed),
                Change::Enable(feature, on) => self.enabled(feature) == Some(on),
                Change::Horizontal(value) => self.horizontal() == Some(value),
            }
    }

    fn refresh_change(&mut self, camera: &Camera, change: Change) -> bool {
        match change {
            Change::Enable(..) => self.refresh_features(camera),
            Change::Speed(_) => self.refresh_speed(camera),
            Change::Horizontal(_) => self.refresh_bias(camera),
        }
    }

    fn refresh_speed(&mut self, camera: &Camera) -> bool {
        let mut speed = [0];
        if !camera.transfer(false, SPEED, &mut speed) || speed[0] > 2 {
            return false;
        }
        self.speed = Some(speed[0]);
        true
    }

    fn refresh_bias(&mut self, camera: &Camera) -> bool {
        let mut bias = [0; 4];
        if !camera.transfer(false, BIAS, &mut bias) {
            return false;
        }
        self.bias = Some(bias);
        true
    }

    pub(crate) fn refresh_features(&mut self, camera: &Camera) -> bool {
        let mut bytes = [0; 2];
        if !camera.transfer(false, FEATURES, &mut bytes) {
            return false;
        }
        self.features = Some(u16::from_le_bytes(bytes));
        true
    }

    pub(crate) fn merge(&mut self, update: Self) {
        self.features = update.features.or(self.features);
        self.speed = update.speed.or(self.speed);
        self.bias = update.bias.or(self.bias);
    }

    pub(crate) fn read(camera: &Camera) -> Self {
        let mut settings = Self::default();
        settings.refresh_speed(camera);
        settings.refresh_bias(camera);
        settings.refresh_features(camera);
        settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn horizontal_flip_changes_only_bit_three() {
        let mut settings = Tracking {
            features: Some(0x019c),
            ..Tracking::default()
        };
        assert_eq!(settings.enabled(Feature::Mirror), Some(true));
        assert!(settings.apply(None, Change::Enable(Feature::Mirror, false)));
        assert_eq!(settings.features, Some(0x0194));
        assert!(settings.apply(None, Change::Enable(Feature::Mirror, true)));
        assert_eq!(settings.features, Some(0x019c));
    }

    #[test]
    #[ignore = "Temporarily flips the connected original Link, then restores it"]
    fn hardware_horizontal_flip() {
        let camera = Camera::open().expect("Original Link");
        let mut settings = Tracking::read(&camera);
        let original = settings.features.expect("Feature register");
        let on = settings.enabled(Feature::Mirror).unwrap();
        let sent = settings.apply(Some(&camera), Change::Enable(Feature::Mirror, !on));
        std::thread::sleep(std::time::Duration::from_millis(350));
        settings.refresh_features(&camera);
        let flipped = settings.features;
        let restored = settings.apply(Some(&camera), Change::Enable(Feature::Mirror, on));
        std::thread::sleep(std::time::Duration::from_millis(350));
        settings.refresh_features(&camera);
        println!(
            "Original {original:#06x}, flipped {flipped:#x?}, restored {:#x?}",
            settings.features
        );
        assert_eq!(settings.features, Some(original));
        assert_eq!(flipped, Some(original ^ 8));
        assert!(sent && restored);
    }

    #[test]
    fn tracking_preserves_hdr_other_flags_and_vertical_offset() {
        let mut t = Tracking {
            speed: Some(1),
            features: Some(0xfc7f),
            bias: Some([0, 0, 17, 99]),
        };
        for flag in [
            Feature::SingleTap,
            Feature::AutoTracking,
            Feature::SmartAdjustment,
        ] {
            assert!(t.apply(None, Change::Enable(flag, true)));
            assert_eq!(t.enabled(flag), Some(true));
        }
        assert_eq!(t.features, Some(0xffff));
        assert!(t.apply(None, Change::Enable(Feature::SingleTap, false)));
        assert_eq!(t.features, Some(0xff7f));
        assert!(t.apply(None, Change::Horizontal(-2)));
        assert_eq!(t.bias, Some([254, 255, 17, 99]));
        assert_eq!(t.horizontal(), Some(-2));
        assert!(t.apply(None, Change::Horizontal(0)));
        assert_eq!(t.bias, Some([0, 0, 17, 99]));
    }

    #[test]
    fn rejects_invalid_or_unavailable_settings() {
        let mut t = Tracking::default();
        for change in [
            Change::Enable(Feature::SingleTap, true),
            Change::Speed(0),
            Change::Horizontal(1),
        ] {
            assert!(!t.apply(None, change));
        }
        assert_eq!(t, Tracking::default());
        let mut t = Tracking::demo();
        assert!(!t.apply(None, Change::Speed(3)));
        assert!(!t.apply(None, Change::Horizontal(i16::MAX)));
        assert_eq!(t, Tracking::demo());
        assert!(t.apply(None, Change::Speed(2)));
        assert_eq!(t.speed, Some(2));
    }
}

#[test]
fn a_partial_refresh_keeps_the_other_cached_controls() {
    let mut settings = Tracking::demo();
    let before = settings;
    settings.merge(Tracking::default());
    assert_eq!(settings, before);
    settings.merge(Tracking {
        features: Some(0x019c),
        ..Tracking::default()
    });
    assert_eq!(settings.enabled(Feature::Mirror), Some(true));
    assert_eq!(settings.bias, before.bias);
    assert_eq!(settings.speed, before.speed);
}
