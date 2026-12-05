//! Parameters from the caller: `chit::params`, what a chit asks its sender for, and the values given.

#[test]
fn declared_params_in_order_with_defaults() {
    let src =
        "{params name=\"Jordan Example\" seat order}\nHi {$name}\n{params seat=ignored-dup tip=10}";
    let got = chit::params(src, &chit::Options::default());
    let want: Vec<(&str, Option<&str>)> = vec![
        ("name", Some("Jordan Example")),
        ("seat", None),
        ("order", None),
        ("tip", Some("10")),
    ];
    assert_eq!(
        got.iter()
            .map(|p| (p.name.as_str(), p.default.as_deref()))
            .collect::<Vec<_>>(),
        want
    );
}

#[test]
fn names_that_cant_be_used_arent_asked_for() {
    let got = chit::params("{params \"first name\" table}", &chit::Options::default());
    assert_eq!(
        got.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["table"]
    );
}

#[test]
fn no_params() {
    assert!(chit::params("{center}Hi{/center}", &chit::Options::default()).is_empty());
}

/// A value with line breaks (`\n`, `\r\n` or a lone `\r`, as old Mac text
/// has), as `--param`, `Options.params`, the proxy's JSON and the browser
/// build all hand it over, prints the same bytes as the lines written with
/// `{br}`, with nothing to warn about.
#[test]
fn line_breaks_in_values() {
    let compile = |src: &str, v: Option<&str>| {
        let mut opts = chit::Options::default();
        if let Some(v) = v {
            opts.params.insert("addr".into(), v.into());
        }
        chit::compile(src, &opts)
    };
    let want = compile("{center}12 Smith St{br}Darwin{/center}", None);
    for v in [
        "12 Smith St\nDarwin",
        "12 Smith St\r\nDarwin",
        "12 Smith St\rDarwin",
    ] {
        let got = compile("{params addr}\n{center}{$addr}{/center}", Some(v));
        assert!(got.diags.is_empty(), "{v:?}: {:?}", got.diags);
        assert_eq!(got.bytes, want.bytes, "{v:?}");
    }
    // In an option's value, each kind of line break is a space, with a warning.
    for v in ["Hot\nTea", "Hot\r\nTea", "Hot\rTea"] {
        let got = compile("{params addr}\n{box title=$addr}x{/box}", Some(v));
        let want = compile("{box title=\"Hot Tea\"}x{/box}", None);
        assert_eq!(got.bytes, want.bytes, "{v:?}");
        assert_eq!(got.diags.len(), 1, "{v:?}: {:?}", got.diags);
    }
}

/// A value is isolated, so an RLO at its end turns nothing after it: the
/// price beside it prints the same bytes as with no RLO at all, and the
/// override is warned once, where `$item` is first used. A value with
/// nothing that has a direction isn't touched at all.
#[test]
fn direction_override_in_a_value_stays_in_it() {
    let compile = |src: &str, v: Option<&str>| {
        let mut opts = chit::Options::default();
        if let Some(v) = v {
            opts.params.insert("item".into(), v.into());
        }
        chit::compile(src, &opts)
    };
    let src = "{params item}\n{$item} 12.50\n{$item}{leader}12.50";
    let want = compile("Coffee 12.50\nCoffee{leader}12.50", None);
    let got = compile(src, Some("Coffee\u{202E}"));
    assert_eq!(got.bytes, want.bytes);
    let codes: Vec<_> = got.diags.iter().map(|d| (d.code.id, d.span.line)).collect();
    assert_eq!(codes, [("C061", 2)]);
    let plain = compile(src, Some("Coffee"));
    assert!(plain.diags.is_empty(), "{:?}", plain.diags);
    assert_eq!(plain.bytes, want.bytes);
    // An isolated value's line breaks are each one break, of any kind.
    let lines = |v: &str| compile("{params item}\n{$item}", Some(v)).bytes;
    let want = lines("\u{202E}Tea\nCoffee");
    assert_eq!(lines("\u{202E}Tea\r\nCoffee"), want);
    assert_eq!(lines("\u{202E}Tea\rCoffee"), want);
}
