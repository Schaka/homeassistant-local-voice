//! The crates of the workspace, and which crate may use which. A crate is one responsibility: a
//! group of modules in `crates/NAME`, with the name `assistant-hub-NAME`. The package of the repository
//! root is the group `hub`, which composes the others. Cargo refuses a cycle between crates. This test
//! refuses a dependency that is no cycle but that the table does not allow, such as speech
//! on the LLM. This file owns the table. `docs/architecture.md` shows it.

#![expect(clippy::unwrap_used, reason = "a test reports a failure by a panic")]

use std::path::{Path, PathBuf};

/// One group: its name, which is the name of its crate, its modules, and the groups that it may use.
type Group = (&'static str, &'static [&'static str], &'static [&'static str]);

/// The group of the root package, which builds the program.
const BINARY: &str = "hub";

/// The groups from the bottom to the top. A group may only name groups before it.
const GROUPS: [Group; 8] = [
    ("base", &["audio", "env", "gguf", "gpu", "text"], &[]),
    ("testing", &["testing"], &[]),
    ("supervisor", &["output"], &["base"]),
    ("llm", &["chat_body", "config", "defer", "engine", "eval", "ik", "llamacpp", "proxy", "slots", "specs", "template"], &["base", "supervisor"]),
    ("media", &["config", "docs", "embed", "eval", "index", "jellyfin", "tests"], &["base"]),
    ("speech", &["config", "denoise", "stt", "tts", "wyoming"], &["base", "supervisor"]),
    ("search", &["config", "mcp", "search", "youtube"], &["base"]),
    (BINARY, &["cli", "commands", "config", "probe", "serve", "server"], &["base", "supervisor", "llm", "media", "speech", "search"]),
];

fn app() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn manifest_of(path: &Path) -> toml::Table {
    std::fs::read_to_string(path).unwrap().parse().unwrap()
}

/// The crates of the workspace that a manifest names outside its tests.
fn dependencies(manifest: &toml::Table) -> Vec<String> {
    let targets = manifest.get("target").and_then(toml::Value::as_table);
    let tables = std::iter::once(manifest).chain(targets.into_iter().flat_map(|t| t.values().filter_map(toml::Value::as_table)));
    tables
        .flat_map(|table| ["dependencies", "build-dependencies"].into_iter().filter_map(|kind| table.get(kind)?.as_table()))
        .flatten()
        // A renamed dependency names its crate in `package`.
        .filter_map(|(key, spec)| spec.get("package").and_then(toml::Value::as_str).unwrap_or(key).strip_prefix("assistant-hub-"))
        .map(str::to_owned)
        .collect()
}

/// The crate takes the lint tables of the workspace, and its root limits the size of a function.
fn lint_problems(name: &str, src: &Path, manifest: &toml::Table) -> Vec<String> {
    let mut problems = Vec::new();
    if manifest.get("lints").and_then(|lints| lints.get("workspace")).and_then(toml::Value::as_bool) != Some(true) {
        problems.push(format!("The crate `{name}` needs `[lints]` with `workspace = true`."));
    }
    let root = std::fs::read_to_string(src.join("lib.rs")).unwrap();
    if !root.contains("deny(clippy::too_many_lines)") {
        problems.push(format!("The root of the crate `{name}` needs `#![cfg_attr(not(test), deny(clippy::too_many_lines))]`."));
    }
    problems
}

/// The source folder and the manifest of a group: `crates/NAME`, or `app` itself for the binary.
fn place(name: &str) -> (PathBuf, PathBuf) {
    let folder = if name == BINARY { app().to_path_buf() } else { app().join("crates").join(name) };
    (folder.join("src"), folder.join("Cargo.toml"))
}

/// True if the source folder holds the module: as a file, as a folder, or as the root of a crate
/// that is this one module.
fn holds(src: &Path, module: &str, only: bool) -> bool {
    src.join(format!("{module}.rs")).is_file() || src.join(module).is_dir() || (only && src.join("lib.rs").is_file())
}

#[test]
fn each_crate_is_one_group_and_names_only_the_crates_that_its_group_may_use() {
    let mut problems = Vec::new();
    for (at, (name, modules, allowed)) in GROUPS.iter().enumerate() {
        let before: Vec<&str> = GROUPS.iter().take(at).map(|(name, _, _)| *name).collect();
        problems.extend(allowed.iter().filter(|a| !before.contains(*a)).map(|a| format!("The group `{name}` allows `{a}`, which is no group before it in GROUPS.")));
        let (src, manifest) = place(name);
        if !manifest.is_file() {
            problems.push(format!("The group `{name}` has no crate: {} is missing.", manifest.display()));
            continue;
        }
        let only = modules.len() == 1 && *name != BINARY;
        problems.extend(modules.iter().filter(|m| !holds(&src, m, only)).map(|m| format!("The crate of the group `{name}` does not hold the module `{m}`.")));
        // A module of a crate that the group does not name belongs to another group, or to none.
        let listed = |entry: &str| modules.contains(&entry) || ["lib", "main", "bin"].contains(&entry) || only;
        for entry in std::fs::read_dir(&src).unwrap() {
            let entry = entry.unwrap().file_name().to_string_lossy().into_owned();
            let module = entry.trim_end_matches(".rs");
            if (entry.ends_with(".rs") || src.join(&entry).is_dir()) && !listed(module) {
                problems.push(format!(
                    "{}: the module `{module}` is not in the group `{name}` of GROUPS in tests/crate_order.rs. Put it into the crate of the group whose responsibility it shares, and name it there.",
                    src.join(&entry).strip_prefix(app()).unwrap().display()
                ));
            }
        }
        let table = manifest_of(&manifest);
        problems.extend(lint_problems(name, &src, &table));
        problems.extend(dependencies(&table).iter().filter(|d| !allowed.contains(&d.as_str())).map(|d| {
            format!(
                "{}: the crate `{name}` depends on `{d}`, which the group `{name}` may not use. Move what it needs into a crate that it may use, or let the caller pass the value in.",
                manifest.strip_prefix(app()).unwrap().display()
            )
        }));
    }
    for entry in std::fs::read_dir(app().join("crates")).unwrap() {
        let entry = entry.unwrap().file_name().to_string_lossy().into_owned();
        if !GROUPS.iter().any(|(name, _, _)| *name == entry) {
            problems.push(format!("The crate crates/{entry} has no group of its name in GROUPS in tests/crate_order.rs."));
        }
    }
    assert!(problems.is_empty(), "the table of the crates does not hold:\n{}", problems.join("\n"));
}

/// The row of a group in the table of `docs/architecture.md`.
fn row((name, modules, allowed): &Group) -> String {
    let allowed = if allowed.is_empty() { "none".to_string() } else { allowed.join(", ") };
    format!("| `{name}` | {} | {allowed} |", modules.join(", "))
}

#[test]
fn the_documentation_shows_the_table_of_this_file() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/architecture.md");
    let text = std::fs::read_to_string(&file).unwrap();
    let section: Vec<&str> = text.lines().skip_while(|line| *line != "## Source").skip(1).take_while(|line| !line.starts_with("## ")).collect();
    let missing: Vec<String> = GROUPS.iter().map(row).filter(|row| !section.contains(&row.as_str())).collect();
    assert!(missing.is_empty(), "docs/architecture.md does not show these rows of GROUPS. Put them into its table of the crates:\n{}", missing.join("\n"));
    let rows = section.iter().filter(|line| line.starts_with("| `") && !line.contains('/')).count();
    assert_eq!(rows, GROUPS.len(), "docs/architecture.md has a row of a group that GROUPS does not hold");
}
