//! Changing the tag markers (`--tags '<< >>'`, `--escape '~'`): every form
//! follows them, and the default markers become plain text.

use chit::{Delimiters, Options};

fn opts(tags: &str, escape: Option<&str>) -> Options {
    Options {
        delimiters: Delimiters::parse(Some(tags), escape).unwrap(),
        ..Options::default()
    }
}

/// The printable ASCII a chit prints, with the commands round it dropped.
fn prints(src: &str, o: &Options) -> String {
    let out = chit::compile(src, o);
    assert!(out.diags.is_empty(), "{src:?}: {:?}", out.diags);
    String::from_utf8_lossy(&out.bytes)
        .chars()
        .filter(|c| (' '..='~').contains(c) || *c == '\n')
        .collect()
}

/// The same chit written with each set of markers prints the same bytes.
#[test]
fn same_bytes_with_other_markers() {
    let default = "{params name=Jo}{-- a note --}\n{center}{bold}Hi {$name}{/bold}{/center}\nTea{leader}4.50\n{rule/}\n";
    let angle = "<<params name=Jo>><<-- a note -->>\n<<center>><<bold>>Hi <<$name>><</bold>><</center>>\nTea<<leader>>4.50\n<<rule/>>\n";
    let a = chit::compile(default, &Options::default());
    let b = chit::compile(angle, &opts("<< >>", None));
    assert!(
        a.diags.is_empty() && b.diags.is_empty(),
        "{:?} {:?}",
        a.diags,
        b.diags
    );
    assert_eq!(a.bytes, b.bytes);
}

/// With other markers, braces are plain text; the escape makes an opener literal.
#[test]
fn braces_are_text_and_escapes_follow() {
    let o = opts("<< >>", None);
    assert!(prints("{bold}x{/bold} \\<<not a tag>>\n", &o).contains("{bold}x{/bold} <<not a tag>>"));
    let o = opts("<< >>", Some("~"));
    assert!(prints("~<<lit>> C:\\path\n", &o).contains("<<lit>> C:\\path"));
}

/// Jinja-style text around chit passes through untouched.
#[test]
fn template_braces_pass_through() {
    let o = opts("<< >>", None);
    assert!(prints("{{ shop.name }}<<leader>>{% if x %}\n", &o).contains("{{ shop.name }}"));
}

/// An include reads the file with the same markers, unless `syntax=default`.
#[test]
fn include_markers() {
    let mut o = opts("<< >>", None);
    o.files.allowed = true;
    o.source = chit::Source::memory([
        ("plain.chit", b"{bold}x{/bold}".to_vec()),
        ("angle.chit", b"<<bold>>y<</bold>>".to_vec()),
    ]);
    let out = chit::compile(
        "<<include plain.chit syntax=default>>\n<<include angle.chit>>\n",
        &o,
    );
    assert!(out.diags.is_empty(), "{:?}", out.diags);
    let listing = chit::disassemble_in(&out.bytes, &o.printer.codepages);
    assert!(
        listing.contains("\"x\"") && listing.contains("\"y\"") && listing.contains("ESC E 1"),
        "{listing}"
    );
}

/// `escape()` uses the markers in use.
#[test]
fn escape_uses_the_markers() {
    let o = opts("<< >>", Some("~"));
    let data = "<<bold>> and {bold}";
    assert!(prints(&chit::escape(data, &o.delimiters), &o).contains(data));
}

/// Bad markers are refused with a reason.
#[test]
fn bad_markers() {
    for (tags, escape, want) in [
        (Some("<<"), None, "two words"),
        (Some("<< >> !!"), None, "two words"),
        (Some("## ##"), None, "differ"),
        (Some("<< >>"), Some(""), "no spaces"),
        (Some("<< >>"), Some("<"), "overlap the opener"),
        (Some("{ }"), Some("{x"), "overlap the opener"),
        // The escape the same as a marker, inside one, or holding one.
        (Some("<< >>"), Some("<<"), "overlap the opener"),
        (Some("<< >>"), Some(">>"), "overlap the closer"),
        (Some("<< >>"), Some(">"), "overlap the closer"),
        (Some("{ }"), Some("x}"), "overlap the closer"),
        (Some("[% %]"), Some("%"), "overlap the opener"),
        (None, Some("{"), "overlap the opener"),
        (None, Some("}"), "overlap the closer"),
        // The default escape `\` counts too.
        (Some("\\{ }"), None, "overlap the opener"),
        (Some("{ \\}"), None, "overlap the closer"),
        // The escape and the opener overlapping where they meet.
        (Some("<< >>"), Some("~<"), "where they meet"),
        (Some("<< >>"), Some("<~"), "where they meet"),
        (Some("<! !>"), Some("!~"), "where they meet"),
        // One tag marker inside the other.
        (Some("< <<"), None, "inside the other"),
        (Some("<< <"), None, "inside the other"),
        (Some("{ {}"), None, "inside the other"),
        // A quote in a tag marker.
        (Some("<\" \">"), None, "quotes a value"),
        (Some("<< \">>"), None, "quotes a value"),
    ] {
        let e = Delimiters::parse(tags, escape).unwrap_err();
        assert!(e.contains(want), "{tags:?} {escape:?}: {e}");
    }
    assert_eq!(
        Delimiters::parse(None, None).unwrap(),
        Delimiters::default()
    );
    // Markers that only share characters away from where they meet are fine.
    for (tags, escape) in [
        ("<< >>", "~"),
        ("[[ ]]", "^"),
        ("<% %>", "\\"),
        ("{{ }}", "~"),
        ("<< >>", "~>"),
    ] {
        assert!(
            Delimiters::parse(Some(tags), Some(escape)).is_ok(),
            "{tags} {escape}"
        );
    }
}

/// Markers that read two ways are refused through `Config` too, as misuse.
#[test]
fn config_refuses_ambiguous_markers() {
    let c = chit::Config {
        tags: Some("<< >>".into()),
        escape: Some("<~".into()),
        ..chit::Config::default()
    };
    let e = c.options().unwrap_err();
    assert_eq!(e.setting, chit::Setting::Tags);
    assert!(e.message.contains("where they meet"), "{e}");
}

/// Problems point where they were written with other markers too: a word
/// too long for the line, after tags and an escaped opener.
#[test]
fn positions_follow_the_markers() {
    let o = opts("<< >>", None);
    let src = "<<wrap>>\n<<box width=20>>a \\<<b <<bold>>supercalifragilistic<</bold>><</box>>\n";
    let out = chit::compile(src, &o);
    let d = out
        .diags
        .iter()
        .find(|d| d.message.contains("supercalifragilistic"))
        .expect("a does-not-fit hint");
    assert_eq!((d.span.line, d.span.col), (2, 32));
}
