use super::{MicError, PreviewError};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained, MainThreadBound};
use objc2::{
    MainThreadMarker, MainThreadOnly,
    rc::{Retained, autoreleasepool},
};
use objc2_app_kit::{NSAutoresizingMaskOptions as Resize, NSView};
use objc2_av_foundation::*;
use objc2_core_foundation::CGAffineTransform;
use objc2_core_media::*;
use objc2_foundation::{NSArray, NSString};
use objc2_quartz_core::CATransaction;
use std::{
    sync::{Arc, LazyLock, mpsc},
    time::Duration,
};

mod capture;
static WRITERS: std::sync::Mutex<std::collections::BTreeSet<u32>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());
pub(crate) async fn shutdown() {
    let _ = nsh_core::prelude::blocking(|| {
        super::lease::Lease::wait_for_release(
            &WRITERS,
            std::time::Instant::now() + Duration::from_secs(10),
        )
    })
    .await;
}
mod usb;
pub(super) use usb::{Device, devices, open};

fn authorize(media: &AVMediaType) -> Result<(), PreviewError> {
    unsafe {
        match AVCaptureDevice::authorizationStatusForMediaType(media) {
            AVAuthorizationStatus::Authorized => Ok(()),
            AVAuthorizationStatus::NotDetermined => {
                let handler = RcBlock::new(|_: objc2::runtime::Bool| {});
                AVCaptureDevice::requestAccessForMediaType_completionHandler(media, &handler);
                Err(PreviewError::PermissionRequested)
            }
            _ => Err(PreviewError::PermissionDenied),
        }
    }
}
#[allow(deprecated)]
fn discover(media: &AVMediaType, audio: bool) -> Retained<NSArray<AVCaptureDevice>> {
    unsafe {
        // These are also the runtime values of the renamed macOS 14 symbols.
        // Referencing the new globals creates strong imports on older macOS.
        let types = [
            AVCaptureDeviceTypeExternalUnknown,
            AVCaptureDeviceTypeBuiltInMicrophone,
        ];
        AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
            &NSArray::from_slice(&types[..if audio { 2 } else { 1 }]),
            Some(media),
            AVCaptureDevicePosition::Unspecified,
        )
        .devices()
    }
}
pub(crate) fn microphones() -> Vec<(String, String)> {
    autoreleasepool(|_| unsafe {
        let Some(media) = AVMediaTypeAudio else {
            return vec![];
        };
        discover(media, true)
            .iter()
            .map(|d| (d.uniqueID().to_string(), d.localizedName().to_string()))
            .collect()
    })
}
fn input_session(device: &AVCaptureDevice) -> Option<Retained<AVCaptureSession>> {
    unsafe {
        let input = AVCaptureDeviceInput::deviceInputWithDevice_error(device).ok()?;
        let session = AVCaptureSession::new();
        if !session.canAddInput(&input) {
            return None;
        }
        session.addInput(&input);
        Some(session)
    }
}
fn dimensions(format: &AVCaptureDeviceFormat) -> (u32, u32) {
    let d = unsafe { CMVideoFormatDescriptionGetDimensions(&format.formatDescription()) };
    (d.width.max(0) as u32, d.height.max(0) as u32)
}
fn configure(
    device: &AVCaptureDevice,
    session: &AVCaptureSession,
    height: u32,
    fps: u32,
) -> Result<(), PreviewError> {
    unsafe {
        for format in device.formats().iter() {
            if dimensions(&format) != (height * 16 / 9, height) {
                continue;
            }
            for range in format.videoSupportedFrameRateRanges().iter() {
                if range.minFrameRate() > fps as f64 + 0.05
                    || range.maxFrameRate() < fps as f64 - 0.05
                {
                    continue;
                }
                let duration = CMTime::new(1, fps as i32)
                    .minimum(range.maxFrameDuration())
                    .maximum(range.minFrameDuration());
                device
                    .lockForConfiguration()
                    .map_err(|_| PreviewError::Unavailable)?;
                session.beginConfiguration();
                device.setActiveFormat(&format);
                device.setActiveVideoMinFrameDuration(duration);
                device.setActiveVideoMaxFrameDuration(duration);
                device.unlockForConfiguration();
                session.commitConfiguration();
                return Ok(());
            }
        }
        Err(PreviewError::FormatUnavailable)
    }
}

