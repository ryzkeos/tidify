//! tidify: tidy input handling for rust programs.
//!
//! ```
//! use tidify::import::*;
//!
//! fn main() -> res<()> {
//!     // `input` reads from any `BufRead`. the global functions use stdin.
//!     let mut inp = input::new("3 ignored\n10 20 30\n".as_bytes());
//!     let n: i64 = inp.int()?;
//!     let nums: vec<i64> = parse(&inp.scanln()?)?;
//!     assert_eq!(n, 3);
//!     assert_eq!(nums, [10, 20, 30]);
//!     ok(())
//! }
//! ```
//!
//! # reading rules
//!
//! - [`scan()`], [`int()`], [`flt()`], [`str()`] and [`chr()`] take the first
//!   value on a line. the rest of that line is thrown away. blank lines are skipped.
//! - [`rescan()`], [`reint()`], [`reflt()`], [`restr()`] and [`rechr()`] print a
//!   prompt and ask again until the value is valid. a blank line asks again.
//! - [`scanln()`] reads one full line, [`scanlns()`] all lines and [`scantxt()`]
//!   all input as one string.
//!
//! # printing
//!
//! [`out!`], [`outln!`] and [`errln!`] work like `print!`, `println!` and
//! `eprintln!`, but a closed pipe (`./prog | head -1`) ends the program quietly
//! instead of panicking.
//!
//! # fast output
//!
//! inside [`run()`], when stdout is a pipe or a file, `out!` and `outln!` are
//! collected and written in large blocks. the text is written before input is
//! read, before `errln!`, on [`exit()`] and when `run` ends. on a terminal, and
//! outside `run`, every print is written at once.
//!
//! inside `run`, do not mix them with std `print!`, and end the program with
//! [`exit()`], not `std::process::exit`, or text can be lost or out of order.

