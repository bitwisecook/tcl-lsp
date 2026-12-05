// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Small shared helpers for the xtask subcommands.

pub(crate) mod source_literals;
pub(crate) mod test_sources;
pub(crate) mod tsv;
pub(crate) mod waivers;

use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, bail};

static NEXT_STAGED_FILE: AtomicU64 = AtomicU64::new(0);

/// The AGPL-3.0 copyright banner, every line prefixed with `line_comment`
/// (e.g. `"//"` for Rust/TS/Kotlin/JS, `"#"` for Python/shell).
///
/// Generated source files must carry the same licence header as hand-written
/// ones; the generator inserts it at the top of the file it emits. The banner
/// ends with a trailing newline but no blank line, so callers append their own
/// `\n` separator before the generated-marker / body.
#[must_use]
pub fn license_banner(line_comment: &str) -> String {
    const LINES: &[&str] = &[
        "tcl-lsp — a language server and toolchain for Tcl",
        "Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>",
        "",
        "This program is free software: you can redistribute it and/or modify",
        "it under the terms of the GNU Affero General Public License as published by",
        "the Free Software Foundation, either version 3 of the License, or",
        "(at your option) any later version.",
        "",
        "This program is distributed in the hope that it will be useful,",
        "but WITHOUT ANY WARRANTY; without even the implied warranty of",
        "MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the",
        "GNU Affero General Public License for more details.",
        "",
        "You should have received a copy of the GNU Affero General Public License",
        "along with this program.  If not, see <https://www.gnu.org/licenses/>.",
        "",
        "SPDX-License-Identifier: AGPL-3.0-or-later",
    ];
    let mut out = String::new();
    for line in LINES {
        if line.is_empty() {
            let _ = writeln!(out, "{line_comment}");
        } else {
            let _ = writeln!(out, "{line_comment} {line}");
        }
    }
    out
}

/// Whether `attribute` gates its item to test code: `#[cfg(test)]`, or
/// `#[cfg(feature = "test-support")]`, under which a crate keeps the bodies
/// of tests that another crate runs (`tcl-compiler-it` runs `tcl-compiler`'s
/// tests that need `tcl-spectcl`).
pub fn is_test_gate(attribute: &str) -> bool {
    let attribute = attribute.trim_start();
    attribute.starts_with("#[cfg(test)]")
        || attribute.starts_with("#[cfg(feature = \"test-support\")]")
}

/// The line of the test gate ([`is_test_gate`]) that annotates a **module**
/// (`mod tests`), after which nothing is production code. A `#[cfg(test)]` on
/// a single `use` or helper item near the top of a file does not end the
/// scan — that was how a dozen large files went unscanned.
pub fn test_module_start(lines: &[&str]) -> Option<usize> {
    lines.iter().enumerate().find_map(|(i, l)| {
        if !is_test_gate(l) {
            return None;
        }
        let next = lines[i + 1..]
            .iter()
            .map(|l| l.trim_start())
            .find(|l| !l.is_empty() && !l.starts_with("#["))?;
        // Any visibility: `pub`, `pub(crate)`, `pub(super)`, `pub(in path)`.
        let item = next.strip_prefix("pub").map_or(next, |rest| {
            rest.strip_prefix('(')
                .and_then(|scoped| scoped.split_once(')'))
                .map_or(rest, |(_, after)| after)
                .trim_start()
        });
        (item.starts_with("mod ")).then_some(i)
    })
}

