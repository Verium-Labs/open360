use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Default)]
struct Sample {
    bytes: Vec<u8>,
    unread: bool,
    disconnected: bool,
    received: Option<Instant>,
}
impl Sample {
    fn fresh(&self) -> bool {
        self.received
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
    }
}

// Only the latest complete RGB32 sample is retained. The renderer never waits
// on the capture thread, and recording uses the original full-resolution data.
#[derive(Clone)]
pub(super) struct Frames {
    pub size: (u32, u32),
    pixels: Arc<Mutex<Sample>>,
}
impl Frames {
    pub fn new(w: i32, h: i32, bits: u16) -> Option<Self> {
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) || bits != 32 {
            return None;
        }
        Some(Self {
            size: (w as _, h as _),
            pixels: Arc::default(),
        })
    }
    pub fn publish(&self, bytes: &[u8]) {
        let (w, h) = self.size;
        if bytes.len() == (w * h * 4) as usize
            && let Ok(mut p) = self.pixels.try_lock()
        {
            if p.disconnected {
                return;
            }
            p.bytes.clear();
            p.bytes.extend_from_slice(bytes);
            p.unread = true;
            p.received = Some(Instant::now());
        }
    }
    pub fn disconnect(&self) {
        if let Ok(mut p) = self.pixels.lock() {
            *p = Sample {
                disconnected: true,
                ..Sample::default()
            };
        }
    }
    pub fn ready(&self) -> bool {
        self.pixels.lock().is_ok_and(|p| p.fresh())
    }
    // Keep the display copy small. Recording and snapshots still use the
    // original dimensions. DirectShow provides bottom-up BGRX, NSH wants RGBA.
    pub fn display(&self) -> Option<(u32, u32, Vec<u8>)> {
        let (w, h) = self.size;
        let mut pixels = self.pixels.try_lock().ok()?;
        if !pixels.unread || !pixels.fresh() {
            return None;
        }
        pixels.unread = false;
        let step = w.div_ceil(1280);
        let (width, height) = (w.div_ceil(step), h.div_ceil(step));
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for row in pixels
            .bytes
            .rchunks_exact(w as usize * 4)
            .step_by(step as usize)
        {
            // Mirror only the self-view, leaving the camera's pixels intact.
            for pixel in row.as_chunks::<4>().0.iter().step_by(step as usize).rev() {
                rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
            }
        }
        Some((width, height, rgba))
    }
    pub fn bmp(&self) -> Option<Vec<u8>> {
        let (w, h) = self.size;
        let pixels = self.pixels.lock().ok()?;
        if !pixels.fresh() {
            return None;
        }
        let mut bmp = Vec::with_capacity(pixels.bytes.len() + 54);
        bmp.extend_from_slice(b"BM");
        for value in [
            54 + w * h * 4,
            0,
            54,
            40,
            w,
            h,
            0x00200001,
            0,
            w * h * 4,
            0,
            0,
            0,
            0,
        ] {
            bmp.extend_from_slice(&value.to_le_bytes());
        }
        bmp.extend_from_slice(&pixels.bytes);
        Some(bmp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_complete_frames_are_published() {
        let frames = Frames::new(1, 2, 32).unwrap();
        frames.publish(&[0; 7]);
        assert!(!frames.ready());
        frames.publish(&[1, 2, 3, 0, 4, 5, 6, 0]);
        assert!(frames.ready());
        assert_eq!(
            frames.display(),
            Some((1, 2, vec![6, 5, 4, 255, 3, 2, 1, 255]))
        );
        assert!(frames.display().is_none());
        let image = image::load_from_memory(&frames.bmp().unwrap())
            .unwrap()
            .to_rgb8();
        assert_eq!(image.into_raw(), [6, 5, 4, 3, 2, 1]);
    }
    #[test]
    fn self_view_mirrors_both_hardware_orientations_without_changing_snapshots() {
        let frames = Frames::new(2, 1, 32).unwrap();
        for (left, right) in [(12, 34), (34, 12)] {
            frames.publish(&[0, 0, left, 0, 0, 0, right, 0]);
            let (_, _, display) = frames.display().unwrap();
            assert_eq!(display, [right, 0, 0, 255, left, 0, 0, 255]);
            let snapshot = image::load_from_memory(&frames.bmp().unwrap())
                .unwrap()
                .to_rgb8();
            assert_eq!(snapshot.into_raw(), [left, 0, 0, right, 0, 0]);
        }
    }
    #[test]
    fn device_loss_invalidates_even_a_recent_frame_and_ignores_late_callbacks() {
        let frames = Frames::new(1, 1, 32).unwrap();
        let callback = frames.clone();
        callback.publish(&[1; 4]);
        frames.disconnect();
        callback.publish(&[2; 4]);
        assert!(!frames.ready() && frames.bmp().is_none() && frames.display().is_none());
    }
    #[test]
    fn stall_expires_both_snapshot_and_display() {
        let frames = Frames::new(1, 1, 32).unwrap();
        frames.publish(&[1; 4]);
        frames.pixels.lock().unwrap().received = Some(Instant::now() - Duration::from_secs(3));
        frames.publish(&[2; 3]);
        assert!(!frames.ready());
        assert!(frames.bmp().is_none() && frames.display().is_none());
        frames.publish(&[2; 4]);
        assert!(frames.ready() && frames.bmp().is_some() && frames.display().is_some());
    }
    #[test]
    fn display_scaling_preserves_the_full_snapshot() {
        let frames = Frames::new(1920, 1080, 32).unwrap();
        frames.publish(&vec![0; 1920 * 1080 * 4]);
        let (w, h, bytes) = frames.display().unwrap();
        assert_eq!((w, h, bytes.len()), (960, 540, 960 * 540 * 4));
        assert_eq!(frames.bmp().unwrap().len(), 54 + 1920 * 1080 * 4);
    }
}
