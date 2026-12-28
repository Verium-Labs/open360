// Original Link (4c01) extension unit 9.
// Mode changes are commands, independent of the 17 saved scene controls.
use super::Camera;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Mode {
    Normal = 0,
    Tracking = 1,
    Whiteboard = 4,
    Overhead = 5,
    DeskView = 6,
}

const MODE_LEN: usize = 52;
const MODE: (i32, i32, usize) = (9, 2, MODE_LEN);
const FRAME: (i32, i32, usize) = (9, 19, 1);

impl Mode {
    fn packet(self) -> [u8; MODE_LEN] {
        let mut bytes = [0; MODE_LEN];
        bytes[0] = self as u8;
        if self == Self::Whiteboard {
            bytes[1] = 1;
        }
        if matches!(self, Self::Normal | Self::Overhead | Self::DeskView) {
            // Link Controller leaves the 36-byte board region empty and
            // supplies three default framing values after it on the 4c01.
            for field in bytes[38..50].as_chunks_mut::<4>().0 {
                *field = 3610_i32.to_le_bytes();
            }
        }
        bytes
    }

    fn decode(bytes: &[u8; MODE_LEN]) -> Option<Self> {
        // GET can retain a previous flag (observed 00 10 on a 4c01).
        // Match only the mode ID. Reject transitional 0xff and unknown IDs.
        [
            Self::Normal,
            Self::Tracking,
            Self::Whiteboard,
            Self::Overhead,
            Self::DeskView,
        ]
        .into_iter()
        .find(|mode| *mode as u8 == bytes[0])
    }
}

impl Camera {
    pub(crate) fn mode(&self) -> Option<Mode> {
        let mut bytes = [0; MODE_LEN];
        if !self.transfer(false, MODE, &mut bytes) {
            return None;
        }
        Mode::decode(&bytes)
    }

    pub(crate) fn set_mode(&self, mode: Mode) -> bool {
        self.transfer(true, MODE, &mut mode.packet())
    }

    pub(crate) fn framing(&self) -> Option<u8> {
        let mut bytes = [0];
        (self.transfer(false, FRAME, &mut bytes) && (1..=3).contains(&bytes[0])).then_some(bytes[0])
    }

    pub(crate) fn set_framing(&self, frame: u8) -> bool {
        (1..=3).contains(&frame) && self.transfer(true, FRAME, &mut [frame])
    }
}

#[test]
fn original_link_mode_packets() {
    for (mode, header) in [
        (Mode::Normal, [0, 0]),
        (Mode::Tracking, [1, 0]),
        (Mode::Whiteboard, [4, 1]),
        (Mode::Overhead, [5, 0]),
        (Mode::DeskView, [6, 0]),
    ] {
        let mut expected = [0; 52];
        expected[..2].copy_from_slice(&header);
        if matches!(mode, Mode::DeskView | Mode::Overhead | Mode::Normal) {
            expected[38..50].copy_from_slice(&[0x1a, 0x0e, 0, 0].repeat(3));
        }
        assert_eq!(mode.packet(), expected);
        assert_eq!(Mode::decode(&expected), Some(mode));
    }
    let mut idle = Mode::Normal.packet();
    idle[1] = 0x10;
    assert_eq!(Mode::decode(&idle), Some(Mode::Normal));
    assert_eq!(Mode::decode(&[0xff; 52]), None);
}

#[test]
#[ignore = "Reads mode and framing from an original Link without starting a stream."]
fn hardware_mode_readback() {
    let camera = Camera::open().expect("Original Link");
    let mut packet = [0; MODE_LEN];
    assert!(camera.transfer(false, MODE, &mut packet));
    println!(
        "Mode header {:02x?}, framing {:?}",
        &packet[..2],
        camera.framing()
    );
    assert!(Mode::decode(&packet).is_some());
}
