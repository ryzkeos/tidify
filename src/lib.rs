//! tidify: tiny, forgiving input reading for rust programs.
//!
//! read numbers, words and lines from stdin (or any [`BufRead`]) with one call each.
//! every function returns [`res<T>`](res), and every error is a plain message.
//!
//! the recommended import is the prelude, which also brings lowercase aliases
//! for common std types (`vec`, `string`, `option`, `ok`, `err`, ...):
//!
//! ```
//! use tidify::prelude::*;
//!
//! fn main() -> res<()> {
//!     // `input` reads from any `BufRead`. the global functions use stdin.
//!     let mut inp = input::new("3\n10 20 30\nhello world\n".as_bytes());
//!     let n: usize = inp.tok()?;
//!     let nums: vec<i64> = inp.toks(n)?;
//!     let text = inp.line()?;
//!     assert_eq!(nums, [10, 20, 30]);
//!     assert_eq!(text, "hello world");
//!     ok(())
//! }
//! ```
//!
//! # reading rules
//!
//! - tokens are separated by any whitespace, across lines.
//! - [`line()`] returns the rest of the current line if some of it was already read
//!   as tokens, otherwise the next full line. line endings are removed.
//! - a token that fails to parse is still consumed. use [`peek()`] to look first.
//! - global functions share one buffer and lock stdin only during each call,
//!   so mixing them with `std::io::stdin()` does not deadlock.
//!
//! # output
//!
//! rust sets sigpipe to ignore, so std `println!` panics when the reader of a
//! pipe goes away (`./prog | head -1`). [`say!`], [`put!`], [`esay!`] and
//! [`eput!`] print like `println!` and `print!` (stdout, stderr) but return
//! [`res<()>`](res), so `?` works. [`out()`] and [`outln()`] do the same for one
//! value. what a closed pipe does is set once with [`on_pipe()`]:
//! [`pipe::quiet`] (default) ends the program with status 0, [`pipe::error`]
//! returns an error. the macro names are placeholders.
//!
//! # more
//!
//! - errors: [`context`] adds a message to any error (`.ctx("reading config")?`),
//!   [`ensure!`] checks a condition, [`die!`] prints and exits, [`run()`] wraps `main`.
//! - files and paths: [`read_file()`], [`write_file()`], [`read_lines()`],
//!   [`open_input()`], [`list_dir()`], [`file_ext()`] and friends. errors name the path.
//! - process and env: [`args()`], [`arg()`], [`env_or()`], [`env_val()`], [`cwd()`],
//!   [`cmd()`], [`exit()`].
//! - short forms: [`int()`], [`float()`], [`word()`], [`s!`], [`join()`].
//!
//! # errors
//!
//! [`error`] holds a message. it does not implement `std::error::Error`,
//! because that would conflict with the blanket `From<E: std::error::Error>`
//! that makes `?` work on std errors. it converts into
//! `Box<dyn std::error::Error>` and works as the error of `fn main`.

#![allow(non_camel_case_types)]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::fmt;
use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;

use crate::prelude::*;

/// returns early with an [`error`] built from a format string.
///
/// ```
/// use tidify::prelude::*;
///
/// fn check(n: i32) -> res<i32> {
///     if n < 0 {
///         fail!("negative: {}", n);
///     }
///     ok(n)
/// }
/// assert_eq!(check(3).unwrap(), 3);
/// assert!(check(-1).is_err());
/// ```
#[macro_export]
macro_rules! fail {
    ($($a:tt)*) => {
        return $crate::prelude::err($crate::error(::std::format!($($a)*)))
    };
}

/// reads several tokens of different types from the global input.
///
/// with one type it returns the value itself, with more it returns a tuple.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let n = scan!(usize)?;
///     let (a, b) = scan!(i32, f64)?;
///     println!("{} {} {}", n, a, b);
///     ok(())
/// }
/// ```
#[macro_export]
macro_rules! scan {
    ($t:ty $(,)?) => {
        $crate::tok::<$t>()
    };
    ($($t:ty),+ $(,)?) => {
        (|| -> $crate::res<_> { $crate::prelude::ok(($($crate::tok::<$t>()?,)+)) })()
    };
}

/// implements [`val`] for types that implement `FromStr`.
///
/// the text is trimmed before parsing. the error type of `FromStr` must
/// implement `Display`.
///
/// ```
/// use tidify::prelude::*;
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

/// prints to stdout with a newline. returns [`res<()>`](res), so use `?`.
///
/// ```
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     say!("{} {}", 1, 2)?;
///     say!()?;
///     ok(())
/// }
/// ```
#[macro_export]
macro_rules! say {
    () => {
        $crate::__emit(false, ::std::format_args!(""), true)
    };
    ($($a:tt)*) => {
        $crate::__emit(false, ::std::format_args!($($a)*), true)
    };
}

/// prints to stdout without a newline. returns [`res<()>`](res).
///
/// ```
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     put!("{}", 1)?;
///     put!("\n")?;
///     ok(())
/// }
/// ```
#[macro_export]
macro_rules! put {
    ($($a:tt)*) => {
        $crate::__emit(false, ::std::format_args!($($a)*), false)
    };
}

