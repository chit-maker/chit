//! The `chit` command: `serve` end to end, safe by default, and `--no-urls`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const CHIT: &str = env!("CARGO_BIN_EXE_chit");

struct Kill(std::process::Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn serve_filters_a_job_to_the_printer() {
    // The fake printer: records one job and answers a status request.
    let printer = TcpListener::bind("127.0.0.1:0").unwrap();
    let paddr = printer.local_addr().unwrap().to_string();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let (mut c, _) = printer.accept().unwrap();
        let mut got = Vec::new();
        let mut b = [0u8; 4096];
        let mut answered = false;
        while let Ok(n) = c.read(&mut b) {
            if n == 0 {
                break;
            }
            got.extend_from_slice(&b[..n]);
            if !answered && got.windows(3).any(|w| w == b"\x10\x04\x01") {
                c.write_all(&[0x12]).unwrap();
                answered = true;
            }
        }
        tx.send(got).unwrap();
    });

    let mut child = Command::new(CHIT)
        .env_remove("CHIT_TO")
        .env_remove("CHIT_PRINTER")
        .args([
            "serve",
            "--listen",
            "127.0.0.1:0",
            "--to",
            &paddr,
            "--strict",
        ])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = BufReader::new(child.stderr.take().unwrap());
    let _guard = Kill(child);
    let [(addr, reach)] = &listening(&mut err, 1)[..] else {
        unreachable!()
    };
    assert_eq!(reach, "this machine only");
    let addr = addr.clone();
    thread::spawn(move || for _ in err.lines() {});

    let mut c = TcpStream::connect(&addr).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c.write_all(b"\x1b@\x1c{1{center}Served{/center}\x1c}\x10\x04\x01")
        .unwrap();
    c.shutdown(Shutdown::Write).unwrap();
    let mut back = Vec::new();
    c.read_to_end(&mut back).unwrap();
    let replies = chit::read_replies(&back);
    assert!(
        replies.contains(&chit::Reply::Block("ok".into())),
        "{replies:?}"
    );
    assert!(
        replies.contains(&chit::Reply::Printer(vec![0x12])),
        "{replies:?}"
    );
    let got = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(got.starts_with(b"\x1b@"));
    assert!(got.windows(6).any(|w| w == b"Served"));
    assert!(got.ends_with(b"\x10\x04\x01"));
}

