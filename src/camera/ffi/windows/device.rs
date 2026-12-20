use super::*;
use ::windows::Win32::{
    Media::KernelStreaming::*,
    System::{Com::StructuredStorage::IPropertyBag, Variant::VARIANT},
};

struct Apartment(bool);
impl Apartment {
    fn new(model: COINIT) -> Option<Self> {
        let status = unsafe { CoInitializeEx(None, model) };
        // The shell may already own the controller's apartment.
        (status.is_ok() || (model == COINIT_APARTMENTTHREADED && status == RPC_E_CHANGED_MODE))
            .then(|| Self(status.is_ok()))
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

fn links() -> Option<Vec<(u32, IMoniker)>> {
    unsafe {
        let dev: ICreateDevEnum =
            CoCreateInstance(&CLSID_SystemDeviceEnum, None, CLSCTX_INPROC_SERVER).ok()?;
        let mut list = None;
        dev.CreateClassEnumerator(&CLSID_VideoInputDeviceCategory, &mut list, 0)
            .ok()?;
        let list = list?;
        let mut out = Vec::new();
        let mut slot = [None];
        while list.Next(&mut slot, None) == S_OK {
            let m = slot[0].take()?;
            let Ok(bag) = m.BindToStorage::<_, _, IPropertyBag>(None, None) else {
                continue;
            };
            let mut value = VARIANT::default();
            if bag.Read(w!("DevicePath"), &mut value, None).is_err() {
                continue;
            }
            let Ok(path) = BSTR::try_from(&value) else {
                continue;
            };
            let path = path.to_string().to_lowercase();
            if path.contains("vid_2e1a&pid_4c01") {
                // Preserve saved slots from the original UTF-16 device path hash.
                let id = path
                    .encode_utf16()
                    .fold(2166136261u32, |h, c| {
                        (h ^ u32::from(c)).wrapping_mul(16777619)
                    })
                    .max(1);
                out.push((id, m));
            }
        }
        Some(out)
    }
}
pub(in crate::camera::ffi) fn devices() -> Vec<u32> {
    let Some(_com) = Apartment::new(COINIT_APARTMENTTHREADED) else {
        return vec![];
    };
    links()
        .unwrap_or_default()
        .into_iter()
        .map(|(id, _)| id)
        .collect()
}
pub(in crate::camera::ffi) struct Bound {
    pub(super) filter: IBaseFilter,
    // Drop the filter before balancing CoInitializeEx.
    _com: Apartment,
}
type Request = Box<dyn FnOnce(&Bound) + Send>;
#[derive(Clone)]
pub(in crate::camera::ffi) struct Device {
    queue: mpsc::Sender<Request>,
    retry_after: std::sync::Arc<Mutex<Option<Instant>>>,
}
impl Device {
    #[cfg(test)]
    pub(in crate::camera::ffi) fn disconnected() -> Self {
        let (queue, _) = mpsc::channel();
        Self {
            queue,
            retry_after: Default::default(),
        }
    }
    // Suppress a cascade of timeouts, then allow a new read without replaying a write.
    pub(in crate::camera::ffi) fn cooling_down(&self, now: Instant) -> bool {
        self.retry_after
            .lock()
            .map_or(true, |until| until.is_some_and(|t| t > now))
    }

    pub(in crate::camera::ffi) fn transfer(
        &self,
        write: bool,
        unit: i32,
        sel: i32,
        data: &mut [u8],
    ) -> bool {
        if self.cooling_down(Instant::now()) {
            return false;
        }
        let mut bytes = data.to_vec();
        let (tx, rx) = mpsc::channel();
        let deadline = Instant::now() + Duration::from_millis(200);
        let _ = self.queue.send(Box::new(move |bound| {
            if Instant::now() < deadline {
                let result = bound.io(write, unit, sel, &mut bytes).map(|_| bytes);
                let _ = tx.send(result);
            }
        }));
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Some(bytes)) => {
                data.copy_from_slice(&bytes);
                true
            }
            Ok(None) => false,
            Err(_) => {
                if let Ok(mut until) = self.retry_after.lock() {
                    *until = Some(Instant::now() + Duration::from_millis(500));
                }
                false
            }
        }
    }
}
pub(in crate::camera::ffi) fn open(wanted: u32) -> Option<(u32, Device)> {
    let deadline = Instant::now() + Duration::from_secs(10);
    worker::start(deadline, move |ready| {
        static ACTIVE: Mutex<std::collections::BTreeSet<u32>> =
            Mutex::new(std::collections::BTreeSet::new());
        let Some(mut lease) = Lease::acquire(&ACTIVE, wanted, deadline) else {
            return;
        };
        let Some((id, moniker, com)) = find(wanted) else {
            return;
        };
        // Resolve the default slot before binding. A stalled USB call must not
        // reserve the default slot for every camera plugged in later.
        if wanted != id {
            drop(lease);
            let Some(actual) = Lease::acquire(&ACTIVE, id, deadline) else {
                drop(moniker);
                return;
            };
            lease = actual;
        }
        let _lease = lease;
        let Some(bound) = bind_filter(moniker, com) else {
            return;
        };
        let (queue, requests) = mpsc::channel::<Request>();
        if ready
            .send((
                id,
                Device {
                    queue,
                    retry_after: Default::default(),
                },
            ))
            .is_ok()
        {
            for request in requests {
                request(&bound);
            }
        }
    })
    .ok()
}
pub(super) fn bind(wanted: u32) -> Option<Bound> {
    let (_, m, com) = find(wanted)?;
    bind_filter(m, com)
}
fn find(wanted: u32) -> Option<(u32, IMoniker, Apartment)> {
    let com = Apartment::new(COINIT_MULTITHREADED)?;
    let (id, m) = links()?
        .into_iter()
        .find(|(id, _)| wanted == 0 || *id == wanted)?;
    Some((id, m, com))
}
fn bind_filter(m: IMoniker, com: Apartment) -> Option<Bound> {
    let filter = unsafe { m.BindToObject(None, None) };
    drop(m);
    Some(Bound {
        filter: filter.ok()?,
        _com: com,
    })
}

