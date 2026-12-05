//! USB printers on Windows, through the `usbprint` driver Windows gives
//! every USB printer: SetupAPI finds each printer's device interface
//! (`GUID_DEVINTERFACE_USBPRINT`), and the job is written to it, and the
//! replies read from it, as a file. Normal printing through the spooler
//! keeps working, since no driver is replaced.

use std::io;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::Duration;

use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW, SetupDiGetDeviceRegistryPropertyW, DIGCF_DEVICEINTERFACE,
    DIGCF_PRESENT, HDEVINFO, SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME, SPDRP_MFG,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_BUSY, ERROR_INVALID_FUNCTION,
    ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, ERROR_NOT_SUPPORTED, ERROR_NO_MORE_ITEMS,
    ERROR_SHARING_VIOLATION, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, INFINITE};
use windows_sys::Win32::System::IO::{
    CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
};

use super::super::{Ends, Replies, Sink, Timeout, TICK};
use super::{describe, from_usbprint_path, Plugged};

/// `GUID_DEVINTERFACE_USBPRINT`, from Windows' `usbprint.h`.
const USBPRINT: GUID = GUID::from_u128(0x28d78fad_5a12_11d1_ae5b_0000f803a8c2);

/// How much of the job goes in each write.
const CHUNK: usize = 64 * 1024;

/// Every USB printer plugged in, with its device interface's path.
pub(super) fn found() -> io::Result<Vec<(Plugged, Vec<u16>)>> {
    // SAFETY: SetupAPI calls on a device list this function owns, with
    // structures sized as each call asks.
    unsafe {
        let set = SetupDiGetClassDevsW(
            &USBPRINT,
            null(),
            null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        );
        if set == INVALID_HANDLE_VALUE as HDEVINFO {
            return Err(io::Error::last_os_error());
        }
        let all = interfaces(set);
        SetupDiDestroyDeviceInfoList(set);
        all
    }
}

/// Each printer interface in the device list `set`.
///
/// # Safety
/// `set` must be a live device list.
unsafe fn interfaces(set: HDEVINFO) -> io::Result<Vec<(Plugged, Vec<u16>)>> {
    let mut all = Vec::new();
    for i in 0.. {
        let mut iface: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
        iface.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
        if SetupDiEnumDeviceInterfaces(set, null(), &USBPRINT, i, &mut iface) == 0 {
            match GetLastError() {
                ERROR_NO_MORE_ITEMS => break,
                e => return Err(io::Error::from_raw_os_error(e as i32)),
            }
        }
        let mut need = 0u32;
        SetupDiGetDeviceInterfaceDetailW(set, &iface, null_mut(), 0, &mut need, null_mut());
        if need == 0 {
            continue;
        }
        // A u64 buffer, for the structure's alignment.
        let mut buf = vec![0u64; (need as usize).div_ceil(8)];
        let detail = buf.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
        (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
        let mut dev: SP_DEVINFO_DATA = std::mem::zeroed();
        dev.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
        if SetupDiGetDeviceInterfaceDetailW(set, &iface, detail, need, null_mut(), &mut dev) == 0 {
            continue;
        }
        let start = std::ptr::addr_of!((*detail).DevicePath).cast::<u16>();
        let most = (need as usize
            - std::mem::offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath))
            / 2;
        let wide = std::slice::from_raw_parts(start, most);
        let len = wide.iter().position(|&c| c == 0).unwrap_or(most);
        let mut path = wide[..len].to_vec();
        let Some((vendor, product, serial)) = from_usbprint_path(&String::from_utf16_lossy(&path))
        else {
            continue;
        };
        let name = property(set, &dev, SPDRP_FRIENDLYNAME)
            .or_else(|| property(set, &dev, SPDRP_DEVICEDESC));
        let maker = property(set, &dev, SPDRP_MFG);
        path.push(0);
        let p = Plugged {
            vendor,
            product,
            serial,
            description: describe(name.as_deref(), maker.as_deref()),
        };
        all.push((p, path));
    }
    Ok(all)
}

