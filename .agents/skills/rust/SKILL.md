---
name: rust
description: Rust rules for this repository. They cover errors with anyhow, panics, enums and structs in place of strings and JSON values, modules with one job, decisions apart from effects, processes, locks and async, text for models, tests, the lint table, layout and the searches to run on a diff. Use before you write, change or review Rust in this repository.
---

# Rust in this repository

The rules are shared with other projects. This file names no module or type of this repository.

`PROJECT.md` in this folder belongs to this repository alone. It names the crates, the home of each rule and one example of each form. Read it after this file.

These rules take the parts of the [Microsoft Pragmatic Rust Guidelines](https://microsoft.github.io/rust-guidelines) that fit an application. An id in brackets, such as [M-APP-ERROR], names the guideline that a rule follows. Read the guideline there when a rule here is not enough. The section "Sources" says what comes from where.

## Errors

- A function that can fail returns `anyhow::Result` [M-APP-ERROR]. Add context at each call of the file system, the network or a process: `.with_context(|| format!("cannot read the file {}", file.display()))`. Refuse bad input with `bail!`.
- An error message is lower case and plain English. It names the object that failed. If the user can act, it names the next step.
- A caller that acts by the kind of failure gets an enum of the kinds. Never match on the text of an error.
- Do not drop an error. `let _ =` and `.ok()` are only for side work whose failure is harmless, and the code says why. Where the lint table has `let_underscore_must_use`, a `let _ =` on a result carries `#[expect(clippy::let_underscore_must_use, reason = "...")]` with that reason. Elsewhere a comment gives it. A closure of `map_err` names the error that it drops, such as `|_elapsed|`.
- A failure that the user should know of goes to standard error.
- A value of a setting or a file that does not parse is an error. `.ok()` or `filter_map(.. .ok())` on such a parse drops it without a word, and a default then looks like a real value.
- Check first, then act. Write a file, send a signal or change state only after each check of the command passed. A command that fails leaves no trace.
- For a child process, check the exit status, and put its error output into the context.

## Panics

- No `unwrap()` outside tests, also not in `main.rs`.
- `expect` is only for an invariant that this code itself made true. Its message states the invariant, such as `expect("each row of the table has a name")` [M-PANIC-ON-BUG, M-PANIC-MESSAGE]. Input, files, the network, processes and the environment never reach an `expect`.
- A shape where the case cannot happen beats an `expect`. Look a value up once and pass the reference on. Do not call `map.get_mut(&n).expect(..)` again in each method. If your diff adds a second `expect` with the same message, or a message such as "checked" that names no invariant, change the shape.
- `v[i]` and `s[a..b]` panic too. Walk a list with an iterator, `split_first` or a slice pattern, and cut a text with `split_once`, `strip_prefix`, `split_at_checked` or `get`. A byte index into a `str` panics inside a character that is not ASCII.
- A place in a text is a place in that text alone. A place that was found in a changed copy, such as a copy in small letters, is wrong in the text itself as soon as a letter changes its length. Search in the text that you cut.
- A cast with `as` can cut a number without a word. Use `try_from`, or one function that names what it does at the ends of the range.
- A poisoned `Mutex` is no reason to stop. Use `lock().unwrap_or_else(|poisoned| poisoned.into_inner())`. `lock().ok()?` is wrong too: it drops the data without a word.

## Types over strings

- A value with a fixed set of cases is an enum with serde names [M-STRONG-TYPES]. A `String` field whose doc comment lists its allowed words is a missing enum. If you change such a field, make it an enum.
- A comparison of our own data with a word is a missing enum: `== "user"`, `contains("done")`, `starts_with("blocked")`. So is a list of strings in a `const` that code matches against.
- A reason that code reads later is an enum, not text. The text for a person comes from the enum. Free text loses the reason, and the next step has to guess it.
- `serde_json::Value` and `json!` belong only at a border, where the form of the data belongs to another program. A value that code passes on, stores or matches is a struct with `Serialize` and `Deserialize`. A reader that accepts one field as a string or a number is a sign of an untyped writer. Fix the writer.
- A serde enum gets its words from serde. Do not write a second `fn name` that repeats them.
- A path is a `Path` or a `PathBuf`. Join it with `join`, never with `format!`.
- A time span is a `Duration` in code. In a settings file it is a whole number with its unit in the name, such as `timeout_secs`. Ids of two kinds that must not mix get a newtype each.
- Parse at the border. Settings, files and the output of other programs become typed structs at once, with serde. Our own file formats use `#[serde(deny_unknown_fields)]`, so a typo is an error and no default. Inner code gets the struct and never the text.
- Output for another program, such as a shell script or a hook, is a `#[derive(Serialize)]` struct, printed with serde_json, or one plain value per line. The struct is the format.

## Modules

- One module has one job. Its first `//!` comment names the job, the rule that it owns and the users of that rule, in at most about five lines [M-MODULE-DOCS].
- `main.rs` parses the arguments and calls one function of the library. Logic lives in the library, where tests reach it.
- Split a file over 1000 lines or a function over 60 lines by job before you add to it. Do the split in a commit of its own. clippy refuses a function over 60 lines outside tests, and CI refuses a file over 1000 lines.
- Make an item `pub` only if code outside the crate uses it: the binary, the tests in `tests/`, or a user of the library. Only other modules of the crate use it: `pub(crate)` or `pub(super)`. Only its own file uses it: private. Before you write `pub`, search for the name outside its file.
- A limit, a field name or an exit status is a rule. It exists once, as a named constant of the module that owns it. A module doc names the constant, not its value.
- One question has one function. Before you write a predicate or a helper, search for one that answers the same question. A second helper that differs in one detail splits the class, and a later fix reaches only one half.
- One type owns the layout of each folder that the program keeps, and names each file and folder in it. A `format!("{name}.lock")`, a `join("notes")` or a second default path outside that type is a copy.

## Decisions apart from effects

- A choice between cases is a pure function of plain inputs, with a table test. The caller gathers the inputs, calls the function and acts on the result.
- A function that reads files, starts processes or awaits, and also decides, has no unit test for its decision. If you fix a bug in such a function, first move the decision out. Pass a process tree, a clock or a call of another program in as a value or a closure.
- A `match` on an enum names each variant, also an enum of another crate such as `serde_json::Value`, and also the dispatch of subcommands. It has no `_` arm. Then the compiler names each place that a new variant must reach. A `_` arm is fine on outside data, such as a string or a number.
- A missing setting gets a finite default as a named `const`, and the doc of the setting names it. `u32::MAX`, `None` as "no limit", or a guessed value for an empty cell hides the gap. A rule that guards safety fails closed.

## Processes and async

- Start a program with `Command::new(program).args(..)`. Never build a shell line from values. The only shell lines are those that a person or a model wrote as a shell line.
- A child process has a time limit, and a child that passes it is stopped together with the programs that it started. `output()` and `status()` of the standard library have no time limit. Start a child through the one module of the project that owns that rule.
- Run git through the helpers of the one module that already does it. Add a step there and do not write a second wrapper.
- Find a process by an id that the program recorded, not by a guess from command lines. A pid can be reused, so record its start time with it.
- In async code, use `tokio::process` and `tokio::fs`, or `spawn_blocking` for long work that blocks. Do not hold a `std::sync::Mutex` guard across an `.await`. A file lock and a `sleep` block too.
- Work that must finish does not run as a spawned task of a runtime that ends with the command. The runtime drops the task, and `kill_on_drop` stops its child. Wait for it, or start it as its own process.

## Files that jobs share

- Never delete a lock file. Else a job that holds the old file and a job that opens a new one both hold the lock. Open a lock file without truncating it.
- Open, take and look at a file lock only through the one module of the project that owns file locks. Its guard unlocks when it is dropped. A close alone leaves the lock with each copy of the handle that a child of another thread holds until it starts its program, and a second job then sees a job that has ended.
- Hold a lock for the whole work that it guards, also for the removal at the end. A temporary or download folder of a project takes the lock of that project. Its lock name comes from the type that owns the layout.
- Test each lock with a second handle that holds it, and check that the other side waits or skips.

## Text for models

- No prompt text in Rust. A text that a model reads is a file with placeholders that the code fills. A sentence in a Rust string escapes the checks of the prompt files, and a search of them does not find it.
- A format that code reads back from a model, such as the columns of a table, is a `const` in Rust. The const fills the placeholder in the prompt. The code reads the table by the names of its header row, not by position.
- Text for a model has no capitals for stress and no history.

## Tests

- Unit tests sit in `#[cfg(test)] mod tests` at the end of the file that they test. Tests of a whole command, binary or server go into `tests/`.
- A test gives an input and checks the output. Write the expected value by hand, from the specification or a real sample. Never compute it with the code under test [M-TAUTOLOGICAL-TESTS].
- A test of a parser of text that a model or a person writes holds the real variants: bold field names, dashes in place of colons, quotes, missing lines and text that is not ASCII. It also holds sentences that only name a label, deny it or quote it in code marks. A bug in such a parser adds its sample and the other variants of its class.
- Test the cases that a normal run does not reach. Examples are a missing setting and its default, an unknown key and a nested instance of the same kind. Others are a link to another file, a program that fails and a restart. Tests that pass prove nothing about a path that no test takes.
- A test makes its folder below `std::env::temp_dir()` with a random name, and removes it at the end.
- A test that writes a program and then runs it writes the file through the one helper of the project for that. A thread of a test that forks keeps a file that is open for writing busy, and the program then does not start.
- `unwrap()` is fine in tests.

## Lints and layout

- `cargo clippy --all-targets` shows no warning. Fix the cause. If a lint is wrong in one place, put `#[expect(clippy::name, reason = "...")]` on the smallest item [M-LINT-OVERRIDE-EXPECT]. Never use `#[allow]`.
- The lint table in the manifest holds the rules of this file that clippy and the compiler can check, each as `deny`: no `unwrap`, no panic macro, no catch-all arm on an enum, no `#[allow]`, a reason on each `#[expect]`. A further rule joins the table when the code has no hit left: no dropped result, no index that can panic, no byte index into a `str`, no cast that can cut a number, no `pub` item that nothing outside can reach. `clippy.toml` lets tests use `unwrap`, `expect`, `panic!` and indexes.
- Run `cargo fmt` before you commit. `rustfmt.toml` holds the settings, with lines up to 180 characters, and CI checks them.
- Comments follow `AGENTS.md`: they say why, never what and never history. Error texts tell no history either. Evidence from experiments goes into the commit message, not into a comment or a document.
- After you move, insert or split a function, read the doc comment above each changed item. A comment that now sits above the wrong item is a common slip of an edit.

## Check the diff

Run these searches on the added lines of `git diff -U0` before you commit. Each hit needs a reason that the rules above allow. `PROJECT.md` names more searches of this project.

| Search the added lines for | It can mean |
|---|---|
| `serde_json::Value`, `json!(` | an untyped value past the border |
| `== "`, `.contains("`, `starts_with("` on our own data | a missing enum |
| `_ =>` | a catch-all arm on an enum |
| `.ok()`, `let _ =`, `.ok()?` | a dropped error, without its reason |
| `.expect(` | a repeated lookup, or a message without an invariant |
| `[i]`, `[a..b]` on a text or a list | an index that can panic |
| ` as ` between number types | a cast that can cut a number |
| `to_lowercase`, `replace` or `trim` next to `find` | a place from a changed copy of a text |
| a file or folder name in quotes, such as `"lock"` | a layout name outside its owner |
| `remove_file` on a lock | a deleted lock file |
| `.lock()`, `try_lock` on a `File` | a file lock outside its one module |
| `Command::new`, `/proc`, `kill` | a second wrapper of processes or of git |
| `.output()`, `.status()` on a `Command` | a child without a time limit |
| a sentence in a string literal | prompt text in Rust |
| a number literal that is a limit or an exit status | a second copy of a rule |
| `pub ` on a new item | an item that only its crate or its file uses |

Then count: `wc -l` on each changed file, and the lines of each function that you changed. Over the limits of the section "Modules", split first.

## Crates

- Look up the API of a crate at the version in `Cargo.lock` before you call it: in the source of the crate in the cargo registry, or in a code index if you have one. Do not write a signature from memory.
- Add a crate only if the standard library and the crates of the manifest cannot do the job. Name the reason in the commit. Its license must be in the list of `deny.toml`, and `cargo deny check` must pass.

## Sources

- [Microsoft Pragmatic Rust Guidelines](https://microsoft.github.io/rust-guidelines), by Microsoft, under the MIT license. Each rule above with an id in brackets follows the guideline of that id. The ids are theirs. The wording here is cut down to what these two applications need, and it left out the guidelines that an application does not need, such as those for published libraries. A version of the guidelines for agents is at `agents/all.txt` on that site.
- [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/), for names and the newtype pattern (C-NEWTYPE).
- [Clippy lints](https://rust-lang.github.io/rust-clippy/master/), for the meaning of a warning.
- The rules without an id come from faults that these two projects had.
