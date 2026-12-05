//! Printers plugged in by USB.
//!
//! On macOS and Windows a USB printer's address is `usb:VVVV:PPPP`, or
//! `usb:VVVV:PPPP:SERIAL`: its vendor and product numbers in hex, as the
//! printer reports them, and its serial number. Only a printer matching
//! all of what's written is used, and only if it's the only one that does.
//! On Linux a USB printer is its device file (`/dev/usb/lp0`), which
//! [`super::to`] sends to like any other. [`list`] says what's plugged in,
//! for `chit usb`.

use std::io;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

use super::{named, Ends, Timeout};

/// What a `usb:` address names.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Address {
    pub vendor: u16,
    pub product: u16,
    /// Any serial number, if not given.
    pub serial: Option<String>,
}

/// A USB printer that's plugged in, as [`list`] shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    /// What to give `--to`.
    pub address: String,
    /// The printer's name and maker, as far as they're known.
    pub description: String,
}

/// A USB printer found plugged in (macOS and Windows).
#[cfg(any(target_os = "macos", windows, test))]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plugged {
    pub vendor: u16,
    pub product: u16,
    pub serial: Option<String>,
    pub description: String,
}

#[cfg(any(target_os = "macos", windows, test))]
impl Plugged {
    /// Its whole address, serial number and all.
    pub fn address(&self) -> String {
        let mut a = format!("usb:{:04x}:{:04x}", self.vendor, self.product);
        if let Some(s) = &self.serial {
            a.push(':');
            a.push_str(s);
        }
        a
    }

    pub fn listed(&self) -> Listed {
        Listed {
            address: self.address(),
            description: self.description.clone(),
        }
    }
}

const FORM: &str = "a USB printer is usb:VVVV:PPPP or usb:VVVV:PPPP:SERIAL, its vendor and product as four hex digits (`chit usb` lists the printers plugged in)";

impl Address {
    /// Read `usb:VVVV:PPPP[:SERIAL]`. Anything else is
    /// [`io::ErrorKind::InvalidInput`], naming `to`.
    pub fn parse(to: &str) -> io::Result<Address> {
        let bad = || io::Error::new(io::ErrorKind::InvalidInput, format!("{to}: {FORM}"));
        let rest = to.strip_prefix("usb:").ok_or_else(bad)?;
        let mut parts = rest.splitn(3, ':');
        let mut hex = || {
            parts
                .next()
                .filter(|p| p.len() == 4 && p.bytes().all(|b| b.is_ascii_hexdigit()))
                .and_then(|p| u16::from_str_radix(p, 16).ok())
                .ok_or_else(bad)
        };
        let (vendor, product) = (hex()?, hex()?);
        let serial = match parts.next() {
            None => None,
            Some("") => return Err(bad()),
            Some(s) => Some(s.to_owned()),
        };
        Ok(Address {
            vendor,
            product,
            serial,
        })
    }

    /// Whether `p` is the printer this names.
    #[cfg(any(target_os = "macos", windows, test))]
    pub fn matches(&self, p: &Plugged) -> bool {
        p.vendor == self.vendor
            && p.product == self.product
            && (self.serial.is_none() || self.serial == p.serial)
    }
}

/// Which of `found` the address `to` names: the only one that matches. No
/// match is [`io::ErrorKind::NotFound`]; more than one is
/// [`io::ErrorKind::InvalidInput`], listing them all, since chit never
/// chooses between printers.
#[cfg(any(target_os = "macos", windows, test))]
pub(crate) fn choose(to: &str, a: &Address, found: &[Plugged]) -> io::Result<usize> {
    let matching: Vec<usize> = (0..found.len()).filter(|&i| a.matches(&found[i])).collect();
    match matching[..] {
        [i] => Ok(i),
        [] => {
            let what = match a.serial {
                Some(_) => "that vendor, product and serial number",
                None => "that vendor and product",
            };
            Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "{to}: no USB printer plugged in has {what} (`chit usb` lists those that are)"
                ),
            ))
        }
        _ => {
            let all: Vec<&Plugged> = matching.iter().map(|&i| &found[i]).collect();
            let same = all.iter().any(|p| p.serial.is_none())
                || all.windows(2).any(|w| w[0].serial == w[1].serial);
            let mut m = format!(
                "{to}: {} USB printers plugged in match, and chit won't choose between them: give the whole address of the one to use",
                all.len()
            );
            if same {
                m.push_str(" (two with the same address can't be told apart: unplug all but one)");
            }
            for p in all {
                m.push_str(&format!("\n  {}", line(&p.listed())));
            }
            Err(io::Error::new(io::ErrorKind::InvalidInput, m))
        }
    }
}

/// A printer as `chit usb` shows it: the address, then what it is.
pub fn line(l: &Listed) -> String {
    format!("{}   {}", l.address, l.description)
        .trim_end()
        .to_owned()
}