#![allow(non_camel_case_types)]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::fmt;
use std::io::{self, BufRead, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::import::{err, none, ok, option, path, pathbuf, result, some, string, vec};

/// returns early with an [`error`] built from a format string.
///
/// ```
/// use tidify::import::*;
///
/// fn check(n: i32) -> res<i32> {
///     if n < 0 {
///         throw!("negative: {}", n);
///     }
///     ok(n)
/// }
/// assert!(check(-1).is_err());
/// ```
#[macro_export]
macro_rules! throw {
    ($($a:tt)*) => {
        return $crate::import::err($crate::error(::std::format!($($a)*)))
    };
}

/// reads an environment variable as a `res<string>`.
///
/// with a fallback, a missing variable gives the fallback. without one, it is
/// an error. a value that is not valid unicode is always an error.
///
/// ```
/// use tidify::import::*;
///
/// let host = env_get!("TIDIFY_DOC_HOST", "localhost").unwrap();
/// assert_eq!(host, "localhost");
/// assert!(env_get!("TIDIFY_DOC_HOST").is_err());
/// ```
#[macro_export]
macro_rules! env_get {
    ($name:expr $(,)?) => {
        $crate::__env($name, ::std::option::Option::None)
    };
    ($name:expr, $fallback:expr $(,)?) => {
        $crate::__env($name, ::std::option::Option::Some($fallback))
    };
}

/// prints to stdout without a newline. a closed pipe ends the program quietly.
///
/// ```
/// use tidify::import::*;
///
/// out!("{}", 1);
/// ```
#[macro_export]
macro_rules! out {
    ($($a:tt)*) => {
        $crate::__print(::std::format_args!($($a)*), false)
    };
}

/// prints to stdout with a newline. a closed pipe ends the program quietly.
///
/// ```
/// use tidify::import::*;
///
/// outln!("{}", 1);
/// ```
#[macro_export]
macro_rules! outln {
    () => {
        $crate::__print(::std::format_args!(""), true)
    };
    ($($a:tt)*) => {
        $crate::__print(::std::format_args!($($a)*), true)
    };
}

/// prints to stderr with a newline. a closed pipe ends the program quietly.
///
/// ```
/// use tidify::import::*;
///
/// errln!("{}", 1);
/// ```
#[macro_export]
macro_rules! errln {
    () => {
        $crate::__eprint(::std::format_args!(""))
    };
    ($($a:tt)*) => {
        $crate::__eprint(::std::format_args!($($a)*))
    };
}

/// implements [`val`] for types that implement `FromStr`.
///
/// the text is trimmed before parsing. the error type of `FromStr` must
/// implement `Display`.
///
/// ```
/// use tidify::import::*;
///
/// struct id(u32);
///
/// impl std::str::FromStr for id {
///     type Err = std::num::ParseIntError;
///     fn from_str(s: &str) -> Result<id, Self::Err> {
///         s.parse().map(id)
///     }
/// }
///
/// val_from_str!(id);
///
/// assert_eq!(parse::<id>(" 7 ").unwrap().0, 7);
/// ```
#[macro_export]
macro_rules! val_from_str {
    ($($t:ty),* $(,)?) => {$(
        impl $crate::val for $t {
            fn from_text(s: &str) -> $crate::res<$t> {
                let s = s.trim();
                s.parse::<$t>().map_err(|e| {
                    $crate::error(::std::format!(
                        "cannot parse '{}' as {}: {}",
                        $crate::__show(s),
                        ::std::stringify!($t),
                        e
                    ))
                })
            }
        }
    )*};
}

/// everything most programs need, in one import: `use tidify::import::*;`.
///
/// it holds lowercase aliases for common std types and the whole public api.
pub mod import {
    pub use std::boxed::Box as boxed;
    pub use std::cell::{Cell as cell, RefCell as refcell};
    pub use std::collections::{
        BTreeMap as btreemap, BTreeSet as btreeset, HashMap as hashmap, HashSet as hashset,
        VecDeque as vecdeque,
    };
    pub use std::option::Option as option;
    pub use std::option::Option::{None as none, Some as some};
    pub use std::path::{Path as path, PathBuf as pathbuf};
    pub use std::rc::Rc as rc;
    pub use std::result::Result as result;
    pub use std::result::Result::{Err as err, Ok as ok};
    pub use std::string::String as string;
    pub use std::sync::{Arc as arc, Mutex as mutex};
    pub use std::vec::Vec as vec;

    pub use crate::context as _;
    pub use crate::{
        append_file, arg, args, chr, cmd, copy_dir, copy_file, cwd, env_get, errln, error, exists,
        exit, file_ext, file_name, file_stem, flt, input, int, is_dir, is_file, join, join_path,
        list_dir, make_dir, move_dir, move_file, open_input, parent_dir, parse, read_file,
        read_lines, rechr, reflt, reint, remove, res, rescan, restr, run, scan, scanln, scanlns,
        scanmap, scanrow, scantxt, split, str, throw, val, val_from_str, write_file,
    };
    pub use crate::{out, outln};
}

/// the error type of this crate. it holds a message.
///
/// `Debug` prints the bare message, so `fn main() -> res<()>` reports clean errors.
/// it does not implement `std::error::Error` (see the crate docs).
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct error(pub string);

/// result type used everywhere in this crate.
pub type res<T> = result<T, error>;

impl fmt::Display for error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl fmt::Debug for error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl<E: std::error::Error> From<E> for error {
    fn from(e: E) -> error {
        error(e.to_string())
    }
}

impl From<error> for Box<dyn std::error::Error> {
    fn from(e: error) -> Self {
        e.0.into()
    }
}

impl From<error> for Box<dyn std::error::Error + Send + Sync> {
    fn from(e: error) -> Self {
        e.0.into()
    }
}

/// shortens text for messages. used by [`val_from_str!`], not public api.
#[doc(hidden)]
pub fn __show(s: &str) -> string {
    let mut t: string = s.chars().take(40).collect();
    if s.chars().nth(40).is_some() {
        t.push_str("...");
    }
    t
}

fn item<T: val>(i: usize, x: &str) -> res<T> {
    T::from_text(x).map_err(|e| error(format!("item {}: {}", i + 1, e)))
}

/// a type that can be read from text.
///
/// implement it by hand, or use [`val_from_str!`] for types with `FromStr`.
pub trait val: Sized {
    /// converts text into a value. the text is not trimmed by the caller.
    fn from_text(s: &str) -> res<Self>;

    #[doc(hidden)]
    fn from_line(s: &str) -> res<Self> {
        Self::from_text(s.split_whitespace().next().unwrap_or_default())
    }
}

val_from_str!(
    i8,
    i16,
    i32,
    i64,
    i128,
    isize,
    u8,
    u16,
    u32,
    u64,
    u128,
    usize,
    f32,
    f64,
    std::net::IpAddr,
    std::net::Ipv4Addr,
    std::net::Ipv6Addr,
    std::net::SocketAddr
);

/// reads one character. a single character is taken as is, so a lone space
/// works. otherwise the text is trimmed first and must be one character.
impl val for char {
    fn from_text(s: &str) -> res<char> {
        let mut it = s.chars();
        if let (some(c), none) = (it.next(), it.next()) {
            return ok(c);
        }
        let t = s.trim();
        let mut it = t.chars();
        match (it.next(), it.next()) {
            (some(c), none) => ok(c),
            _ => err(error(format!(
                "expected one character, got '{}'",
                __show(t)
            ))),
        }
    }
}

/// takes the text as is, without trimming.
impl val for string {
    fn from_text(s: &str) -> res<string> {
        ok(s.to_string())
    }
}

/// takes the text as is, without trimming.
impl val for pathbuf {
    fn from_text(s: &str) -> res<pathbuf> {
        ok(pathbuf::from(s))
    }
}

/// accepts `y`, `yes`, `true`, `1` and `n`, `no`, `false`, `0`, in any case.
impl val for bool {
    fn from_text(s: &str) -> res<bool> {
        let t = s.trim();
        let is = |w: &&str| t.eq_ignore_ascii_case(w);
        if ["y", "yes", "true", "1"].iter().any(is) {
            ok(true)
        } else if ["n", "no", "false", "0"].iter().any(is) {
            ok(false)
        } else {
            let x = t.to_lowercase();
            err(error(format!("expected yes or no, got '{}'", __show(&x))))
        }
    }
}

/// reads whitespace separated items. errors name the item number.
impl<T: val> val for vec<T> {
    fn from_line(s: &str) -> res<vec<T>> {
        Self::from_text(s)
    }

    fn from_text(s: &str) -> res<vec<T>> {
        s.split_whitespace()
            .enumerate()
            .map(|(i, x)| item::<T>(i, x))
            .collect()
    }
}

/// parses a whole string into one value.
///
/// ```
/// use tidify::import::*;
///
/// assert_eq!(parse::<i32>(" 42 ").unwrap(), 42);
/// assert!(parse::<i32>("4 2").is_err());
/// ```
pub fn parse<T: val>(s: &str) -> res<T> {
    T::from_text(s)
}

/// splits a string on a separator and parses every part. items are trimmed by
/// numeric types, so `"1, 2 ,3"` works. an empty separator is an error.
///
/// ```
/// use tidify::import::*;
///
/// assert_eq!(split::<i32>("1,2,3", ",").unwrap(), [1, 2, 3]);
/// assert!(split::<i32>("1,2,", ",").is_err());
/// ```
pub fn split<T: val>(s: &str, d: &str) -> res<vec<T>> {
    if d.is_empty() {
        throw!("empty separator");
    }
    s.split(d)
        .enumerate()
        .map(|(i, x)| item::<T>(i, x))
        .collect()
}

fn strip_bom(s: &mut string) {
    if s.starts_with('\u{feff}') {
        s.remove(0);
    }
}

/// reads one line without its ending. `none` at the end of input.
fn read_raw<R: BufRead + ?Sized>(r: &mut R) -> res<option<string>> {
    let mut l = string::new();
    if r.read_line(&mut l)? == 0 {
        return ok(none);
    }
    strip_bom(&mut l);
    while l.ends_with('\n') || l.ends_with('\r') {
        l.pop();
    }
    ok(some(l))
}

/// reads one line. the end of input is an error.
fn need_line<R: BufRead + ?Sized>(r: &mut R) -> res<string> {
    match read_raw(r)? {
        some(l) => ok(l),
        none => throw!("end of input"),
    }
}

/// parses the first value of the next line that is not blank.
fn first<T: val, R: BufRead + ?Sized>(r: &mut R) -> res<T> {
    loop {
        let l = need_line(r)?;
        if !l.trim().is_empty() {
            return T::from_line(&l);
        }
    }
}

/// reads `n` lines of `key value` into a map.
fn map<K: val, V: val, M: FromIterator<(K, V)>, R: BufRead + ?Sized>(
    r: &mut R,
    n: usize,
) -> res<M> {
    let mut pairs = vec::with_capacity(n.min(4096));
    each_pair(r, n, |k, v| {
        pairs.push((K::from_text(k)?, V::from_text(v)?));
        ok(())
    })?;
    ok(pairs.into_iter().collect())
}

/// parses every value of one line into a list type.
fn row<T: val, C: FromIterator<T>, R: BufRead + ?Sized>(r: &mut R) -> res<C> {
    need_line(r)?
        .split_whitespace()
        .enumerate()
        .map(|(i, x)| item::<T>(i, x))
        .collect()
}

/// calls `f` with the first two values of each of the next `n` lines that are
/// not blank.
fn each_pair<R: BufRead + ?Sized>(
    r: &mut R,
    n: usize,
    mut f: impl FnMut(&str, &str) -> res<()>,
) -> res<()> {
    let mut done = 0;
    while done < n {
        let l = need_line(r)?;
        let mut words = l.split_whitespace();
        match (words.next(), words.next()) {
            (some(k), some(v)) => f(k, v)?,
            (some(k), none) => throw!("missing value for '{}'", __show(k)),
            _ => continue,
        }
        done += 1;
    }
    ok(())
}

/// prompts until the first value of a line parses.
fn again<T: val, R: BufRead + ?Sized>(r: &mut R, p: &str) -> res<T> {
    loop {
        prompt(p);
        let l = need_line(r)?;
        let v = if l.trim().is_empty() {
            err(error("a value is needed".into()))
        } else {
            T::from_line(&l)
        };
        match v {
            ok(v) => return ok(v),
            err(e) => __eprint(format_args!("{}", e)),
        }
    }
}

fn rest<R: BufRead + ?Sized>(r: &mut R) -> res<vec<string>> {
    let mut v = vec::new();
    while let some(l) = read_raw(r)? {
        v.push(l);
    }
    ok(v)
}

/// reads from any [`BufRead`]: a file, a `Cursor`, a byte slice or stdin.
///
/// it has the same reading methods as the global functions, so code can be
/// tested with in-memory text.
///
/// ```
/// use tidify::import::*;
///
/// let mut inp = input::new("ada lovelace\n36 years\n".as_bytes());
/// assert_eq!(inp.str().unwrap(), "ada");
/// assert_eq!(inp.int().unwrap(), 36);
/// ```
pub struct input<R> {
    r: R,
}

impl<R: BufRead> input<R> {
    /// wraps a reader.
    pub fn new(r: R) -> input<R> {
        input { r }
    }

    /// reads the first value of a line, as the type you ask for.
    pub fn scan<T: val>(&mut self) -> res<T> {
        first(&mut self.r)
    }

    /// reads the first value of a line, as a whole number.
    pub fn int(&mut self) -> res<i64> {
        first(&mut self.r)
    }

    /// reads the first value of a line, as a decimal.
    pub fn flt(&mut self) -> res<f64> {
        first(&mut self.r)
    }

    /// reads the first word of a line.
    pub fn str(&mut self) -> res<string> {
        first(&mut self.r)
    }

    /// reads the first value of a line, as one character.
    pub fn chr(&mut self) -> res<char> {
        first(&mut self.r)
    }

    /// reads the like `scan`, with a prompt, asks again.
    pub fn rescan<T: val>(&mut self, p: &str) -> res<T> {
        again(&mut self.r, p)
    }

    /// reads the like `int`, with a prompt, asks again.
    pub fn reint(&mut self, p: &str) -> res<i64> {
        again(&mut self.r, p)
    }

    /// reads the like `flt`, with a prompt, asks again.
    pub fn reflt(&mut self, p: &str) -> res<f64> {
        again(&mut self.r, p)
    }

    /// reads the like `str`, with a prompt, asks again.
    pub fn restr(&mut self, p: &str) -> res<string> {
        again(&mut self.r, p)
    }

    /// reads the like `chr`, with a prompt, asks again.
    pub fn rechr(&mut self, p: &str) -> res<char> {
        again(&mut self.r, p)
    }

    /// reads the one full line, spaces included.
    pub fn scanln(&mut self) -> res<string> {
        need_line(&mut self.r)
    }

    /// reads the all remaining lines.
    pub fn scanlns(&mut self) -> res<vec<string>> {
        rest(&mut self.r)
    }

    /// reads the all remaining input as one string, lines joined with `\n`.
    pub fn scantxt(&mut self) -> res<string> {
        ok(rest(&mut self.r)?.join("\n"))
    }

    /// reads `n` lines of `key value` into a map.
    pub fn scanmap<K: val, V: val, M: FromIterator<(K, V)>>(&mut self, n: usize) -> res<M> {
        map(&mut self.r, n)
    }

    /// reads every value of one line into a list type.
    pub fn scanrow<T: val, C: FromIterator<T>>(&mut self) -> res<C> {
        row(&mut self.r)
    }
}

/// reads the first value of a line, as the type you ask for, from stdin.
///
/// ```no_run
/// use tidify::import::*;
///
/// let v = scan::<i32>();
/// ```
pub fn scan<T: val>() -> res<T> {
    first(&mut stdin())
}

/// reads the first value of a line, as a whole number, from stdin.
///
/// ```no_run
/// use tidify::import::*;
///
/// let v = int();
/// ```
pub fn int() -> res<i64> {
    first(&mut stdin())
}

/// reads the first value of a line, as a decimal, from stdin.
///
/// ```no_run
/// use tidify::import::*;
///
/// let v = flt();
/// ```
pub fn flt() -> res<f64> {
    first(&mut stdin())
}

/// reads the first word of a line, from stdin.
///
/// ```no_run
/// use tidify::import::*;
///
/// let v = str();
/// ```
pub fn str() -> res<string> {
    first(&mut stdin())
}

/// reads the first value of a line, as one character, from stdin.
///
/// ```no_run
/// use tidify::import::*;
///
/// let v = chr();
/// ```
pub fn chr() -> res<char> {
    first(&mut stdin())
}

/// reads the like `scan`, with a prompt, asks again, from stdin.
///
/// ```no_run
/// use tidify::import::*;
///
/// let v = rescan::<i32>("> ");
/// ```
pub fn rescan<T: val>(p: &str) -> res<T> {
    again(&mut stdin(), p)
}

/// reads the like `int`, with a prompt, asks again, from stdin.
///
/// ```no_run
/// use tidify::import::*;
///
/// let v = reint("> ");
/// ```
pub fn reint(p: &str) -> res<i64> {
    again(&mut stdin(), p)
}

/// reads the like `flt`, with a prompt, asks again, from stdin.
///
/// ```no_run
/// use tidify::import::*;
///
/// let v = reflt("> ");
/// ```
pub fn reflt(p: &str) -> res<f64> {
    again(&mut stdin(), p)
}

/// reads the like `str`, with a prompt, asks again, from stdin.
///
/// ```no_run
/// use tidify::import::*;
///
/// let v = restr("> ");
/// ```
pub fn restr(p: &str) -> res<string> {
    again(&mut stdin(), p)
}

/// reads the like `chr`, with a prompt, asks again, from stdin.
///
/// ```no_run
/// use tidify::import::*;
///
/// let v = rechr("> ");
/// ```
pub fn rechr(p: &str) -> res<char> {
    again(&mut stdin(), p)
}

/// reads the one full line, spaces included, from stdin.
///
/// ```no_run
/// use tidify::import::*;
///
/// let v = scanln();
/// ```
pub fn scanln() -> res<string> {
    need_line(&mut stdin())
}

/// reads the all remaining lines, from stdin.
///
/// ```no_run
/// use tidify::import::*;
///
/// let v = scanlns();
/// ```
pub fn scanlns() -> res<vec<string>> {
    rest(&mut stdin())
}

/// reads the all remaining input as one string, lines joined with `\n`, from stdin.
///
/// ```no_run
/// use tidify::import::*;
///
/// let v = scantxt();
/// ```
pub fn scantxt() -> res<string> {
    ok(scanlns()?.join("\n"))
}

/// reads `n` lines of `key value` from stdin into a `hashmap` or `btreemap`. only the first two
/// values of a line are used, blank lines are skipped, and a repeated key keeps
/// the last value.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     let ages: hashmap<string, u32> = scanmap(2)?;
///     outln!("{}", ages.len());
///     ok(())
/// }
/// ```
pub fn scanmap<K: val, V: val, M: FromIterator<(K, V)>>(n: usize) -> res<M> {
    map(&mut stdin(), n)
}

/// reads every value of one line into a list type: `vec`, `hashset`,
/// `btreeset`, `vecdeque` and others. a blank line gives an empty one.
///
/// ```
/// use tidify::import::*;
///
/// let mut inp = input::new("3 1 3\n".as_bytes());
/// let seen: btreeset<i64> = inp.scanrow().unwrap();
/// assert_eq!(join(seen, " "), "1 3");
/// ```
pub fn scanrow<T: val, C: FromIterator<T>>() -> res<C> {
    row(&mut stdin())
}

fn pipe_check(r: io::Result<()>, what: &str) {
    if let err(e) = r {
        if e.kind() == io::ErrorKind::BrokenPipe {
            std::process::exit(0);
        }
        panic!("failed printing to {}: {}", what, e);
    }
}

fn write_to<W: Write>(mut w: W, a: fmt::Arguments<'_>, nl: bool) -> io::Result<()> {
    w.write_fmt(a)?;
    if nl {
        w.write_all(b"\n")?;
    }
    ok(())
}

/// true while `run` is collecting output.
static COLLECT: AtomicBool = AtomicBool::new(false);
/// output not written yet.
static PENDING: std::sync::Mutex<vec<u8>> = std::sync::Mutex::new(vec::new());
/// collected output is written when it reaches this size.
const BLOCK: usize = 64 * 1024;

fn pending() -> std::sync::MutexGuard<'static, vec<u8>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

fn drain(buf: &mut vec<u8>) -> io::Result<()> {
    if buf.is_empty() {
        return ok(());
    }
    let mut o = io::stdout().lock();
    let r = o.write_all(buf).and_then(|_| o.flush());
    buf.clear();
    r
}

fn flush_out() {
    let r = drain(&mut pending()).and_then(|_| io::stdout().flush());
    pipe_check(r, "stdout");
}

/// backs `out!` and `outln!`, not public api.
#[doc(hidden)]
pub fn __print(a: fmt::Arguments<'_>, nl: bool) {
    if !COLLECT.load(Ordering::Relaxed) {
        pipe_check(write_to(io::stdout().lock(), a, nl), "stdout");
        return;
    }
    // formatted before locking, so a `Display` that prints cannot deadlock
    let text = a.to_string();
    let mut buf = pending();
    buf.extend_from_slice(text.as_bytes());
    if nl {
        buf.push(b'\n');
    }
    if buf.len() >= BLOCK {
        let r = drain(&mut buf);
        pipe_check(r, "stdout");
    }
}

/// backs `errln!`, not public api.
#[doc(hidden)]
pub fn __eprint(a: fmt::Arguments<'_>) {
    flush_out();
    pipe_check(write_to(io::stderr().lock(), a, true), "stderr");
}

fn prompt(p: &str) {
    flush_out();
    let mut o = io::stdout().lock();
    pipe_check(o.write_all(p.as_bytes()).and_then(|_| o.flush()), "stdout");
}

/// stdin, with pending output written first.
fn stdin() -> io::StdinLock<'static> {
    flush_out();
    io::stdin().lock()
}

