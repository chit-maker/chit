//! Chit never sends a real-time command (`10 04`, `10 05`, `10 14`) it
//! didn't mean: a printer acts on one wherever it is, even inside a
//! picture's or a barcode's data. Thousands of random pictures and codes,
//! from a fixed seed, through every path that sends dots or data.

use crate::diag::{self, Diag, Level, Span};
use crate::plan::Band;
use crate::raster::Bitmap;
use crate::wire::HostState;
use crate::{realtime, Options, Printer};

/// A seeded xorshift.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    /// A byte, often one that makes or completes a real-time command.
    fn byte(&mut self) -> u8 {
        match self.below(4) {
            0 => [0x10, 0x04, 0x05, 0x14, 0x01, 0x08][self.below(6) as usize],
            _ => self.next() as u8,
        }
    }
}

fn pairs(bytes: &[u8]) -> usize {
    realtime::find(bytes).count()
}

/// A picture `w` x `h` whose packed rows are random bytes, rich in 0x10.
fn picture(r: &mut Rng, w: usize, h: usize) -> Bitmap {
    let mut b = Bitmap::new(w, h);
    for y in 0..h {
        for x in (0..w).step_by(8) {
            let byte = r.byte();
            for bit in 0..8 {
                if byte & (0x80 >> bit) != 0 {
                    b.ink((x + bit) as i64, y as i64);
                }
            }
        }
    }
    b
}

/// A random band of pictures, defined characters, feeds and cuts: all chit's
/// own bytes, so the block must hold no real-time command at all.
fn band(r: &mut Rng, p: &Printer) -> Band {
    match r.below(6) {
        0..=2 => {
            // The full width (sent left, centred or right) or narrower.
            let w =
                [p.width_dots, p.width_dots, 384, 1 + r.below(200) as usize][r.below(4) as usize];
            let mut full = Bitmap::new(p.width_dots, 1 + r.below(40) as usize);
            let x = r.below((p.width_dots - w + 1) as u64) as i64;
            full.blit(&picture(r, w, full.h), x, 0);
            Band::Raster(full, vec![(0, Span::at(1, 1))])
        }
        3 => Band::Define {
            first: 0x7E - 2,
            cells: (0..3).map(|_| std::array::from_fn(|_| r.byte())).collect(),
        },
        4 => Band::Feed([16, 1 + r.below(600) as usize][r.below(2) as usize]),
        _ => Band::Cut {
            partial: r.below(2) == 0,
        },
    }
}

fn host(r: &mut Rng) -> HostState {
    HostState {
        size: [0, 0x10, 0x11, r.next() as u8][r.below(4) as usize],
        spacing: [None, Some(16), Some(r.next() as u8)][r.below(3) as usize],
        ..HostState::default()
    }
}

#[test]
fn pictures_and_icons_never_hold_one() {
    let mut r = Rng(0x00C0_FFEE);
    let mut cleared = 0;
    for _ in 0..3000 {
        let p = Printer {
            feed_before_cut_mm: [2.0, 3.0][r.below(2) as usize],
            ..Printer::default()
        };
        let bands: Vec<Band> = (0..1 + r.below(4)).map(|_| band(&mut r, &p)).collect();
        let mut out = Vec::new();
        let diags = crate::emit::emit_block(&bands, &host(&mut r), &p, &mut out, &mut Vec::new());
        assert_eq!(pairs(&out), 0, "{bands:?}");
        assert!(
            diags
                .iter()
                .all(|d| d.code == diag::REALTIME_IN_PICTURE && d.level == Level::Hint),
            "{diags:?}"
        );
        cleared += diags.len();
        // The preview reads the same bytes: it finds nothing hidden either.
        assert!(crate::preview::read(&out, &p)
            .notes
            .iter()
            .all(|d| d.code != diag::REALTIME_IN_DATA));
    }
    assert!(
        cleared > 1000,
        "the pictures should often need a dot cleared: {cleared}"
    );
}

#[test]
fn raw_is_sent_as_written_and_warned() {
    let mut r = Rng(0xD0D0);
    for _ in 0..2000 {
        let p = Printer::default();
        let mut bands: Vec<Band> = (0..r.below(3)).map(|_| band(&mut r, &p)).collect();
        let raw: Vec<u8> = (0..1 + r.below(8)).map(|_| r.byte()).collect();
        bands.insert(
            r.below(bands.len() as u64 + 1) as usize,
            Band::Raw(raw.clone(), Span::at(2, 1)),
        );
        let mut out = Vec::new();
        let diags =
            crate::emit::emit_block(&bands, &HostState::default(), &p, &mut out, &mut Vec::new());
        // The raw bytes are there unchanged, and every real-time command
        // in the block is one of theirs, warned about (all but a status
        // request on its own, at the start of a command: quiet).
        assert!(out.windows(raw.len()).any(|w| w == raw));
        let warned = diags.iter().any(|d| d.code == diag::REALTIME_IN_RAW);
        let mut starts = vec![0];
        while let Some(&i) = starts.last().filter(|&&i| i < raw.len()) {
            starts.push(
                i + match crate::wire::command_len(&raw, i) {
                    crate::wire::Len::Whole(n) => n.max(1),
                    _ => 1,
                },
            );
        }
        let worse = realtime::find(&raw)
            .any(|i| raw[i + 1] != 0x04 || !starts.contains(&i) || i + 3 > raw.len());
        assert!(!warned || pairs(&raw) > 0, "{raw:02X?} {diags:?}");
        assert!(warned || !worse, "{raw:02X?} {diags:?}");
        assert!(pairs(&out) <= pairs(&raw), "{raw:02X?}");
        assert!(diags.iter().all(|d| d.code != diag::REALTIME_LEAK));
    }
}