/// A device's text property, if it has one.
///
/// # Safety
/// `set` must be a live device list holding `dev`.
unsafe fn property(set: HDEVINFO, dev: &SP_DEVINFO_DATA, which: u32) -> Option<String> {
    let mut buf = [0u16; 256];
    let ok = SetupDiGetDeviceRegistryPropertyW(
        set,
        dev,
        which,
        null_mut(),
        buf.as_mut_ptr().cast(),
        (buf.len() * 2) as u32,
        null_mut(),
    );
    if ok == 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// A handle closed when dropped.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: a handle this owns, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

// SAFETY: a kernel handle may be used, and closed, from any thread; each
// overlapped operation on it has an event of its own (see `Port`).
unsafe impl Send for Owned {}
// SAFETY: as above.
unsafe impl Sync for Owned {}

/// A printer's device interface, opened for overlapped reads and writes.
/// Each `Port` has its own event, so one can write while another, on the
/// same file, reads.
struct Port {
    file: Arc<Owned>,
    event: Owned,
}

/// `d` in milliseconds, for a Windows wait.
fn millis(d: Option<Duration>) -> u32 {
    d.map_or(INFINITE, |d| {
        d.as_millis().min(u128::from(INFINITE - 1)) as u32
    })
}

impl Port {
    fn open(path: &[u16]) -> io::Result<Port> {
        // SAFETY: a NUL-terminated path; the handles returned are owned here.
        unsafe {
            let file = CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                null_mut(),
            );
            if file == INVALID_HANDLE_VALUE {
                return Err(match GetLastError() {
                    ERROR_SHARING_VIOLATION | ERROR_BUSY | ERROR_ACCESS_DENIED => io::Error::new(
                        io::ErrorKind::ResourceBusy,
                        "the printer is in use by another program (the print spooler, perhaps): wait for it to finish, or pause its queue, and try again",
                    ),
                    e => io::Error::from_raw_os_error(e as i32),
                });
            }
            Port::on(Arc::new(Owned(file)))
        }
    }

    /// A port on `file`, with an event of its own.
    fn on(file: Arc<Owned>) -> io::Result<Port> {
        // SAFETY: the event returned is owned here.
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Port {
            file,
            event: Owned(event),
        })
    }

    /// Start `op` (a `ReadFile` or `WriteFile`) and wait up to `ms` for it:
    /// the bytes it moved, or `None` if it was still going and has been
    /// cancelled.
    fn io(&self, ms: u32, op: impl FnOnce(*mut OVERLAPPED) -> i32) -> io::Result<Option<u32>> {
        // SAFETY: `ov` lives until the operation has finished or been
        // cancelled and waited for.
        unsafe {
            let mut ov: OVERLAPPED = std::mem::zeroed();
            ov.hEvent = self.event.0;
            ResetEvent(self.event.0);
            if op(&mut ov) == 0 {
                let e = GetLastError();
                if e != ERROR_IO_PENDING {
                    return Err(io::Error::from_raw_os_error(e as i32));
                }
            }
            let mut n = 0u32;
            if GetOverlappedResultEx(self.file.0, &ov, &mut n, ms, 0) != 0 {
                return Ok(Some(n));
            }
            match GetLastError() {
                WAIT_TIMEOUT | ERROR_IO_INCOMPLETE => {
                    CancelIoEx(self.file.0, &ov);
                    // It may have finished just before the cancel.
                    let done = GetOverlappedResult(self.file.0, &ov, &mut n, 1) != 0;
                    Ok(done.then_some(n))
                }
                e => Err(io::Error::from_raw_os_error(e as i32)),
            }
        }
    }

    /// Write all of `bytes`, giving up once the printer has taken nothing
    /// for `timeout`.
    fn write_all(&self, bytes: &[u8], timeout: Option<Duration>) -> io::Result<()> {
        let ms = millis(timeout);
        let mut done = 0;
        while done < bytes.len() {
            let chunk = &bytes[done..bytes.len().min(done + CHUNK)];
            let f = self.file.0;
            // SAFETY: `chunk` outlives the operation, which `io` waits for.
            let wrote = self.io(ms, |ov| unsafe {
                WriteFile(f, chunk.as_ptr(), chunk.len() as u32, null_mut(), ov)
            })?;
            match wrote {
                Some(0) => return Err(io::Error::from(io::ErrorKind::WriteZero)),
                Some(n) => done += n as usize,
                None => {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "timed out: the printer stopped taking the job",
                    ))
                }
            }
        }
        Ok(())
    }
}

impl Replies for Port {
    fn read_tick(&mut self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        let f = self.file.0;
        let len = buf.len() as u32;
        let ptr = buf.as_mut_ptr();
        // SAFETY: `buf` outlives the operation, which `io` waits for.
        match self.io(millis(Some(TICK)), |ov| unsafe {
            ReadFile(f, ptr, len, null_mut(), ov)
        }) {
            Ok(n) => Ok(Some(n.unwrap_or(0) as usize)),
            // A printer that only takes data sends nothing back.
            Err(e)
                if [ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED]
                    .iter()
                    .any(|&c| e.raw_os_error() == Some(c as i32)) =>
            {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Each write waited for the printer to take it.
    fn unsent(&self) -> Option<usize> {
        Some(0)
    }
}

/// Open the printer at the device interface `path`: one port writes the
/// job, another reads its replies.
pub(super) fn open(path: &[u16], timeout: &Timeout) -> io::Result<Ends> {
    let port = Port::open(path)?;
    let back = Port::on(port.file.clone())?;
    let out = Out {
        port,
        write: timeout.write,
    };
    Ok((Box::new(out), Some(Box::new(back))))
}

/// The port the job is written to, with how long the printer may take
/// nothing of it.
struct Out {
    port: Port,
    write: Option<Duration>,
}

impl Sink for Out {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.port.write_all(bytes, self.write)
    }

    /// Each write waited for the printer to take it.
    fn end(&mut self) -> io::Result<()> {
        Ok(())
    }
}