/// The listed file that answers for `path`: `path` itself when listed, else
/// the nearest listed module file above it (`a/b.rs` or `a/b/mod.rs` for
/// `a/b/c.rs`, then further up, the crate root last), else `path`.
///
/// A per-file ledger names files; a file split into child modules keeps
/// answering for the code it held, so the ledger does not move with it.
pub fn listed_module_owner(path: &str, listed: impl Fn(&str) -> bool) -> String {
    if listed(path) {
        return path.to_owned();
    }
    let mut directory = Path::new(path).parent();
    while let Some(dir) = directory {
        let dir_text = dir.to_string_lossy().replace('\\', "/");
        if dir_text.is_empty() {
            break;
        }
        let candidates = [
            format!("{dir_text}.rs"),
            format!("{dir_text}/mod.rs"),
            format!("{dir_text}/lib.rs"),
            format!("{dir_text}/main.rs"),
        ];
        if let Some(owner) = candidates
            .iter()
            .find(|candidate| candidate.as_str() != path && listed(candidate))
        {
            return owner.clone();
        }
        // A crate root ends the walk: nothing above `src/` is this crate's module.
        if dir.file_name().is_some_and(|name| name == "src") {
            break;
        }
        directory = dir.parent();
    }
    path.to_owned()
}

/// The repository root, derived from this crate's location
/// (`<root>/rust/xtask`) so tasks work regardless of the working
/// directory `cargo xtask` is invoked from.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("xtask crate lives at <root>/rust/xtask")
        .to_path_buf()
}

/// Atomically replace generated bytes only when their content differs from the
/// file on disk. Preserving the mtime for an identical output keeps Cargo
/// build-script dependencies fresh across consecutive generators; staging a
/// changed output beside its destination prevents an interrupted write from
/// leaving a partial tracked file.
///
/// Returns `true` when the file was created or replaced.
pub fn write_if_changed(path: &Path, contents: impl AsRef<[u8]>) -> Result<bool> {
    let contents = contents.as_ref();
    match fs::read(path) {
        Ok(current) if current == contents => return Ok(false),
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => {
            return Err(error).with_context(|| format!("reading {}", path.display()));
        }
    }

    let parent = path
        .parent()
        .with_context(|| format!("generated path has no parent: {}", path.display()))?;
    let (staged_path, mut staged) = loop {
        let serial = NEXT_STAGED_FILE.fetch_add(1, Ordering::Relaxed);
        let mut name = OsString::from(".");
        name.push(path.file_name().unwrap_or_default());
        name.push(format!(".{}.{serial}.tmp", std::process::id()));
        let staged_path = parent.join(name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged_path)
        {
            Ok(file) => break (staged_path, file),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(error).with_context(|| format!("staging {}", path.display()));
            }
        }
    };

    // Replacing an existing path via rename would otherwise adopt the staged
    // file's creation mode. Generated scripts and data must keep the
    // permissions they had before this helper was introduced.
    let permissions = match fs::metadata(path) {
        Ok(metadata) => Some(metadata.permissions()),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => {
            drop(staged);
            let _ = fs::remove_file(&staged_path);
            return Err(error).with_context(|| format!("reading metadata for {}", path.display()));
        }
    };

    let stage_result = (|| -> Result<()> {
        staged
            .write_all(contents)
            .with_context(|| format!("staging contents for {}", path.display()))?;
        if let Some(permissions) = permissions {
            staged
                .set_permissions(permissions)
                .with_context(|| format!("preserving permissions for {}", path.display()))?;
        }
        staged
            .sync_all()
            .with_context(|| format!("syncing staged contents for {}", path.display()))?;
        Ok(())
    })();
    drop(staged);
    if let Err(error) = stage_result {
        let _ = fs::remove_file(&staged_path);
        return Err(error);
    }
    if let Err(error) = fs::rename(&staged_path, path) {
        let _ = fs::remove_file(&staged_path);
        return Err(error).with_context(|| format!("replacing {}", path.display()));
    }
    Ok(true)
}

