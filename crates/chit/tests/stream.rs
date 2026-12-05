//! The incremental filter: `Stream`, block headers, and reply frames.

use chit::{filter, Options, Output, Stream};
use chit::{read_replies, Reply};

/// A stream with a bit of everything: state, a raster image, a block, a
/// query, a cancelled block and a status request.
fn mixed() -> Vec<u8> {
    let mut v = b"\x1ba\x01\x1bE\x01Title\n".to_vec();
    // GS v 0: 2 bytes wide, 40 rows, data that includes 1C 7B.
    v.extend_from_slice(b"\x1dv0\x00\x02\x00\x28\x00");
    v.extend((0..80).map(|k| if k % 2 == 0 { 0x1c } else { 0x7b }));
    v.extend_from_slice(b"half\x1c{\x01{right}{bold}x{/bold}\n{rule}\x1c}after\n\x1c|");
    v.extend_from_slice(b"\x1c{\x01{big}never\x18\x10\x04\x01tail\n");
    v
}

#[test]
fn any_chunking_gives_the_same_result() {
    let data = mixed();
    let whole = filter(&data, &Options::default());
    for size in [1, 2, 3, 7, 64] {
        let mut s = Stream::new(Options::default());
        let mut out = Output::default();
        for chunk in data.chunks(size) {
            s.push(chunk, &mut out);
        }
        s.finish(&mut out);
        assert_eq!(out.bytes, whole.bytes, "chunks of {size}");
        assert_eq!(out.replies, whole.replies, "chunks of {size}");
        assert_eq!(out.wire_replies, whole.wire_replies, "chunks of {size}");
    }
    assert_eq!(whole.replies, ["ok", chit::VERSION, "cancelled"]);
}

#[test]
fn passthrough_is_not_held_back() {
    let mut s = Stream::new(Options::default());
    let mut out = Output::default();
    s.push(b"\x1b@hello\n\x10\x04\x01", &mut out);
    assert_eq!(out.bytes, b"\x1b@hello\n\x10\x04\x01");
    // Inside a block, nothing comes out until `FS }`.
    let mut out = Output::default();
    s.push(b"before\x1c{\x01{bold}hi", &mut out);
    assert_eq!(out.bytes, b"before");
    assert!(s.in_block().is_some());
    let mut out = Output::default();
    s.push(b"{/bold}\x1c}", &mut out);
    assert!(out.bytes.windows(2).any(|w| w == b"hi"));
    assert_eq!(out.replies, ["ok"]);
    assert!(s.in_block().is_none());
}

#[test]
fn a_long_command_streams_once_its_header_is_in() {
    let mut s = Stream::new(Options::default());
    let mut out = Output::default();
    // GS v 0 for 72 x 1000 bytes; send the header and part of the data.
    let mut head = b"\x1dv0\x00\x48\x00\xe8\x03".to_vec();
    head.extend(std::iter::repeat_n(0x1c, 500));
    s.push(&head, &mut out);
    assert_eq!(out.bytes.len(), head.len());
    // The rest of the data, `1C 7B` included, still isn't a block.
    let mut out = Output::default();
    s.push(&[0x1c, b'{'].repeat(35_750), &mut out);
    s.push(b"\x1c{\x01x\x1c}", &mut out);
    assert_eq!(out.replies, ["ok"]);
}

#[test]
fn a_short_command_split_in_two_is_waited_for() {
    let mut s = Stream::new(Options::default());
    let mut out = Output::default();
    s.push(b"ab\x1b", &mut out);
    assert_eq!(out.bytes, b"ab");
    s.push(b"a\x01c", &mut out);
    assert_eq!(out.bytes, b"ab\x1ba\x01c");
}

#[test]
fn a_block_too_large_is_dropped() {
    let mut s = Stream::new(Options::default()).with_max_block(10);
    let mut out = Output::default();
    s.push(b"a\x1c{\x01this is far too long", &mut out);
    s.push(b" and more\x1c}b", &mut out);
    s.finish(&mut out);
    assert_eq!(out.bytes, b"ab");
    assert!(out.replies[0].starts_with("error: block dropped"));
    assert_eq!(out.diags[0].code, chit::codes::BLOCK_TOO_LARGE);
}

#[test]
fn a_dropped_block_is_thrown_away_up_to_its_end() {
    let mut s = Stream::new(Options::default());
    let mut out = Output::default();
    s.push(b"a\x1c{\x01slow", &mut out);
    s.drop_block("too slow", &mut out);
    s.push(b"still the block\x1c}b", &mut out);
    assert_eq!(out.bytes, b"ab");
    assert_eq!(out.replies, ["error: block dropped (too slow)"]);
    assert_eq!(out.diags[0].code, chit::codes::BLOCK_TIMED_OUT);
}

