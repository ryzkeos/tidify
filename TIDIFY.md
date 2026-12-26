# TIDIFY (Rust Crate to Simplify the Syntaxes).
### Created By: John Ruenz - Keos under Arkeos Legacies.

For Tidify 0.3.0, start every program with `use tidify::import::*;`. It needs Rust 1.70 or newer. Most lines below go inside a function that returns `res<()>`.

## Starter

```rust
use tidify::import::*;

fn app() -> res<()> {
    let n = int()?;
    outln!("{n}");
    ok(())
}

fn main() {
    run(app)
}
```

## Reading input

A **value** is one piece of text separated by spaces. The line `10 20 hello` has three values.

The scans below take **only the first value on a line**. The rest of that line is thrown away and nothing is kept for later. Empty lines are skipped.

**`scan`** converts the value to the type on the left.

```rust
let n: u8 = scan()?;
```

**`int`**, **`flt`**, **`str`** and **`chr`** do the same, so you do not write the type.

| name | gives | rust type |
| --- | --- | --- |
| `int` | whole number | `i64` |
| `flt` | decimal | `f64` |
| `str` | one word | `string` |
| `chr` | one character | `char` |

```rust
let n = int()?;
let x = flt()?;
let w = str()?;
let c = chr()?;
```

With the line `10 20`, `int()` gives only 10. The next call reads the next line.

**`scanln`** reads one whole line, spaces included. Use it for full names.

```rust
let full = scanln()?;
```

**`scanlns`** reads all lines left, as a list. **`scantxt`** reads everything left as one long text. When typing by hand, press ctrl+d to end (ctrl+z then enter on Windows).

```rust
let rows = scanlns()?;
let t = scantxt()?;
```

**`scanrow`** reads **all values on one line** into a list. The type on the left picks the kind of list. An empty line gives an empty list.

```rust
let nums: vec<i64> = scanrow()?;
let unique: hashset<i64> = scanrow()?;
let sorted: btreeset<i64> = scanrow()?;
let queue: vecdeque<i64> = scanrow()?;
```

**`scanmap`** reads `key value` lines into a `hashmap` or `btreemap`. You give the number of lines. Only the first two values of a line are used, empty lines are skipped, and a repeated key keeps the last value.

```rust
let ages: hashmap<string, u32> = scanmap(2)?;
let ranked: btreemap<string, u32> = scanmap(2)?;
```

With the lines `ana 20` and `ben 31`, `ages["ana"]` is 20.

**`input::new`** reads from something other than the keyboard, such as text inside your code. This is useful for testing.

```rust
let mut i = input::new("1 2".as_bytes());
let a = i.int()?;
```

**`open_input`** does the same with a file, one line at a time.

```rust
let mut f = open_input("data.txt")?;
let n = f.int()?;
```

`input` and `open_input` have the same scans, such as `i.scanln()?`.

## Prompts

A prompt is the question shown before the user types, such as `age:`.

These show the question and read the first value of the answer. On a wrong or empty answer, they show the problem and ask again. They stop with an error only when input ends.

| name | asks for |
| --- | --- |
| `rescan` | the type on the left |
| `reint` | whole number |
| `reflt` | decimal |
| `restr` | one word |
| `rechr` | one character |

```rust
let age: u32 = rescan("age: ")?;
let n = reint("number: ")?;
let price = reflt("price: ")?;
let name = restr("name: ")?;
let c = rechr("letter: ")?;
```

`restr` gives one word only. For a full name, print the question and use `scanln`.

```rust
outln!("full name:");
let full = scanln()?;
```

## Text parsing

**Parsing** means turning text you already have into a value. These do not read from the keyboard.

**`parse`** turns one whole text into a value. `"42"` becomes the number 42.

```rust
let n: i32 = parse("42")?;
```

**`split`** cuts text at a mark and converts each part. `"1,2,3"` becomes a list of three numbers.

```rust
let v: vec<i32> = split("1,2,3", ",")?;
```

**`join`** is the opposite of `split`. It glues list items into one text, with your mark between them. This gives `1, 2, 3`.

```rust
let s = join(&[1, 2, 3], ", ");
```

**`val`** is the rule that says a type can be read from text. Numbers, text and `bool` already have it. **`val_from_str!`** gives it to another type that Rust can already convert from text (`FromStr`), so `scan` and `parse` work with it.

```rust
struct id(u32);

impl std::str::FromStr for id {
    type Err = std::num::ParseIntError;
    fn from_str(s: &str) -> Result<id, Self::Err> {
        s.parse().map(id)
    }
}

val_from_str!(id);
```

## Printing

The screen has two outputs: **normal output** for results, and **error output** for warnings. They can be saved separately.

| name | same as rust | what it does |
| --- | --- | --- |
| `out!` | `print!` | prints and stays on the line |
| `outln!` | `println!` | prints and moves to a new line |
| `errln!` | `eprintln!` | prints a line to error output |

```rust
out!("hello ");
outln!("world");
errln!("warning: low space");
```

No `?` is needed. If you send output to another program, as in `./app | head -1`, and it stops reading early, your program ends silently.

**Fast output:** inside `run`, output sent to a file or another program is written in large blocks. On the screen, lines still show right away. Inside `run`, do not mix these with Rust `print!`.

