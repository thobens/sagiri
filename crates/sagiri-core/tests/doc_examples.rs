//! Keeps the examples of the `sagiri-core` documentation complete.
//!
//! Every public function and method outside a test module, the methods of a public trait
//! included, has a code block in its own doc comment that `cargo test --doc` runs, unless
//! [`EXCEPTIONS`] names it with a reason. A block marked `text`, another language,
//! `ignore` or `no_run` does not count. No code block of a doc comment is marked `ignore`
//! or `no_run`.
//!
//! The test scans the lines of the sources, which `cargo fmt` keeps regular: an item
//! starts on its own line, an `impl` block, a trait and a test module start at the start
//! of a line and end at a `}` with the same indentation.

use std::fs;
use std::path::{Path, PathBuf};

/// A public function that has no example of its own, and why.
struct Exception {
    /// The file, relative to the crate directory.
    file: &'static str,
    /// The function, `Type::method` for a method.
    function: &'static str,
    reason: &'static str,
}

/// The public functions that need no example of their own.
const EXCEPTIONS: &[Exception] = &[
    Exception {
        file: "src/paths.rs",
        function: "config_dir",
        reason: "reads the process environment; the example of `config_dir_with` shows the rules",
    },
    Exception {
        file: "src/paths.rs",
        function: "data_dir",
        reason: "reads the process environment; the example of `data_dir_with` shows the rules",
    },
    Exception {
        file: "src/paths.rs",
        function: "runtime_dir",
        reason: "reads the process environment; the example of `runtime_dir_with` shows the rules",
    },
    Exception {
        file: "src/key.rs",
        function: "Scheme::label",
        reason: "the example of `Scheme` calls it",
    },
    Exception {
        file: "src/key.rs",
        function: "Scheme::from_label",
        reason: "the example of `Scheme` calls it",
    },
    Exception {
        file: "src/rule.rs",
        function: "Context::pseudo",
        reason: "the example of `Rule` calls it",
    },
    Exception {
        file: "src/rule.rs",
        function: "Context::nested",
        reason: "the example of `Rule` calls it",
    },
    Exception {
        file: "src/rule.rs",
        function: "Context::is_allowed",
        reason: "the example of `Rule` calls it",
    },
];

/// One public function or method found in a source file.
struct Function {
    /// `Type::method` for a method, the bare name for a free function.
    name: String,
    /// Line of the `fn`, counting from 1.
    line: usize,
    /// True if its doc comment holds a code block.
    has_example: bool,
}

/// One source file of the crate.
struct Source {
    /// Relative to the crate directory, with `/` as separator.
    file: String,
    text: String,
}

/// Every `.rs` file under `src`, sorted by path.
fn sources() -> Vec<Source> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut paths = Vec::new();
    collect(&root.join("src"), &mut paths);
    paths.sort();
    let sources: Vec<Source> = paths
        .into_iter()
        .map(|path| {
            let text = fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            let file = path
                .strip_prefix(root)
                .expect("below the crate directory")
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            Source { file, text }
        })
        .collect();
    assert!(
        sources.iter().any(|s| s.file == "src/lib.rs"),
        "the scan found no src/lib.rs"
    );
    sources
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries =
        fs::read_dir(dir).unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// True if `line` opens an inline module of any visibility: `mod tests {`,
/// `pub mod x {`, `pub(crate) mod test_support {`.
fn is_mod_start(line: &str) -> bool {
    let mut t = line.trim_start();
    if let Some(rest) = t.strip_prefix("pub") {
        t = match rest.strip_prefix('(') {
            Some(inner) => inner.split_once(')').map_or(rest, |(_, after)| after),
            None => rest,
        }
        .trim_start();
    }
    t.starts_with("mod ") && t.ends_with('{')
}

/// The type an `impl` line at the start of a line is for: `Key` for `impl Key {`,
/// `HostnameRule` for `impl Rule for HostnameRule {`, `Context` for `impl Context<'_> {`.
fn impl_type(line: &str) -> String {
    let mut rest = line.trim_start_matches("impl");
    // Generic parameters of the impl: `impl<'a> Scan<'a>`.
    if let Some(after) = rest.strip_prefix('<') {
        let mut depth = 1;
        let end = after
            .char_indices()
            .find(|&(_, c)| {
                match c {
                    '<' => depth += 1,
                    '>' => depth -= 1,
                    _ => {}
                }
                depth == 0
            })
            .map_or(after.len(), |(i, _)| i + 1);
        rest = &after[end..];
    }
    if let Some((_, ty)) = rest.split_once(" for ") {
        rest = ty;
    }
    let path: String = rest
        .trim_start()
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':')
        .collect();
    path.rsplit("::").next().unwrap_or_default().to_string()
}

/// The name of the function a line declares, if it is a public `fn`.
fn public_fn_name(line: &str) -> Option<&str> {
    let mut rest = line.trim_start().strip_prefix("pub ")?;
    for qualifier in ["const ", "async ", "unsafe "] {
        rest = rest.strip_prefix(qualifier).unwrap_or(rest);
    }
    let rest = rest.strip_prefix("fn ")?;
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

/// The info string of a doc comment line that is a code fence (`rust,no_run` for a
/// fence that opens a block marked `rust,no_run`), `None` for any other line.
fn fence_info(doc: &str) -> Option<&str> {
    doc.trim_start().strip_prefix("```").map(str::trim)
}

/// The attributes of an info string.
fn fence_attrs(info: &str) -> impl Iterator<Item = &str> {
    info.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|a| !a.is_empty())
}

