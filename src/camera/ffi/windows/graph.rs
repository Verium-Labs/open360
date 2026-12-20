use super::*;
use recording::{Grabber, Recorder};
use std::{mem::ManuallyDrop, ptr};

pub(super) struct MediaType(pub AM_MEDIA_TYPE);
impl Drop for MediaType {
    fn drop(&mut self) {
        unsafe {
            CoTaskMemFree(Some(self.0.pbFormat.cast()));
            ManuallyDrop::drop(&mut self.0.pUnk);
        }
    }
}
impl MediaType {
    pub(super) fn info(&self) -> Option<VIDEOINFOHEADER> {
        let t = &self.0;
        if t.formattype != FORMAT_VideoInfo
            || t.pbFormat.is_null()
            || (t.cbFormat as usize) < size_of::<VIDEOINFOHEADER>()
        {
            return None;
        }
        Some(unsafe { t.pbFormat.cast::<VIDEOINFOHEADER>().read_unaligned() })
    }
}
fn configure(
    builder: &ICaptureGraphBuilder2,
    source: &IBaseFilter,
    height: u32,
    fps: u32,
    deadline: Instant,
) -> Option<()> {
    unsafe {
        let config = [PIN_CATEGORY_PREVIEW, PIN_CATEGORY_CAPTURE]
            .into_iter()
            .find_map(|category| {
                let mut raw = ptr::null_mut();
                builder
                    .FindInterface(
                        Some(&category),
                        Some(&MEDIATYPE_Video),
                        source,
                        &IAMStreamConfig::IID,
                        &mut raw,
                    )
                    .ok()?;
                (!raw.is_null()).then(|| IAMStreamConfig::from_raw(raw))
            })?;
        let (mut count, mut bytes) = (0, 0);
        config
            .GetNumberOfCapabilities(&mut count, &mut bytes)
            .ok()?;
        if bytes as usize != size_of::<VIDEO_STREAM_CONFIG_CAPS>() {
            return None;
        }
        let interval = 10_000_000 / i64::from(fps);
        for i in 0..count {
            let mut caps = VIDEO_STREAM_CONFIG_CAPS::default();
            let mut raw = ptr::null_mut();
            if config
                .GetStreamCaps(i, &mut raw, (&raw mut caps).cast())
                .is_err()
                || raw.is_null()
            {
                continue;
            }
            // GetStreamCaps allocates the outer structure and its payload separately.
            let mt = MediaType(raw.read());
            CoTaskMemFree(Some(raw.cast()));
            let Some(mut info) = mt.info() else { continue };
            let (min, max) = (caps.MinFrameInterval, caps.MaxFrameInterval);
            if info.bmiHeader.biWidth != (height * 16 / 9) as i32
                || info.bmiHeader.biHeight.unsigned_abs() != height
                || min > interval + 500
                || max < interval - 500
                || min > max
            {
                continue;
            }
            info.AvgTimePerFrame = interval.clamp(min, max);
            mt.0.pbFormat
                .cast::<VIDEOINFOHEADER>()
                .write_unaligned(info);
            stage(deadline, "SetFormat")?;
            if config.SetFormat(&mt.0).is_ok() {
                return Some(());
            }
        }
        None
    }
}
struct Flip {
    control: IAMVideoControl,
    pin: IPin,
    original: i32,
}
impl Flip {
    fn new(builder: &ICaptureGraphBuilder2, source: &IBaseFilter) -> Option<Self> {
        unsafe {
            let pin = builder
                .FindPin(
                    source,
                    PINDIR_OUTPUT,
                    Some(&PIN_CATEGORY_PREVIEW),
                    Some(&MEDIATYPE_Video),
                    false,
                    0,
                )
                .ok()?;
            let control = source.cast::<IAMVideoControl>().ok()?;
            if control.GetCaps(&pin).ok()? & VideoControlFlag_FlipHorizontal.0 == 0 {
                return None;
            }
            let original = control.GetMode(&pin).ok()?;
            Some(Self {
                control,
                pin,
                original,
            })
        }
    }
    fn set(&self, enabled: bool) -> Option<()> {
        unsafe {
            let mode = self.control.GetMode(&self.pin).ok()?;
            let flag = VideoControlFlag_FlipHorizontal.0;
            let next = if enabled { mode | flag } else { mode & !flag };
            if mode != next {
                self.control.SetMode(&self.pin, next).ok()?
            }
            Some(())
        }
    }
}

