//! tests for the global stdin functions and printing.
//!
//! stdin is process wide, so each scenario runs in a child process: this test
//! binary starts itself, runs only the `child` test with a mode in an env var,
//! and the parent feeds it input and checks what it printed.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use tidify::import::*;

const MODE: &str = "TIDIFY_CHILD_MODE";

#[test]
fn child() {
    let mode = match std::env::var(MODE) {
        Ok(m) => m,
        Err(_) => return,
    };
    match mode.as_str() {
        "scan" => {
            let a = int().unwrap();
            let b = flt().unwrap();
            let c = str().unwrap();
            let d = chr().unwrap();
            let e: u8 = scan().unwrap();
            let line = scanln().unwrap();
            let rest = scanlns().unwrap();
            outln!("\nOUT:{} {} {} {} {} [{}] {:?}", a, b, c, d, e, line, rest);
        }
        "ask" => {
            let a = reint("a: ").unwrap();
            let b = reflt("b: ").unwrap();
            let c = restr("c: ").unwrap();
            let d = rechr("d: ").unwrap();
            let e: bool = rescan("e: ").unwrap();
            let text = scantxt().unwrap();
            outln!("\nOUT:{} {} {} {} {} {:?}", a, b, c, d, e, text);
        }
        "print" => {
            outln!();
            out!("OUT:{}", 1);
            outln!(" {}", 2);
            errln!("warn {}", 3);
        }
        "flood" => {
            for i in 0..1_000_000 {
                outln!("{}", i);
            }
            std::process::exit(7);
        }
        "run" => run(|| {
            outln!("OUT:1");
            errln!("middle");
            out!("OUT:");
            outln!("{}", int()?);
            outln!("OUT:{}", scanln()?);
            outln!("OUT:last");
            exit(0)
        }),
        "run_error" => run(|| {
            outln!("OUT:kept");
            throw!("boom");
        }),
        "run_panic" => run(|| {
            outln!("OUT:kept");
            panic!("oh no");
        }),
        "run_flood" => {
            run(|| {
                for i in 0..1_000_000 {
                    outln!("{}", i);
                }
                ok(())
            });
            std::process::exit(7);
        }
        other => panic!("unknown mode {}", other),
    }
}

fn spawn(mode: &str) -> std::process::Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env(MODE, mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// runs one scenario. returns the OUT lines and stderr.
fn check(mode: &str, input: &str) -> (vec<string>, string) {
    let mut child = spawn(mode);
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let stdout = string::from_utf8_lossy(&out.stdout).to_string();
    let stderr = string::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success(), "child failed: {}\n{}", stdout, stderr);
    let outs = stdout
        .lines()
        .filter_map(|l| l.find("OUT:").map(|i| l[i + 4..].to_string()))
        .collect();
    (outs, stderr)
}

#[test]
fn global_scans() {
    let (o, _) = check("scan", "1 9\n2.5 9\nbob x\nc d\n4 5\n  full line \nx\ny\n");
    assert_eq!(o, ["1 2.5 bob c 4 [  full line ] [\"x\", \"y\"]"]);
}

#[test]
fn global_asks_again() {
    let (o, e) = check("ask", "no\n1\n2\nbob\nz\ny\nrest\n");
    assert_eq!(o, ["1 2 bob z true \"rest\""]);
    assert!(e.contains("cannot parse 'no' as i64"), "{}", e);
}

#[test]
fn printing() {
    let (o, e) = check("print", "");
    assert_eq!(o, ["1 2"]);
    assert!(e.contains("warn 3"), "{}", e);
}

#[test]
fn closed_pipe_ends_quietly() {
    quiet_on_closed_pipe("flood");
}

#[test]
fn closed_pipe_ends_quietly_inside_run() {
    quiet_on_closed_pipe("run_flood");
}

fn quiet_on_closed_pipe(mode: &str) {
    let mut child = spawn(mode);
    let mut out = child.stdout.take().unwrap();
    // wait for the child's own output, past the test runner's header
    let mut seen = vec::new();
    let mut chunk = [0; 64];
    while !string::from_utf8_lossy(&seen).contains("\n100\n") {
        let n = out.read(&mut chunk).unwrap();
        assert!(n > 0, "child stopped early");
        seen.extend_from_slice(&chunk[..n]);
    }
    drop(out);
    let done = child.wait_with_output().unwrap();
    assert!(
        done.status.success(),
        "{:?} {}",
        done.status,
        string::from_utf8_lossy(&done.stderr)
    );
    assert!(done.stderr.is_empty());
}

#[test]
fn run_writes_collected_output() {
    let (o, _) = check("run", "5\nline\n");
    assert_eq!(o, ["1", "5", "line", "last"]);
}

#[test]
fn run_keeps_output_on_error_and_panic() {
    for (mode, message) in [("run_error", "error: boom"), ("run_panic", "oh no")] {
        let out = spawn(mode).wait_with_output().unwrap();
        assert!(!out.status.success());
        let stdout = string::from_utf8_lossy(&out.stdout);
        let stderr = string::from_utf8_lossy(&out.stderr);
        assert!(stdout.contains("OUT:kept"), "{}", stdout);
        // the test runner captures the panic message in its own report
        assert!(
            stderr.contains(message) || stdout.contains(message),
            "{}",
            stderr
        );
    }
}

#[test]
fn copying_a_file_onto_itself_keeps_it() {
    let p = std::env::temp_dir().join(format!("tidify_self_{}", std::process::id()));
    write_file(&p, "hello").unwrap();
    assert!(copy_file(&p, &p).is_err());
    assert_eq!(read_file(&p).unwrap(), "hello");
    std::fs::remove_file(&p).unwrap();
}

#[test]
fn scanning_a_vec_takes_the_whole_line() {
    let mut inp = input::new("\n1 2 3\n4 5\n".as_bytes());
    let v: vec<i64> = inp.scan().unwrap();
    assert_eq!(v, [1, 2, 3]);
    assert_eq!(inp.int().unwrap(), 4);
}

#[test]
fn a_leading_bom_is_ignored() {
    let mut inp = input::new("\u{feff}5\n".as_bytes());
    assert_eq!(inp.int().unwrap(), 5);
}