trait Field {
    fn field(&self, id: i32, write: bool, v: i32, auto: bool) -> Option<i32>;
}
macro_rules! field {
    ($kind:ty) => {
        impl Field for $kind {
            fn field(&self, id: i32, write: bool, mut v: i32, auto: bool) -> Option<i32> {
                unsafe {
                    let (mut current, mut flags) = (0, 0);
                    self.Get(id, &mut current, &mut flags).ok()?;
                    if !write {
                        return Some(if auto { flags & 1 } else { current });
                    }
                    if auto {
                        self.Set(id, current, if v != 0 { 1 } else { 2 }).ok()?;
                    } else {
                        let (mut a, mut b, mut step) = (0, 0, 0);
                        if self
                            .GetRange(id, &mut a, &mut b, &mut step, &mut 0, &mut 0)
                            .is_ok()
                            && step > 0
                            && a <= b
                        {
                            v = (a as f64
                                + ((v as f64 - a as f64) / step as f64).round() * step as f64)
                                as i32;
                            v = v.clamp(a, b);
                        }
                        self.Set(id, v, 2).ok()?;
                    }
                    Some(v)
                }
            }
        }
    };
}
field!(IAMCameraControl);
field!(IAMVideoProcAmp);
fn property(set: GUID, id: u32, write: bool, flags: u32) -> KSIDENTIFIER {
    KSIDENTIFIER {
        Anonymous: KSIDENTIFIER_0 {
            Anonymous: KSIDENTIFIER_0_0 {
                Set: set,
                Id: id,
                Flags: flags
                    | if write {
                        KSPROPERTY_TYPE_SET
                    } else {
                        KSPROPERTY_TYPE_GET
                    },
            },
        },
    }
}