/// The USB printers plugged in: on macOS and Windows their `usb:`
/// addresses, on Linux their device files.
pub fn list() -> io::Result<Vec<Listed>> {
    #[cfg(any(target_os = "macos", windows))]
    {
        Ok(platform::found()?.iter().map(|(p, _)| p.listed()).collect())
    }
    #[cfg(target_os = "linux")]
    {
        linux_list()
    }
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    {
        Err(unsupported())
    }
}

/// Open the USB printer `to` names, for a [`super::Connection`]: the job
/// goes to it, and its replies come back, as on the network.
pub(crate) fn open(to: &str, timeout: &Timeout) -> io::Result<Ends> {
    #[cfg(any(target_os = "macos", windows))]
    {
        let a = Address::parse(to)?;
        let found = platform::found().map_err(|e| named(to, e))?;
        let plugged: Vec<Plugged> = found.iter().map(|(p, _)| p.clone()).collect();
        let i = choose(to, &a, &plugged)?;
        platform::open(&found[i].1, timeout).map_err(|e| named(to, e))
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = timeout;
        Address::parse(to)?;
        Err(named(to, unsupported()))
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn unsupported() -> io::Error {
    #[cfg(target_os = "linux")]
    let m =
        "on Linux a USB printer is its device file, such as /dev/usb/lp0 (`chit usb` lists them)";
    #[cfg(not(target_os = "linux"))]
    let m = "chit can't reach a USB printer on this system";
    io::Error::new(io::ErrorKind::Unsupported, m)
}

/// The printer device files (`/dev/usb/lp*`), each with the maker and
/// model the kernel read from it, where it says.
#[cfg(target_os = "linux")]
fn linux_list() -> io::Result<Vec<Listed>> {
    let dir = match std::fs::read_dir("/dev/usb") {
        Ok(d) => d,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut names: Vec<String> = dir
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| {
            n.strip_prefix("lp")
                .is_some_and(|d| d.parse::<u32>().is_ok())
        })
        .collect();
    names.sort_by_key(|n| n[2..].parse::<u32>().unwrap_or(0));
    Ok(names
        .into_iter()
        .map(|n| {
            let id = std::fs::read_to_string(format!("/sys/class/usbmisc/{n}/device/ieee1284_id"))
                .unwrap_or_default();
            Listed {
                address: format!("/dev/usb/{n}"),
                description: describe_1284(&id),
            }
        })
        .collect())
}

/// The model and maker from an IEEE 1284 device ID
/// (`MFG:EPSON;MDL:TM-T88V;…`), as `TM-T88V (EPSON)`.
#[cfg(any(target_os = "linux", test))]
fn describe_1284(id: &str) -> String {
    let field = |keys: &[&str]| {
        id.split(';').find_map(|kv| {
            let (k, v) = kv.split_once(':')?;
            keys.contains(&k.trim()).then(|| v.trim().to_owned())
        })
    };
    let maker = field(&["MFG", "MANUFACTURER"]);
    let model = field(&["MDL", "MODEL"]);
    describe(model.as_deref(), maker.as_deref())
}

/// The vendor, product and serial number in a `usbprint` device
/// interface's path (`\\?\usb#vid_0416&pid_5011#83700000000#{…}`). The
/// third part is the serial number unless Windows made it up, for a
/// printer without one (it then has `&` in it).
#[cfg(any(windows, test))]
fn from_usbprint_path(path: &str) -> Option<(u16, u16, Option<String>)> {
    let mut parts = path.split('#');
    let ids = parts.nth(1)?.to_ascii_lowercase();
    let instance = parts.next()?;
    let id = |key: &str| {
        let at = ids.find(key)? + key.len();
        u16::from_str_radix(ids.get(at..at + 4)?, 16).ok()
    };
    let serial = (!instance.is_empty() && !instance.contains('&')).then(|| instance.to_owned());
    Some((id("vid_")?, id("pid_")?, serial))
}

/// `model (maker)`, or as much of it as is known.
pub(crate) fn describe(model: Option<&str>, maker: Option<&str>) -> String {
    let model = model.map(str::trim).filter(|s| !s.is_empty());
    let maker = maker.map(str::trim).filter(|s| !s.is_empty());
    match (model, maker) {
        (Some(p), Some(m)) => format!("{p} ({m})"),
        (Some(p), None) => p.to_owned(),
        (None, Some(m)) => format!("({m})"),
        (None, None) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos80(serial: Option<&str>) -> Plugged {
        Plugged {
            vendor: 0x0416,
            product: 0x5011,
            serial: serial.map(str::to_owned),
            description: "POS80 Printer USB (STMicroelectronics)".into(),
        }
    }

    #[test]
    fn an_address_is_vendor_product_and_maybe_serial() {
        assert_eq!(
            Address::parse("usb:0416:5011").unwrap(),
            Address {
                vendor: 0x0416,
                product: 0x5011,
                serial: None
            }
        );
        // Hex in either case; the serial is the rest, colons and all.
        assert_eq!(
            Address::parse("usb:04B8:0E15:A:1").unwrap(),
            Address {
                vendor: 0x04b8,
                product: 0x0e15,
                serial: Some("A:1".into())
            }
        );
    }

    #[test]
    fn a_wrong_address_says_what_one_looks_like() {
        for bad in [
            "usb:",
            "usb:416:5011",
            "usb:0416",
            "usb:0416:50110",
            "usb:04g6:5011",
            "usb:0416:5011:",
            "usb:+416:5011",
        ] {
            let e = Address::parse(bad).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{bad}");
            assert_eq!(e.to_string(), format!("{bad}: {FORM}"));
        }
    }

    #[test]
    fn only_a_printer_matching_everything_written_is_chosen() {
        let other = Plugged {
            vendor: 0x04b8,
            product: 0x0e15,
            serial: Some("X".into()),
            description: "TM-T20 (EPSON)".into(),
        };
        let found = [other, pos80(Some("83700000000"))];
        let a = Address::parse("usb:0416:5011").unwrap();
        assert_eq!(choose("usb:0416:5011", &a, &found).unwrap(), 1);
        let a = Address::parse("usb:0416:5011:83700000000").unwrap();
        assert_eq!(choose("usb:0416:5011:83700000000", &a, &found).unwrap(), 1);
    }

    #[test]
    fn no_match_points_at_chit_usb() {
        let found = [pos80(Some("83700000000"))];
        let to = "usb:0416:5011:999";
        let e = choose(to, &Address::parse(to).unwrap(), &found).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
        assert_eq!(e.to_string(), "usb:0416:5011:999: no USB printer plugged in has that vendor, product and serial number (`chit usb` lists those that are)");
        let to = "usb:0416:5012";
        let e = choose(to, &Address::parse(to).unwrap(), &[]).unwrap_err();
        assert_eq!(e.to_string(), "usb:0416:5012: no USB printer plugged in has that vendor and product (`chit usb` lists those that are)");
    }

    #[test]
    fn more_than_one_match_lists_them_all() {
        let found = [pos80(Some("1")), pos80(Some("2"))];
        let to = "usb:0416:5011";
        let e = choose(to, &Address::parse(to).unwrap(), &found).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(
            e.to_string(),
            "usb:0416:5011: 2 USB printers plugged in match, and chit won't choose between them: give the whole address of the one to use\n  usb:0416:5011:1   POS80 Printer USB (STMicroelectronics)\n  usb:0416:5011:2   POS80 Printer USB (STMicroelectronics)"
        );
        // Two without serial numbers can't be told apart at all.
        let found = [pos80(None), pos80(None)];
        let e = choose(to, &Address::parse(to).unwrap(), &found).unwrap_err();
        assert!(
            e.to_string()
                .contains("can't be told apart: unplug all but one"),
            "{e}"
        );
    }

    #[test]
    fn a_line_is_the_address_then_the_printer() {
        assert_eq!(
            line(&pos80(Some("83700000000")).listed()),
            "usb:0416:5011:83700000000   POS80 Printer USB (STMicroelectronics)"
        );
        assert_eq!(
            line(&pos80(None).listed()),
            "usb:0416:5011   POS80 Printer USB (STMicroelectronics)"
        );
    }

    #[test]
    fn a_usbprint_path_has_the_vendor_product_and_serial() {
        assert_eq!(
            from_usbprint_path(
                r"\\?\usb#vid_0416&pid_5011#83700000000#{28d78fad-5a12-11d1-ae5b-0000f803a8c2}"
            ),
            Some((0x0416, 0x5011, Some("83700000000".into())))
        );
        // One Windows named itself has no serial number.
        assert_eq!(
            from_usbprint_path(
                r"\\?\usb#vid_04b8&pid_0e15&mi_00#7&1a2b3c&0&0000#{28d78fad-5a12-11d1-ae5b-0000f803a8c2}"
            ),
            Some((0x04b8, 0x0e15, None))
        );
        assert_eq!(from_usbprint_path(r"\\?\lpt#1"), None);
    }

    #[test]
    fn an_ieee_1284_id_names_the_model_and_maker() {
        assert_eq!(
            describe_1284("MFG:EPSON;CMD:ESC/POS;MDL:TM-T88V;CLS:PRINTER;"),
            "TM-T88V (EPSON)"
        );
        assert_eq!(describe_1284(""), "");
        assert_eq!(describe(None, Some("Acme")), "(Acme)");
    }
}
