//! Wave input buffers have stable addresses from prepare through unprepare.
//! The recording callback polls completed 10ms packets under the writer lock.
use ::windows::{
    Win32::Media::{
        Audio::*,
        Multimedia::{DRV_QUERYDEVICEINTERFACE, DRV_QUERYDEVICEINTERFACESIZE},
    },
    core::PSTR,
};
use std::cell::UnsafeCell;

fn wide(data: &[u16]) -> String {
    String::from_utf16_lossy(&data[..data.iter().position(|&x| x == 0).unwrap_or(data.len())])
}
fn info(index: u32) -> Option<(String, String)> {
    unsafe {
        let mut caps = WAVEINCAPSW::default();
        if waveInGetDevCapsW(index as _, &mut caps, size_of::<WAVEINCAPSW>() as _) != 0 {
            return None;
        }
        let chars = caps.szPname;
        let name = wide(&chars);
        let mut path = [0u16; 1024];
        let mut bytes = 0u32;
        let device = Some(HWAVEIN(index as usize as _));
        let id = if waveInMessage(
            device,
            DRV_QUERYDEVICEINTERFACESIZE,
            Some((&raw mut bytes) as usize),
            None,
        ) == 0
            && bytes > 0
            && bytes as usize <= size_of_val(&path)
            && waveInMessage(
                device,
                DRV_QUERYDEVICEINTERFACE,
                Some(path.as_mut_ptr() as usize),
                Some(bytes as _),
            ) == 0
            && path[0] != 0
        {
            wide(&path)
        } else {
            format!("{index}:{name}")
        };
        Some((id, name))
    }
}
pub(crate) fn microphones() -> Vec<(String, String)> {
    (0..unsafe { waveInGetNumDevs() })
        .filter_map(info)
        .collect()
}

pub(super) const BYTES: usize = 480 * 2;
const HEADER: u32 = size_of::<WAVEHDR>() as _;
#[repr(C, align(8))]
struct Packet {
    header: UnsafeCell<WAVEHDR>,
    samples: UnsafeCell<[u8; BYTES]>,
}
// Retain the original packet addresses if the driver still has a buffer.
// Retry cleanup before opening another input instead of losing ownership.
struct Retired {
    input: HWAVEIN,
    packets: Vec<Packet>,
}
// SAFETY: CALLBACK_NULL has no thread affinity. The packets remain in their
// original allocation. Only the cleanup owner can access the retired handle.
unsafe impl Send for Retired {}
static RETIRED: std::sync::Mutex<Vec<Retired>> = std::sync::Mutex::new(Vec::new());
fn release(input: HWAVEIN, packets: &[Packet]) -> bool {
    unsafe {
        if waveInReset(input) != 0 {
            return false;
        }
        for p in packets {
            let h = p.header.get();
            if (*h).dwFlags & WHDR_PREPARED != 0 && waveInUnprepareHeader(input, h, HEADER) != 0 {
                return false;
            }
        }
        waveInClose(input) == 0
    }
}
pub(super) struct Mic {
    input: HWAVEIN,
    packets: Vec<Packet>,
    next: usize,
}
impl Mic {
    pub(super) fn open(id: &str, paused: bool) -> Option<Self> {
        {
            let mut old = RETIRED.try_lock().ok()?;
            old.retain(|device| !release(device.input, &device.packets));
            if !old.is_empty() {
                return None;
            }
        }
        let index = if id.is_empty() {
            WAVE_MAPPER
        } else {
            (0..unsafe { waveInGetNumDevs() })
                .find(|i| info(*i).is_some_and(|(key, _)| key == id))?
        };
        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as _,
            nChannels: 1,
            nSamplesPerSec: 48000,
            nAvgBytesPerSec: 96000,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        unsafe {
            let mut input = HWAVEIN::default();
            if waveInOpen(Some(&mut input), index, &fmt, None, None, CALLBACK_NULL) != 0 {
                return None;
            }
            let mic = Self {
                input,
                packets: (0..50)
                    .map(|_| Packet {
                        header: UnsafeCell::default(),
                        samples: UnsafeCell::new([0; BYTES]),
                    })
                    .collect(),
                next: 0,
            };
            for p in &mic.packets {
                let h = p.header.get();
                (*h).lpData = PSTR(p.samples.get().cast());
                (*h).dwBufferLength = BYTES as u32;
                if waveInPrepareHeader(input, h, HEADER) != 0 {
                    return None;
                }
            }
            if !paused && !mic.run() {
                return None;
            }
            Some(mic)
        }
    }
    pub(super) fn reset(&mut self) {
        unsafe {
            waveInReset(self.input);
        }
        self.next = 0;
    }
    pub(super) fn run(&self) -> bool {
        unsafe {
            self.packets
                .iter()
                .all(|p| waveInAddBuffer(self.input, p.header.get(), HEADER) == 0)
                && waveInStart(self.input) == 0
        }
    }
    pub(super) fn read(&mut self, dest: &mut [u8; BYTES]) -> bool {
        let p = &self.packets[self.next];
        let h = p.header.get();
        unsafe {
            // WAVEHDR is packed but the packet aligns its flags to a DWORD.
            if (&raw const (*h).dwFlags).read_volatile() & WHDR_DONE == 0 {
                return true;
            }
            let count = ((*h).dwBytesRecorded as usize).min(BYTES);
            std::ptr::copy_nonoverlapping(p.samples.get().cast(), dest.as_mut_ptr(), count);
            self.next = (self.next + 1) % self.packets.len();
            waveInAddBuffer(self.input, h, HEADER) == 0
        }
    }
}
impl Drop for Mic {
    fn drop(&mut self) {
        if !release(self.input, &self.packets) {
            RETIRED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(Retired {
                    input: self.input,
                    packets: std::mem::take(&mut self.packets),
                });
        }
    }
}
