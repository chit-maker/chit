//! A printer that's a device file, such as `/dev/usb/lp0` (Linux's
//! `usblp`): the job is written, and the printer's replies read from the
//! same file, as from a printer on the network.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
use std::path::Path;
use std::time::{Duration, Instant};

use super::{Ends, Replies, Sink, Timeout, TICK};

/// Whether `to` is a character device (a printer's port), rather than a
/// plain file.
pub(crate) fn is_device(to: &str) -> bool {
    std::fs::metadata(Path::new(to)).is_ok_and(|m| m.file_type().is_char_device())
}

/// Open the device file `to` both ways, non-blocking. A device chit may
/// write to but not read from is only written to: nothing comes back.
pub(crate) fn open(to: &str, timeout: &Timeout) -> io::Result<Ends> {
    let open = |read: bool| {
        std::fs::OpenOptions::new()
            .read(read)
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(to)
    };
    let (f, two_way) = match open(true) {
        Ok(f) => (f, true),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => (open(false)?, false),
        Err(e) => return Err(e),
    };
    let back: Option<Box<dyn Replies + Send>> = match two_way {
        true => Some(Box::new(Device(f.try_clone()?))),
        false => None,
    };
    let out = Out {
        f,
        write: timeout.write,
    };
    Ok((Box::new(out), back))
}

/// A device's write side, with how long it may take nothing of the job.
struct Out {
    f: File,
    write: Option<Duration>,
}

impl Sink for Out {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        write(&mut self.f, bytes, self.write)
    }

    fn end(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Write all of `bytes` to a non-blocking device, waiting while it's busy:
/// for ever, or until it has taken nothing for `timeout`.
fn write(f: &mut File, bytes: &[u8], timeout: Option<Duration>) -> io::Result<()> {
    let mut done = 0;
    let mut last = Instant::now();
    while done < bytes.len() {
        match f.write(&bytes[done..]) {
            Ok(n) => {
                done += n;
                last = Instant::now();
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                if timeout.is_some_and(|t| last.elapsed() >= t) {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "timed out: the printer stopped taking the job",
                    ));
                }
                // A device poll doesn't work on says so at once: wait anyway.
                if poll(f, libc::POLLOUT)? & libc::POLLNVAL != 0 {
                    std::thread::sleep(TICK);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Wait a tick at most for `f` to be ready for `events`; the events that
/// came.
fn poll(f: &File, events: libc::c_short) -> io::Result<libc::c_short> {
    let mut p = libc::pollfd {
        fd: f.as_raw_fd(),
        events,
        revents: 0,
    };
    // SAFETY: one pollfd, on a live file.
    let r = unsafe { libc::poll(&mut p, 1, TICK.as_millis() as libc::c_int) };
    match r {
        -1 => match io::Error::last_os_error() {
            e if e.kind() == io::ErrorKind::Interrupted => Ok(0),
            e => Err(e),
        },
        _ => Ok(p.revents),
    }
}

/// A device file opened both ways, non-blocking.
struct Device(File);

impl Replies for Device {
    fn read_tick(&mut self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        let ready = poll(&self.0, libc::POLLIN)?;
        if ready & libc::POLLIN == 0 {
            // Hung up, or an error: nothing more will come.
            return Ok(
                (ready & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) == 0).then_some(0),
            );
        }
        match self.0.read(buf) {
            Ok(0) => Ok(None),
            Ok(n) => Ok(Some(n)),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(Some(0))
            }
            // A printer that only takes data (usblp says EINVAL) sends nothing back.
            Err(e) if e.raw_os_error() == Some(libc::EINVAL) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn unsent(&self) -> Option<usize> {
        None
    }
}