/// Replace the lines between the line holding `begin` and the line holding
/// `end`, keeping both marker lines as they are.
///
/// The end marker keeps its indentation: `find(end)` lands on the marker
/// itself, so replacing from there would pull an indented marker to column
/// zero.
///
/// # Errors
/// When either marker is missing, or the begin marker line is unterminated.
pub fn replace_marked_block(text: &str, begin: &str, end: &str, body: &str) -> Result<String> {
    let start = text
        .find(begin)
        .with_context(|| format!("missing {begin:?}"))?;
    let body_start = text[start..]
        .find('\n')
        .map(|n| start + n + 1)
        .with_context(|| format!("{begin:?} must end in a newline"))?;
    let end_tag_start = text[body_start..]
        .find(end)
        .map(|n| body_start + n)
        .with_context(|| format!("missing {end:?} after {begin:?}"))?;
    let end_line_start = text[..end_tag_start].rfind('\n').map_or(0, |n| n + 1);
    Ok(format!(
        "{}{}{}",
        &text[..body_start],
        body,
        &text[end_line_start..]
    ))
}

/// Replace the body of the generated region called `name`: the lines between
/// the one holding `<generated: name>` and the next one holding
/// `</generated>`. Both marker lines stay, in whatever comment syntax the
/// file gives them, so prose around a region survives a regeneration.
///
/// # Errors
/// When the region's markers are missing.
pub fn replace_generated_region(text: &str, name: &str, body: &str) -> Result<String> {
    let begin = format!("<generated: {name}>");
    replace_marked_block(text, &begin, "</generated>", body)
}

/// Placeholder registry entry (`irules_disabled.rs`) marking a command as
/// unavailable in iRules — never a real command name to project into a
/// generated editor grammar/query. Shared by every generator that walks
/// [`tcl_registry::CommandRegistry::command_names`] (`gen_zed_queries`,
/// `gen_tmlanguage_keywords`).
pub const DISABLED_SENTINEL: &str = "disabled_in_irules";

/// `true` when `name` is safe to embed literally in a generated regex
/// alternation / tree-sitter `#any-of?` list: ASCII alphanumerics, `_`, or
/// `:` only. Shared by every generator that projects
/// [`tcl_registry::CommandRegistry::command_names`] into a static editor
/// grammar/query (`gen_zed_queries`, `gen_tmlanguage_keywords`).
#[must_use]
pub fn is_safe_command_name(name: &str) -> bool {
    name.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':')
}

/// The analysis and tooling tiers: the compiler crate, the editor and MCP
/// tiers, the CLI, the diagram generator, and the dialect-specific crates
/// that read commands and subcommands by name (`tcl-irules`,
/// `tcl-irule-test`, `tcl-bigip`, `tcl-sslictcl`, `tcl-syntax`). The registry
/// is outside them by construction — it is where the vocabulary and the
/// dispatch it drives both live. Shared by the two source lints that scan
/// these same roots for vocabulary the registry should own instead: the
/// value-transfer gate (`value_transfers::scan`, recognising a command name
/// read outside the registry's own dispatch) and the registry-axes gate
/// (`registry_axes::scan`, recognising a wider vocabulary — subcommands,
/// options, member and clause keywords, special variables). A crate added to
/// one gate's concern belongs to both, so the root list is one list, not two
/// that drift.
pub const ANALYSIS_TIER_ROOTS: &[&str] = &[
    "rust/tcl-source/src",
    "rust/tcl-source-store/src",
    "rust/tcl-compiler/src",
    "rust/tcl-diagnostics/src",
    "rust/tcl-ir/src",
    "rust/tcl-binding/src",
    "rust/tcl-lowering/src",
    "rust/tcl-analysis/src",
    "rust/tcl-native-plan/src",
    "rust/tcl-optimiser/src",
    "rust/tcl-codegen/src",
    "rust/tcl-compile/src",
    "rust/tcl-ide-model/src",
    "rust/tcl-ide-names/src",
    "rust/tcl-ide-diagnostics/src",
    "rust/tcl-ide-workspace/src",
    "rust/tcl-ide-symbols/src",
    "rust/tcl-ide-format/src",
    "rust/tcl-ide-nav/src",
    "rust/tcl-ide-assist/src",
    "rust/tcl-ide-tokens/src",
    "rust/tcl-ide-views/src",
    "rust/tcl-ide-edit/src",
    "rust/tcl-ide-f5/src",
    "rust/tcl-ide-sslictcl/src",
    "rust/tcl-mcp/src",
    "rust/tcl-cli/src",
    "rust/tcl-diagram/src",
    "rust/tcl-irules/src",
    "rust/tcl-irule-test/src",
    "rust/tcl-bigip/src",
    "rust/tcl-sslictcl/src",
    "rust/tcl-syntax/src",
    "rust/tcl-numeric/src",
    "rust/tcl-value-syntax/src",
    "rust/tcl-expr/src",
];