/// prints to stderr with a newline. returns [`res<()>`](res).
///
/// ```
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     esay!("{}", "warning")?;
///     ok(())
/// }
/// ```
#[macro_export]
macro_rules! esay {
    () => {
        $crate::__emit(true, ::std::format_args!(""), true)
    };
    ($($a:tt)*) => {
        $crate::__emit(true, ::std::format_args!($($a)*), true)
    };
}

/// prints to stderr without a newline. returns [`res<()>`](res).
///
/// ```
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     eput!("{}", "warning\n")?;
///     ok(())
/// }
/// ```
#[macro_export]
macro_rules! eput {
    ($($a:tt)*) => {
        $crate::__emit(true, ::std::format_args!($($a)*), false)
    };
}

/// returns early with an [`error`] when the condition is false.
///
/// ```
/// use tidify::prelude::*;
///
/// fn half(n: i32) -> res<i32> {
///     ensure!(n % 2 == 0, "{} is odd", n);
///     ok(n / 2)
/// }
/// assert_eq!(half(4).unwrap(), 2);
/// assert!(half(3).is_err());
/// ```
#[macro_export]
macro_rules! ensure {
    ($c:expr, $($a:tt)*) => {
        if !($c) {
            $crate::fail!($($a)*);
        }
    };
}

/// prints `error: message` to stderr and exits with status 1.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// let n: i32 = parse("x").unwrap_or_else(|e| die!("bad number: {}", e));
/// ```
#[macro_export]
macro_rules! die {
    ($($a:tt)*) => {
        $crate::__die(::std::format!($($a)*))
    };
}

/// shorthand for `format!`.
///
/// ```
/// use tidify::prelude::*;
///
/// let name: string = s!("{}-{}", "a", 1);
/// assert_eq!(name, "a-1");
/// ```
#[macro_export]
macro_rules! s {
    ($($a:tt)*) => {
        ::std::format!($($a)*)
    };
}

/// everything most programs need, in one import: `use tidify::prelude::*;`.
///
/// it holds lowercase aliases for common std types and the whole public api.
/// the aliases live here and not at the crate root, so a plain
/// `use tidify::*;` cannot clash with names in your own code.
pub mod prelude {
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

    pub use crate::{
        all, append_file, arg, args, ask, cmd, context, copy_file, cwd, die, ensure, env_get,
        env_need, env_or, env_val, eput, error, esay, exists, exit, fail, file_ext, file_name,
        file_stem, float, input, int, is_dir, is_file, join, join_path, line, lines, lines_n,
        list_dir, make_dir, more, on_pipe, open_input, out, outln, pair, parent_dir, parse, peek,
        pipe, prompt, put, read_file, read_lines, remove, res, retry, retry_with, run, s, say,
        scan, split, text, tok, toks, val, val_from_str, word, write_file,
    };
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
        match s.trim().to_lowercase().as_str() {
            "y" | "yes" | "true" | "1" => ok(true),
            "n" | "no" | "false" | "0" => ok(false),
            x => err(error(format!("expected yes or no, got '{}'", __show(x)))),
        }
    }
}

/// reads whitespace separated items. errors name the item number.
impl<T: val> val for vec<T> {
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
/// use tidify::prelude::*;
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
/// use tidify::prelude::*;
///
/// assert_eq!(split::<i32>("1,2,3", ",").unwrap(), [1, 2, 3]);
/// assert!(split::<i32>("1,2,", ",").is_err());
/// ```
pub fn split<T: val>(s: &str, d: &str) -> res<vec<T>> {
    if d.is_empty() {
        fail!("empty separator");
    }
    s.split(d)
        .enumerate()
        .map(|(i, x)| item::<T>(i, x))
        .collect()
}

/// splits a string at the first separator and parses both sides.
///
/// ```
/// use tidify::prelude::*;
///
/// let (k, v): (string, i32) = pair("key=42", "=").unwrap();
/// assert_eq!((k.as_str(), v), ("key", 42));
/// ```
pub fn pair<A: val, B: val>(s: &str, d: &str) -> res<(A, B)> {
    if d.is_empty() {
        fail!("empty separator");
    }
    let (a, b) = match s.split_once(d) {
        some(x) => x,
        none => fail!("missing '{}' in '{}'", d, __show(s.trim())),
    };
    ok((A::from_text(a)?, B::from_text(b)?))
}

/// the unread part of the input: at most one line, plus a read position.
///
/// `live` is true while `buf` holds a line that is not fully used up.
/// `pos == 0` on a live line means nothing was read from it yet, so `line`
/// can return it untouched, spaces included.
struct Pending {
    buf: string,
    pos: usize,
    live: bool,
}

impl Pending {
    const fn new() -> Pending {
        Pending {
            buf: string::new(),
            pos: 0,
            live: false,
        }
    }

