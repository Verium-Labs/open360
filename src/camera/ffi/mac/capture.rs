use super::*;
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_avf_audio::*;
use objc2_core_audio_types::*;
use objc2_core_foundation::{CFRetained, CGRect};
use objc2_core_graphics::CGColorSpace;
use objc2_core_image::{CIContext, CIImage, kCIFormatRGBA8};
use objc2_foundation::{NSDictionary, NSNumber, NSObject, NSObjectProtocol, NSURL};
use std::{
    path::Path,
    ptr::{self, NonNull},
    sync::Mutex,
};

const RATE: i32 = 48000;
struct Writer {
    _lease: super::super::lease::Lease,
    file: Retained<AVAssetWriter>,
    video: Retained<AVAssetWriterInput>,
    audio: Retained<AVAssetWriterInput>,
    format: CFRetained<CMFormatDescription>,
    pcm: Vec<u8>,
    frames: i64,
    origin: Option<CMTime>,
    next: CMTime,
    paused: bool,
    failed: bool,
}
fn audio_settings(aac: bool) -> Option<Retained<NSDictionary<NSString, AnyObject>>> {
    unsafe {
        let mut settings = vec![
            (
                AVFormatIDKey?,
                if aac {
                    kAudioFormatMPEG4AAC
                } else {
                    kAudioFormatLinearPCM
                },
            ),
            (AVSampleRateKey?, RATE as u32),
            (AVNumberOfChannelsKey?, 1),
        ];
        if aac {
            settings.push((AVEncoderBitRateKey?, 96000))
        } else {
            settings.extend([
                (AVLinearPCMBitDepthKey?, 16),
                (AVLinearPCMIsFloatKey?, 0),
                (AVLinearPCMIsBigEndianKey?, 0),
                (AVLinearPCMIsNonInterleaved?, 0),
            ]);
        }
        let keys: Vec<_> = settings.iter().map(|(key, _)| *key).collect();
        let values: Vec<_> = settings
            .iter()
            .map(|(_, n)| NSNumber::new_u32(*n).into_super().into_super().into_super())
            .collect();
        Some(NSDictionary::from_retained_objects(&keys, &values))
    }
}
fn pcm_format() -> Option<CFRetained<CMFormatDescription>> {
    let mut pcm = AudioStreamBasicDescription {
        mSampleRate: RATE as f64,
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
        mBytesPerPacket: 2,
        mFramesPerPacket: 1,
        mBytesPerFrame: 2,
        mChannelsPerFrame: 1,
        mBitsPerChannel: 16,
        mReserved: 0,
    };
    unsafe {
        let mut desc = ptr::null();
        if CMAudioFormatDescriptionCreate(
            None,
            NonNull::from(&mut pcm),
            0,
            ptr::null(),
            0,
            ptr::null(),
            None,
            NonNull::from(&mut desc),
        ) != 0
        {
            return None;
        }
        Some(CFRetained::from_raw(NonNull::new(desc.cast_mut())?))
    }
}
impl Writer {
    fn new(path: &Path, (w, h): (u32, u32)) -> Option<Self> {
        unsafe {
            let lease = super::super::lease::Lease::try_acquire(&WRITERS, 0)?;
            let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
            let kind = if path.extension()?.to_str()? == "mov" {
                AVFileTypeQuickTimeMovie?
            } else {
                AVFileTypeMPEG4?
            };
            let file = AVAssetWriter::assetWriterWithURL_fileType_error(&url, kind).ok()?;
            let settings = NSDictionary::<NSString, AnyObject>::from_slices(
                &[AVVideoCodecKey?, AVVideoWidthKey?, AVVideoHeightKey?],
                &[
                    AVVideoCodecTypeH264?,
                    &NSNumber::new_u32(w),
                    &NSNumber::new_u32(h),
                ],
            );
            let video = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                AVMediaTypeVideo?,
                Some(&settings),
            );
            let format = pcm_format()?;
            let audio =
                AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings_sourceFormatHint(
                    AVMediaTypeAudio?,
                    Some(&*audio_settings(true)?),
                    Some(&format),
                );
            for track in [&video, &audio] {
                track.setExpectsMediaDataInRealTime(true);
                if !file.canAddInput(track) {
                    return None;
                }
                file.addInput(track);
            }
            if !file.startWriting() {
                return None;
            }
            Some(Self {
                _lease: lease,
                file,
                video,
                audio,
                format,
                pcm: vec![],
                frames: 0,
                origin: None,
                next: kCMTimeZero,
                paused: false,
                failed: false,
            })
        }
    }
    fn receive_audio(&mut self, sample: &CMSampleBuffer) {
        unsafe {
            let Some(data) = sample.data_buffer() else {
                return;
            };
            let len = data.data_length();
            let start = self.pcm.len();
            // At most 250ms of mono PCM16.
            if len == 0 || len > RATE as usize / 2 - start {
                return;
            }
            self.pcm.resize(start + len, 0);
            if data.copy_data_bytes(0, len, NonNull::from(&mut self.pcm[start]).cast()) != 0 {
                self.pcm.truncate(start)
            }
        }
    }
    fn flush_audio(&mut self) -> Option<()> {
        unsafe {
            let target = self
                .next
                .convert_scale(RATE, CMTimeRoundingMethod::Default)
                .value;
            while self.frames < target && self.audio.isReadyForMoreMediaData() {
                let count = (target - self.frames).min(4096);
                let bytes = count as usize * 2;
                let mut raw = ptr::null_mut();
                if CMBlockBuffer::create_with_memory_block(
                    None,
                    ptr::null_mut(),
                    bytes,
                    None,
                    ptr::null(),
                    0,
                    bytes,
                    kCMBlockBufferAssureMemoryNowFlag,
                    NonNull::from(&mut raw),
                ) != 0
                {
                    return None;
                }
                let block = CFRetained::from_raw(NonNull::new(raw)?);
                // Fill gaps with silence when muted or changing inputs.
                if self.pcm.len() < bytes {
                    self.pcm.resize(bytes, 0)
                }
                if CMBlockBuffer::replace_data_bytes(
                    NonNull::from(&mut self.pcm[0]).cast(),
                    &block,
                    0,
                    bytes,
                ) != 0
                {
                    return None;
                }
                self.pcm.drain(..bytes);
                let mut raw = ptr::null_mut();
                if CMAudioSampleBufferCreateReadyWithPacketDescriptions(
                    None,
                    &block,
                    &self.format,
                    count as _,
                    CMTime::new(self.frames, RATE),
                    ptr::null(),
                    NonNull::from(&mut raw),
                ) != 0
                {
                    return None;
                }
                let sample = CFRetained::from_raw(NonNull::new(raw)?);
                if !self.audio.appendSampleBuffer(&sample) {
                    return None;
                }
                self.frames += count;
            }
        }
        Some(())
    }
    fn write(&mut self, sample: &CMSampleBuffer) -> Option<()> {
        unsafe {
            if !self.video.isReadyForMoreMediaData() {
                return Some(());
            }
            let mut timing = CMSampleTimingInfo {
                duration: kCMTimeInvalid,
                presentationTimeStamp: kCMTimeInvalid,
                decodeTimeStamp: kCMTimeInvalid,
            };
            if sample.sample_timing_info(0, NonNull::from(&mut timing)) != 0 {
                return None;
            }
            if timing.duration.value <= 0 || timing.duration.timescale <= 0 {
                timing.duration = CMTime::new(1, 30)
            }
            if self.next.value == 0 {
                self.file.startSessionAtSourceTime(kCMTimeZero)
            }
            let origin = *self
                .origin
                .get_or_insert_with(|| timing.presentationTimeStamp.subtract(self.next));
            timing.presentationTimeStamp = timing
                .presentationTimeStamp
                .subtract(origin)
                .maximum(self.next);
            timing.decodeTimeStamp = kCMTimeInvalid;
            let mut raw = ptr::null_mut();
            if CMSampleBuffer::create_copy_with_new_timing(
                None,
                sample,
                1,
                &timing,
                NonNull::from(&mut raw),
            ) != 0
            {
                return None;
            }
            let frame = CFRetained::from_raw(NonNull::new(raw)?);
            if !self.video.appendSampleBuffer(&frame) {
                return None;
            }
            self.next = timing.presentationTimeStamp.add(timing.duration);
            self.flush_audio()
        }
    }
}

