# TIDIFY

Tidy Input Handling for Rust.

## About

read numbers, words and lines from stdin with one call each. no setup, no boilerplate, and every error is a plain message.

- `scan`, `int`, `flt`, `str`, `chr` read the first value on a line
- `rescan`, `reint`, `reflt`, `restr`, `rechr` prompt and ask again
- `scanln`, `scanlns`, `scantxt` read one line, all lines or all text
- `scanrow` reads one line into a `vec`, set or queue
- `scanmap` reads `key value` lines into a `hashmap` or `btreemap`
- `out!`, `outln!`, `errln!` that never panic on a closed pipe (`./prog | head -1`), and are fast inside `run`
- `parse`, `split`, `join` for strings, `val_from_str!` for your own types
- `throw!`, `run`, `.ctx`, `.ctx_with` for errors
- file, folder and path helpers, including `copy_dir`, `move_dir` and `mv`
- `args`, `arg`, `env_get!`, `cwd`, `cmd`, `exit` for process and env
- `input` reads from any `BufRead`, so your code can be tested with plain text
- lowercase aliases for common std types in `import` (`vec`, `string`, `ok`, `err`, ...)
- no dependencies, no unsafe code

## Installation

```
cargo add tidify
```

minimum rust version: 1.70.

## Usage

```rust
use tidify::import::*;

fn app() -> res<()> {
    let n = int()?;
    let nums: vec<i64> = parse(&scanln()?)?;
    let name = restr("name: ")?;
    outln!("{} {} {}", n, nums.iter().sum::<i64>(), name);
    ok(())
}

fn main() {
    run(app)
}
```

pick the type with `scan`:

```rust
let port: u16 = scan()?;
```

environment values, with or without a fallback:

```rust
let host = env_get!("HOST", "localhost")?;
let key = env_get!("API_KEY")?; // error if missing
```

test with plain text instead of stdin:

```rust
let mut inp = input::new("3 4\n".as_bytes());
assert_eq!(inp.int()?, 3); // the 4 is thrown away
```

rules worth knowing:

- inside `run`, output to a pipe or file is written in large blocks. use `out!` and `outln!` there, not std `print!` or `println!`, and use `exit`, not `std::process::exit`.
- `scan`, `int`, `flt`, `str` and `chr` take the first value on a line and drop the rest. blank lines are skipped. `scan::<vec<_>>` takes the whole line.
- the `re` forms ask again on a bad or blank line.
- for several values on one line, use `parse(&scanln()?)`.
- `error` does not implement `std::error::Error`. it converts into `Box<dyn Error>` and works as the error of `fn main`.

## Credits

- author: ryzkeos
- created: 2026-12-12
- license: MIT or Apache-2.0, at your option

## Version history

- v0.1: first release
- v0.2: pipe safe output, `say!` macros, error helpers, file and path helpers, process and env helpers
- v0.3: shorter names, one value per line for scans, `scanmap`, `scanrow`, faster output, `copy_dir`, `move_dir`, `move_file`. minimum rust is 1.70. breaks code written for v0.2
- v0.3.1: fixed prompts from `print!` and `out!` not showing before input is read
- v0.3.2: fixed `copy_file` emptying a file copied onto itself
- v0.3.3: fixed `println!` output showing before earlier `outln!` output when piped
- v0.3.4: fixed `scan` returning only the first item for a `vec`
- v0.3.5: fixed files starting with a BOM failing to parse
- v0.3.6: shorter names: `read`, `write`, `append`, `ls`, `mkdir`, `rm`, `cp`, `mv`. the old names are gone
- v0.3.7: `out!` and `outln!` are fast again inside `run`. do not mix them with `print!` or `println!` there