    /// loads the next line. returns false at the end of input.
    fn fill<R: BufRead>(&mut self, r: &mut R) -> res<bool> {
        self.buf.clear();
        self.pos = 0;
        self.live = false;
        if r.read_line(&mut self.buf)? == 0 {
            return ok(false);
        }
        while self.buf.ends_with('\n') || self.buf.ends_with('\r') {
            self.buf.pop();
        }
        self.live = true;
        ok(true)
    }

    /// finds the next token as a byte range in `buf`, loading lines as needed.
    /// nothing is consumed.
    fn next_tok<R: BufRead>(&mut self, r: &mut R) -> res<option<(usize, usize)>> {
        loop {
            if self.live {
                let rest = &self.buf[self.pos..];
                let start = self.buf.len() - rest.trim_start().len();
                if start < self.buf.len() {
                    let t = &self.buf[start..];
                    let len = t.find(char::is_whitespace).unwrap_or(t.len());
                    return ok(some((start, start + len)));
                }
            }
            if !self.fill(r)? {
                return ok(none);
            }
        }
    }

    fn tok<T: val, R: BufRead>(&mut self, r: &mut R) -> res<T> {
        match self.next_tok(r)? {
            some((a, b)) => {
                let v = T::from_text(&self.buf[a..b]);
                self.pos = b;
                v
            }
            none => fail!("end of input"),
        }
    }

    fn peek<T: val, R: BufRead>(&mut self, r: &mut R) -> res<T> {
        match self.next_tok(r)? {
            some((a, b)) => T::from_text(&self.buf[a..b]),
            none => fail!("end of input"),
        }
    }

    fn toks<T: val, R: BufRead>(&mut self, n: usize, r: &mut R) -> res<vec<T>> {
        let mut v = vec::with_capacity(n.min(4096));
        for _ in 0..n {
            v.push(self.tok::<T, R>(r)?);
        }
        ok(v)
    }

    fn all<T: val, R: BufRead>(&mut self, r: &mut R) -> res<vec<T>> {
        let mut v = vec::new();
        while let some((a, b)) = self.next_tok(r)? {
            let x = item::<T>(v.len(), &self.buf[a..b]);
            self.pos = b;
            v.push(x?);
        }
        ok(v)
    }

    fn more<R: BufRead>(&mut self, r: &mut R) -> res<bool> {
        ok(self.next_tok(r)?.is_some())
    }

    fn line<R: BufRead>(&mut self, r: &mut R) -> res<string> {
        if self.live {
            if self.pos == 0 {
                // untouched line: return it as is
                self.live = false;
                return ok(std::mem::take(&mut self.buf));
            }
            let s = self.buf[self.pos..].trim_start().to_string();
            if !s.is_empty() {
                self.live = false;
                self.pos = 0;
                self.buf.clear();
                return ok(s);
            }
        }
        if !self.fill(r)? {
            fail!("end of input");
        }
        self.live = false;
        ok(std::mem::take(&mut self.buf))
    }

    fn lines<R: BufRead>(&mut self, r: &mut R) -> res<vec<string>> {
        let mut v = vec::new();
        if self.live {
            if self.pos == 0 {
                v.push(std::mem::take(&mut self.buf));
            } else {
                let s = self.buf[self.pos..].trim_start().to_string();
                if !s.is_empty() {
                    v.push(s);
                }
            }
        }
        self.live = false;
        self.pos = 0;
        self.buf.clear();
        while self.fill(r)? {
            v.push(std::mem::take(&mut self.buf));
            self.live = false;
        }
        ok(v)
    }

    fn lines_n<R: BufRead>(&mut self, n: usize, r: &mut R) -> res<vec<string>> {
        let mut v = vec::with_capacity(n.min(4096));
        for _ in 0..n {
            v.push(self.line(r)?);
        }
        ok(v)
    }

    fn text<R: BufRead>(&mut self, r: &mut R) -> res<string> {
        ok(self.lines(r)?.join("\n"))
    }
}

/// reads from any [`BufRead`]: a file, a `Cursor`, a byte slice or stdin.
///
/// it has the same methods as the global functions, so code written against
/// stdin can be tested with in-memory text.
///
/// ```
/// use tidify::prelude::*;
///
/// let mut inp = input::new("name: ada lovelace\n1 2 3\n".as_bytes());
/// let label: string = inp.tok().unwrap();
/// let name = inp.line().unwrap();
/// let nums: vec<i32> = inp.all().unwrap();
/// assert_eq!((label.as_str(), name.as_str()), ("name:", "ada lovelace"));
/// assert_eq!(nums, [1, 2, 3]);
/// ```
pub struct input<R> {
    r: R,
    st: Pending,
}

impl<R: BufRead> input<R> {
    /// wraps a reader.
    pub fn new(r: R) -> input<R> {
        input {
            r,
            st: Pending::new(),
        }
    }

    /// reads the next whitespace separated token and parses it.
    /// a token that fails to parse is still consumed.
    pub fn tok<T: val>(&mut self) -> res<T> {
        self.st.tok(&mut self.r)
    }

    /// reads the next token as `i64`.
    pub fn int(&mut self) -> res<i64> {
        self.tok()
    }