// SAFETY: constructed only after detach has drained the serial sample queue.
// The writer is transferred exclusively to the finish queue, then retained
// until AVFoundation invokes its completion handler.
struct Finalizing(Writer);
unsafe impl Send for Finalizing {}
impl Finalizing {
    fn finish(self, tx: mpsc::Sender<bool>) {
        unsafe {
            let writer = &self.0;
            if writer.file.status() != AVAssetWriterStatus::Writing {
                return;
            }
            if writer.next.value == 0 {
                writer.file.cancelWriting();
                return;
            }
            writer.video.markAsFinished();
            writer.audio.markAsFinished();
            let file = writer.file.clone();
            let pending = Mutex::new(Some(self));
            let done = RcBlock::new(move || {
                if let Some(Finalizing(w)) =
                    pending.lock().unwrap_or_else(|e| e.into_inner()).take()
                {
                    let ok = !w.failed && w.file.status() == AVAssetWriterStatus::Completed;
                    drop(w);
                    let _ = tx.send(ok);
                }
            });
            file.finishWritingWithCompletionHandler(&done);
        }
    }
}

fn png(sample: &CMSampleBuffer, full: bool) -> Option<Vec<u8>> {
    unsafe {
        let buffer = sample.image_buffer()?;
        let mut image = CIImage::imageWithCVPixelBuffer(&buffer);
        if !full {
            let b = image.extent();
            let side = b.size.width.min(b.size.height);
            if side < 1. {
                return None;
            }
            let square = CGRect::new(
                objc2_core_foundation::CGPoint::new(
                    b.origin.x + (b.size.width - side) / 2.,
                    b.origin.y + (b.size.height - side) / 2.,
                ),
                objc2_core_foundation::CGSize::new(side, side),
            );
            image = image
                .imageByCroppingToRect(square)
                .imageByApplyingTransform(scale(160. / side, 160. / side));
        }
        let space = CGColorSpace::new_device_rgb()?;
        let data = CIContext::contextWithOptions(None)
            .PNGRepresentationOfImage_format_colorSpace_options(
                &image,
                kCIFormatRGBA8,
                &space,
                &NSDictionary::new(),
            )?;
        Some(data.to_vec())
    }
}
#[derive(Default)]
struct State {
    stopped: Arc<std::sync::atomic::AtomicBool>,
    video: Option<Retained<AVCaptureVideoDataOutput>>,
    writer: Option<Writer>,
    source: Option<Retained<AVCaptureAudioDataOutput>>,
    snapshot: Option<(bool, mpsc::Sender<Option<Vec<u8>>>)>,
}
impl State {
    fn receive(&mut self, output: &AVCaptureOutput, sample: &CMSampleBuffer) {
        if self.stopped.load(std::sync::atomic::Ordering::Acquire) {
            return;
        }
        // Both delegates have the same selector. Reject stale callbacks after
        // a microphone switch by comparing the retained output identities.
        let writer = self.writer.as_mut().filter(|w| !w.failed && !w.paused);
        if self
            .video
            .as_ref()
            .is_some_and(|s| std::ptr::eq(&***s, output))
        {
            if let Some(w) = writer {
                w.failed = w.write(sample).is_none();
            }
            if let Some((full, tx)) = self.snapshot.take() {
                let _ = tx.send(png(sample, full));
            }
        } else if self
            .source
            .as_ref()
            .is_some_and(|s| std::ptr::eq(&***s, output))
            && let Some(w) = writer
        {
            w.receive_audio(sample);
        }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Mutex<State>]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl AVCaptureAudioDataOutputSampleBufferDelegate for Delegate {}
    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Delegate {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        unsafe fn sample(
            &self,
            output: &AVCaptureOutput,
            sample: &CMSampleBuffer,
            _connection: &AVCaptureConnection,
        ) {
            autoreleasepool(|_| {
                if let Ok(mut state) = self.ivars().lock() {
                    state.receive(output, sample);
                }
            });
        }
    }
);

