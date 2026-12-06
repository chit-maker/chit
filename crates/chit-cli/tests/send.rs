//! `chit print --to host:port`: how chit finishes a connection to a
//! printer. A local fake printer stands in; never a real one.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Output};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const CHIT: &str = env!("CARGO_BIN_EXE_chit");

/// How the fake printer behaves.
#[derive(Clone, Copy)]
struct Fake {
    /// Answer each `DLE EOT n` in what it reads with a status byte, as a
    /// printer's real-time parser does, even inside a picture's data.
    answer: bool,
    /// Pause after each read, like a printer busy printing.
    slow: Duration,
    /// After the job ends, keep the connection open this long before closing.
    hold: Duration,
}

/// Start a fake printer for one job: its address, and what it received.
fn fake(f: Fake) -> (String, mpsc::Receiver<Vec<u8>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let (mut c, _) = l.accept().unwrap();
        let mut got = Vec::new();
        let mut asked = 0;
        let mut b = [0u8; 4096];
        loop {
            match c.read(&mut b) {
                Ok(0) | Err(_) => break,
                Ok(n) => got.extend_from_slice(&b[..n]),
            }
            if f.answer {
                let qs: Vec<u8> = got
                    .windows(3)
                    .filter(|w| w[0] == 0x10 && w[1] == 0x04 && (1..=4).contains(&w[2]))
                    .map(|w| w[2])
                    .collect();
                for &q in &qs[asked..] {
                    let _ = c.write_all(&[if q == 1 { 0x16 } else { 0x12 }]);
                }
                asked = qs.len();
            }
            thread::sleep(f.slow);
        }
        tx.send(got).unwrap();
        thread::sleep(f.hold);
    });
    (addr, rx)
}

/// A picture job (`GS v 0`, 576 dots wide) whose data holds 35 status
/// questions by chance, as the one that hung a printer did. At 576 KB
/// it's more than the operating system will hold for sending, so chit is
/// still writing when the first replies come back.
fn picture_job() -> Vec<u8> {
    let (w, h) = (72usize, 8000usize);
    let mut data = vec![0x55u8; w * h];
    for i in 0..35 {
        let at = 1000 + i * 16000;
        data[at..at + 3].copy_from_slice(&[0x10, 0x04, if i % 2 == 0 { 1 } else { 2 }]);
    }
    let mut job = vec![
        0x1d,
        b'v',
        b'0',
        0,
        w as u8,
        0,
        (h & 0xff) as u8,
        (h >> 8) as u8,
    ];
    job.extend(data);
    job.extend(b"\x1dV\x41\x00");
    job
}

/// A `--wait` for a fake printer that closes once it has the job and has
/// answered: chit leaves when it closes. The operating system takes the
/// whole job into the fake's buffer at once, so chit's quiet time starts
/// before the fake has read most of it; a busy machine can hold up the
/// fake's thread for longer than a short quiet time, and chit then rightly
/// leaves without the answers still to come.
const UNTIL_CLOSED: &str = "30";

fn print(job: &[u8], to: &str, wait: &str) -> (Output, Duration) {
    print_with(job, to, wait, &[])
}