    /// reads the next token as `f64`.
    pub fn float(&mut self) -> res<f64> {
        self.tok()
    }

    /// reads the next token as a `string`.
    pub fn word(&mut self) -> res<string> {
        self.tok()
    }

    /// parses the next token without consuming it.
    pub fn peek<T: val>(&mut self) -> res<T> {
        self.st.peek(&mut self.r)
    }

    /// reads `n` tokens.
    pub fn toks<T: val>(&mut self, n: usize) -> res<vec<T>> {
        self.st.toks(n, &mut self.r)
    }

    /// reads every remaining token. errors name the item number.
    pub fn all<T: val>(&mut self) -> res<vec<T>> {
        self.st.all(&mut self.r)
    }

    /// true if a token is left. blank lines are skipped, nothing is consumed.
    pub fn more(&mut self) -> res<bool> {
        self.st.more(&mut self.r)
    }

    /// reads the rest of the current line if part of it was read as tokens,
    /// otherwise the next full line. a line is returned as is, spaces included.
    pub fn line(&mut self) -> res<string> {
        self.st.line(&mut self.r)
    }

    /// reads every remaining line.
    pub fn lines(&mut self) -> res<vec<string>> {
        self.st.lines(&mut self.r)
    }

    /// reads exactly `n` lines.
    pub fn lines_n(&mut self, n: usize) -> res<vec<string>> {
        self.st.lines_n(n, &mut self.r)
    }

    /// reads all remaining input as one string, lines joined with `\n`.
    pub fn text(&mut self) -> res<string> {
        self.st.text(&mut self.r)
    }

    /// prints a prompt, then reads one line and parses it.
    pub fn ask<T: val>(&mut self, p: &str) -> res<T> {
        prompt(p)?;
        T::from_text(&self.line()?)
    }

    /// like [`ask`](input::ask), but asks again until the line parses.
    /// parse errors go to stderr. it stops with an error at the end of input.
    pub fn retry<T: val>(&mut self, p: &str) -> res<T> {
        self.retry_with(p, |_| ok(()))
    }