impl Bound {
    fn extension(&self, write: bool, sel: i32, data: &mut [u8]) -> Option<()> {
        const LINK: GUID = GUID::from_u128(0xfaf1672d_b71b_4793_8c91_7b1c9b7f95f8);
        let ks = self.filter.cast::<IKsControl>().ok()?;
        let topology = self.filter.cast::<IKsTopologyInfo>().ok()?;
        unsafe {
            for node in 0..topology.NumNodes().ok()? {
                if topology.get_NodeType(node).ok() != Some(KSNODETYPE_DEV_SPECIFIC) {
                    continue;
                }
                let prop = KSP_NODE {
                    Property: property(LINK, sel as u32, write, KSPROPERTY_TYPE_TOPOLOGY),
                    NodeId: node,
                    Reserved: 0,
                };
                let mut done = 0;
                if ks
                    .KsProperty(
                        &prop.Property,
                        size_of::<KSP_NODE>() as _,
                        data.as_mut_ptr().cast(),
                        data.len() as _,
                        &mut done,
                    )
                    .is_ok()
                    && (write || done as usize == data.len())
                {
                    return Some(());
                }
            }
        }
        None
    }
    fn io(&self, write: bool, unit: i32, sel: i32, data: &mut [u8]) -> Option<()> {
        if unit == 9 && self.extension(write, sel, data).is_some() {
            return Some(());
        }
        if matches!((unit, sel), (1, 13) | (9, 26)) && data.len() == 8 {
            let ct = self.filter.cast::<IAMCameraControl>().ok()?;
            let degrees = |b: &[u8]| {
                (i32::from_le_bytes(b.try_into().unwrap()) as f64 / 3600.).round() as i32
            };
            let pan = ct.field(CameraControl_Pan.0, write, degrees(&data[..4]), false)?;
            let tilt = ct.field(CameraControl_Tilt.0, write, degrees(&data[4..]), false)?;
            if !write {
                data[..4].copy_from_slice(&tilt.checked_mul(3600)?.to_le_bytes());
                data[4..].copy_from_slice(&pan.checked_mul(3600)?.to_le_bytes());
            }
            return Some(());
        }
        if data.len() > 2 {
            return None;
        }
        let mut bytes = [0; 4];
        bytes[..data.len()].copy_from_slice(data);
        let v = i32::from_le_bytes(bytes);
        let result = match unit {
            1 => self.filter.cast::<IAMCameraControl>().ok()?.field(
                if sel == 11 {
                    CameraControl_Zoom
                } else {
                    CameraControl_Focus
                }
                .0,
                write,
                v,
                sel == 8,
            )?,
            5 if sel == 5 => {
                let mut p = KSPROPERTY_VIDEOPROCAMP_S {
                    Property: property(
                        PROPSETID_VIDCAP_VIDEOPROCAMP,
                        KSPROPERTY_VIDEOPROCAMP_POWERLINE_FREQUENCY.0 as _,
                        write,
                        0,
                    ),
                    Value: v,
                    Flags: 2,
                    Capabilities: 0,
                };
                let n = size_of_val(&p) as u32;
                unsafe {
                    self.filter
                        .cast::<IKsControl>()
                        .ok()?
                        .KsProperty(&raw const p.Property, n, (&raw mut p).cast(), n, &mut 0)
                        .ok()?
                }
                p.Value
            }
            5 => {
                let id = match sel {
                    2 => VideoProcAmp_Brightness,
                    3 => VideoProcAmp_Contrast,
                    7 => VideoProcAmp_Saturation,
                    8 => VideoProcAmp_Sharpness,
                    _ => VideoProcAmp_WhiteBalance,
                };
                self.filter
                    .cast::<IAMVideoProcAmp>()
                    .ok()?
                    .field(id.0, write, v, sel == 11)?
            }
            _ => return None,
        };
        if !write {
            data.copy_from_slice(&result.to_le_bytes()[..data.len()])
        }
        Some(())
    }
}

#[cfg(test)]
#[test]
fn timeout_only_suppresses_the_current_burst() {
    let dev = Device::disconnected();
    assert!(!dev.transfer(false, 1, 1, &mut [0]));
    assert!(dev.clone().cooling_down(Instant::now()));
    assert!(!dev.cooling_down(Instant::now() + Duration::from_secs(1)));
}