/// Compiled for a printer with its own QR codes and barcodes, whose data
/// goes out as it is.
fn compile(src: &str, params: &[(&str, String)]) -> crate::Output {
    let opts = Options {
        params: params
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect(),
        printer: Printer {
            native_qr: true,
            native_barcode: true,
            ..Printer::default()
        },
        ..Options::default()
    };
    crate::compile(src, &opts)
}

fn errors(diags: &[Diag]) -> Vec<&Diag> {
    diags
        .iter()
        .filter(|d| d.code == diag::REALTIME_IN_CODE && d.level == Level::Error)
        .collect()
}

#[test]
fn barcodes_and_qr_codes_never_hold_one() {
    let mut r = Rng(0xBA4C0DE);
    let (mut refused, mut digits_with_pairs) = (0, 0);
    for _ in 0..1500 {
        // Digits: Code 128 sends them a pair to a byte in set C.
        let digits: String = (0..1 + r.below(15))
            .map(|_| ["16", "04", "05", "20", "1", "37"][r.below(6) as usize])
            .collect();
        if digits
            .as_bytes()
            .chunks(2)
            .zip(digits.as_bytes().chunks(2).skip(1))
            .any(|(a, b)| a == b"16" && matches!(b, b"04" | b"05" | b"20"))
        {
            digits_with_pairs += 1;
        }
        let out = compile(
            "{params d}{barcode $d text=none}\n",
            &[("d", digits.clone())],
        );
        assert_eq!(pairs(&out.bytes), 0, "{digits}");
        assert!(
            errors(&out.diags).is_empty(),
            "{digits}: digits are re-encoded, never refused"
        );
        // Any ASCII, control characters included, for both codes.
        let data: String = (0..1 + r.below(12))
            .map(|_| char::from(r.byte() & 0x7F))
            .filter(|c| !matches!(c, '\n' | '\r' | '{' | '}' | '\\' | '$' | '\0'))
            .collect();
        if data.trim().is_empty() {
            continue;
        }
        for src in ["{params d}{barcode $d text=none}\n", "{params d}{qr $d}\n"] {
            let out = compile(src, &[("d", data.clone())]);
            assert_eq!(pairs(&out.bytes), 0, "{src} {data:?}");
            let held = pairs(data.as_bytes()) > 0;
            assert_eq!(
                !errors(&out.diags).is_empty(),
                held,
                "{src} {data:?} {:?}",
                out.diags
            );
            refused += usize::from(held);
        }
    }
    assert!(
        refused > 50 && digits_with_pairs > 50,
        "{refused} {digits_with_pairs}"
    );
}

#[test]
fn a_qr_codes_length_never_makes_one() {
    for n in [1037, 1293] {
        let out = compile(
            "{params d}{qr $d size=1 level=L}\n",
            &[("d", "a".repeat(n))],
        );
        assert_eq!(pairs(&out.bytes), 0);
        assert!(
            out.diags
                .iter()
                .any(|d| d.code == diag::REALTIME_IN_CODE && d.level == Level::Warning),
            "{n}: {:?}",
            out.diags
        );
        assert!(out.plan.iter().any(|s| s.how == "raster"));
    }
    let out = compile(
        "{params d}{qr $d size=1 level=L}\n",
        &[("d", "a".repeat(1036))],
    );
    assert!(
        out.diags.is_empty() && out.plan.iter().all(|s| s.how == "native"),
        "{:?}",
        out.diags
    );
}

/// A move to dot 1040 (`ESC $ 10 04`) would hold one: it's a move a
/// space short, then a space, and the line stays native.
#[test]
fn a_move_to_a_dot_never_makes_one() {
    let opts = Options {
        printer: Printer {
            width_dots: 1440,
            ..Printer::default()
        },
        ..Options::default()
    };
    let out = crate::compile("{space 1040dots}B\n", &opts);
    assert_eq!(pairs(&out.bytes), 0);
    assert!(out.diags.is_empty(), "{:?}", out.diags);
    assert!(out.plan.iter().all(|s| s.how == "native"));
    assert!(out.bytes.windows(6).any(|w| w == b"\x1b$\x04\x04 B"));
}

