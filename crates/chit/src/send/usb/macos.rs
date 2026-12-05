//! USB printers on macOS, through IOKit (the `nusb` crate): the printer
//! interface (USB class 7) is claimed, the job sent on its bulk OUT
//! endpoint, and replies read from its bulk IN endpoint.

use std::io::{self, BufRead, Read, Write};
use std::time::Duration;

use nusb::descriptors::{InterfaceDescriptor, TransferType};
use nusb::transfer::{Bulk, Direction, In, Out};
use nusb::{DeviceInfo, MaybeFuture};

use super::super::{stalled, Ends, Replies, Sink, Timeout, TICK};
use super::{describe, Plugged};

/// The USB class of a printer's interface.
const PRINTER: u8 = 7;

/// Every device with a printer interface that's plugged in.
pub(super) fn found() -> io::Result<Vec<(Plugged, DeviceInfo)>> {
    Ok(nusb::list_devices()
        .wait()?
        .filter(|d| d.interfaces().any(|i| i.class() == PRINTER))
        .map(|d| {
            let p = Plugged {
                vendor: d.vendor_id(),
                product: d.product_id(),
                serial: d
                    .serial_number()
                    .map(str::to_owned)
                    .filter(|s| !s.is_empty()),
                description: describe(d.product_string(), d.manufacturer_string()),
            };
            (p, d)
        })
        .collect())
}

/// Open the printer `d`: claim its printer interface, and start reading
/// its replies, if it can send any.
pub(super) fn open(d: &DeviceInfo, timeout: &Timeout) -> io::Result<Ends> {
    let device = d.open().wait()?;
    let config = device.active_configuration()?;
    let (alt, out_ep) = config
        .interface_alt_settings()
        .filter(|i| i.class() == PRINTER)
        .filter_map(|i| {
            let out = endpoint(&i, Direction::Out)?;
            Some((i, out))
        })
        // Bidirectional (protocol 2) where there's a choice.
        .max_by_key(|(i, _)| endpoint(i, Direction::In).is_some())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "the printer has no printer interface to send to",
            )
        })?;
    let (number, setting) = (alt.interface_number(), alt.alternate_setting());
    let in_ep = endpoint(&alt, Direction::In);
    let interface = device.claim_interface(number).wait().map_err(|e| match e.kind() {
        nusb::ErrorKind::Busy => io::Error::new(
            io::ErrorKind::ResourceBusy,
            "the printer is in use by another program (a print queue, perhaps): stop it, or pause its queue, and try again",
        ),
        _ => e.into(),
    })?;
    if interface.get_alt_setting() != setting {
        interface.set_alt_setting(setting).wait()?;
    }
    // Reads are waiting before the job goes, so a reply the printer sends
    // while it takes the job, or while it prints, has somewhere to go at once.
    // A printer that only takes data sends nothing back.
    let back: Option<Box<dyn Replies + Send>> = match in_ep {
        Some(ep) => Some(Box::new(Usb(listen(interface.endpoint::<Bulk, In>(ep)?)))),
        None => None,
    };
    let writer = interface
        .endpoint::<Bulk, Out>(out_ep)?
        .writer(16384)
        .with_num_transfers(4)
        .with_write_timeout(timeout.write.unwrap_or(Duration::MAX));
    let out = UsbOut {
        writer,
        _interface: interface,
    };
    Ok((Box::new(out), back))
}

/// A printer's bulk OUT endpoint, and the interface claimed for it.
struct UsbOut {
    writer: nusb::io::EndpointWrite<Bulk>,
    _interface: nusb::Interface,
}

impl Sink for UsbOut {
    /// The bytes are buffered, and what fills a transfer is sent; the rest
    /// is sent at once too, so the printer has all of it without waiting
    /// for more.
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.writer.write_all(bytes).map_err(stalled)?;
        self.writer.submit();
        Ok(())
    }

    /// Waits until every transfer has finished.
    fn end(&mut self) -> io::Result<()> {
        self.writer.flush_end().map_err(stalled)
    }
}

/// A reader for the bulk IN endpoint `ep`, its reads already asked for.
fn listen(ep: nusb::Endpoint<Bulk, In>) -> nusb::io::EndpointRead<Bulk> {
    let mut r = ep
        .reader(512)
        .with_num_transfers(4)
        .with_read_timeout(Duration::ZERO);
    // Asking for nothing with no time to wait sends the reads, and returns.
    let _ = r.fill_buf();
    r.set_read_timeout(TICK);
    r
}

/// The address of `alt`'s bulk endpoint going `dir`.
fn endpoint(alt: &InterfaceDescriptor, dir: Direction) -> Option<u8> {
    alt.endpoints()
        .find(|e| e.transfer_type() == TransferType::Bulk && e.direction() == dir)
        .map(|e| e.address())
}

/// A printer's bulk IN endpoint, whose reads time out.
struct Usb(nusb::io::EndpointRead<Bulk>);

impl Replies for Usb {
    fn read_tick(&mut self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        match self.0.read(buf) {
            Ok(n) => Ok(Some(n)),
            Err(e) if e.kind() == io::ErrorKind::TimedOut => Ok(Some(0)),
            Err(e) => Err(e),
        }
    }

    /// Once the job has ended, the writer has waited for every transfer.
    fn unsent(&self) -> Option<usize> {
        Some(0)
    }
}