/// [`print`], with more arguments.
fn print_with(job: &[u8], to: &str, wait: &str, more: &[&str]) -> (Output, Duration) {
    let dir = std::env::temp_dir().join(format!(
        "chit-send-{}-{}",
        std::process::id(),
        to.replace(':', "-")
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("job.bin");
    std::fs::write(&file, job).unwrap();
    let t = Instant::now();
    let out = Command::new(CHIT)
        .args(["print", file.to_str().unwrap(), "--to", to, "--wait", wait])
        .args(more)
        .env_remove("CHIT_TO")
        .env_remove("CHIT_PRINTER")
        .output()
        .unwrap();
    let took = t.elapsed();
    let _ = std::fs::remove_dir_all(&dir);
    (out, took)
}

#[test]
fn every_byte_arrives_though_the_printer_answers_mid_job() {
    // Closing with the printer's replies unread resets the connection and
    // throws away what hadn't been sent: chit must read them first.
    let (to, got) = fake(Fake {
        answer: true,
        slow: Duration::from_millis(2),
        hold: Duration::ZERO,
    });
    let job = picture_job();
    let (out, _) = print(&job, &to, UNTIL_CLOSED);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    let got = got.recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(
        got.len(),
        job.len() + 2,
        "every byte of the job, after ESC @"
    );
    assert!(got == [&b"\x1b@"[..], &job].concat());
    assert!(
        err.contains("warning: ") && err.contains("the printer sent 35 status bytes unasked: online, no errors; the job has 35 status questions (DLE EOT, 10 04 n) in it"),
        "{err}"
    );
}

#[test]
fn the_answer_to_status_is_said_plainly() {
    // The chit asks on purpose, twice over two copies: its answers are
    // the status, not a warning.
    let (to, got) = fake(Fake {
        answer: true,
        slow: Duration::ZERO,
        hold: Duration::ZERO,
    });
    let (out, _) = print_with(b"Hi\n{status}\n", &to, UNTIL_CLOSED, &["--copies", "2"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    let job = got.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(job.windows(3).filter(|w| w == b"\x10\x04\x01").count(), 2);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("{to}: status: online, no errors\n")
    );
    assert!(!err.contains("unasked"), "{err}");
}

#[test]
fn a_silent_printer_is_left_after_the_quiet_time() {
    // It keeps the connection open for 20 s; chit goes after 0.5 s of quiet.
    let (to, got) = fake(Fake {
        answer: false,
        slow: Duration::ZERO,
        hold: Duration::from_secs(20),
    });
    let (out, took) = print(b"\x1b@Hi\n", &to, "0.5");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        got.recv_timeout(Duration::from_secs(5)).unwrap(),
        b"\x1b@\x1b@Hi\n"
    );
    assert!(
        took >= Duration::from_millis(500) && took < Duration::from_secs(10),
        "took {took:?}"
    );
    assert!(
        !String::from_utf8_lossy(&out.stderr).contains("unasked"),
        "nothing came back"
    );
}

#[test]
fn a_printer_that_closes_ends_the_wait() {
    // It closes as soon as the job ends: chit needn't sit out its 10 s.
    let (to, got) = fake(Fake {
        answer: false,
        slow: Duration::ZERO,
        hold: Duration::ZERO,
    });
    let (out, took) = print(b"\x1b@Hi\n", &to, "10");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        got.recv_timeout(Duration::from_secs(5)).unwrap(),
        b"\x1b@\x1b@Hi\n"
    );
    assert!(took < Duration::from_secs(5), "took {took:?}");
}

#[test]
fn wait_must_be_more_than_nothing() {
    let (out, _) = print(b"\x1b@Hi\n", "127.0.0.1:9", "0");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--wait must be more than 0"));
}

/// Which of `fakes` got a job when chit ran with `args` (and `env`), each
/// fake by its index; none if none did.
fn which_got(
    fakes: &[(String, mpsc::Receiver<Vec<u8>>)],
    args: &[&str],
    env: &[(&str, &str)],
) -> Option<usize> {
    let out = Command::new(CHIT)
        .args(args)
        .env_remove("CHIT_TO")
        .env_remove("CHIT_PRINTER")
        .envs(env.iter().copied())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    fakes.iter().position(|(_, rx)| {
        rx.recv_timeout(Duration::from_millis(500))
            .is_ok_and(|j| !j.is_empty())
    })
}

/// A quiet fake printer.
fn quiet() -> (String, mpsc::Receiver<Vec<u8>>) {
    fake(Fake {
        answer: false,
        slow: Duration::ZERO,
        hold: Duration::ZERO,
    })
}

/// The settings' `address` is where chit sends, unless `--to` says.
#[test]
fn the_settings_address_is_used_unless_to_says() {
    let dir = std::env::temp_dir().join(format!("chit-send-address-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let chit_file = dir.join("hi.chit");
    std::fs::write(&chit_file, "Hi\n").unwrap();
    let job = chit_file.to_str().unwrap();
    let settings = dir.join("kitchen.toml");
    let set = settings.to_str().unwrap();
    for given in [false, true] {
        let fakes = [quiet(), quiet()];
        std::fs::write(&settings, format!("address = \"{}\"\n", fakes[0].0)).unwrap();
        let mut args = vec!["print", job, "--printer", set, "--wait", "0.2"];
        if given {
            args.extend(["--to", &fakes[1].0]);
        }
        assert_eq!(which_got(&fakes, &args, &[]), Some(usize::from(given)));
    }
    // The printer tests go there too, unless -o says to write them.
    let fakes = [quiet()];
    std::fs::write(&settings, format!("address = \"{}\"\n", fakes[0].0)).unwrap();
    assert_eq!(
        which_got(&fakes, &["printer", "test", set, "T7"], &[]),
        Some(0)
    );
    let fakes = [quiet()];
    std::fs::write(&settings, format!("address = \"{}\"\n", fakes[0].0)).unwrap();
    let out = dir.join("t7.bin");
    assert_eq!(
        which_got(
            &fakes,
            &["printer", "test", set, "T7", "-o", out.to_str().unwrap()],
            &[]
        ),
        None
    );
    assert!(out.is_file());
    // With no address anywhere, print says how to give one.
    std::fs::write(&settings, "").unwrap();
    let out = Command::new(CHIT)
        .args(["print", job, "--printer", set])
        .env_remove("CHIT_TO")
        .env_remove("CHIT_PRINTER")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no printer to send to: give --to"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where an address comes from, first match winning: `--to`, `CHIT_TO`,
/// then the settings' `address`; and the settings file from `--printer`,
/// then `CHIT_PRINTER`.
#[test]
fn where_chit_sends_in_order() {
    let dir = std::env::temp_dir().join(format!("chit-send-order-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let chit_file = dir.join("hi.chit");
    std::fs::write(&chit_file, "Hi\n").unwrap();
    let job = chit_file.to_str().unwrap();
    let one: &'static str = dir.join("one.toml").to_str().unwrap().to_owned().leak();
    let two: &'static str = dir.join("two.toml").to_str().unwrap().to_owned().leak();
    // Fakes: 0 in one.toml, 1 in two.toml, 2 CHIT_TO, 3 --to.
    let run = |args: &[&str], env: &[(&str, &str)], to: bool, chit_to: bool| {
        let fakes = [quiet(), quiet(), quiet(), quiet()];
        std::fs::write(one, format!("address = \"{}\"\n", fakes[0].0)).unwrap();
        std::fs::write(two, format!("address = \"{}\"\n", fakes[1].0)).unwrap();
        let mut args: Vec<&str> = args.to_vec();
        if to {
            args.extend(["--to", &fakes[3].0]);
        }
        let mut env = env.to_vec();
        if chit_to {
            env.push(("CHIT_TO", &fakes[2].0));
        }
        which_got(&fakes, &args, &env)
    };
    let print = ["print", job, "--wait", "0.2"];
    let with = |more: &[&'static str]| [&print[..], more].concat();
    // --to, then CHIT_TO, then the address.
    assert_eq!(run(&with(&["--printer", one]), &[], true, true), Some(3));
    assert_eq!(run(&with(&["--printer", one]), &[], false, true), Some(2));
    assert_eq!(run(&with(&["--printer", one]), &[], false, false), Some(0));
    // --printer, then CHIT_PRINTER, for the file the address is in.
    assert_eq!(
        run(
            &with(&["--printer", one]),
            &[("CHIT_PRINTER", two)],
            false,
            false
        ),
        Some(0)
    );
    assert_eq!(run(&print, &[("CHIT_PRINTER", two)], false, false), Some(1));
    // A blank one counts as unset.
    assert_eq!(
        run(
            &with(&["--printer", one]),
            &[("CHIT_TO", " ")],
            false,
            false
        ),
        Some(0)
    );
    // The printer tests: --to, CHIT_TO, then the file's address; -o writes instead.
    assert_eq!(
        run(&["printer", "test", one, "T7"], &[], true, true),
        Some(3)
    );
    assert_eq!(
        run(&["printer", "test", one, "T7"], &[], false, true),
        Some(2)
    );
    assert_eq!(run(&["printer", "check", one], &[], false, false), Some(0));
    let out = dir.join("t7.bin");
    assert_eq!(
        run(
            &["printer", "test", one, "T7", "-o", out.to_str().unwrap()],
            &[],
            false,
            true
        ),
        None
    );
    let _ = std::fs::remove_dir_all(&dir);
}