/// A block may end on `0x10` (`ESC J 16`); the sender's bytes after it,
/// `14 01 00 01`, then make the drawer kick, which neither holds alone.
/// The same the other way, a sender's `0x10` before a block.
#[test]
fn a_block_and_the_bytes_beside_it_are_warned_where_they_meet() {
    let block = b"\x1c{\x01{feed 16dots}\x1c}";
    let mut stream = block.to_vec();
    stream.extend([0x14, 0x01, 0x00, 0x01]);
    let out = crate::filter(&stream, &Options::default());
    assert!(out
        .bytes
        .ends_with(&[0x1B, 0x4A, 0x10, 0x14, 0x01, 0x00, 0x01]));
    let d = out
        .diags
        .iter()
        .find(|d| d.code == diag::REALTIME_IN_DATA)
        .expect("warned");
    assert!(d.message.contains("opens the cash drawer"), "{}", d.message);
    assert!(d.message.contains("block's end"), "{}", d.message);
    assert_eq!(d.span.offset, Some(block.len()));

    // The bytes after the block as a piece of their own, as a proxy gets them.
    let mut s = crate::Stream::new(Options::default());
    let mut out = crate::Output::default();
    s.push(block, &mut out);
    s.push(&[0x14, 0x01, 0x00, 0x01], &mut out);
    s.finish(&mut out);
    assert_eq!(realtime_warnings(&out.diags), 1);

    // The sender's `0x10` before a block that starts with `{raw 14 01 00 01}`.
    let mut stream = vec![0x1B, 0x4A, 0x10];
    stream.extend(b"\x1c{\x01{raw 14 01 00 01}\x1c}");
    let out = crate::filter(&stream, &Options::default());
    let d = out
        .diags
        .iter()
        .find(|d| d.code == diag::REALTIME_IN_DATA)
        .expect("warned");
    assert!(d.message.contains("block's start"), "{}", d.message);

    // Without the 0x10, nothing to say.
    let out = crate::filter(
        b"\x1c{\x01{feed 8dots}\x1c}\x14\x01\x00\x01",
        &Options::default(),
    );
    assert_eq!(realtime_warnings(&out.diags), 0);
}

fn realtime_warnings(diags: &[Diag]) -> usize {
    diags
        .iter()
        .filter(|d| d.code == diag::REALTIME_IN_DATA)
        .count()
}

#[test]
fn bytes_from_elsewhere_are_warned_not_changed() {
    // A raster image from another program, holding the drawer kick.
    let mut stream = vec![
        0x1D, b'v', b'0', 0, 5, 0, 1, 0, 0x10, 0x14, 0x01, 0x00, 0x08,
    ];
    stream.extend(b"after\n");
    let out = crate::filter(&stream, &Options::default());
    assert_eq!(out.bytes, stream);
    let d = out
        .diags
        .iter()
        .find(|d| d.code == diag::REALTIME_IN_DATA)
        .expect("warned");
    assert!(d.message.contains("opens the cash drawer"), "{}", d.message);
    assert_eq!(d.span.offset, Some(8));
    let notes = crate::preview::read(&stream, &Printer::default()).notes;
    assert!(notes
        .iter()
        .any(|d| d.code == diag::REALTIME_IN_DATA && d.span.offset == Some(8)));
    // A real-time command on its own is the sender's to send.
    let out = crate::filter(
        &[0x10, 0x04, 0x01, 0x10, 0x14, 0x01, 0x00, 0x08],
        &Options::default(),
    );
    assert!(out.diags.is_empty(), "{:?}", out.diags);
}

#[test]
fn a_long_command_streamed_in_pieces_is_warned_once() {
    // 200 rows of 10 bytes, a status request split across two pieces.
    let mut stream = vec![0x1D, b'v', b'0', 0, 10, 0, 200, 0];
    let mut data = vec![0xAA; 2000];
    data[999] = 0x10;
    data[1000] = 0x04;
    data[1500] = 0x10;
    data[1501] = 0x05;
    stream.extend(&data);
    let mut s = crate::Stream::new(Options::default());
    let mut out = crate::Output::default();
    for piece in stream.chunks(8 + 999 + 1) {
        s.push(piece, &mut out);
    }
    s.finish(&mut out);
    assert_eq!(out.bytes, stream);
    let found: Vec<_> = out
        .diags
        .iter()
        .filter(|d| d.code == diag::REALTIME_IN_DATA)
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].span.offset, Some(8 + 999));
}

#[test]
fn only_a_status_question_on_its_own_is_asked() {
    // `{status}` asks; a `DLE EOT` inside another raw command (warned
    // about) doesn't.
    let out = compile("Hi\n{status}\n{raw 1b 61 10 04 01}\n{status}\n", &[]);
    let at = |from: usize| {
        from + out.bytes[from..]
            .windows(3)
            .position(|w| w == b"\x10\x04\x01")
            .unwrap()
    };
    let (first, hidden) = (at(0), at(at(0) + 1));
    let last = at(hidden + 1);
    assert_eq!(out.asked, [first, last]);
    assert!(out.diags.iter().any(|d| d.code == diag::REALTIME_IN_RAW));
}