## Errors

An error is a message that says what went wrong. The `?` mark means: if this failed, leave the function now and pass the error up.

**`res<T>`** is the answer type of a function that can fail. It holds either `ok(value)` or `err(error)`. `res<()>` means success gives no value.

```rust
fn check() -> res<()> {
    ok(())
}
```

**`error`** is the error itself. It holds only a text message. `err` wraps it as a failed answer.

```rust
let e = error("bad input".to_string());
let failed: res<()> = err(e);
```

**`throw!`** stops the current function and returns your message as an error.

```rust
let n = int()?;
if n < 0 {
    throw!("negative: {n}");
}
```

**`run`** goes in `main`. It runs your function, and if it fails, prints `error: message` and exits with code 1.

```rust
fn main() {
    run(app)
}
```

**`.ctx`** adds your own note in front of an error, so you know where it happened. The result reads `reading age: cannot parse ...`. **`.ctx_with`** builds the note only when there is an error.

```rust
let a = parse::<u32>("x").ctx("reading age")?;
let b = parse::<u32>("x").ctx_with(|| format!("row {}", 5))?;
```

## Files

If a file action fails, the error message names the path.

**`read_file`** gives the whole file as one text. **`read_lines`** gives it as a list, one item per line.

```rust
let t = read_file("a.txt")?;
let v = read_lines("a.txt")?;
```

**`write_file`** replaces everything in the file, and creates it if missing. **`append_file`** keeps the old content and adds to the end.

```rust
write_file("a.txt", "hi\n")?;
append_file("a.txt", "more\n")?;
```

**`copy_file`** makes a copy. **`move_file`** moves or renames a file, and replaces a file that is already there.

```rust
copy_file("a.txt", "b.txt")?;
move_file("b.txt", "c.txt")?;
```

**`remove`** deletes a file, or a folder **with everything inside it**, with no undo.

```rust
remove("c.txt")?;
```

**`make_dir`** creates a folder and any missing parent folders. **`list_dir`** gives what is inside a folder, sorted.

```rust
make_dir("out/logs")?;
let items = list_dir(".")?;
```

**`copy_dir`** copies a folder with everything inside. Files with the same name are replaced. A link to another folder stops it with an error. **`move_dir`** moves or renames a folder. When moving to another drive, the new folder must not exist yet.

```rust
copy_dir("out", "backup")?;
move_dir("backup", "old_backup")?;
```

**`exists`**, **`is_file`** and **`is_dir`** answer `true` or `false`: is something there, is it a file, is it a folder.

```rust
if is_file("a.txt") {
    outln!("found");
}
```

## Paths

| name | result for `a/b.txt` | example |
| --- | --- | --- |
| `file_name` | `b.txt` | `file_name("a/b.txt")` |
| `file_stem` | `b` | `file_stem("a/b.txt")` |
| `file_ext` | `txt` | `file_ext("a/b.txt")` |
| `parent_dir` | `a` | `parent_dir("a/b.txt")` |
| `join_path` | joins two paths | `join_path("a", "b.txt")` |

The first four return an `option`: `some(..)` or `none`.

## Program and environment

**Arguments** are words typed after the program name, as in `./app 5 hello`. **Environment variables** are named settings your system gives to programs.

**`args`** gives all arguments as a list. **`arg`** gives one by position, starting at 1, and converts it. Above, `arg(1)` is 5.

```rust
let all_args = args();
let n: u32 = arg(1)?;
```

**`env_get!`** reads a variable. With a backup value, a missing variable gives the backup. Without one, a missing variable is an error. A value that is not valid text is always an error.

```rust
let host = env_get!("HOST", "localhost")?;
let key = env_get!("API_KEY")?;
```

It gives text. To get another type, use `parse`.

```rust
let port: u16 = parse(&env_get!("PORT", "8080")?)?;
```

**`cwd`** gives the folder you are running from.

```rust
let d = cwd()?;
outln!("{}", d.display());
```

**`cmd`** runs another program and gives back what it printed. If that program fails, you get an error.

```rust
let v = cmd("git", &["--version"])?;
```

**`exit`** ends your program right away. Code 0 means success, and other numbers mean failure. Use this, not Rust `std::process::exit`, so no output is lost.

```rust
exit(0);
```

## Lowercase names

| tidify | rust |
| --- | --- |
| `vec`, `string`, `boxed` | `Vec`, `String`, `Box` |
| `hashmap`, `hashset` | `HashMap`, `HashSet` |
| `btreemap`, `btreeset`, `vecdeque` | `BTreeMap`, `BTreeSet`, `VecDeque` |
| `option`, `some`, `none` | `Option`, `Some`, `None` |
| `result`, `ok`, `err` | `Result`, `Ok`, `Err` |
| `path`, `pathbuf` | `Path`, `PathBuf` |
| `rc`, `arc`, `mutex` | `Rc`, `Arc`, `Mutex` |
| `cell`, `refcell` | `Cell`, `RefCell` |

## Readable types

Numbers, `char`, `string`, `bool` (`y`, `yes`, `n`, `no`, and more), `pathbuf`, IP and socket addresses, and `vec<T>` of these. `scan` takes one value, or the whole line for `vec<T>`. For many values on a line, use `scanrow`.
