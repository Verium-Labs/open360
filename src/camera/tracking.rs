//! Original Link UVC controls, following the Link SDK's SetTrackSpeed,
//! EnableExtendFuncWork and SetCompositionBias. The flags share a register
//! with HDR. The two signed composition offsets share a second register.
//! Reference: Insta360Develop/Link-SDK @ 2dd2c78, UVCCamera_mac/include/uvc_common.h.
//! For bits 7 and 8, follow the SDK enum identifiers (EnableSingleTapTracking,
//! EnableTracking). Their translated header comments appear transposed.
use super::Camera;

const SPEED: (i32, i32, usize) = (9, 18, 1);
const FEATURES: (i32, i32, usize) = (9, 27, 2);
const BIAS: (i32, i32, usize) = (9, 24, 4);

#[derive(Clone, Copy, Debug)]
pub(crate) enum Feature {
    SingleTap = 7,
    AutoTracking = 8,
    SmartAdjustment = 9,
}

#[derive(Clone, Copy, Debug)]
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
        // Read immediately before writing so that changes made from the main
        // controls or another app aren't reverted by the settings window.
        if let Some(camera) = camera {
            *self = Self::read(camera);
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
        *self = Self::read(camera);
        sent && match change {
            Change::Speed(speed) => self.speed == Some(speed),
            Change::Enable(feature, on) => self.enabled(feature) == Some(on),
            Change::Horizontal(value) => self.horizontal() == Some(value),
        }
    }

    pub(crate) fn read(camera: &Camera) -> Self {
        let mut speed = [0];
        let mut features = [0; 2];
        let mut bias = [0; 4];
        Self {
            speed: (camera.transfer(false, SPEED, &mut speed) && speed[0] <= 2).then_some(speed[0]),
            features: camera
                .transfer(false, FEATURES, &mut features)
                .then(|| u16::from_le_bytes(features)),
            bias: camera.transfer(false, BIAS, &mut bias).then_some(bias),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