/// `true` when `name` is registry noise that is real (has a `CommandSpec`)
/// but not a "common built-in" or "common command" by any reasonable
/// definition, so generated editor grammars/queries should exclude it even
/// though it passes the ambient-dialect / no-`required_package` filter:
///
/// * `testXxx` — Tcl core's own, stable naming convention for commands that
///   exist only in the special `tcltest`-instrumented debug build
///   (`tclUnixTest.c` et al), never present in a normal user interpreter.
/// * `::tcl::…` / `tcl::…` — Tcl's own reserved internal-implementation
///   namespace (documented as such), technically callable but not something
///   a user would recognise as a built-in command. Checked as a *prefix*
///   (`name.starts_with("tcl::")`, after stripping a leading `::`), not a
///   substring match — a substring check would also match unrelated
///   namespaces that merely end in `tcl` before their own `::`, e.g.
///   `itcl::class` (the `itcl` package's own namespace, not `::tcl::`).
///
/// Shared by every generator that projects
/// [`tcl_registry::CommandRegistry::command_names`] into a static editor
/// grammar/query (`gen_zed_queries`, `gen_tmlanguage_keywords`).
#[must_use]
pub fn is_internal_or_test_harness_noise(name: &str) -> bool {
    let is_test_harness = name.starts_with("test") && name.len() > "test".len();
    let is_tcl_internal_namespace = tcl_syntax::naming::unroot_rooted_key(name)
        .unwrap_or(name)
        .starts_with("tcl::");
    is_test_harness || is_tcl_internal_namespace
}