/// True if rustdoc runs the code block that a fence with `info` opens: an empty info
/// string, or only `rust`, `should_panic` and an edition. `ignore`, `no_run`, `text` and
/// any other language do not count as an example.
fn runs(info: &str) -> bool {
    fence_attrs(info).all(|a| matches!(a, "rust" | "should_panic") || a.starts_with("edition"))
}

/// The name of the trait that a line at the start of a line declares, if it is a public
/// trait: `Rule` for `pub trait Rule: Send + Sync {`.
fn public_trait_name(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("pub trait ")?;
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

/// The name of the method that a line in a trait declares, if it is a `fn` at the
/// indentation of the trait's items. Every method of a public trait is public.
fn trait_fn_name(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("    fn ")?;
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

/// The text of a doc comment line, `///` or `//!`, without the marker.
fn doc_text(line: &str) -> Option<&str> {
    let t = line.trim_start();
    t.strip_prefix("///").or_else(|| t.strip_prefix("//!"))
}

/// The public functions and methods of `text` outside test modules: `pub fn` items, and
/// every method of a `pub trait`.
fn public_functions(text: &str) -> Vec<Function> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut current_impl: Option<String> = None;
    let mut current_trait: Option<String> = None;
    // Whether the doc comment above the current line holds a code block that runs.
    let mut doc_has_block = false;
    // Whether the current doc comment line is inside a code block.
    let mut in_block = false;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        if trimmed == "#[cfg(test)]" {
            // A test module: skip to the `}` at its indentation.
            let next = lines[i + 1..]
                .iter()
                .position(|l| !l.trim_start().starts_with("#["))
                .map(|p| i + 1 + p);
            if let Some(m) = next.filter(|&m| is_mod_start(lines[m])) {
                let close = format!("{}}}", " ".repeat(indent(lines[m])));
                let end = lines[m + 1..]
                    .iter()
                    .position(|l| *l == close)
                    .map_or(lines.len(), |p| m + 1 + p);
                i = end + 1;
                doc_has_block = false;
                in_block = false;
                continue;
            }
        }
        if trimmed.starts_with("//!") {
            // An inner doc comment documents the module, never the item after it.
            doc_has_block = false;
            i += 1;
            continue;
        }
        if let Some(doc) = doc_text(line) {
            if let Some(info) = fence_info(doc) {
                if !in_block {
                    doc_has_block |= runs(info);
                }
                in_block = !in_block;
            }
            i += 1;
            continue;
        }
        if trimmed.starts_with("#[") {
            // Attributes stand between a doc comment and its item.
            i += 1;
            continue;
        }
        if line.starts_with("impl") {
            current_impl = Some(impl_type(line));
        } else if let Some(name) = public_trait_name(line) {
            current_trait = Some(name.to_string());
        } else if line == "}" {
            current_impl = None;
            current_trait = None;
        }
        let found = match &current_trait {
            Some(tr) => trait_fn_name(line).map(|name| format!("{tr}::{name}")),
            None => public_fn_name(line).map(|name| match (&current_impl, indent(line)) {
                (Some(ty), n) if n > 0 => format!("{ty}::{name}"),
                _ => name.to_string(),
            }),
        };
        if let Some(name) = found {
            out.push(Function {
                name,
                line: i + 1,
                has_example: doc_has_block,
            });
        }
        doc_has_block = false;
        in_block = false;
        i += 1;
    }
    out
}

fn is_exception(file: &str, function: &str) -> bool {
    EXCEPTIONS
        .iter()
        .any(|e| e.file == file && e.function == function)
}

#[test]
fn every_public_function_has_an_example() {
    let mut seen = 0;
    let mut missing = Vec::new();
    for source in sources() {
        for f in public_functions(&source.text) {
            seen += 1;
            if !f.has_example && !is_exception(&source.file, &f.name) {
                missing.push(format!("{}:{}: {}", source.file, f.line, f.name));
            }
        }
    }
    // A scan that finds nothing would pass; the crate has far more than this.
    assert!(seen >= 40, "the scan found only {seen} public functions");
    assert!(
        missing.is_empty(),
        "public functions without an example in their doc comment (add one, or an entry \
         with a reason to EXCEPTIONS in tests/doc_examples.rs):\n{}",
        missing.join("\n")
    );
}

#[test]
fn exceptions_are_still_needed() {
    let sources = sources();
    let mut stale = Vec::new();
    for e in EXCEPTIONS {
        assert!(
            !e.reason.is_empty(),
            "{} {} has no reason",
            e.file,
            e.function
        );
        let found = sources.iter().find(|s| s.file == e.file).and_then(|s| {
            public_functions(&s.text)
                .into_iter()
                .find(|f| f.name == e.function)
        });
        match found {
            None => stale.push(format!(
                "{}: {} is not a public function there",
                e.file, e.function
            )),
            Some(f) if f.has_example => stale.push(format!(
                "{}:{}: {} has an example of its own",
                e.file, f.line, e.function
            )),
            Some(_) => {}
        }
    }
    assert!(
        stale.is_empty(),
        "entries of EXCEPTIONS in tests/doc_examples.rs that are no longer needed:\n{}",
        stale.join("\n")
    );
}

#[test]
fn no_example_is_skipped() {
    let mut skipped = Vec::new();
    for source in sources() {
        for (n, line) in source.text.lines().enumerate() {
            let Some(doc) = doc_text(line) else {
                continue;
            };
            let Some(info) = fence_info(doc) else {
                continue;
            };
            let marked = fence_attrs(info).any(|attr| attr == "ignore" || attr == "no_run");
            if marked {
                skipped.push(format!("{}:{}", source.file, n + 1));
            }
        }
    }
    assert!(
        skipped.is_empty(),
        "code blocks in doc comments marked `ignore` or `no_run`:\n{}",
        skipped.join("\n")
    );
}
