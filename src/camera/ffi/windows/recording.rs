use super::*;
use graph::MediaType;
use microphone::{BYTES, Mic};
use std::{ffi::c_void, path::Path, ptr, sync::Arc};
use windows_core::IUnknown_Vtbl;
use windows_core::{HRESULT, HSTRING, implement, interface};

// The legacy DirectShow Sample Grabber is missing from current SDK metadata.
// Keep the original COM method order, including slots we never call.
#[interface("6b652fff-11fe-4fce-92ad-0266b5d7c78f")]
pub(super) unsafe trait Grabber: IUnknown {
    fn one_shot(&self, once: i32) -> HRESULT;
    fn media_type(&self, mt: *const AM_MEDIA_TYPE) -> HRESULT;
    fn connected(&self, mt: *mut AM_MEDIA_TYPE) -> HRESULT;
    fn buffer_samples(&self, enable: i32) -> HRESULT;
    fn current_buffer(&self, len: *mut i32, data: *mut i32) -> HRESULT;
    fn current_sample(&self, sample: *mut *mut c_void) -> HRESULT;
    fn callback(&self, cb: *mut c_void, method: i32) -> HRESULT;
}
#[interface("0579154a-2b53-4994-b0d0-e773148eff85")]
unsafe trait SampleCallback: IUnknown {
    fn sample(&self, seconds: f64, sample: *mut c_void) -> HRESULT;
    fn buffer(&self, seconds: f64, data: *const u8, len: i32) -> HRESULT;
}
pub(super) fn attach(graph: &IGraphBuilder) -> Option<(IBaseFilter, Grabber)> {
    const CLASS: GUID = GUID::from_u128(0xc1f400a0_3f08_11d3_9f0b_006008039e37);
    unsafe {
        let filter: IBaseFilter = CoCreateInstance(&CLASS, None, CLSCTX_INPROC_SERVER).ok()?;
        let grabber = filter.cast::<Grabber>().ok()?;
        let rgb = AM_MEDIA_TYPE {
            majortype: MEDIATYPE_Video,
            subtype: MEDIASUBTYPE_RGB32,
            formattype: FORMAT_VideoInfo,
            ..Default::default()
        };
        grabber.media_type(&rgb).ok().ok()?;
        graph.AddFilter(&filter, w!("Recording")).ok()?;
        Some((filter, grabber))
    }
}
struct Foundation;
impl Drop for Foundation {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}
// Shared directly with the controller. A stalled graph command must never
// be required to process a mute, stop, or preview cancellation.
#[derive(Clone, Default)]
pub(in crate::camera::ffi) struct CaptureGate(Arc<std::sync::atomic::AtomicU8>);
impl CaptureGate {
    const VIDEO: u8 = 1;
    const AUDIO: u8 = 2;
    const MIC_FAILED: u8 = 4;
    fn mic_failed(&self) {
        self.0
            .fetch_or(Self::MIC_FAILED, std::sync::atomic::Ordering::AcqRel);
        self.mute();
    }
    pub(super) fn take_mic_failure(&self) -> bool {
        self.0
            .fetch_and(!Self::MIC_FAILED, std::sync::atomic::Ordering::AcqRel)
            & Self::MIC_FAILED
            != 0
    }
    pub(in crate::camera::ffi) fn start(&self) {
        self.0
            .store(Self::VIDEO, std::sync::atomic::Ordering::Release);
    }
    pub(in crate::camera::ffi) fn stop(&self) {
        self.0.store(0, std::sync::atomic::Ordering::Release);
    }
    pub(in crate::camera::ffi) fn mute(&self) {
        self.0
            .fetch_and(!Self::AUDIO, std::sync::atomic::Ordering::AcqRel);
    }
    pub(in crate::camera::ffi) fn allow_audio(&self) {
        let _ = self.0.compare_exchange(
            Self::VIDEO,
            Self::VIDEO | Self::AUDIO,
            std::sync::atomic::Ordering::AcqRel,
            std::sync::atomic::Ordering::Acquire,
        );
    }
    pub(in crate::camera::ffi) fn video(&self) -> bool {
        !quitting() && self.0.load(std::sync::atomic::Ordering::Acquire) & Self::VIDEO != 0
    }
    fn audio(&self) -> bool {
        !quitting() && self.0.load(std::sync::atomic::Ordering::Acquire) & Self::AUDIO != 0
    }
}
struct Writer {
    gate: CaptureGate,
    sink: IMFSinkWriter,
    video: u32,
    audio: u32,
    bytes: usize,
    duration: i64,
    origin: Option<i64>,
    end: i64,
    audio_time: i64,
    mic: Option<Mic>,
    paused: bool,
    failed: bool,
    _foundation: Foundation,
}
// SAFETY: the Media Foundation sink is free-threaded. All access, including
// polling the WinMM handle, is serialized by the same mutex in both callbacks
// and worker commands. The worker removes the writer before finalization.
unsafe impl Send for Writer {}
fn pair(a: u32, b: u32) -> u64 {
    (u64::from(a) << 32) | u64::from(b)
}
impl Writer {
    fn new(info: VIDEOINFOHEADER, path: &Path, gate: CaptureGate) -> windows_core::Result<Self> {
        let (w, h) = (info.bmiHeader.biWidth, info.bmiHeader.biHeight);
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
            return Err(E_INVALIDARG.into());
        }
        let duration = if info.AvgTimePerFrame > 0 {
            info.AvgTimePerFrame
        } else {
            333333
        };
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let foundation = Foundation;
            let sink = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, None)?;
            let (out, input) = (MFCreateMediaType()?, MFCreateMediaType()?);
            for t in [&out, &input] {
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as _)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, pair(w as _, h as _))?;
                t.SetUINT64(&MF_MT_FRAME_RATE, pair(10_000_000, duration as _))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
            }
            out.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, 8_000_000)?;
            let video = sink.AddStream(&out)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            input.SetUINT32(&MF_MT_DEFAULT_STRIDE, (-4 * w) as _)?;
            sink.SetInputMediaType(video, &input, None)?;
            let (out, input) = (MFCreateMediaType()?, MFCreateMediaType()?);
            for t in [&out, &input] {
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 1)?;
                t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48000)?;
            }
            out.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
            out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 12000)?;
            let audio = sink.AddStream(&out)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 2)?;
            input.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 96000)?;
            sink.SetInputMediaType(audio, &input, None)?;
            sink.BeginWriting()?;
            Ok(Self {
                gate,
                sink,
                video,
                audio,
                bytes: (w * h * 4) as _,
                duration,
                origin: None,
                end: 0,
                audio_time: 0,
                mic: None,
                paused: false,
                failed: false,
                _foundation: foundation,
            })
        }
    }
    fn finish(mut self) -> bool {
        // Each accepted video frame already has its audio. Finalization
        // never reads the microphone after stop.
        self.mic = None;
        unsafe { self.sink.Finalize().is_ok() && !self.failed && self.end > 0 }
    }
    fn append(
        &self,
        stream: u32,
        time: i64,
        duration: i64,
        data: &[u8],
    ) -> windows_core::Result<()> {
        unsafe {
            let buf = MFCreateMemoryBuffer(data.len() as _)?;
            let mut dst = ptr::null_mut();
            buf.Lock(&mut dst, None, None)?;
            ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
            buf.Unlock()?;
            buf.SetCurrentLength(data.len() as _)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buf)?;
            sample.SetSampleTime(time)?;
            sample.SetSampleDuration(duration)?;
            self.sink.WriteSample(stream, &sample)
        }
    }
    fn audio_until(&mut self, until: i64) -> windows_core::Result<()> {
        const PACKET: i64 = 100_000;
        while self.audio_time + PACKET <= until && self.gate.video() {
            let mut pcm = [0; BYTES];
            if self.mic.as_mut().is_some_and(|m| !m.read(&mut pcm)) {
                self.gate.mic_failed();
                self.mic = None;
            }
            if !self.gate.audio() {
                pcm.fill(0);
            }
            if !self.gate.video() {
                break;
            }
            self.append(self.audio, self.audio_time, PACKET, &pcm)?;
            self.audio_time += PACKET;
        }
        Ok(())
    }
    fn frame(&mut self, seconds: f64, data: &[u8]) -> windows_core::Result<()> {
        let now = (seconds * 10_000_000.) as i64;
        let mut time = now.saturating_sub(
            *self
                .origin
                .get_or_insert_with(|| now.saturating_sub(self.end)),
        );
        if time <= self.end - self.duration {
            self.origin = Some(now.saturating_sub(self.end));
            time = self.end;
        }
        if !self.gate.video() {
            return Ok(());
        }
        self.append(self.video, time, self.duration, data)?;
        self.end = time + self.duration;
        self.audio_until(self.end)
    }
}
type Shared = Arc<Mutex<Option<Writer>>>;
#[implement(SampleCallback)]
struct Callback(Shared, Frames, CaptureGate);
impl SampleCallback_Impl for Callback_Impl {
    unsafe fn sample(&self, _seconds: f64, _sample: *mut c_void) -> HRESULT {
        E_NOTIMPL
    }
    unsafe fn buffer(&self, seconds: f64, data: *const u8, len: i32) -> HRESULT {
        let (w, h) = self.1.size;
        if data.is_null() || len as u32 != w * h * 4 || !seconds.is_finite() {
            return S_OK;
        }
        // DirectShow lends the sample only until this callback returns.
        let bytes = unsafe { std::slice::from_raw_parts(data, len as usize) };
        self.1.publish(bytes);
        if !self.2.video() {
            return S_OK;
        }
        if let Ok(mut state) = self.0.lock()
            && self.2.video()
            && let Some(w) = state.as_mut().filter(|w| !w.failed && !w.paused)
        {
            w.failed = bytes.len() != w.bytes || w.frame(seconds, bytes).is_err();
        }
        S_OK
    }
}
pub(super) struct Recorder {
    grabber: Grabber,
    _callback: SampleCallback,
    pub(super) frames: Frames,
    pub(super) gate: CaptureGate,
    state: Shared,
}
impl Recorder {
    pub(super) fn new(grabber: Grabber) -> Option<Self> {
        let state = Shared::default();
        let g = &grabber;
        let mut mt = MediaType(AM_MEDIA_TYPE::default());
        unsafe { g.connected(&mut mt.0) }.ok().ok()?;
        let header = mt.info()?.bmiHeader;
        let buffer = Frames::new(header.biWidth, header.biHeight, header.biBitCount)?;
        let gate = CaptureGate::default();
        let cb: SampleCallback = Callback(state.clone(), buffer.clone(), gate.clone()).into();
        unsafe { g.callback(cb.as_raw(), 1) }.ok().ok()?;
        Some(Self {
            grabber,
            _callback: cb,
            frames: buffer,
            gate,
            state,
        })
    }
    fn start(&mut self, path: &Path) -> Option<()> {
        let g = &self.grabber;
        let mut mt = MediaType(AM_MEDIA_TYPE::default());
        unsafe { g.connected(&mut mt.0) }.ok().ok()?;
        let writer = Writer::new(mt.info()?, path, self.gate.clone()).ok()?;
        *self.state.lock().ok()? = Some(writer);
        Some(())
    }
}
impl Drop for Recorder {
    fn drop(&mut self) {
        unsafe {
            let _ = self.grabber.callback(ptr::null_mut(), 1);
        }
    }
}
impl Session {
    pub(in crate::camera::ffi) fn start(&mut self, path: &Path) -> bool {
        self.recorder.start(path).is_some()
    }
    pub(in crate::camera::ffi) fn stop(&mut self) -> bool {
        let Some(w) = self.recorder.state.lock().ok().and_then(|mut s| s.take()) else {
            return false;
        };
        w.finish()
    }
    pub(in crate::camera::ffi) fn pause(&mut self, value: bool) {
        if let Ok(mut state) = self.recorder.state.lock()
            && let Some(w) = state.as_mut().filter(|w| w.paused != value)
        {
            w.paused = value;
            if value {
                if let Some(mic) = &mut w.mic {
                    mic.reset()
                }
            } else {
                if w.mic.as_ref().is_some_and(|m| !m.run()) {
                    w.gate.mic_failed();
                    w.mic = None;
                }
                w.origin = None;
            }
        }
    }
    pub(in crate::camera::ffi) fn set_mic(&mut self, id: Option<&str>) -> Result<(), MicError> {
        let mut state = self
            .recorder
            .state
            .lock()
            .map_err(|_| MicError::Unavailable)?;
        let w = state.as_mut().ok_or(MicError::Unavailable)?;
        w.mic = None;
        w.gate.take_mic_failure();
        if !w.gate.video() {
            return Err(MicError::Unavailable);
        }
        if let Some(key) = id {
            w.mic = Some(Mic::open(key, w.paused).ok_or(MicError::Unavailable)?)
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
#[ignore = "Requires Windows Media Foundation H.264 and AAC encoders"]
fn shutdown_finalizes_synthetic_recording() {
    static WORKERS: Mutex<std::collections::BTreeSet<u32>> =
        Mutex::new(std::collections::BTreeSet::new());
    let deadline = Instant::now() + Duration::from_secs(10);
    let lease = Lease::acquire(&WORKERS, 1, deadline).unwrap();
    let path = std::env::temp_dir().join(format!(
        "open360-synthetic-{}-{}.mp4",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let dest = path.clone();
    let (ready, rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let _lease = lease;
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        }
        let mut info = VIDEOINFOHEADER::default();
        info.bmiHeader.biWidth = 320;
        info.bmiHeader.biHeight = 240;
        let gate = CaptureGate::default();
        gate.start();
        let mut writer = Writer::new(info, &dest, gate.clone()).unwrap();
        let pixels = vec![0; 320 * 240 * 4];
        for i in 0..15 {
            writer.frame(i as f64 / 30., &pixels).unwrap();
        }
        assert!(writer.audio_time > 0 && (0..100_000).contains(&(writer.end - writer.audio_time)));
        let audio_end = writer.audio_time;
        let end = writer.end;
        gate.stop();
        writer.frame(1., &pixels).unwrap();
        assert_eq!(writer.end, end);
        assert_eq!(writer.audio_time, audio_end);
        ready.send(()).unwrap();
        assert!(writer.finish());
        unsafe {
            CoUninitialize();
        }
    });
    rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(Lease::wait_for_release(&WORKERS, deadline));
    worker.join().unwrap();
    let data = std::fs::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(data.windows(4).any(|w| w == b"moov") && data.windows(4).any(|w| w == b"mdat"));
}

#[test]
fn mic_failure_is_reported_once_and_silences_input() {
    let gate = CaptureGate::default();
    gate.start();
    gate.allow_audio();
    assert!(gate.audio());
    gate.mic_failed();
    gate.allow_audio();
    assert!(!gate.audio() && gate.video());
    assert!(gate.take_mic_failure());
    assert!(!gate.take_mic_failure());
}