#[test]
fn block_reply_frames_carry_the_problems() {
    let out = filter(b"\x1c{\x01{centre}x\x1c}\x1c|", &Options::default());
    let r = read_replies(&out.wire_replies);
    let Reply::Block(text) = &r[0] else {
        panic!("{r:?}")
    };
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("ok with 1 errors"));
    let json = lines.next().unwrap();
    assert!(json.contains("\"code\":\"C001\""), "{json}");
    assert_eq!(r[1], Reply::Version(chit::VERSION.into()));
    assert_eq!(out.wire_replies[..2], [0x1c, b'}']);
}

#[test]
fn params_header_fills_params() {
    let data = b"\x1c{\x01\x1c${\"name\":\"Jordan\",\"n\":3,\"vip\":true}\x00{params name n vip role=Guest}{$name}/{$n}/{$vip}/{$role}\x1c}";
    let out = filter(data, &Options::default());
    assert!(out.diags.is_empty(), "{:?}", out.diags);
    assert!(out.bytes.windows(19).any(|w| w == b"Jordan/3/true/Guest"));
}

#[test]
fn params_header_overrides_caller_defaults() {
    let mut o = Options::default();
    o.params.insert("name".into(), "Default".into());
    let out = filter(
        b"\x1c{\x01\x1c${\"name\":\"Sam\"}\x00{params name}{$name}\x1c}",
        &o,
    );
    assert!(out.bytes.windows(3).any(|w| w == b"Sam"));
}

#[test]
fn decomposed_param_prints_natively() {
    // A sender's `e` + U+0301 is read as `é`, CP437 0x82, like the source's own text.
    let out = filter(
        "\x1c{\x01\x1c${\"name\":\"Rene\u{301}e\"}\x00{params name}{$name}\x1c}".as_bytes(),
        &Options::default(),
    );
    assert!(
        out.bytes.windows(4).any(|w| w == b"Ren\x82"),
        "{:?}",
        out.bytes
    );
    assert!(out.plan.iter().all(|s| s.how == "native"));
}

#[test]
fn explain_says_decomposed_accent_is_native() {
    let s = chit::explain("Cafe\u{301}\n", &Options::default());
    assert!(s.starts_with("native  Café\n"), "{s}");
}

#[test]
fn bad_params_header_is_reported() {
    let out = filter(b"\x1c{\x01\x1c$[1,2]\x00hi\x1c}", &Options::default());
    assert_eq!(out.diags[0].code, chit::codes::BAD_BLOCK_HEADER);
    assert!(out.bytes.windows(2).any(|w| w == b"hi"));
}

#[test]
fn preview_only_prints_nothing() {
    let out = filter(b"a\x1c{\x01\x1c?1\x00{big}Hello\x1c}b", &Options::default());
    assert_eq!(out.bytes, b"ab");
    assert_eq!(out.previews.len(), 1);
    assert!(out.previews[0].starts_with(b"\x89PNG"));
    let r = read_replies(&out.wire_replies);
    assert!(matches!(&r[0], Reply::Preview(p) if *p == out.previews[0]));
    assert_eq!(r[1], Reply::Block("ok".into()));
}

#[test]
fn print_and_preview_returns_what_was_printed() {
    let o = Options::default();
    let out = filter(b"\x1c{\x01\x1c?2\x00{big}Hello\x1c}", &o);
    let plain = filter(b"\x1c{\x01{big}Hello\x1c}", &o);
    assert_eq!(out.bytes, plain.bytes);
    assert_eq!(out.previews, [chit::preview_png(&plain.bytes, &o.printer)]);
}

#[test]
fn unknown_header_is_skipped_with_a_warning() {
    let out = filter(b"\x1c{\x01\x1cZwhatever\x00hi\x1c}", &Options::default());
    assert_eq!(out.diags[0].code, chit::codes::BAD_BLOCK_HEADER);
    assert_eq!(out.diags[0].level, chit::Level::Warning);
    assert_eq!(out.replies, ["ok"]);
}

#[test]
fn the_host_code_page_is_used_and_put_back() {
    let printer = chit::Printer::from_toml("[codepages]\ncp437 = 0\ncp1252 = 16\n").unwrap();
    let o = Options {
        printer,
        ..Options::default()
    };
    let has = |out: &[u8], w: &[u8]| out.windows(w.len()).any(|x| x == w);
    // The sender is on page 17, which isn't listed: chit selects CP1252 for
    // the euro and puts 17 back at the end.
    let out = filter(b"\x1bt\x11\x1c{\x01\xe2\x82\xac5\n\x1c}", &o).bytes;
    assert!(has(&out, b"\x1bt\x10\x805\n\x1bt\x11"), "{out:?}");
    // On CP1252 already: no `ESC t` at all.
    let out = filter(b"\x1bt\x10\x1c{\x01\xe2\x82\xac5\n\x1c}", &o).bytes;
    assert_eq!(
        out.windows(2).filter(|w| *w == b"\x1bt").count(),
        1,
        "{out:?}"
    );
}
