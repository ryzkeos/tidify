# tidify

tiny, forgiving input reading for rust.

## About

read numbers, words and lines from stdin with one call each. no setup, no boilerplate, and every error is a plain message.

- `tok`, `toks`, `all`, `line`, `lines`, `text`, `more`, `peek` for reading
- `ask`, `retry`, `retry_with` for prompts
- `parse`, `split`, `pair` for strings you already have
- `say!`, `put!`, `esay!`, `eput!`, `out`, `outln` print and return `res<()>`, so `?` works and a closed pipe (`./prog | head -1`) never panics
- `ctx`, `ensure!`, `die!`, `run` for errors
- `read_file`, `write_file`, `read_lines`, `open_input`, `list_dir`, `file_ext` and more for files and paths
- `args`, `arg`, `env_or`, `env_val`, `cwd`, `cmd`, `exit` for process and env
- `int`, `float`, `word`, `s!`, `join` as short forms
- `input` reads from any `BufRead`, so your code can be tested with plain text
- lowercase aliases for common std types in `prelude` (`vec`, `string`, `ok`, `err`, ...)
- no dependencies, no unsafe code

## Installation

```
cargo add tidify
```

minimum rust version: 1.63.

## Usage

```rust
use tidify::prelude::*;

fn main() -> res<()> {
    let n: usize = tok()?;
    let nums: vec<i64> = toks(n)?;
    let name = ask::<string>("name: ")?;
    println!("{} {}", nums.iter().sum::<i64>(), name);
    ok(())
}
```

read several values at once:

```rust
let (a, b) = scan!(i32, f64)?;
```

test with plain text instead of stdin:

```rust
let mut inp = input::new("3\n1 2 3\n".as_bytes());
let n: usize = inp.tok()?;
let nums: vec<i32> = inp.toks(n)?;
```

add your own types:

```rust
val_from_str!(std::net::IpAddr); // any type with FromStr
```

printing, errors, files, env:

```rust
use tidify::prelude::*;

fn app() -> res<()> {
    let path: string = arg(1)?;
    let port: u16 = env_val("PORT")?;
    let rows = read_lines(&path).ctx("loading rows")?;
    ensure!(!rows.is_empty(), "{} is empty", path);
    say!("{} rows, port {}", rows.len(), port)?;
    say!("{}", join(&rows, ", "))
}

fn main() {
    run(app) // prints `error: message` and exits with 1
}
```

a closed pipe ends the program quietly by default. `on_pipe(pipe::error)` makes the print calls return an error instead. macro and function names are placeholders and may change.

rules worth knowing:

- tokens are split on any whitespace, across lines.
- `line` returns the rest of the current line if tokens were already read from it, otherwise the next full line.
- a token that fails to parse is still consumed. use `peek` to look first.
- `error` does not implement `std::error::Error`. it converts into `Box<dyn Error>` and works as the error of `fn main`.

## Credits

- author: ryzkeos
- created: 2026-12-12
- license: MIT or Apache-2.0, at your option

## Version history

- v0.1: first release
- v0.2: pipe safe output: `out`, `outln`, `on_pipe`
- v0.2.1: `say!` family, error helpers, files and paths, process and env, short forms; removed the `println!` replacements
- v0.2.2: author and repository moved to ryzkeos