#[test]
fn no_urls_turns_urls_off() {
    // Nothing listens here; with --no-urls chit mustn't even try.
    let dir = std::env::temp_dir().join(format!("chit-cli-urls-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("u.chit");
    std::fs::write(&f, "{image http://127.0.0.1:9/x.png}").unwrap();
    let out = Command::new(CHIT)
        .env_remove("CHIT_TO")
        .env_remove("CHIT_PRINTER")
        .args(["check", "--format", "json", "--no-urls"])
        .arg(&f)
        .output()
        .unwrap();
    let json = String::from_utf8_lossy(&out.stdout);
    assert!(json.contains("\"C032\""), "{json}");
    let out = Command::new(CHIT)
        .env_remove("CHIT_TO")
        .env_remove("CHIT_PRINTER")
        .args(["check", "--format", "json"])
        .arg(&f)
        .output()
        .unwrap();
    let json = String::from_utf8_lossy(&out.stdout);
    assert!(json.contains("\"C033\""), "{json}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Start `chit serve` in front of a printer that takes anything; returns
/// it and the address it listens on.
fn serve(args: &[&str]) -> (Kill, String) {
    let printer = TcpListener::bind("127.0.0.1:0").unwrap();
    let paddr = printer.local_addr().unwrap().to_string();
    thread::spawn(move || {
        for c in printer.incoming() {
            let mut c = c.unwrap();
            thread::spawn(move || {
                let mut sink = Vec::new();
                let _ = c.read_to_end(&mut sink);
            });
        }
    });
    let mut child = Command::new(CHIT)
        .env_remove("CHIT_TO")
        .env_remove("CHIT_PRINTER")
        .args(["serve", "--listen", "127.0.0.1:0", "--to", &paddr])
        .args(args)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = BufReader::new(child.stderr.take().unwrap());
    let guard = Kill(child);
    let addr = listening(&mut err, 1).remove(0).0;
    thread::spawn(move || for _ in err.lines() {});
    (guard, addr)
}

/// The startup lines of `chit serve`: a line saying where it prints, then
/// `count` lines, each an address it listens on and who can reach it.
fn listening(err: &mut impl BufRead, count: usize) -> Vec<(String, String)> {
    let mut line = String::new();
    err.read_line(&mut line).unwrap();
    assert!(line.ends_with("listening on:\n"), "{line}");
    (0..count)
        .map(|_| {
            line.clear();
            err.read_line(&mut line).unwrap();
            // "  127.0.0.1:PORT, reached from this machine only"
            let (addr, reach) = line.trim().split_once(", reached from ").unwrap();
            (addr.to_owned(), reach.to_owned())
        })
        .collect()
}

/// By default the proxy listens on this machine only; a name that's
/// neither an address nor an interface is refused before it starts.
#[test]
fn serve_listens_on_this_machine_unless_told() {
    let help = Command::new(CHIT)
        .env_remove("CHIT_TO")
        .env_remove("CHIT_PRINTER")
        .args(["serve", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8_lossy(&help.stdout);
    assert!(help.contains("[default: 127.0.0.1:9100]"), "{help}");
    for (spec, want) in [
        ("nowhere.invalid:9100", "`nowhere.invalid` is neither"),
        ("::1:9100", "in brackets"),
    ] {
        let out = Command::new(CHIT)
            .env_remove("CHIT_TO")
            .env_remove("CHIT_PRINTER")
            .args(["serve", "--listen", spec, "--to", "127.0.0.1:9"])
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && err.contains(want), "{spec}: {err}");
    }
}

/// `--listen` again listens on each address, and the jobs from all of
/// them reach the printer. Each is port 0, a free port chit has the system
/// pick as it listens: a port found free beforehand could be taken by then.
#[test]
fn serve_listens_on_each_address_given() {
    let printer = TcpListener::bind("127.0.0.1:0").unwrap();
    let paddr = printer.local_addr().unwrap().to_string();
    thread::spawn(move || {
        for c in printer.incoming() {
            let mut sink = Vec::new();
            let _ = c.unwrap().read_to_end(&mut sink);
        }
    });
    let any = "127.0.0.1:0";
    let mut child = Command::new(CHIT)
        .env_remove("CHIT_TO")
        .env_remove("CHIT_PRINTER")
        .args(["serve", "--listen", any, "--listen", any, "--to", &paddr])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = BufReader::new(child.stderr.take().unwrap());
    let _guard = Kill(child);
    let got = listening(&mut err, 2);
    thread::spawn(move || for _ in err.lines() {});
    let [(a, ra), (b, rb)] = &got[..] else {
        unreachable!()
    };
    assert_ne!(a, b);
    for (addr, reach) in [(a, ra), (b, rb)] {
        assert!(addr.starts_with("127.0.0.1:"), "{addr}");
        assert_eq!(reach, "this machine only");
        assert_eq!(block(addr, "Hi"), "ok");
    }
}

/// Send one block; its reply.
fn block(addr: &str, chit: &str) -> String {
    let mut c = TcpStream::connect(addr).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c.write_all(&[b"\x1c{\x01".as_slice(), chit.as_bytes(), b"\x1c}"].concat())
        .unwrap();
    c.shutdown(Shutdown::Write).unwrap();
    let mut back = Vec::new();
    c.read_to_end(&mut back).unwrap();
    chit::read_replies(&back)
        .into_iter()
        .find_map(|r| match r {
            chit::Reply::Block(t) => Some(t),
            _ => None,
        })
        .unwrap()
}

#[test]
fn serve_is_safe_unless_told() {
    let job = "{raw 1b 40}{include /etc/hosts}{image http://127.0.0.1:9/x.png}";
    let (_g, addr) = serve(&[]);
    let r = block(&addr, job);
    for code in ["C024", "C028", "C032"] {
        assert!(r.contains(code), "{code}: {r}");
    }
    // A switch turns its own back on.
    let (_g, addr) = serve(&["--raw"]);
    let r = block(&addr, job);
    assert!(!r.contains("C024") && r.contains("C028"), "{r}");
    // --unsafe: everything as `chit compile` has it.
    let (_g, addr) = serve(&["--unsafe", "--no-urls"]);
    let r = block(&addr, "{raw 1b 40}{image http://127.0.0.1:9/x.png}");
    assert!(!r.contains("C024") && r.contains("C032"), "{r}");
}

/// The proxy finds its printer as `chit print` does: `--to`, `CHIT_TO`,
/// then the settings' `address` (here from `CHIT_PRINTER`); with none, it
/// says how to give one.
#[test]
fn serve_finds_its_printer_in_order() {
    let dir = std::env::temp_dir().join(format!("chit-cli-serve-to-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("kitchen.toml");
    std::fs::write(&file, "address = \"127.0.0.1:9101\"\n").unwrap();
    let file = file.to_str().unwrap();
    let first_line = |args: &[&str], env: &[(&str, &str)]| {
        let mut child = Command::new(CHIT)
            .env_remove("CHIT_TO")
            .env_remove("CHIT_PRINTER")
            .envs(env.iter().copied())
            .args(["serve", "--listen", "127.0.0.1:0"])
            .args(args)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut err = BufReader::new(child.stderr.take().unwrap());
        let _guard = Kill(child);
        let mut line = String::new();
        err.read_line(&mut line).unwrap();
        line
    };
    let printing = |at: &str| format!("printing to {at}, listening on:");
    let env = [("CHIT_PRINTER", file), ("CHIT_TO", "127.0.0.1:9102")];
    assert!(first_line(&["--to", "127.0.0.1:9103"], &env).contains(&printing("127.0.0.1:9103")));
    assert!(first_line(&[], &env).contains(&printing("127.0.0.1:9102")));
    assert!(first_line(&[], &env[..1]).contains(&printing("127.0.0.1:9101")));
    assert!(first_line(&[], &[]).contains("no printer to send to: give --to"));
    let _ = std::fs::remove_dir_all(&dir);
}
