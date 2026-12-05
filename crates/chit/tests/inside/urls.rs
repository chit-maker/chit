//! `{image https://…}`, fetched from a small HTTP server on 127.0.0.1 that
//! the test starts itself.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::diag::{self, Code};
use crate::{Options, Urls};

/// A tiny PNG: chit's own preview of a short line.
fn png() -> Vec<u8> {
    let out = crate::compile("{big}Hi", &Options::default());
    crate::preview::png(&out.bytes, &crate::Printer::default())
}

/// Serve a few paths; returns the base URL and a count of requests.
fn server() -> (String, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let base = format!("http://127.0.0.1:{port}");
    let hits = Arc::new(AtomicUsize::new(0));
    let h = hits.clone();
    let png = png();
    thread::spawn(move || {
        for c in l.incoming() {
            let mut c = c.unwrap();
            h.fetch_add(1, Ordering::SeqCst);
            let png = png.clone();
            thread::spawn(move || {
                let mut req = Vec::new();
                let mut b = [0u8; 1024];
                while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                    match c.read(&mut b) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => req.extend_from_slice(&b[..n]),
                    }
                }
                let path = String::from_utf8_lossy(&req)
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("")
                    .to_owned();
                let head = |status: &str, len: Option<usize>| {
                    let mut h = format!(
                        "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: image/png\r\n"
                    );
                    if let Some(n) = len {
                        h += &format!("Content-Length: {n}\r\n");
                    }
                    h + "\r\n"
                };
                let _ = match path.as_str() {
                    "/logo.png" => c.write_all(head("200 OK", Some(png.len())).as_bytes()).and_then(|_| c.write_all(&png)),
                    // Says how big it is.
                    "/big.png" => c.write_all(head("200 OK", Some(50_000)).as_bytes()).and_then(|_| c.write_all(&[0u8; 50_000])),
                    // Doesn't say: the limit has to catch it while reading.
                    "/big-unsized.png" => c.write_all(head("200 OK", None).as_bytes()).and_then(|_| c.write_all(&[0u8; 50_000])),
                    "/slow.png" => {
                        thread::sleep(Duration::from_secs(2));
                        c.write_all(head("200 OK", Some(png.len())).as_bytes()).and_then(|_| c.write_all(&png))
                    }
                    "/moved.png" => c.write_all(b"HTTP/1.1 302 Found\r\nLocation: /logo.png\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                    // To the same machine by another address, which a check must see.
                    "/to-v6.png" => c.write_all(format!("HTTP/1.1 302 Found\r\nLocation: http://[::1]:{port}/logo.png\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()),
                    _ => c.write_all(head("404 Not Found", Some(0)).as_bytes()),
                };
            });
        }
    });
    (base, hits)
}

fn run(src: &str, urls: Urls) -> crate::Output {
    crate::compile(
        src,
        &Options {
            urls,
            ..Options::default()
        },
    )
}

fn codes(out: &crate::Output) -> Vec<Code> {
    out.diags.iter().map(|d| d.code).collect()
}

#[test]
fn an_image_from_a_url_prints() {
    let (base, _) = server();
    let out = run(&format!("{{image {base}/logo.png}}"), Urls::on());
    assert!(out.diags.is_empty(), "{:?}", out.diags);
    assert!(out.plan.iter().any(|s| s.how == "raster"));
    // The same picture from embedded data prints the same bytes.
    let data = base64_encode(&png());
    let embedded = run(&format!("{{image data={data}/}}"), Urls::default());
    assert_eq!(out.bytes, embedded.bytes);
}

#[test]
fn redirects_are_followed() {
    let (base, _) = server();
    let out = run(&format!("{{image {base}/moved.png}}"), Urls::on());
    assert!(out.diags.is_empty(), "{:?}", out.diags);
}

#[test]
fn urls_off_is_an_error() {
    let (base, hits) = server();
    let out = run(&format!("{{image {base}/logo.png}}"), Urls::default());
    assert_eq!(codes(&out), [diag::URLS_DISABLED]);
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

#[test]
fn too_large_is_an_error() {
    let (base, _) = server();
    let small = Urls {
        max_bytes: 10_000,
        ..Urls::on()
    };
    for path in ["big.png", "big-unsized.png"] {
        let out = run(&format!("{{image {base}/{path}}}"), small.clone());
        assert_eq!(codes(&out), [diag::URL_TOO_LARGE], "{path}");
        assert!(
            out.diags[0].message.contains("10000-byte limit"),
            "{}",
            out.diags[0].message
        );
    }
}

#[test]
fn too_slow_is_an_error() {
    let (base, _) = server();
    let quick = Urls {
        timeout: Duration::from_millis(300),
        ..Urls::on()
    };
    let t = std::time::Instant::now();
    let out = run(&format!("{{image {base}/slow.png}}"), quick);
    assert_eq!(codes(&out), [diag::URL_TIMEOUT]);
    assert!(t.elapsed() < Duration::from_millis(1500));
}

#[test]
fn http_errors_and_dead_hosts_are_errors() {
    let (base, _) = server();
    let out = run(&format!("{{image {base}/nope.png}}"), Urls::on());
    assert_eq!(codes(&out), [diag::URL_FAILED]);
    assert!(
        out.diags[0].message.contains("HTTP 404"),
        "{}",
        out.diags[0].message
    );
    // A port nobody listens on.
    let free = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let out = run(&format!("{{image http://{free}/x.png}}"), Urls::on());
    assert_eq!(codes(&out), [diag::URL_FAILED]);
}

#[test]
fn a_url_used_twice_is_fetched_once() {
    let (base, hits) = server();
    let out = run(
        &format!("{{def logo}}{{image {base}/logo.png width=50%}}{{/def}}{{logo/}}\n{{logo/}}"),
        Urls::on(),
    );
    assert!(out.diags.is_empty(), "{:?}", out.diags);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

#[test]
fn not_an_image_is_bad_image() {
    let (base, _) = server();
    let out = run(&format!("{{image {base}/big.png}}"), Urls::on());
    assert_eq!(codes(&out), [diag::BAD_IMAGE]);
}

#[test]
fn public_only_never_reaches_the_machine_itself() {
    let (base, hits) = server();
    let urls = Urls {
        public_only: true,
        ..Urls::on()
    };
    for url in [
        format!("{base}/logo.png"),
        format!("{}/logo.png", base.replace("127.0.0.1", "localhost")),
    ] {
        let out = run(&format!("{{image {url}}}"), urls.clone());
        assert_eq!(codes(&out), [diag::URL_PRIVATE], "{url}");
        assert!(out.diags[0].help.as_deref().unwrap().contains("data="));
    }
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

#[test]
fn safe_options_refuse_private_urls_when_turned_back_on() {
    let (base, hits) = server();
    let mut o = Options::default().safe();
    o.urls.allowed = true;
    let out = crate::compile(&format!("{{image {base}/logo.png}}"), &o);
    assert_eq!(codes(&out), [diag::URL_PRIVATE]);
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

#[test]
fn every_redirect_is_checked() {
    // Only the loopback can be tested on, so here IPv4 counts as public and
    // IPv6 doesn't: a redirect from one to the other must be refused.
    let (base, _) = server();
    let urls = Urls {
        public_only: true,
        ..Urls::on()
    };
    let v4 = |ip: std::net::IpAddr| ip.is_ipv4();
    assert!(crate::fetch::fetch_checked(&format!("{base}/moved.png"), &urls, v4).is_ok());
    assert_eq!(
        crate::fetch::fetch_checked(&format!("{base}/to-v6.png"), &urls, v4),
        Err(crate::fetch::FetchError::Private("[::1]".into()))
    );
}

#[test]
fn public_addresses() {
    use crate::fetch::is_public;
    for ip in [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.1.100",
        "169.254.169.254",
        "100.64.0.1",
        "0.0.0.0",
        "255.255.255.255",
        "::1",
        "::",
        "fd00::1",
        "fe80::1",
        "::ffff:127.0.0.1",
        "::ffff:10.0.0.1",
        "64:ff9b::a00:1",
    ] {
        assert!(!is_public(ip.parse().unwrap()), "{ip}");
    }
    for ip in [
        "1.1.1.1",
        "93.184.216.34",
        "2606:4700:4700::1111",
        "::ffff:8.8.8.8",
    ] {
        assert!(is_public(ip.parse().unwrap()), "{ip}");
    }
}

fn base64_encode(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                s.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}