/// turns collecting on until dropped, then writes what is left. dropping also
/// happens on a panic.
struct Collect {
    before: bool,
}

impl Collect {
    fn start() -> Collect {
        let on = !io::stdout().is_terminal();
        Collect {
            before: COLLECT.swap(on, Ordering::Relaxed),
        }
    }
}

impl Drop for Collect {
    fn drop(&mut self) {
        if !self.before {
            COLLECT.store(false, Ordering::Relaxed);
            // errors are ignored so a panic message is never hidden
            let _ = drain(&mut pending());
        }
    }
}

/// joins items with a separator, for printing lists.
///
/// ```
/// use tidify::import::*;
///
/// assert_eq!(join(&[1, 2, 3], " "), "1 2 3");
/// assert_eq!(join(vec!["a", "b"], ", "), "a, b");
/// ```
pub fn join<I: IntoIterator>(items: I, sep: &str) -> string
where
    I::Item: fmt::Display,
{
    let mut r = string::new();
    for (i, x) in items.into_iter().enumerate() {
        if i > 0 {
            r.push_str(sep);
        }
        // writes in place, so no temporary string per item
        fmt::Write::write_fmt(&mut r, format_args!("{}", x))
            .expect("a Display implementation returned an error");
    }
    r
}

/// adds a message in front of an error, on a `result` or an `option`.
/// the new error reads `message: original`. on an `option`, `none` becomes
/// an error with just the message.
///
/// ```
/// use tidify::import::*;
///
/// fn load() -> res<i32> {
///     let n: i32 = "x".parse::<i32>().ctx("reading count")?;
///     ok(n)
/// }
/// let m = load().unwrap_err().to_string();
/// assert!(m.starts_with("reading count: "));
///
/// let first: res<i32> = vec::<i32>::new().first().copied().ctx("empty list");
/// assert_eq!(first.unwrap_err().to_string(), "empty list");
/// ```
pub trait context<T> {
    /// adds a fixed message.
    fn ctx(self, m: &str) -> res<T>;

