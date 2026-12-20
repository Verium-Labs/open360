use objc2_core_foundation::{CFNumber, CFString, CFUUID};
use objc2_io_kit::*;
use std::{ffi::c_void, ptr};

struct Service(u32);
impl Drop for Service {
    fn drop(&mut self) {
        IOObjectRelease(self.0);
    }
}

fn number(service: u32, key: &str) -> Option<u32> {
    let value = unsafe {
        IORegistryEntryCreateCFProperty(service, Some(&CFString::from_str(key)), None, 0)
    }?;
    Some(value.downcast_ref::<CFNumber>()?.as_i64()? as u32)
}
fn links() -> impl Iterator<Item = (u32, Service)> {
    let mut iter = 0;
    unsafe {
        let matching = IOServiceMatching(c"IOUSBHostInterface".as_ptr());
        if let Some(dict) = matching {
            IOServiceGetMatchingServices(
                0,
                Some(objc2_core_foundation::CFRetained::cast_unchecked(dict)),
                &mut iter,
            );
        }
    }
    let iter = (iter != 0).then(|| Service(iter));
    std::iter::from_fn(move || {
        loop {
            let s = IOIteratorNext(iter.as_ref()?.0);
            if s == 0 {
                return None;
            }
            let service = Service(s);
            if number(s, "idVendor") != Some(0x2e1a)
                || number(s, "idProduct") != Some(0x4c01)
                || number(s, "bInterfaceNumber") != Some(0)
            {
                continue;
            }
            let port = number(s, "locationID")
                .or_else(|| {
                    let mut parent = 0;
                    let mut plane = [0i8; 128];
                    for (dst, b) in plane.iter_mut().zip(b"IOService") {
                        *dst = *b as i8;
                    }
                    if unsafe { IORegistryEntryGetParentEntry(s, &mut plane, &mut parent) } != 0 {
                        return None;
                    }
                    number(Service(parent).0, "locationID")
                })
                .unwrap_or(0);
            return Some((port, service));
        }
    })
}
pub(in crate::camera::ffi) fn devices() -> Vec<u32> {
    links().map(|(id, _)| id).filter(|id| *id != 0).collect()
}

pub(in crate::camera::ffi) struct Device(*mut *mut IOUSBInterfaceInterface100);
impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            if let Some(release) = (**self.0).Release {
                release(self.0.cast());
            }
        }
    }
}
pub(in crate::camera::ffi) fn open(wanted: u32) -> Option<(u32, Device)> {
    // IOKit IOUSBLib user client, CFPlugIn and interface v100 UUIDs.
    let uuid = |s: &str| CFUUID::from_string(None, Some(&CFString::from_str(s)));
    let client = uuid("2d9786c6-9ef3-11d4-ad51-000a27052861")?;
    let plugin = uuid("c244e858-109c-11d4-91d4-0050e4c6426f")?;
    let interface = uuid("73c97ae8-9ef3-11d4-b1d0-000a27052861")?;
    for (id, s) in links() {
        if wanted != 0 && wanted != id {
            continue;
        }
        let mut p = ptr::null_mut();
        let mut raw: *mut c_void = ptr::null_mut();
        unsafe {
            if IOCreatePlugInInterfaceForService(s.0, Some(&client), Some(&plugin), &mut p, &mut 0)
                != 0
                || p.is_null()
            {
                continue;
            }
            // QueryInterface transfers an independent reference to Device.
            let table = &**p;
            let ok = table
                .QueryInterface
                .is_some_and(|query| query(p.cast(), interface.uuid_bytes(), &mut raw) == 0);
            if let Some(release) = table.Release {
                release(p.cast());
            }
            if ok && !raw.is_null() {
                return Some((id, Device(raw.cast())));
            }
        }
    }
    None
}
impl Device {
    pub(in crate::camera::ffi) fn transfer(
        &self,
        write: bool,
        unit: i32,
        sel: i32,
        data: &mut [u8],
    ) -> bool {
        let Ok(len) = u16::try_from(data.len()) else {
            return false;
        };
        let mut req = IOUSBDevRequest {
            bmRequestType: if write { 0x21 } else { 0xa1 },
            bRequest: if write { 1 } else { 0x81 },
            wValue: (sel as u16) << 8,
            wIndex: (unit as u16) << 8,
            wLength: len,
            pData: data.as_mut_ptr().cast(),
            wLenDone: 0,
        };
        // Synchronous pipe zero request borrows the slice only for this call.
        unsafe {
            (**self.0).ControlRequest.is_some_and(|send| {
                send(self.0.cast(), 0, &mut req) == 0 && (write || req.wLenDone == u32::from(len))
            })
        }
    }
}
