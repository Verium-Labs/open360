//! Link USB register layout, indexed in the order defined by settings.
use super::Camera;
use crate::settings::{COUNT, Values};

const PAN: usize = 0;
const TILT: usize = 1;
const COMPENSATION: usize = 6;
use crate::settings::HDR;
const HDR_BIT: u8 = 1 << 2;
type Register = (i32, i32, usize); // unit, selector, payload length
const REGS: [Register; COUNT] = [
    (9, 26, 8),
    (0, 0, 0), // Tilt shares the pan transfer.
    (1, 11, 2),
    (9, 30, 1),
    (9, 25, 2),
    (9, 29, 2),
    (9, 9, 2),
    (5, 11, 1),
    (5, 10, 2),
    (5, 2, 1),
    (5, 3, 1),
    (5, 7, 2),
    (5, 8, 2),
    (1, 8, 1),
    (5, 5, 1),
    (9, 27, 2),
    (1, 6, 2),
];

const WRITE_POSITION: Register = (1, 13, 8);

impl Camera {
    pub(super) fn read_control(&self, index: usize, values: &mut Values) -> bool {
        let mut bytes = [0; 8];
        if !self.transfer(false, REGS[index], &mut bytes) {
            return false;
        }
        decode(index, bytes, values);
        true
    }

    pub(super) fn write_control(&self, index: usize, values: &Values) -> bool {
        let mut bytes = [0; 8];
        // HDR shares a register with unrelated flags. Preserve them on write.
        let _guard = if index == HDR {
            let Ok(guard) = super::tracking::FEATURE_WRITE.try_lock() else {
                return false;
            };
            if !self.transfer(false, REGS[HDR], &mut bytes) {
                return false;
            }
            Some(guard)
        } else {
            None
        };
        encode(index, values, &mut bytes);
        let register = if index == PAN {
            WRITE_POSITION
        } else {
            REGS[index]
        };
        self.transfer(true, register, &mut bytes)
    }
}

fn encode(index: usize, values: &Values, bytes: &mut [u8; 8]) {
    if index == HDR {
        bytes[0] = (bytes[0] & !HDR_BIT) | ((values[HDR] as u8) << 2);
    } else {
        bytes[..4].copy_from_slice(&values[index].to_le_bytes());
        if index == PAN {
            bytes[4..].copy_from_slice(&values[TILT].to_le_bytes());
        }
    }
}

fn decode(index: usize, bytes: [u8; 8], values: &mut Values) {
    match index {
        // The Link returns tilt first but expects pan first on write.
        PAN => {
            values[TILT] = i32::from_le_bytes(bytes[..4].try_into().unwrap());
            values[PAN] = i32::from_le_bytes(bytes[4..].try_into().unwrap());
        }
        HDR => values[HDR] = i32::from(bytes[0] & HDR_BIT != 0),
        COMPENSATION => values[index] = i16::from_le_bytes([bytes[0], bytes[1]]).into(),
        _ => values[index] = u16::from_le_bytes([bytes[0], bytes[1]]).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::DEFAULT;

    #[test]
    fn position_read_and_write_use_opposite_axis_order() {
        let mut values = DEFAULT;
        decode(PAN, [254, 255, 255, 255, 1, 0, 0, 0], &mut values);
        assert_eq!(&values[..2], &[1, -2]);
        let mut bytes = [0; 8];
        encode(PAN, &values, &mut bytes);
        assert_eq!(bytes, [1, 0, 0, 0, 254, 255, 255, 255]);
    }

    #[test]
    fn hdr_preserves_other_register_bits() {
        let mut bytes = [0xab, 0xcd, 0, 0, 0, 0, 0, 0];
        let mut values = DEFAULT;
        values[HDR] = 1;
        encode(HDR, &values, &mut bytes);
        assert_eq!(&bytes[..2], &[0xaf, 0xcd]);
        values[HDR] = 0;
        encode(HDR, &values, &mut bytes);
        assert_eq!(&bytes[..2], &[0xab, 0xcd]);
        decode(HDR, bytes, &mut values);
        assert_eq!(values[HDR], 0);
    }

    #[test]
    fn only_compensation_is_signed_among_two_byte_controls() {
        let mut values = DEFAULT;
        decode(COMPENSATION, [255; 8], &mut values);
        decode(4, [255; 8], &mut values);
        assert_eq!(values[COMPENSATION], -1);
        assert_eq!(values[4], 65535);
    }
}