    /// adds a message built only when there is an error.
    fn ctx_with<F: FnOnce() -> string>(self, f: F) -> res<T>;
}

impl<T, E: fmt::Display> context<T> for result<T, E> {
    fn ctx(self, m: &str) -> res<T> {
        self.map_err(|e| error(format!("{}: {}", m, e)))
    }

    fn ctx_with<F: FnOnce() -> string>(self, f: F) -> res<T> {
        self.map_err(|e| error(format!("{}: {}", f(), e)))
    }
}

impl<T> context<T> for option<T> {
    fn ctx(self, m: &str) -> res<T> {
        self.ok_or_else(|| error(m.to_string()))
    }

    fn ctx_with<F: FnOnce() -> string>(self, f: F) -> res<T> {
        self.ok_or_else(|| error(f()))
    }
}

/// runs a function and reports its error as `error: message` with status 1.
///
/// it also makes printing fast: see "fast output" in the crate docs.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() {
///     run(|| {
///         for i in 0..1_000_000 {
///             outln!("{}", i);
///         }
///         ok(())
///     })
/// }
/// ```
pub fn run<F: FnOnce() -> res<()>>(f: F) {
    let collect = Collect::start();
    let r = f();
    flush_out();
    drop(collect);
    if let err(e) = r {
        let _ = writeln!(io::stderr(), "error: {}", e);
        std::process::exit(1);
    }
}

