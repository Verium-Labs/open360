// Original Link (4c01) extension unit 9, per link-ctl 2.2.1.
// Mode changes are commands, independent of the 17 saved scene controls.
use super::Camera;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Normal,
    Tracking,
    Whiteboard,
    Overhead,
    DeskView,
}

const MODE_LEN: usize = 52;
const MODE: (i32, i32, usize) = (9, 2, MODE_LEN);
const FRAME: (i32, i32, usize) = (9, 19, 1);

impl Mode {
    fn packet(self) -> [u8; MODE_LEN] {
        let mut bytes = [0; MODE_LEN];
        bytes[..2].copy_from_slice(&match self {
            Self::Normal => [0, 0],
            Self::Tracking => [1, 0],
            Self::Whiteboard => [4, 1],
            Self::Overhead => [5, 3],
            Self::DeskView => [6, 0x10],
        });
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
        .find(|mode| mode.packet()[0] == bytes[0])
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
        (Mode::Overhead, [5, 3]),
        (Mode::DeskView, [6, 16]),
    ] {
        let mut expected = [0; 52];
        expected[..2].copy_from_slice(&header);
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
