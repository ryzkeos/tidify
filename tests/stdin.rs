//! tests for the global stdin functions.
//!
//! stdin is process wide, so each scenario runs in a child process: this test
//! binary starts itself, runs only the `child` test with a mode in an env var,
//! and the parent feeds it input and checks what it printed.

#![allow(non_camel_case_types)]

use std::io::Write;
use std::process::{Command, Stdio};
use tidify::prelude::*;

struct id(u32);

impl std::str::FromStr for id {
    type Err = std::num::ParseIntError;
    fn from_str(s: &str) -> Result<id, Self::Err> {
        s.parse().map(id)
    }
}

val_from_str!(id);

const MODE: &str = "TIDIFY_CHILD_MODE";

#[test]
fn child() {
    let mode = match std::env::var(MODE) {
        Ok(m) => m,
        Err(_) => return,
    };
    match mode.as_str() {
        "tokens" => {
            let (a, b) = scan!(i32, i32).unwrap();
            let name = scan!(string).unwrap();
            let rest = line().unwrap();
            let next = line().unwrap();
            let more_left = more().unwrap();
            println!(
                "\nOUT:{} {} {} [{}] [{}] {}",
                a, b, name, rest, next, more_left
            );
        }
        "mix" => {
            let first = line().unwrap();
            let mut second = string::new();
            std::io::stdin().read_line(&mut second).unwrap();
            let third = line().unwrap();
            println!("\nOUT:{}|{}|{}", first, second.trim_end(), third);
        }
        "all" => {
            let head: i64 = tok().unwrap();
            let peeked = peek::<i64>().unwrap();
            let rest: vec<i64> = all().unwrap();
            let none_left = lines().unwrap().len();
            println!("\nOUT:{} {} {:?} {}", head, peeked, rest, none_left);
        }
        "eof" => {
            let a = msg(tok::<i32>());
            let b = msg(line());
            let c = more().unwrap();
            println!("\nOUT:{}|{}|{}", a, b, c);
        }
        "retry" => {
            let n: i32 = retry_with("n: ", |n| {
                if *n < 0 {
                    fail!("negative");
                }
                ok(())
            })
            .unwrap();
            println!("\nOUT:{}", n);
        }
        "ask" => {
            let name: string = ask("name: ").unwrap();
            let age: u8 = ask("age: ").unwrap();
            let who: id = ask("id: ").unwrap();
            println!("\nOUT:{}|{}|{}", name, age, who.0);
        }
        "text" => {
            let n: usize = tok().unwrap();
            let rows = lines_n(n).unwrap();
            let rest = text().unwrap();
            println!("\nOUT:{:?}|{:?}", rows, rest);
        }
        other => panic!("unknown mode {}", other),
    }
}

fn msg<T>(r: res<T>) -> string {
    match r {
        ok(_) => string::new(),
        err(e) => e.0,
    }
}

/// runs one scenario. returns the OUT lines and stderr.
fn run(mode: &str, input: &str) -> (vec<string>, string) {
    let exe = std::env::current_exe().unwrap();
    let mut child = Command::new(exe)
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env(MODE, mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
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
fn global_tokens_and_lines() {
    let (o, _) = run("tokens", "3 4 bob loves rust\nnext line\n");
    assert_eq!(o, ["3 4 bob [loves rust] [next line] false"]);
}

#[test]
fn global_works_with_std_stdin() {
    let (o, _) = run("mix", "first\nsecond\nthird\n");
    assert_eq!(o, ["first|second|third"]);
}

#[test]
fn global_all_and_peek() {
    let (o, _) = run("all", "1 2 3\n4 5\n");
    assert_eq!(o, ["1 2 [2, 3, 4, 5] 0"]);
}

#[test]
fn global_end_of_input() {
    let (o, _) = run("eof", "");
    assert_eq!(o, ["end of input|end of input|false"]);
}

#[test]
fn global_retry_with() {
    let (o, e) = run("retry", "abc\n-1\n9\n");
    assert_eq!(o, ["9"]);
    assert!(e.contains("negative"), "{}", e);
    assert!(e.contains("cannot parse 'abc' as i32"), "{}", e);
}

#[test]
fn global_ask() {
    let (o, _) = run("ask", "  ada lovelace \n36\n 12 \n");
    assert_eq!(o, ["  ada lovelace |36|12"]);
}

#[test]
fn global_lines_n_and_text() {
    let (o, _) = run("text", "2 \na\nb\nc\nd\n");
    assert_eq!(o, ["[\"a\", \"b\"]|\"c\\nd\""]);
}