fn io_fail<T>(what: &str, p: &path, e: io::Error) -> res<T> {
    err(error(format!("cannot {} '{}': {}", what, p.display(), e)))
}

/// reads a whole file as text. errors name the path.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     let t = read_file("notes.txt")?;
///     outln!("{}", t.len());
///     ok(())
/// }
/// ```
pub fn read_file<P: AsRef<path>>(p: P) -> res<string> {
    let p = p.as_ref();
    let mut s = std::fs::read_to_string(p).or_else(|e| io_fail("read", p, e))?;
    strip_bom(&mut s);
    ok(s)
}

/// reads a file as lines, line endings removed.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     for l in read_lines("notes.txt")? {
///         outln!("{}", l);
///     }
///     ok(())
/// }
/// ```
pub fn read_lines<P: AsRef<path>>(p: P) -> res<vec<string>> {
    ok(read_file(p)?.lines().map(string::from).collect())
}

/// opens a file as an [`input`], to read tokens and lines from it.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     let mut inp = open_input("data.txt")?;
///     let n = inp.int()?;
///     let v: vec<i32> = parse(&inp.scanln()?)?;
///     outln!("{} {}", n, v.len());
///     ok(())
/// }
/// ```
pub fn open_input<P: AsRef<path>>(p: P) -> res<input<io::BufReader<std::fs::File>>> {
    let p = p.as_ref();
    match std::fs::File::open(p) {
        ok(f) => ok(input::new(io::BufReader::new(f))),
        err(e) => io_fail("open", p, e),
    }
}

/// writes text or bytes to a file, replacing it.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     write_file("out.txt", "hello\n")
/// }
/// ```
pub fn write_file<P: AsRef<path>, C: AsRef<[u8]>>(p: P, data: C) -> res<()> {
    let p = p.as_ref();
    std::fs::write(p, data).or_else(|e| io_fail("write", p, e))
}

/// adds text or bytes to the end of a file, creating it if needed.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     append_file("log.txt", "started\n")
/// }
/// ```
pub fn append_file<P: AsRef<path>, C: AsRef<[u8]>>(p: P, data: C) -> res<()> {
    let p = p.as_ref();
    let f = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(p);
    match f {
        ok(mut f) => f
            .write_all(data.as_ref())
            .or_else(|e| io_fail("write", p, e)),
        err(e) => io_fail("open", p, e),
    }
}

/// lists a folder, sorted by path.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     for f in list_dir(".")? {
///         outln!("{}", f.display());
///     }
///     ok(())
/// }
/// ```
pub fn list_dir<P: AsRef<path>>(p: P) -> res<vec<pathbuf>> {
    let p = p.as_ref();
    let rd = std::fs::read_dir(p).or_else(|e| io_fail("list", p, e))?;
    let mut v = vec::new();
    for entry in rd {
        v.push(entry.or_else(|e| io_fail("list", p, e))?.path());
    }
    v.sort();
    ok(v)
}

/// creates a folder and any missing parents. it is fine if it exists.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     make_dir("out/reports")
/// }
/// ```
pub fn make_dir<P: AsRef<path>>(p: P) -> res<()> {
    let p = p.as_ref();
    std::fs::create_dir_all(p).or_else(|e| io_fail("create", p, e))
}

/// removes a file, or a folder with everything in it. a missing path is an error.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     remove("old.txt")
/// }
/// ```
pub fn remove<P: AsRef<path>>(p: P) -> res<()> {
    let p = p.as_ref();
    let meta = std::fs::symlink_metadata(p).or_else(|e| io_fail("remove", p, e))?;
    let r = if meta.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    };
    r.or_else(|e| io_fail("remove", p, e))
}

/// copies a file.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     copy_file("a.txt", "b.txt")
/// }
/// ```
pub fn copy_file<A: AsRef<path>, B: AsRef<path>>(from: A, to: B) -> res<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    if same_file(from, to) {
        throw!("cannot copy '{}' onto itself", from.display());
    }
    std::fs::copy(from, to)
        .map(|_| ())
        .or_else(|e| io_fail("copy", from, e))
}

/// moves or renames a file, replacing the destination. works across drives.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     move_file("a.txt", "old/a.txt")
/// }
/// ```
pub fn move_file<A: AsRef<path>, B: AsRef<path>>(from: A, to: B) -> res<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    if from.is_dir() {
        throw!(
            "cannot move '{}': it is a folder, use move_dir",
            from.display()
        );
    }
    match std::fs::rename(from, to) {
        ok(()) => ok(()),
        err(e) if other_drive(&e) => {
            copy_file(from, to)?;
            remove(from)
        }
        err(e) => io_fail("move", from, e),
    }
}