    /// like [`retry`](input::retry), with an extra check on the parsed value.
    /// the check returns an error with the message to show.
    pub fn retry_with<T: val, F: FnMut(&T) -> res<()>>(&mut self, p: &str, check: F) -> res<T> {
        retry_loop(p, || self.line(), check)
    }
}

fn retry_loop<T: val>(
    p: &str,
    mut next_line: impl FnMut() -> res<string>,
    mut check: impl FnMut(&T) -> res<()>,
) -> res<T> {
    loop {
        prompt(p)?;
        let l = next_line()?;
        match T::from_text(&l).and_then(|v| check(&v).map(|_| v)) {
            ok(v) => return ok(v),
            err(e) => {
                let _ = writeln!(io::stderr(), "{}", e);
            }
        }
    }
}

static STATE: Mutex<Pending> = Mutex::new(Pending::new());

/// runs `f` on the shared buffer with stdin locked for this call only.
fn with<T>(f: impl FnOnce(&mut Pending, &mut io::StdinLock<'static>) -> res<T>) -> res<T> {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = io::stdin().lock();
    f(&mut g, &mut r)
}

/// reads the next token from stdin and parses it.
/// a token that fails to parse is still consumed.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let n: usize = tok()?;
///     println!("{}", n);
///     ok(())
/// }
/// ```
pub fn tok<T: val>() -> res<T> {
    with(|s, r| s.tok(r))
}

/// parses the next token from stdin without consuming it.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     if peek::<i32>().is_ok() {
///         let n: i32 = tok()?;
///         println!("{}", n);
///     }
///     ok(())
/// }
/// ```
pub fn peek<T: val>() -> res<T> {
    with(|s, r| s.peek(r))
}

/// reads `n` tokens from stdin.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let n: usize = tok()?;
///     let v: vec<i64> = toks(n)?;
///     println!("{}", v.iter().sum::<i64>());
///     ok(())
/// }
/// ```
pub fn toks<T: val>(n: usize) -> res<vec<T>> {
    with(|s, r| s.toks(n, r))
}

/// reads every remaining token from stdin.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let v: vec<i64> = all()?;
///     println!("{}", v.len());
///     ok(())
/// }
/// ```
pub fn all<T: val>() -> res<vec<T>> {
    with(|s, r| s.all(r))
}

/// true if a token is left on stdin. blank lines are skipped, nothing is consumed.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     while more()? {
///         let n: i32 = tok()?;
///         println!("{}", n);
///     }
///     ok(())
/// }
/// ```
pub fn more() -> res<bool> {
    with(|s, r| s.more(r))
}

/// reads the rest of the current line if part of it was read as tokens,
/// otherwise the next full line. a line is returned as is, spaces included.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let text = line()?;
///     println!("{}", text);
///     ok(())
/// }
/// ```
pub fn line() -> res<string> {
    with(|s, r| s.line(r))
}

/// reads every remaining line from stdin.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     for l in lines()? {
///         println!("{}", l);
///     }
///     ok(())
/// }
/// ```
pub fn lines() -> res<vec<string>> {
    with(|s, r| s.lines(r))
}

/// reads exactly `n` lines from stdin.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let n: usize = tok()?;
///     let rows = lines_n(n)?;
///     println!("{}", rows.len());
///     ok(())
/// }
/// ```
pub fn lines_n(n: usize) -> res<vec<string>> {
    with(|s, r| s.lines_n(n, r))
}

/// reads all remaining stdin as one string, lines joined with `\n`.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let all_text = text()?;
///     println!("{}", all_text.len());
///     ok(())
/// }
/// ```
pub fn text() -> res<string> {
    with(|s, r| s.text(r))
}

/// what `out` and `outln` do when the reader of a pipe has gone away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum pipe {
    /// end the program with status 0 and print nothing. this is the default.
    quiet,
    /// return an [`error`] with the message `broken pipe`.
    error,
}

static PIPE: AtomicU8 = AtomicU8::new(0);

/// sets what a closed pipe does for the print macros, [`out()`], [`outln()`] and
/// [`prompt()`]. the setting is global.
///
/// ```
/// use tidify::prelude::*;
///
/// on_pipe(pipe::error);
/// on_pipe(pipe::quiet);
/// ```
pub fn on_pipe(mode: pipe) {
    PIPE.store(
        match mode {
            pipe::quiet => 0,
            pipe::error => 1,
        },
        Ordering::Relaxed,
    );
}

fn is_closed(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::BrokenPipe
}

fn write_all_to(w: &mut dyn Write, a: fmt::Arguments<'_>, nl: bool, flush: bool) -> io::Result<()> {
    w.write_fmt(a)?;
    if nl {
        w.write_all(b"\n")?;
    }
    if flush {
        w.flush()?;
    }
    ok(())
}

fn finish(r: io::Result<()>) -> res<()> {
    match r {
        ok(()) => ok(()),
        err(e) if is_closed(&e) => {
            if PIPE.load(Ordering::Relaxed) == 0 {
                std::process::exit(0);
            }
            fail!("broken pipe")
        }
        err(e) => err(e.into()),
    }
}

/// backs the print macros, not public api.
#[doc(hidden)]
pub fn __emit(to_err: bool, a: fmt::Arguments<'_>, nl: bool) -> res<()> {
    if to_err {
        finish(write_all_to(&mut io::stderr().lock(), a, nl, false))
    } else {
        finish(write_all_to(&mut io::stdout().lock(), a, nl, false))
    }
}

/// backs [`die!`], not public api.
#[doc(hidden)]
pub fn __die(m: string) -> ! {
    let _ = writeln!(io::stderr(), "error: {}", m);
    std::process::exit(1)
}

/// prints a value to stdout without a newline. see [`on_pipe()`] for a closed pipe.
///
/// ```
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     out("total: ")?;
///     outln(42)?;
///     ok(())
/// }
/// ```
pub fn out<T: fmt::Display>(x: T) -> res<()> {
    __emit(false, format_args!("{}", x), false)
}

/// prints a value to stdout with a newline. see [`on_pipe()`] for a closed pipe.
///
/// ```
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     for i in 0..3 {
///         outln(i)?;
///     }
///     ok(())
/// }
/// ```
pub fn outln<T: fmt::Display>(x: T) -> res<()> {
    __emit(false, format_args!("{}", x), true)
}

/// writes a prompt to stdout and flushes it.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// prompt("name: ").unwrap();
/// ```
pub fn prompt(p: &str) -> res<()> {
    finish(write_all_to(
        &mut io::stdout().lock(),
        format_args!("{}", p),
        false,
        true,
    ))
}

/// prints a prompt, then reads one line from stdin and parses it.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let age: u32 = ask("age: ")?;
///     println!("{}", age);
///     ok(())
/// }
/// ```
pub fn ask<T: val>(p: &str) -> res<T> {
    prompt(p)?;
    T::from_text(&line()?)
}

/// like [`ask`], but asks again until the line parses.
/// parse errors go to stderr. it stops with an error at the end of input.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let age: u32 = retry("age: ")?;
///     println!("{}", age);
///     ok(())
/// }
/// ```
pub fn retry<T: val>(p: &str) -> res<T> {
    retry_with(p, |_| ok(()))
}

/// like [`retry`], with an extra check on the parsed value.
/// the check returns an error with the message to show.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let age: i32 = retry_with("age: ", |n| {
///         if *n < 0 {
///             fail!("age cannot be negative");
///         }
///         ok(())
///     })?;
///     println!("{}", age);
///     ok(())
/// }
/// ```
pub fn retry_with<T: val, F: FnMut(&T) -> res<()>>(p: &str, check: F) -> res<T> {
    retry_loop(p, line, check)
}

/// reads the next token from stdin as `i64`.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let n = int()?;
///     say!("{}", n * 2)
/// }
/// ```
pub fn int() -> res<i64> {
    tok()
}

/// reads the next token from stdin as `f64`.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let x = float()?;
///     say!("{}", x / 2.0)
/// }
/// ```
pub fn float() -> res<f64> {
    tok()
}

/// reads the next token from stdin as a `string`.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let name = word()?;
///     say!("hi {}", name)
/// }
/// ```
pub fn word() -> res<string> {
    tok()
}

/// joins items with a separator, for printing lists.
///
/// ```
/// use tidify::prelude::*;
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
        r.push_str(&x.to_string());
    }
    r
}

