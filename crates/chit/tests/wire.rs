//! Whole streams through `filter`: passthrough, state restore, replies.

use chit::{filter, Options};

fn run(data: &[u8]) -> chit::Output {
    filter(data, &Options::default())
}

#[test]
fn passthrough_is_untouched() {
    let data = b"\x1b@hello\n\x1dV\x42\x00";
    assert_eq!(run(data).bytes, data);
}

#[test]
fn block_restores_sender_state() {
    // Sender centres and bolds, then a chit block, then more sender text.
    let out = run(b"\x1ba\x01\x1bE\x01Title\n\x1c{\x01{right}x\x1c}after\n");
    let b = &out.bytes;
    let after = b.windows(6).position(|w| w == b"after\n").unwrap();
    let tail = &b[..after];
    // Before `after`, alignment and bold are put back to centre and bold.
    let last_a = tail.windows(2).rposition(|w| w == b"\x1ba").unwrap();
    assert_eq!(tail[last_a + 2], 1);
    assert!(!tail.windows(2).any(|w| w == b"\x1b@"), "no reset");
    assert_eq!(out.replies, ["ok"]);
}

#[test]
fn unfinished_sender_line_gets_a_newline() {
    let out = run(b"half a line\x1c{\x01x\x1c}");
    assert!(out.bytes.starts_with(b"half a line\n"));
}

#[test]
fn cancel_prints_nothing() {
    let out = run(b"a\x1c{\x01{big}never\x18b");
    assert_eq!(out.bytes, b"ab");
    assert_eq!(out.replies, ["cancelled"]);
}

#[test]
fn query_replies_with_version() {
    let out = run(b"\x1c|");
    assert_eq!(out.replies, [chit::VERSION]);
    assert!(out.bytes.is_empty());
}

#[test]
fn unknown_version_is_skipped_with_an_error() {
    let out = run(b"a\x1c{\x07hi\x1c}b");
    assert_eq!(out.bytes, b"ab");
    assert!(out.replies[0].starts_with("error"));
}

#[test]
fn version_as_digit_character() {
    let out = run(b"\x1c{1hi\x1c}");
    assert_eq!(out.replies, ["ok"]);
    assert!(out.bytes.windows(2).any(|w| w == b"hi"));
}

#[test]
fn strict_refuses_a_block_with_errors() {
    let o = Options {
        strictness: chit::Strictness::Strict,
        ..Options::default()
    };
    let out = filter(b"a\x1c{\x01{nonsense}\x1c}b", &o);
    assert_eq!(out.bytes, b"ab");
    assert!(out.replies[0].starts_with("error: refused"));
}

#[test]
fn custom_delimiters() {
    let o = Options {
        delimiters: chit::Delimiters::with_tags("<<", ">>"),
        ..Options::default()
    };
    let out = chit::compile("<<bold>>{not a tag}<</bold>>", &o);
    assert!(out.diags.is_empty(), "{:?}", out.diags);
    assert!(out.bytes.windows(12).any(|w| w == b"{not a tag}\n"));
}