/// copies a folder with everything in it. existing files are replaced.
///
/// links to files are copied as normal files. links to folders are an error.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     copy_dir("assets", "backup/assets")
/// }
/// ```
pub fn copy_dir<A: AsRef<path>, B: AsRef<path>>(from: A, to: B) -> res<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    if !from.is_dir() {
        throw!("cannot copy '{}': not a folder", from.display());
    }
    // copying a folder into itself would never end
    let source = from.canonicalize().or_else(|e| io_fail("copy", from, e))?;
    let target = to.ancestors().find_map(|a| {
        let a = if a.as_os_str().is_empty() {
            path::new(".")
        } else {
            a
        };
        a.canonicalize().ok()
    });
    if target.is_some_and(|t| t.starts_with(&source)) {
        throw!("cannot copy '{}' into itself", from.display());
    }
    copy_tree(from, to)
}

fn copy_tree(from: &path, to: &path) -> res<()> {
    make_dir(to)?;
    for p in list_dir(from)? {
        let name = match p.file_name() {
            some(n) => n,
            none => continue,
        };
        let dest = to.join(name);
        let kind = std::fs::symlink_metadata(&p).or_else(|e| io_fail("copy", &p, e))?;
        if kind.is_dir() {
            copy_tree(&p, &dest)?;
        } else if p.is_dir() {
            throw!("cannot copy '{}': it is a link to a folder", p.display());
        } else {
            copy_file(&p, &dest)?;
        }
    }
    ok(())
}

/// moves or renames a folder. works across drives, where the destination must
/// not exist yet.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     move_dir("build", "old/build")
/// }
/// ```
pub fn move_dir<A: AsRef<path>, B: AsRef<path>>(from: A, to: B) -> res<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    if !from.is_dir() {
        throw!("cannot move '{}': not a folder", from.display());
    }
    match std::fs::rename(from, to) {
        ok(()) => ok(()),
        err(e) if other_drive(&e) => {
            if to.exists() {
                throw!("cannot move to '{}': it already exists", to.display());
            }
            copy_dir(from, to)?;
            remove(from)
        }
        err(e) => io_fail("move", from, e),
    }
}