/// adds a message in front of an error, on a `result` or an `option`.
/// the new error reads `message: original`. on an `option`, `none` becomes
/// an error with just the message.
///
/// ```
/// use tidify::prelude::*;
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
/// use it as the body of `main` for a cleaner message than `Error: ...`.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() {
///     run(|| {
///         let n: i32 = tok()?;
///         say!("{}", n)
///     })
/// }
/// ```
pub fn run<F: FnOnce() -> res<()>>(f: F) {
    if let err(e) = f() {
        __die(e.0);
    }
}

fn io_fail<T>(what: &str, p: &path, e: io::Error) -> res<T> {
    err(error(format!("cannot {} '{}': {}", what, p.display(), e)))
}

/// reads a whole file as text. errors name the path.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let t = read_file("notes.txt")?;
///     say!("{}", t.len())
/// }
/// ```
pub fn read_file<P: AsRef<path>>(p: P) -> res<string> {
    let p = p.as_ref();
    std::fs::read_to_string(p).or_else(|e| io_fail("read", p, e))
}

/// reads a file as lines, line endings removed.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     for l in read_lines("notes.txt")? {
///         say!("{}", l)?;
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
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let mut inp = open_input("data.txt")?;
///     let n: usize = inp.tok()?;
///     let v: vec<i32> = inp.toks(n)?;
///     say!("{}", v.len())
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
/// use tidify::prelude::*;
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
/// use tidify::prelude::*;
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
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     for f in list_dir(".")? {
///         say!("{}", f.display())?;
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
/// use tidify::prelude::*;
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
/// use tidify::prelude::*;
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
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     copy_file("a.txt", "b.txt")
/// }
/// ```
pub fn copy_file<A: AsRef<path>, B: AsRef<path>>(from: A, to: B) -> res<()> {
    let from = from.as_ref();
    std::fs::copy(from, to.as_ref())
        .map(|_| ())
        .or_else(|e| io_fail("copy", from, e))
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
/// use tidify::prelude::*;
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
/// use tidify::prelude::*;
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
/// use tidify::prelude::*;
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
/// use tidify::prelude::*;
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
/// use tidify::prelude::*;
///
/// assert_eq!(join_path("a", "b.txt"), pathbuf::from("a").join("b.txt"));
/// ```
pub fn join_path<A: AsRef<path>, B: AsRef<path>>(a: A, b: B) -> pathbuf {
    a.as_ref().join(b.as_ref())
}

/// the program arguments, without the program name.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     say!("{}", args().len())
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
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let n: u32 = arg(1)?;
///     say!("{}", n)
/// }
/// ```
pub fn arg<T: val>(n: usize) -> res<T> {
    if n == 0 {
        fail!("arguments start at 1");
    }
    match std::env::args_os().nth(n) {
        some(a) => T::from_text(&a.to_string_lossy()).ctx_with(|| format!("argument {}", n)),
        none => fail!("missing argument {}", n),
    }
}

/// reads an environment variable. `none` if it is missing or not valid unicode.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// if let some(h) = env_get("HOME") {
///     println!("{}", h);
/// }
/// ```
pub fn env_get(name: &str) -> option<string> {
    std::env::var(name).ok()
}

/// reads an environment variable, or returns a default.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// let host = env_or("HOST", "localhost");
/// ```
pub fn env_or(name: &str, default: &str) -> string {
    env_get(name).unwrap_or_else(|| default.to_string())
}

/// reads an environment variable. a missing one is an error naming it.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let key = env_need("API_KEY")?;
///     say!("{}", key.len())
/// }
/// ```
pub fn env_need(name: &str) -> res<string> {
    match std::env::var(name) {
        ok(v) => ok(v),
        err(std::env::VarError::NotPresent) => fail!("missing env var '{}'", name),
        err(std::env::VarError::NotUnicode(_)) => {
            fail!("env var '{}' is not valid unicode", name)
        }
    }
}

/// reads an environment variable and parses it.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let port: u16 = env_val("PORT")?;
///     say!("{}", port)
/// }
/// ```
pub fn env_val<T: val>(name: &str) -> res<T> {
    T::from_text(&env_need(name)?).ctx_with(|| format!("env var '{}'", name))
}

/// the current working folder.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     say!("{}", cwd()?.display())
/// }
/// ```
pub fn cwd() -> res<pathbuf> {
    ok(std::env::current_dir()?)
}

/// ends the program with a status code.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// exit(2);
/// ```
pub fn exit(code: i32) -> ! {
    std::process::exit(code)
}

/// runs a program and returns its stdout without the trailing newline.
/// a failed start or a non zero status is an error, with stderr as the message.
///
/// ```no_run
/// use tidify::prelude::*;
///
/// fn main() -> res<()> {
///     let v = cmd("git", &["rev-parse", "HEAD"])?;
///     say!("{}", v)
/// }
/// ```
pub fn cmd(program: &str, args: &[&str]) -> res<string> {
    let o = match std::process::Command::new(program).args(args).output() {
        ok(o) => o,
        err(e) => fail!("cannot run '{}': {}", program, e),
    };
    if !o.status.success() {
        let se = string::from_utf8_lossy(&o.stderr);
        let se = se.trim();
        if se.is_empty() {
            fail!("'{}' failed: {}", program, o.status);
        }
        fail!("'{}' failed: {}", program, se);
    }
    ok(string::from_utf8_lossy(&o.stdout).trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::Instant;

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
        assert_eq!(inp(" \nx\n").ask::<char>("").unwrap(), ' ');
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
    fn pairs() {
        let (k, v): (string, i32) = pair("key=42", "=").unwrap();
        assert_eq!((k.as_str(), v), ("key", 42));
        let (a, b): (i32, f64) = pair("1 : 2.5", ":").unwrap();
        assert_eq!((a, b), (1, 2.5));
        assert!(pair::<i32, i32>("12", "=").is_err());
        assert!(pair::<i32, i32>("a=1", "=").is_err());
        assert!(pair::<i32, i32>("1=2", "").is_err());
        let (x, y): (string, string) = pair("a=b=c", "=").unwrap();
        assert_eq!((x.as_str(), y.as_str()), ("a", "b=c"));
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
        let mut i = inp("é ü\nñ");
        assert_eq!(i.tok::<string>().unwrap(), "é");
        assert_eq!(i.line().unwrap(), "ü");
        assert_eq!(i.tok::<string>().unwrap(), "ñ");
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
    fn fail_macro() {
        fn boom(n: i32) -> res<i32> {
            if n > 0 {
                fail!("bad {}", n);
            }
            ok(n)
        }
        assert_eq!(msg(boom(3)), "bad 3");
        assert_eq!(boom(0).unwrap(), 0);
    }

    #[test]
    fn scan_types() {
        let _one: fn() -> res<i32> = || scan!(i32);
        let _one_comma: fn() -> res<i32> = || scan!(i32,);
        let _two: fn() -> res<(i32, string)> = || scan!(i32, string);
        let _three: fn() -> res<(u8, u8, f64)> = || scan!(u8, u8, f64,);
    }

    #[test]
    fn aliases_do_not_break_std() {
        let v: vec<i32> = vec![1, 2];
        let o: option<i32> = some(1);
        let r: result<i32, string> = ok(2);
        let mut m: hashmap<string, i32> = hashmap::new();
        m.insert(string::from("a"), 1);
        assert_eq!(v.len() + m.len(), 3);
        assert_eq!(o, some(1));
        assert_eq!(r, ok(2));
        assert_eq!(none::<i32>, None);
    }

    #[test]
    fn tokens_and_lines() {
        let mut i = inp("3 4\nrest of it\n\nlast");
        assert_eq!(i.tok::<string>().unwrap(), "3");
        assert_eq!(i.tok::<string>().unwrap(), "4");
        assert_eq!(i.line().unwrap(), "rest of it");
        assert_eq!(i.line().unwrap(), "");
        assert_eq!(i.line().unwrap(), "last");
        assert!(i.line().is_err());
        assert!(i.tok::<string>().is_err());
    }

    #[test]
    fn typed_tokens() {
        let mut i = inp("5 -2 3.5 yes x\n");
        assert_eq!(i.tok::<u8>().unwrap(), 5);
        assert_eq!(i.tok::<i32>().unwrap(), -2);
        assert_eq!(i.tok::<f64>().unwrap(), 3.5);
        assert!(i.tok::<bool>().unwrap());
        assert_eq!(i.tok::<char>().unwrap(), 'x');
        assert_eq!(msg(i.tok::<i32>()), "end of input");
    }

    #[test]
    fn line_after_partial_token_line() {
        let mut i = inp("name: John Smith\nnext\n");
        assert_eq!(i.tok::<string>().unwrap(), "name:");
        assert_eq!(i.line().unwrap(), "John Smith");
        assert_eq!(i.line().unwrap(), "next");
    }

    #[test]
    fn fresh_line_keeps_spaces() {
        let mut i = inp("  a b  \n   \n");
        assert_eq!(i.line().unwrap(), "  a b  ");
        assert_eq!(i.line().unwrap(), "   ");
    }

    #[test]
    fn more_then_line_keeps_spaces() {
        let mut i = inp("\n  hello world  \nnext");
        assert!(i.more().unwrap());
        assert_eq!(i.line().unwrap(), "  hello world  ");
        assert_eq!(i.line().unwrap(), "next");
        let mut i = inp("  a b\n");
        assert!(i.more().unwrap());
        assert_eq!(i.lines().unwrap(), vec!["  a b"]);
    }

    #[test]
    fn peek_does_not_consume() {
        let mut i = inp("  7 8\n");
        assert_eq!(i.peek::<i32>().unwrap(), 7);
        assert_eq!(i.peek::<i32>().unwrap(), 7);
        assert_eq!(i.tok::<i32>().unwrap(), 7);
        assert_eq!(i.peek::<string>().unwrap(), "8");
        assert_eq!(i.tok::<i32>().unwrap(), 8);
        assert_eq!(msg(i.peek::<i32>()), "end of input");
        let mut i = inp("  x y\n");
        assert_eq!(i.peek::<string>().unwrap(), "x");
        assert_eq!(i.line().unwrap(), "  x y");
    }

    #[test]
    fn failed_token_is_consumed() {
        let mut i = inp("x 5\n");
        assert!(i.tok::<i32>().is_err());
        assert_eq!(i.tok::<i32>().unwrap(), 5);
        let mut i = inp("x 5\n");
        assert!(i.peek::<i32>().is_err());
        assert!(i.peek::<i32>().is_err());
        assert_eq!(i.peek::<string>().unwrap(), "x");
    }

    #[test]
    fn crlf_and_missing_final_newline() {
        let mut i = inp("a b\r\nc\r\nlast");
        assert_eq!(i.tok::<string>().unwrap(), "a");
        assert_eq!(i.tok::<string>().unwrap(), "b");
        assert_eq!(i.tok::<string>().unwrap(), "c");
        assert_eq!(i.line().unwrap(), "last");
        assert!(i.line().is_err());
    }

    #[test]
    fn tokens_skip_blank_lines() {
        let mut i = inp("\n\n  \n 5\n");
        assert_eq!(i.tok::<i32>().unwrap(), 5);
        assert!(i.tok::<i32>().is_err());
    }

    #[test]
    fn empty_input() {
        let mut i = inp("");
        assert!(i.tok::<string>().is_err());
        assert!(i.line().is_err());
        assert!(i.lines().unwrap().is_empty());
        assert!(i.all::<i32>().unwrap().is_empty());
        assert!(!i.more().unwrap());
        assert_eq!(i.text().unwrap(), "");
    }

    #[test]
    fn lines_collects_rest() {
        let mut i = inp("x y\nz\n\nw\n");
        assert_eq!(i.tok::<string>().unwrap(), "x");
        assert_eq!(i.lines().unwrap(), vec!["y", "z", "", "w"]);
        assert!(i.lines().unwrap().is_empty());
    }

    #[test]
    fn lines_n_and_text() {
        let mut i = inp("a\nb\nc\nd");
        assert_eq!(i.lines_n(2).unwrap(), vec!["a", "b"]);
        assert_eq!(i.text().unwrap(), "c\nd");
        let mut i = inp("a\nb");
        assert!(i.lines_n(3).is_err());
    }

    #[test]
    fn toks_reads_n() {
        let mut i = inp("1 2\n3 4");
        assert_eq!(i.toks::<i32>(3).unwrap(), vec![1, 2, 3]);
        assert!(i.toks::<i32>(2).is_err());
        let mut i = inp("");
        assert!(i.toks::<i32>(0).unwrap().is_empty());
    }

    #[test]
    fn all_collects_rest() {
        let mut i = inp("1 2\n3\n\n4 5");
        assert_eq!(i.tok::<i32>().unwrap(), 1);
        assert_eq!(i.all::<i32>().unwrap(), vec![2, 3, 4, 5]);
        let mut i = inp("1 x\n");
        assert!(msg(i.all::<i32>()).contains("item 2"));
    }

    #[test]
    fn more_reads_ahead() {
        let mut i = inp("  \n\n 5\n");
        assert!(i.more().unwrap());
        assert_eq!(i.tok::<i32>().unwrap(), 5);
        assert!(!i.more().unwrap());
    }

    #[test]
    fn invalid_utf8_is_an_error() {
        let mut i = inp(vec![0xff, 0xfe, b'\n']);
        assert!(i.line().is_err());
    }

    #[test]
    fn ask_and_retry() {
        assert_eq!(inp("42\n").ask::<i32>("? ").unwrap(), 42);
        assert_eq!(inp("abc\n 8 \n").retry::<i32>("? ").unwrap(), 8);
        assert_eq!(msg(inp("abc\n").retry::<i32>("? ")), "end of input");
    }

    #[test]
    fn retry_with_check() {
        let mut calls = 0;
        let n: i32 = inp("abc\n-5\n7\n")
            .retry_with("n: ", |n| {
                calls += 1;
                if *n < 0 {
                    fail!("negative");
                }
                ok(())
            })
            .unwrap();
        assert_eq!(n, 7);
        assert_eq!(calls, 2);
    }

    #[test]
    fn long_line_is_linear() {
        let text = "1 ".repeat(300_000);
        let t = Instant::now();
        let v = inp(text.as_str()).all::<u32>().unwrap();
        assert_eq!(v.len(), 300_000);
        let v = inp(text.as_str()).toks::<u32>(300_000).unwrap();
        assert_eq!(v.len(), 300_000);
        assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    }
}