/// Format generated Rust using the workspace toolchain and edition.
pub fn format_rust(text: &str) -> Result<String> {
    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .context("spawning rustfmt (part of the pinned Rust toolchain)")?;
    child
        .stdin
        .take()
        .context("rustfmt stdin")?
        .write_all(text.as_bytes())
        .context("writing to rustfmt")?;
    let output = child.wait_with_output().context("waiting for rustfmt")?;
    if !output.status.success() {
        bail!("rustfmt rejected the generated module: {}", output.status);
    }
    String::from_utf8(output.stdout).context("rustfmt output is not UTF-8")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_test_support_module_is_test_code() {
        let lines = [
            "fn f() {}",
            "#[cfg(feature = \"test-support\")]",
            "#[doc(hidden)]",
            "pub mod tests {",
            "}",
        ];
        assert_eq!(super::test_module_start(&lines), Some(1));
        let item = ["#[cfg(feature = \"test-support\")]", "pub fn fixture() {}"];
        assert_eq!(super::test_module_start(&item), None);
    }

    #[test]
    fn a_child_module_answers_through_its_listed_parent() {
        let listed = |path: &str| {
            matches!(
                path,
                "rust/a/src/walk.rs" | "rust/a/src/deep/mod.rs" | "rust/b/src/lib.rs"
            )
        };
        assert_eq!(
            super::listed_module_owner("rust/a/src/walk/steps/first.rs", listed),
            "rust/a/src/walk.rs"
        );
        assert_eq!(
            super::listed_module_owner("rust/a/src/deep/part.rs", listed),
            "rust/a/src/deep/mod.rs"
        );
        assert_eq!(
            super::listed_module_owner("rust/b/src/other.rs", listed),
            "rust/b/src/lib.rs"
        );
        assert_eq!(
            super::listed_module_owner("rust/a/src/alone.rs", listed),
            "rust/a/src/alone.rs"
        );
        assert_eq!(
            super::listed_module_owner("rust/a/src/walk.rs", listed),
            "rust/a/src/walk.rs"
        );
    }

    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn internal_namespace_check_is_a_prefix_not_a_substring() {
        // The actual reserved namespace — must be excluded, bare and `::`-qualified.
        assert!(is_internal_or_test_harness_noise("tcl::mathop::eq"));
        assert!(is_internal_or_test_harness_noise("::tcl::mathop::eq"));
        assert!(is_internal_or_test_harness_noise("::tcl::process"));
        // A package namespace ending in "tcl" is not the reserved "tcl::" prefix.
        assert!(!is_internal_or_test_harness_noise("itcl::class"));
        assert!(!is_internal_or_test_harness_noise("itcl::configure"));
    }

    #[test]
    fn test_prefix_check_requires_more_than_the_bare_word() {
        assert!(is_internal_or_test_harness_noise("testalarm"));
        assert!(is_internal_or_test_harness_noise("testchannel"));
        // Real commands that merely start with "test" as a substring of a
        // longer unrelated word, or are exactly "test", must survive.
        assert!(!is_internal_or_test_harness_noise("test"));
    }

    #[test]
    fn a_marked_block_keeps_both_markers_and_the_end_indent() {
        let text = "a\n    // begin x\n    old\n    // end x\nb\n";
        assert_eq!(
            replace_marked_block(text, "// begin x", "// end x", "    new\n").unwrap(),
            "a\n    // begin x\n    new\n    // end x\nb\n"
        );
        assert!(replace_marked_block(text, "// begin y", "// end x", "").is_err());
        assert!(replace_marked_block(text, "// begin x", "// end y", "").is_err());
    }

    #[test]
    fn a_generated_region_is_found_by_name_in_any_comment_syntax() {
        let text =
            "; <generated: one>\nold\n; </generated>\n-- <generated: two>\nkept\n-- </generated>\n";
        assert_eq!(
            replace_generated_region(text, "one", "new\n").unwrap(),
            "; <generated: one>\nnew\n; </generated>\n-- <generated: two>\nkept\n-- </generated>\n"
        );
        assert!(replace_generated_region(text, "three", "").is_err());
    }

    #[test]
    fn safe_command_name_rejects_regex_metacharacters() {
        assert!(is_safe_command_name("lappend"));
        assert!(is_safe_command_name("tcl::mathop::eq"));
        assert!(!is_safe_command_name("+"));
        assert!(!is_safe_command_name("a.b"));
    }

    #[test]
    fn generated_output_is_created_changed_or_preserved_by_content() {
        let serial = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock is after the Unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "tcl-xtask-write-if-changed-{}-{nanos}-{serial}",
            std::process::id()
        ));
        assert!(write_if_changed(&path, b"same\n").expect("create generated file"));
        let before = fs::metadata(&path)
            .expect("stat generated file")
            .modified()
            .expect("read generated file mtime");

        assert!(!write_if_changed(&path, b"same\n").expect("compare identical output"));
        assert_eq!(
            before,
            fs::metadata(&path)
                .expect("restat generated file")
                .modified()
                .expect("reread generated file mtime")
        );
        assert!(write_if_changed(&path, b"changed\n").expect("replace changed output"));
        assert_eq!(fs::read(&path).expect("read changed output"), b"changed\n");

        fs::remove_file(path).expect("remove temporary generated file");
    }

    #[cfg(unix)]
    #[test]
    fn changed_generated_output_preserves_existing_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let serial = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "tcl-xtask-write-permissions-{}-{serial}",
            std::process::id()
        ));
        fs::write(&path, b"before\n").expect("create generated file");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o754))
            .expect("set generated file permissions");

        assert!(write_if_changed(&path, b"after\n").expect("replace generated file"));
        assert_eq!(
            fs::metadata(&path)
                .expect("stat generated file")
                .permissions()
                .mode()
                & 0o777,
            0o754
        );

        fs::remove_file(path).expect("remove temporary generated file");
    }
}