pub(in crate::camera::ffi) struct Session {
    pub(super) recorder: Recorder,
    flip: Option<Flip>,
    run: IMediaControl,

    graph: IGraphBuilder,

    // Last field balances COM initialization after every graph object drops.
    _device: device::Bound,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
        self.mirror(self.initial_mirror());
        unsafe {
            let _ = self.run.Stop();
            let _ = self.graph.RemoveFilter(&self._device.filter);
        }
    }
}
impl Session {
    pub(super) fn open(id: u32, height: u32, fps: u32, deadline: Instant) -> Option<Self> {
        let device = device::bind(id)?;
        let source = &device.filter;
        unsafe {
            let (graph, builder, grabber) = create_graph(source, height, fps, deadline)?;
            let run = graph.cast::<IMediaControl>().ok()?;
            stage(deadline, "Preview pin")?;
            let flip = Flip::new(&builder, source);
            drop(builder);
            let session = Self {
                graph,
                run,

                flip,
                recorder: Recorder::new(grabber)?,

                _device: device,
            };
            stage(deadline, "Run")?;
            session.run.Run().ok()?;
            stage(deadline, "Waiting for first RGB frame")?;
            while !session.recorder.frames.ready() {
                if Instant::now() >= deadline {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            log("Received RGB frame");
            Some(session)
        }
    }
    pub(super) fn device_lost(&self) -> bool {
        let Ok(events) = self.graph.cast::<IMediaEvent>() else {
            return false;
        };
        let (mut code, mut first, mut second) = (0, 0, 0);
        unsafe {
            while events
                .GetEvent(&mut code, &mut first, &mut second, 0)
                .is_ok()
            {
                let _ = events.FreeEventParams(code, first, second);
                // EC_DEVICE_LOST also reports reappearance (second == 1).
                if matches!(code as u32, EC_ERRORABORT | EC_ERRORABORTEX)
                    || (code as u32 == EC_DEVICE_LOST && second == 0)
                {
                    return true;
                }
            }
        }
        false
    }
    pub(super) fn initial_mirror(&self) -> bool {
        self.flip
            .as_ref()
            .is_some_and(|f| f.original & VideoControlFlag_FlipHorizontal.0 != 0)
    }
    pub(in crate::camera::ffi) fn mirror(&self, enabled: bool) -> bool {
        self.flip.as_ref().is_some_and(|f| f.set(enabled).is_some())
    }
}
fn create_graph(
    source: &IBaseFilter,
    height: u32,
    fps: u32,
    deadline: Instant,
) -> Option<(IGraphBuilder, ICaptureGraphBuilder2, Grabber)> {
    unsafe {
        stage(deadline, "Create graph")?;
        let graph: IGraphBuilder =
            CoCreateInstance(&CLSID_FilterGraph, None, CLSCTX_INPROC_SERVER).ok()?;
        let builder: ICaptureGraphBuilder2 =
            CoCreateInstance(&CLSID_CaptureGraphBuilder2, None, CLSCTX_INPROC_SERVER).ok()?;
        builder.SetFiltergraph(&graph).ok()?;
        graph.AddFilter(source, w!("Link")).ok()?;
        stage(deadline, "Stream capabilities")?;
        configure(&builder, source, height, fps, deadline)?;
        let (filter, grabber) = recording::attach(&graph)?;
        stage(deadline, "RenderStream RGB")?;
        // The shell renders RGB frames. A child HWND can be hidden behind DirectComposition.
        const NULL_RENDERER: GUID = GUID::from_u128(0xc1f400a4_3f08_11d3_9f0b_006008039e37);
        let sink: IBaseFilter =
            CoCreateInstance(&NULL_RENDERER, None, CLSCTX_INPROC_SERVER).ok()?;
        graph.AddFilter(&sink, w!("Null Renderer")).ok()?;
        builder
            .RenderStream(
                Some(&PIN_CATEGORY_PREVIEW),
                &MEDIATYPE_Video,
                source,
                &filter,
                &sink,
            )
            .ok()?;
        Some((graph, builder, grabber))
    }
}