/// true when a rename failed because the two paths are on different drives.
#[cfg(unix)]
fn same_file(a: &path, b: &path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (ok(a), ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_file(a: &path, b: &path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (ok(a), ok(b)) => a == b,
        _ => false,
    }
}

fn other_drive(e: &io::Error) -> bool {
    let code = if cfg!(windows) { 17 } else { 18 };
    e.raw_os_error() == some(code)
}

/// true if the path exists.
pub fn exists<P: AsRef<path>>(p: P) -> bool {
    p.as_ref().exists()
}

/// true if the path is a file.
pub fn is_file<P: AsRef<path>>(p: P) -> bool {
    p.as_ref().is_file()
}

/// true if the path is a folder.
pub fn is_dir<P: AsRef<path>>(p: P) -> bool {
    p.as_ref().is_dir()
}

/// the last part of a path: `a/b.txt` gives `b.txt`.
///
/// ```
/// use tidify::import::*;
///
/// assert_eq!(file_name("a/b.txt"), some(string::from("b.txt")));
/// ```
pub fn file_name<P: AsRef<path>>(p: P) -> option<string> {
    p.as_ref()
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
}

/// the file name without its extension: `a/b.txt` gives `b`.
///
/// ```
/// use tidify::import::*;
///
/// assert_eq!(file_stem("a/b.txt"), some(string::from("b")));
/// ```
pub fn file_stem<P: AsRef<path>>(p: P) -> option<string> {
    p.as_ref()
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
}

/// the extension without the dot: `a/b.txt` gives `txt`.
///
/// ```
/// use tidify::import::*;
///
/// assert_eq!(file_ext("a/b.txt"), some(string::from("txt")));
/// assert_eq!(file_ext("a/b"), none);
/// ```
pub fn file_ext<P: AsRef<path>>(p: P) -> option<string> {
    p.as_ref()
        .extension()
        .map(|s| s.to_string_lossy().into_owned())
}

/// the folder part of a path: `a/b.txt` gives `a`. `none` when there is none.
///
/// ```
/// use tidify::import::*;
///
/// assert_eq!(parent_dir("a/b.txt"), some(pathbuf::from("a")));
/// assert_eq!(parent_dir("b.txt"), none);
/// ```
pub fn parent_dir<P: AsRef<path>>(p: P) -> option<pathbuf> {
    p.as_ref()
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .map(|d| d.to_path_buf())
}

/// joins two paths.
///
/// ```
/// use tidify::import::*;
///
/// assert_eq!(join_path("a", "b.txt"), pathbuf::from("a").join("b.txt"));
/// ```
pub fn join_path<A: AsRef<path>, B: AsRef<path>>(a: A, b: B) -> pathbuf {
    a.as_ref().join(b.as_ref())
}

/// the program arguments, without the program name.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     outln!("{}", args().len());
///     ok(())
/// }
/// ```
pub fn args() -> vec<string> {
    std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

/// reads program argument `n` (counting from 1) and parses it.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     let n: u32 = arg(1)?;
///     outln!("{}", n);
///     ok(())
/// }
/// ```
pub fn arg<T: val>(n: usize) -> res<T> {
    if n == 0 {
        throw!("arguments start at 1");
    }
    match std::env::args_os().nth(n) {
        some(a) => T::from_text(&a.to_string_lossy()).ctx_with(|| format!("argument {}", n)),
        none => throw!("missing argument {}", n),
    }
}

/// backs [`env_get!`], not public api.
#[doc(hidden)]
pub fn __env(name: &str, fallback: option<&str>) -> res<string> {
    match (std::env::var(name), fallback) {
        (ok(v), _) => ok(v),
        (err(std::env::VarError::NotPresent), some(d)) => ok(d.to_string()),
        (err(std::env::VarError::NotPresent), none) => throw!("missing env var '{}'", name),
        (err(std::env::VarError::NotUnicode(_)), _) => {
            throw!("env var '{}' is not valid unicode", name)
        }
    }
}

/// the current working folder.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     outln!("{}", cwd()?.display());
///     ok(())
/// }
/// ```
pub fn cwd() -> res<pathbuf> {
    ok(std::env::current_dir()?)
}

/// ends the program with a status code.
///
/// ```no_run
/// use tidify::import::*;
///
/// exit(2);
/// ```
pub fn exit(code: i32) -> ! {
    flush_out();
    std::process::exit(code)
}

/// runs a program and returns its stdout without the trailing newline.
/// a failed start or a non zero status is an error, with stderr as the message.
///
/// ```no_run
/// use tidify::import::*;
///
/// fn main() -> res<()> {
///     let v = cmd("git", &["rev-parse", "HEAD"])?;
///     outln!("{}", v);
///     ok(())
/// }
/// ```
pub fn cmd(program: &str, args: &[&str]) -> res<string> {
    let o = match std::process::Command::new(program).args(args).output() {
        ok(o) => o,
        err(e) => throw!("cannot run '{}': {}", program, e),
    };
    if !o.status.success() {
        let se = string::from_utf8_lossy(&o.stderr);
        let se = se.trim();
        if se.is_empty() {
            throw!("'{}' failed: {}", program, o.status);
        }
        throw!("'{}' failed: {}", program, se);
    }
    ok(string::from_utf8_lossy(&o.stdout).trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::{boxed, btreemap, btreeset, hashmap, hashset, vecdeque};
    use std::io::Cursor;

    fn inp<B: AsRef<[u8]>>(b: B) -> input<Cursor<B>> {
        input::new(Cursor::new(b))
    }

    fn msg<T>(r: res<T>) -> string {
        match r {
            ok(_) => string::new(),
            err(e) => e.0,
        }
    }

    struct id(u32);

    impl std::str::FromStr for id {
        type Err = std::num::ParseIntError;
        fn from_str(s: &str) -> Result<id, Self::Err> {
            s.parse().map(id)
        }
    }

    val_from_str!(id);

    #[test]
    fn ints() {
        assert_eq!(parse::<i32>(" 42 ").unwrap(), 42);
        assert_eq!(parse::<i8>("-128").unwrap(), -128);
        assert_eq!(parse::<u64>("18446744073709551615").unwrap(), u64::MAX);
        assert!(parse::<i8>("128").is_err());
        assert!(parse::<u32>("-1").is_err());
        assert!(parse::<i32>("").is_err());
        assert!(parse::<i32>("   ").is_err());
        assert!(parse::<i32>("1.5").is_err());
        assert!(parse::<i32>("1 2").is_err());
    }

    #[test]
    fn floats() {
        assert_eq!(parse::<f64>("2.5").unwrap(), 2.5);
        assert_eq!(parse::<f32>("-1e3").unwrap(), -1000.0);
        assert!(parse::<f64>("abc").is_err());
    }

    #[test]
    fn chars() {
        assert_eq!(parse::<char>("x").unwrap(), 'x');
        assert_eq!(parse::<char>("é").unwrap(), 'é');
        assert_eq!(parse::<char>(" ").unwrap(), ' ');
        assert_eq!(parse::<char>(" x ").unwrap(), 'x');
        assert!(parse::<char>("xy").is_err());
        assert!(parse::<char>("").is_err());
        assert!(parse::<char>("  ").is_err());
    }

    #[test]
    fn bools() {
        for s in ["y", "Y", "yes", "YES", "true", "True", "1", " yes "] {
            assert!(parse::<bool>(s).unwrap());
        }
        for s in ["n", "N", "no", "NO", "false", "False", "0", " no "] {
            assert!(!parse::<bool>(s).unwrap());
        }
        assert!(parse::<bool>("maybe").is_err());
        assert!(parse::<bool>("").is_err());
    }

    #[test]
    fn strings_stay_raw() {
        assert_eq!(parse::<string>("  a b  ").unwrap(), "  a b  ");
        assert_eq!(parse::<string>("").unwrap(), "");
        assert_eq!(parse::<pathbuf>("a/b c").unwrap(), pathbuf::from("a/b c"));
    }

    #[test]
    fn std_types() {
        let ip: std::net::IpAddr = parse(" 127.0.0.1 ").unwrap();
        assert!(ip.is_loopback());
        assert!(parse::<std::net::Ipv4Addr>("1.2.3").is_err());
        assert!(parse::<std::net::SocketAddr>("127.0.0.1:80").is_ok());
    }

    #[test]
    fn custom_type_with_macro() {
        assert_eq!(parse::<id>(" 7 ").unwrap().0, 7);
        let m = msg(parse::<id>("x"));
        assert!(m.contains("cannot parse 'x' as id"), "{}", m);
        let v: vec<id> = parse("1 2 3").unwrap();
        assert_eq!(v.len(), 3);
    }

    #[test]
    fn vecs() {
        assert_eq!(parse::<vec<i32>>("1 2  3\t4").unwrap(), vec![1, 2, 3, 4]);
        assert_eq!(parse::<vec<i32>>("").unwrap(), vec::<i32>::new());
        assert_eq!(parse::<vec<string>>("a b").unwrap(), vec!["a", "b"]);
        let m = msg(parse::<vec<i32>>("1 x 3"));
        assert!(m.contains("item 2"), "{}", m);
    }

    #[test]
    fn splitting() {
        assert_eq!(split::<i32>("1,2,3", ",").unwrap(), vec![1, 2, 3]);
        assert_eq!(split::<i32>("1, 2 ,3", ",").unwrap(), vec![1, 2, 3]);
        assert!(split::<i32>("1,2,", ",").is_err());
        assert!(split::<i32>("1,2", "").is_err());
    }

    #[test]
    fn long_input_is_cut_in_messages() {
        let m = msg(parse::<i32>(&"x".repeat(500)));
        assert!(m.len() < 150, "{}", m.len());
        assert!(m.contains("..."));
        let short = msg(parse::<i32>("abc"));
        assert!(!short.contains("..."));
    }

    #[test]
    fn unicode_is_safe() {
        let m = msg(parse::<i32>(&"é".repeat(100)));
        assert!(m.contains("..."));
        assert_eq!(parse::<string>("héllo").unwrap(), "héllo");
        assert_eq!(parse::<vec<string>>("é ü").unwrap(), vec!["é", "ü"]);
    }

    #[test]
    fn question_mark_on_std_errors() {
        fn a() -> res<i32> {
            let n: i32 = "x".parse()?;
            ok(n)
        }
        fn b() -> res<i32> {
            let n: i32 = "7".parse()?;
            ok(n)
        }
        fn c() -> res<string> {
            let s = std::fs::read_to_string("/definitely/not/here")?;
            ok(s)
        }
        assert!(a().is_err());
        assert_eq!(b().unwrap(), 7);
        assert!(c().is_err());
    }

    #[test]
    fn error_traits() {
        let e = error("boom".to_string());
        assert_eq!(e.clone(), e);
        assert_eq!(format!("{}", e), "boom");
        assert_eq!(format!("{:?}", e), "boom");
        let b: boxed<dyn std::error::Error> = e.clone().into();
        assert_eq!(b.to_string(), "boom");
        let b: boxed<dyn std::error::Error + Send + Sync> = e.into();
        assert_eq!(b.to_string(), "boom");
        fn f() -> Result<i32, boxed<dyn std::error::Error>> {
            let n = parse::<i32>("x")?;
            Ok(n)
        }
        assert!(f().is_err());
    }

    #[test]
    fn throw_macro() {
        fn boom(n: i32) -> res<i32> {
            if n > 0 {
                throw!("bad {}", n);
            }
            ok(n)
        }
        assert_eq!(msg(boom(3)), "bad 3");
        assert_eq!(boom(0).unwrap(), 0);
    }

    #[test]
    fn first_value_only() {
        let mut i = inp("10 20\n\n  \n 2.5 x\r\nbob smith\ny z\nyes\n");
        assert_eq!(i.int().unwrap(), 10);
        assert_eq!(i.flt().unwrap(), 2.5);
        assert_eq!(i.str().unwrap(), "bob");
        assert_eq!(i.chr().unwrap(), 'y');
        assert!(i.scan::<bool>().unwrap());
        assert_eq!(msg(i.int()), "end of input");
    }

    #[test]
    fn bad_value_drops_its_line() {
        let mut i = inp("x 5\n6\nab\n");
        assert!(i.int().is_err());
        assert_eq!(i.int().unwrap(), 6);
        assert!(i.chr().is_err());
    }

    #[test]
    fn full_lines_and_text() {
        let mut i = inp("1 2\n  a b  \n\nc\r\nlast");
        assert_eq!(i.int().unwrap(), 1);
        assert_eq!(i.scanln().unwrap(), "  a b  ");
        assert_eq!(i.scanln().unwrap(), "");
        assert_eq!(i.scanlns().unwrap(), vec!["c", "last"]);
        assert!(i.scanln().is_err());
        assert!(i.scanlns().unwrap().is_empty());
        assert_eq!(inp("a\nb\n").scantxt().unwrap(), "a\nb");
        assert_eq!(inp("").scantxt().unwrap(), "");
    }

    #[test]
    fn invalid_utf8_is_an_error() {
        assert!(inp(vec![0xff, 0xfe, b'\n']).scanln().is_err());
    }

    #[test]
    fn asks_again() {
        assert_eq!(inp("abc\n\n 8 9\n").reint("").unwrap(), 8);
        assert_eq!(inp("x\n1.5\n").reflt("").unwrap(), 1.5);
        assert_eq!(inp("\nbob x\n").restr("").unwrap(), "bob");
        assert_eq!(inp("ab\nc\n").rechr("").unwrap(), 'c');
        assert_eq!(inp("-1\n3\n").rescan::<u8>("").unwrap(), 3);
        assert_eq!(msg(inp("abc\n").reint("")), "end of input");
    }

    /// an empty folder for one test.
    fn scratch(name: &str) -> pathbuf {
        let d = std::env::temp_dir().join(format!("tidify_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        make_dir(&d).unwrap();
        d
    }

    #[test]
    fn copy_and_move() {
        let d = scratch("move");
        let a = d.join("a");
        make_dir(a.join("sub")).unwrap();
        write_file(a.join("sub/f.txt"), "hi").unwrap();

        copy_dir(&a, d.join("b")).unwrap();
        assert_eq!(read_file(d.join("b/sub/f.txt")).unwrap(), "hi");
        assert!(a.exists());

        move_dir(d.join("b"), d.join("c")).unwrap();
        assert!(!d.join("b").exists() && d.join("c/sub/f.txt").is_file());

        move_file(d.join("c/sub/f.txt"), d.join("g.txt")).unwrap();
        assert!(!d.join("c/sub/f.txt").exists());
        assert_eq!(read_file(d.join("g.txt")).unwrap(), "hi");

        assert!(move_file(&a, d.join("x")).is_err());
        assert!(move_dir(d.join("g.txt"), d.join("x")).is_err());
        assert!(copy_dir(d.join("g.txt"), d.join("x")).is_err());
        assert!(copy_dir(&a, a.join("inside/deeper")).is_err());
        assert!(copy_dir(&a, &a).is_err());
        assert!(!a.join("inside").exists());
        remove(&d).unwrap();
    }

    #[test]
    fn map_from_lines() {
        let mut i = inp("ana 20 extra\n\nben 31\nana 22\nnext\n");
        let m: hashmap<string, u32> = i.scanmap(3).unwrap();
        assert_eq!(m.len(), 2);
        assert_eq!((m["ana"], m["ben"]), (22, 31));
        assert_eq!(i.str().unwrap(), "next");
        assert!(inp("solo\n")
            .scanmap::<string, u32, hashmap<_, _>>(1)
            .is_err());
        assert!(inp("a x\n")
            .scanmap::<string, u32, hashmap<_, _>>(1)
            .is_err());
        assert!(inp("a 1\n")
            .scanmap::<string, u32, hashmap<_, _>>(2)
            .is_err());
        assert!(inp("")
            .scanmap::<string, u32, hashmap<_, _>>(0)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn rows_and_maps_of_any_kind() {
        let mut i = inp("3 1 3\n3 1 3\n3 1 3\n3 1 3\n\n1 x\nb 2\na 1\n");
        let v: vec<u8> = i.scanrow().unwrap();
        let h: hashset<u8> = i.scanrow().unwrap();
        let b: btreeset<u8> = i.scanrow().unwrap();
        let q: vecdeque<u8> = i.scanrow().unwrap();
        assert_eq!(v, [3, 1, 3]);
        assert_eq!(h.len(), 2);
        assert_eq!(join(b, " "), "1 3");
        assert_eq!(join(q, " "), "3 1 3");
        assert!(i.scanrow::<u8, vec<u8>>().unwrap().is_empty());
        assert!(msg(i.scanrow::<u8, vec<u8>>()).contains("item 2"));
        let m: btreemap<string, u8> = i.scanmap(2).unwrap();
        assert_eq!(join(m.keys(), " "), "a b");
    }
}