static SESSIONS: LazyLock<DispatchRetained<DispatchQueue>> =
    LazyLock::new(|| DispatchQueue::new("open360.video", None));
struct Surface {
    host: Retained<NSView>,
    layer: Retained<AVCaptureVideoPreviewLayer>,
}
impl Surface {
    fn mirror(&self, enabled: bool) {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        unsafe {
            if let Some(c) = self
                .layer
                .connection()
                .filter(|c| c.isVideoMirroringSupported())
            {
                c.setAutomaticallyAdjustsVideoMirroring(false);
                c.setVideoMirrored(enabled);
            } else {
                self.layer
                    .setAffineTransform(scale(if enabled { -1. } else { 1. }, 1.));
            }
        }
        CATransaction::commit();
    }
}
fn scale(a: f64, d: f64) -> CGAffineTransform {
    CGAffineTransform {
        a,
        b: 0.,
        c: 0.,
        d,
        tx: 0.,
        ty: 0.,
    }
}

struct Video(Retained<AVCaptureSession>);
// SAFETY: configuration precedes startup. The serial queue orders start and
// stop. The controller modifies outputs only after startup has completed.
unsafe impl Send for Video {}
impl Video {
    fn start(self) -> bool {
        unsafe {
            self.0.startRunning();
            self.0.isRunning()
        }
    }
    fn stop(self) {
        unsafe {
            self.0.stopRunning();
            for input in self.0.inputs().iter() {
                self.0.removeInput(&input)
            }
        }
    }
}
pub(super) struct Session {
    video: Video,
    device: Retained<AVCaptureDevice>,
    surface: Arc<MainThreadBound<Surface>>,
    capture: Option<capture::Capture>,
    lease: Option<super::lease::Lease>,
}
// SAFETY: moved once from AppKit to the engine via the startup waiter.
// AppKit objects remain main-thread bound. No capture exists during transfer.
pub struct PreviewTarget(Session);
unsafe impl Send for PreviewTarget {}
impl PreviewTarget {
    pub(super) fn call<T>(&mut self, f: impl FnOnce(&mut Session) -> T) -> Option<T> {
        Some(autoreleasepool(|_| f(&mut self.0)))
    }
    pub(super) fn size(&self) -> Option<(u32, u32)> {
        Some(self.0.size())
    }
}
impl Session {
    fn size(&self) -> (u32, u32) {
        unsafe { dimensions(&self.device.activeFormat()) }
    }
    pub(super) fn mirror(&self, enabled: bool) -> bool {
        let ui = self.surface.clone();
        DispatchQueue::main()
            .exec_async(move || ui.get(MainThreadMarker::new().unwrap()).mirror(enabled));
        true
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        if self.capture.is_some() {
            drop(self.stop());
        }
        let ui = self.surface.clone();
        let video = Video(self.video.0.clone());
        let lease = self.lease.take();
        DispatchQueue::main().exec_async(move || {
            let view = ui.get(MainThreadMarker::new().unwrap());
            view.host.removeFromSuperview();
            unsafe {
                view.layer.setSession(None);
            }
            view.host.setLayer(None);
            SESSIONS.exec_async(move || {
                autoreleasepool(|_| video.stop());
                drop(lease);
            });
        });
    }
}
pub async fn preview_target(
    node: nsh_core::NodeId,
    port: u32,
    (height, fps): (u32, u32),
    _mirror: bool,
) -> Result<PreviewTarget, PreviewError> {
    // All starts and stops share one serial queue. Reserve it before allocating
    // an AV session so retries behind a stalled driver cannot pile up.
    static ACTIVE: std::sync::Mutex<std::collections::BTreeSet<u32>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    let lease = nsh_core::prelude::blocking(|| {
        super::lease::Lease::acquire(
            &ACTIVE,
            0,
            std::time::Instant::now() + Duration::from_secs(2),
        )
    })
    .await
    .map_err(|_| PreviewError::Unavailable)?
    .ok_or(PreviewError::TimedOut)?;
    let (target, rx) = nsh_core::element::run_on_main_thread(move || unsafe {
        let mtm = MainThreadMarker::new().ok_or(PreviewError::Unavailable)?;
        let parent = nsh_platform_macos::native_view(mtm, node).ok_or(PreviewError::Unavailable)?;
        if !parent.window().is_some_and(|w| w.isVisible()) {
            return Err(PreviewError::Unavailable);
        }
        let media = AVMediaTypeVideo.ok_or(PreviewError::Unavailable)?;
        authorize(media)?;
        let device = discover(media, false)
            .iter()
            .find(|d| {
                let uid = d.uniqueID().to_string().to_ascii_lowercase();
                d.localizedName().to_string() == "Insta360 Link"
                    && uid.ends_with("2e1a4c01")
                    && (port == 0
                        || u64::from_str_radix(uid.trim_start_matches("0x"), 16)
                            .is_ok_and(|id| (id >> 32) as u32 == port))
            })
            .ok_or(PreviewError::Unavailable)?;
        let session = input_session(&device).ok_or(PreviewError::Unavailable)?;
        configure(&device, &session, height, fps)?;
        let layer = AVCaptureVideoPreviewLayer::layerWithSession(&session);
        layer.setVideoGravity(AVLayerVideoGravityResizeAspect.ok_or(PreviewError::Unavailable)?);
        layer.setCornerRadius(9.);
        layer.setMasksToBounds(true);
        let host = NSView::initWithFrame(NSView::alloc(mtm), parent.bounds());
        host.setAutoresizingMask(Resize::ViewWidthSizable | Resize::ViewHeightSizable);
        host.setLayer(Some(&layer));
        host.setWantsLayer(true);
        parent.addSubview(&host);
        let surface = Arc::new(MainThreadBound::new(Surface { host, layer }, mtm));
        surface.get(mtm).mirror(false);
        let ui = surface.clone();
        let video = Video(session.clone());
        let (tx, rx) = mpsc::channel();
        SESSIONS.exec_async(move || {
            let running = autoreleasepool(|_| video.start());
            DispatchQueue::main().exec_async(move || {
                let Surface { host, layer } = ui.get(MainThreadMarker::new().unwrap());
                let ready = running
                    && layer.connection().is_some_and(|c| c.isActive())
                    && host.window().is_some()
                    && !host.isHiddenOrHasHiddenAncestor()
                    && !host.visibleRect().is_empty()
                    && layer.superlayer().is_some()
                    && !layer.bounds().is_empty();
                if std::env::var_os("OPEN360_PREVIEW_DEBUG").is_some() {
                    eprintln!(
                        "Preview running={running} ready={ready} bounds={:?}",
                        layer.bounds()
                    );
                }
                let _ = tx.send(ready);
            });
        });
        Ok((
            PreviewTarget(Session {
                video: Video(session),
                device,
                surface,
                capture: None,
                lease: Some(lease),
            }),
            rx,
        ))
    })
    .await
    .map_err(|_| PreviewError::Unavailable)??;
    nsh_core::prelude::blocking(move || match rx.recv_timeout(Duration::from_secs(8)) {
        Ok(true) => Ok(target),
        Err(mpsc::RecvTimeoutError::Timeout) => Err(PreviewError::TimedOut),
        _ => Err(PreviewError::Unavailable),
    })
    .await
    .map_err(|_| PreviewError::Unavailable)?
}