pub(super) struct Capture {
    stopped: Arc<std::sync::atomic::AtomicBool>,
    output: Retained<AVCaptureVideoDataOutput>,
    receiver: Retained<Delegate>,
    queue: DispatchRetained<DispatchQueue>,
    mic: Option<Retained<AVCaptureSession>>,
}
// SAFETY: stop takes the capture out of the controller before transfer.
// The serial sessions queue owns output removal and runs before Video::stop.
// The delegate is retained until its own sample queue has drained.
struct Detaching(Capture, Video);
unsafe impl Send for Detaching {}
impl Detaching {
    fn finish(self, tx: mpsc::Sender<bool>) {
        let Self(mut capture, video) = self;
        capture.detach(&video);
        let writer = capture.state().writer.take();
        if let Some(writer) = writer {
            Finalizing(writer).finish(tx);
        }
    }
}
impl Capture {
    fn detach(&mut self, video: &Video) {
        self.mute();
        unsafe {
            self.output.setSampleBufferDelegate_queue(None, None);
            video.0.removeOutput(&self.output);
        }
        self.queue.exec_sync(|| {});
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.receiver
            .ivars()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }
    fn mute(&mut self) {
        {
            let mut s = self.state();
            s.source = None;
            if let Some(w) = &mut s.writer {
                w.pcm.clear()
            }
        }
        if let Some(old) = self.mic.take() {
            unsafe { old.stopRunning() }
        }
    }
    fn mic(&mut self, id: &str) -> Result<(), MicError> {
        unsafe {
            let media = AVMediaTypeAudio.ok_or(MicError::Unavailable)?;
            authorize(media).map_err(|status| {
                if status == PreviewError::PermissionRequested {
                    MicError::PermissionRequested
                } else {
                    MicError::Unavailable
                }
            })?;
            let device = if id.is_empty() {
                AVCaptureDevice::defaultDeviceWithMediaType(media)
            } else {
                AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(id))
            }
            .filter(|d| d.hasMediaType(media))
            .ok_or(MicError::Unavailable)?;
            let session = input_session(&device).ok_or(MicError::Unavailable)?;
            let output = AVCaptureAudioDataOutput::new();
            if !session.canAddOutput(&output) {
                return Err(MicError::Unavailable);
            }
            let settings = audio_settings(false).ok_or(MicError::Unavailable)?;
            output.setAudioSettings(Some(&settings));
            output.setSampleBufferDelegate_queue(
                Some(ProtocolObject::from_ref(&*self.receiver)),
                Some(&self.queue),
            );
            session.addOutput(&output);
            let paused = self.state().writer.as_ref().is_some_and(|w| w.paused);
            if !paused {
                session.startRunning();
                if !session.isRunning() {
                    return Err(MicError::Unavailable);
                }
            }
            self.mute();
            self.state().source = Some(output);
            self.mic = Some(session);
            Ok(())
        }
    }
}
impl Session {
    fn attach(&mut self) -> Option<&mut Capture> {
        if self.capture.is_none() {
            if !WRITERS.lock().ok()?.is_empty() {
                return None;
            }
            unsafe {
                let output = AVCaptureVideoDataOutput::new();
                if !self.video.0.isRunning() || !self.video.0.canAddOutput(&output) {
                    return None;
                }
                let receiver: Retained<Delegate> =
                    msg_send![super(Delegate::alloc().set_ivars(Mutex::default())), init];
                receiver.ivars().lock().unwrap().video = Some(output.clone());
                let stopped = receiver.ivars().lock().unwrap().stopped.clone();
                let queue = DispatchQueue::new("open360.frames", None);
                output.setAlwaysDiscardsLateVideoFrames(true);
                output.setSampleBufferDelegate_queue(
                    Some(ProtocolObject::from_ref(&*receiver)),
                    Some(&queue),
                );
                self.video.0.addOutput(&output);
                self.capture = Some(Capture {
                    stopped,
                    output,
                    receiver,
                    queue,
                    mic: None,
                });
            }
        }
        self.capture.as_mut()
    }
    fn detach(&mut self) {
        if let Some(mut c) = self.capture.take() {
            c.detach(&self.video);
        }
    }
    pub(in crate::camera::ffi) fn frame(&mut self, full: bool) -> Option<Vec<u8>> {
        let temporary = self.capture.is_none();
        let capture = self.attach()?;
        let (tx, rx) = mpsc::channel();
        capture.state().snapshot = Some((full, tx));
        let result = rx.recv_timeout(Duration::from_millis(1500)).ok().flatten();
        capture.state().snapshot = None;
        if temporary {
            self.detach();
        }
        result
    }
    pub(in crate::camera::ffi) fn start(&mut self, path: &Path) -> bool {
        if self.capture.is_some() {
            return false;
        }
        let size = self.size();
        let Some(c) = self.attach() else { return false };
        let Some(writer) = Writer::new(path, size) else {
            self.detach();
            return false;
        };
        c.state().writer = Some(writer);
        true
    }
    pub(in crate::camera::ffi) fn pause(&mut self, paused: bool) {
        if let Some(c) = &self.capture {
            if let Some(w) = &mut c.state().writer {
                if w.paused && !paused {
                    w.origin = None
                }
                w.paused = paused;
                w.pcm.clear();
            }
            if let Some(mic) = &c.mic {
                unsafe {
                    if paused {
                        mic.stopRunning()
                    } else {
                        mic.startRunning()
                    }
                }
            }
        }
    }
    pub(in crate::camera::ffi) fn set_mic(&mut self, id: Option<&str>) -> Result<(), MicError> {
        let c = self.capture.as_mut().ok_or(MicError::Unavailable)?;
        if let Some(id) = id {
            c.mic(id)
        } else {
            c.mute();
            Ok(())
        }
    }
    pub(in crate::camera::ffi) fn stop(&mut self) -> Option<mpsc::Receiver<bool>> {
        let capture = self.capture.take()?;
        capture
            .stopped
            .store(true, std::sync::atomic::Ordering::Release);
        let work = Detaching(capture, Video(self.video.0.clone()));
        let (tx, rx) = mpsc::channel();
        SESSIONS.exec_async(move || autoreleasepool(|_| work.finish(tx)));
        Some(rx)
    }
}
