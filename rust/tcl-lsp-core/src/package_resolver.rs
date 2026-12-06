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

//! Tcl package + auto-load resolution, aligned to C Tcl's own loading
//! machinery.
//!
//! # What C Tcl actually does (the reference this module mirrors)
//!
//! * **`package require Name ?ver?`** — when `Name` isn't already present, the
//!   `package unknown` handler [`tclPkgUnknown`] walks `$auto_path` (each
//!   directory *and its immediate subdirectories*, `*/pkgIndex.tcl`),
//!   `source`-ing every `pkgIndex.tcl`. Each runs
//!   `package ifneeded NAME VERSION SCRIPT`, registering the version→script
//!   map. `package require` then evaluates the best-matching version's script,
//!   which `load`s a shared library or `source`s Tcl files — *that* is what
//!   defines the package's commands. See `library/package.tcl:467`
//!   (`tclPkgUnknown`).
//!
//! * **auto-loading an unknown command** — `unknown` → `auto_load` consults the
//!   `auto_index` array, populated by [`auto_load_index`] from `tclIndex` files
//!   found on `$auto_path`. A `tclIndex` maps a (qualified) command name to the
//!   file that `source`s its definition. Name lookup is qualified through
//!   [`auto_qualify`]. See `library/init.tcl:353` (`auto_load`), `:422`
//!   (`auto_load_index`), `:488` (`auto_qualify`).
//!
//! # What this module provides
//!
//! [`parse_pkg_index`] and [`parse_tcl_index`] extract, respectively, the
//! `package ifneeded` source targets and the `auto_index` proc→file mappings
//! from index-file *content* (tokenised with the real Tcl lexer, so nested
//! `[file join $dir x]` / quoted / braced forms are handled structurally, not
//! by regex). [`auto_qualify`] faithfully implements the name-qualification
//! rules. [`PackageResolver`] ties them together over a set of search paths
//! (an `auto_path`), resolving `package require` and auto-loaded command names
//! to the files C Tcl would load.
//!
//! The differential tests in this module verify the output against a real
//! `tclsh` (`auto_qualify`, and `pkg_mkIndex` / `auto_mkindex`-generated index
//! files) so this module cannot silently drift from C Tcl.
//!
//! [`tclPkgUnknown`]: https://www.tcl-lang.org/man/tcl/TclCmd/package.htm
//! [`auto_load_index`]: https://www.tcl-lang.org/man/tcl/TclCmd/library.htm

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::vfs::{NativeStore, SourceStore};

use tcl_lexer::{Lexer, Token, TokenType};

pub use tcl_dialect::PackagePrefer;

/// The `package prefer` mode in force at `at` in `analysis` — the
/// interpreter-global selection rule [`PackageResolver::resolve_require`]
/// needs.
///
/// `package prefer` is a monotone latch: it starts at `default`, a
/// `package prefer latest` raises it, and
/// nothing lowers it again (`package prefer stable` afterwards is silently
/// ineffective — transcript on
/// [`tcl_compiler::signature_scan::types::SignaturePackagePrefer`]). So the
/// whole state is "has a raise already run at this point", and the answer
/// needs no fold over an ordered log — just one existence test.
///
/// Ordering is [`tcl_compiler::analyser::indirection::in_effect`], the rule
/// every other "had this statement already run?" question in the resolver
/// family uses: a top-level raise counts for a `package require` written
/// anywhere in a proc body of the same file (the file loads before any body
/// runs), while a raise inside a body does not reach back to a top-level
/// require.
///
/// A **conditional** raise (inside `if` / `catch` / `try`) is ignored — it may
/// not run, and flipping the selection rule would move go-to-definition onto a
/// different release of the package.  That abstention is toward `default`.
///
/// # What `default` carries
///
/// The interpreter's own starting mode is not always `stable`:
/// `TCL_PKG_PREFER_LATEST` in the environment makes it `latest`, and on 9.0+
/// so does running an unstable build of Tcl itself (the registry's `prefer`
/// subcommand detail documents both).  Neither is a fact about the source
/// tree, so it is a caller-supplied input rather than an inference —
/// [`PackagePrefer::Stable`] unless the workspace says otherwise.
///
/// It is also where a raise in **another document** arrives.  The state is
/// interpreter-global, so a `package prefer latest` in a file that runs first
/// really does change this file's answer; along the `source` graph "runs
/// first" is a static fact, and
/// [`WorkspaceIndex::source_ancestor_prefers_latest`](crate::workspace_index::WorkspaceIndex::source_ancestor_prefers_latest)
/// answers it.  A raise reaching this file some *other* way (a load order no
/// `source` edge records) is still unseen — the abstention the import family
/// records for every cross-file event
/// (`docs/design/analysis/import-order-source-graph.md`).
#[must_use]
pub fn package_prefer_at(
    analysis: &tcl_compiler::analyser::AnalysisResult,
    at: u32,
    default: PackagePrefer,
) -> PackagePrefer {
    // Monotone latch: once raised, nothing lowers it, so an inherited
    // `latest` default is the answer whatever this document writes.
    if default == PackagePrefer::Latest {
        return PackagePrefer::Latest;
    }
    let raised = analysis.package_prefer_latest.iter().any(|p| {
        !p.conditional
            && tcl_compiler::analyser::indirection::in_effect(analysis, p.range.start(), at)
    });
    if raised {
        PackagePrefer::Latest
    } else {
        default
    }
}

/// Metadata for one `package ifneeded` declaration discovered in a
/// `pkgIndex.tcl`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PackageInfo {
    /// Package name (the `NAME` in `package ifneeded NAME VERSION …`).
    pub name: String,
    /// Declared version.
    pub version: String,
    /// Absolute paths to the Tcl implementation files the `ifneeded` script
    /// would `source`.
    ///
    /// **Empty** means "declared, but its command set is not statically
    /// enumerable" — a binary-only C extension whose `ifneeded` body just
    /// `load`s a shared object, with no companion `.tcl` in its directory.
    /// The package genuinely exists ([`PackageResolver::provides`] answers
    /// `true`, so a `package require` of it is not an unknown package), but
    /// nothing can be said about which commands it installs, so a consumer
    /// must neither claim its commands are missing nor claim they exist.
    pub source_files: Vec<PathBuf>,
    /// The file that declared this entry: the `pkgIndex.tcl`, the `.tm`
    /// module itself, or the `tclpkg.tcl` manifest, as [`Self::origin`] says.
    pub pkg_index_path: PathBuf,
    /// How the declaration was found.
    pub origin: PackageOrigin,
    /// What must hold for the interpreter to reach this declaration at all —
    /// empty for the ordinary unguarded index file.  See
    /// [`reachability`] for the guard shapes modelled.
    pub conditions: reachability::Conditions,
}

/// How a [`PackageInfo`] was declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PackageOrigin {
    /// A `package ifneeded` in a `pkgIndex.tcl`.
    PkgIndex,
    /// A Tcl module, `NAME-VERSION.tm`, which is its own implementation.
    Module,
    /// A `tcl pkg` manifest, `tclpkg.tcl`, naming the package's entry file.
    Manifest,
}

impl PackageOrigin {
    /// The origin's name as the issue-report bundle spells it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::PkgIndex => "pkgIndex",
            Self::Module => "module",
            Self::Manifest => "manifest",
        }
    }
}

impl PackageInfo {
    /// Whether a Tcl release running this index registers the declaration.
    ///
    /// `target` is the release the workspace targets; `None` (an unversioned
    /// `tcl` dialect, or a non-Tcl one) leaves every version guard undecided,
    /// so a guarded entry reports [`reachability::Availability::Conditional`]
    /// rather than being guessed either way.
    #[must_use]
    pub fn availability(
        &self,
        target: Option<tcl_dialect::TclVersion>,
    ) -> reachability::Availability {
        self.conditions.availability(target)
    }
}

/// One `proc → file` mapping from a `tclIndex` auto-load index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoIndexEntry {
    /// The (possibly namespace-qualified) command name, e.g. `::http::geturl`.
    pub proc_name: String,
    /// Absolute path to the file that defines it.
    pub source_file: PathBuf,
}

// Tokeniser-based word/command walking.

/// Tokenise `text` and group tokens into commands of words.
///
/// Each command is a `Vec` of words; each word is the run of adjacent
/// non-separator tokens between `Sep` / `Eol` boundaries (so `a$b[c]` is one
/// word). `{*}` expansion markers and comments are word/command boundaries.
pub(super) fn walk_command_words(text: &str) -> Vec<Vec<Vec<Token>>> {
    // dialect-drift-ok: on-disk `pkgIndex.tcl` / `tclIndex` auto-load index
    // content from `auto_path`, read as C Tcl's own loader reads it — not the
    // open document's Tcl, and no document dialect reaches this walk.
    let tokens = Lexer::new(text).tokenise_all().unwrap_or_default();
    let mut commands: Vec<Vec<Vec<Token>>> = Vec::new();
    let mut words: Vec<Vec<Token>> = Vec::new();
    let mut word: Vec<Token> = Vec::new();

    for tok in tokens {
        match tok.kind {
            TokenType::Comment | TokenType::Eof => {}
            TokenType::Eol => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                if !words.is_empty() {
                    commands.push(std::mem::take(&mut words));
                }
            }
            TokenType::Sep | TokenType::Expand => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            _ => word.push(tok),
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    if !words.is_empty() {
        commands.push(words);
    }
    commands
}

/// The verbatim source slice spanning `word` within `text`.
///
/// For a `[...]` command-substitution word the lexer's `Cmd` token excludes
/// the closing `]` from its span, so this returns `[list …` (no trailing
/// bracket).
pub(super) fn word_raw<'t>(text: &'t str, word: &[Token]) -> &'t str {
    let start = word[0].span.start() as usize;
    let end = word[word.len() - 1].span.end() as usize;
    text.get(start..end).unwrap_or("")
}

/// The inner script text of `word` if it is a single wrapper word
/// (`[...]` command substitution, `{...}` braced literal, or `"..."` quoted
/// word); `None` for a bare word.
pub(super) fn word_unwrap(text: &str, word: &[Token]) -> Option<String> {
    if word.len() == 1 {
        let tok = word[0];
        if matches!(tok.kind, TokenType::Cmd | TokenType::Str) {
            let start = tok.span.start() as usize + tok.content_offset as usize;
            let end = tok.span.end() as usize;
            return text.get(start..end).map(str::to_owned);
        }
    }
    let open_off = word[0].span.start() as usize;
    if word[0].in_quote && text.as_bytes().get(open_off) == Some(&b'"') {
        // Locate the closing quote with a backslash-aware forward scan; the
        // inner script is the span between the two quotes.
        let bytes = text.as_bytes();
        let mut i = open_off + 1;
        while i < bytes.len() {
            match bytes[i] {
                b'\\' => i += 2,
                b'"' => return text.get(open_off + 1..i).map(str::to_owned),
                _ => i += 1,
            }
        }
        return text.get(open_off + 1..).map(str::to_owned);
    }
    None
}

/// Extract the package-relative filename from a `source` argument word.
///
/// Accepts the two structural forms real index files use, via the tokeniser:
///
/// * `[file join $dir X …]` — path components after `$dir` joined by `/`.
/// * `$dir/X` — the path tail after a bare `$dir/` prefix.
fn source_filename(text: &str, arg: &[Token]) -> Option<String> {
    let raw = word_raw(text, arg);

    // `[file join $dir X]` — a single command-substitution word.
    if arg.len() == 1 && arg[0].kind == TokenType::Cmd {
        let start = arg[0].span.start() as usize + arg[0].content_offset as usize;
        let end = arg[0].span.end() as usize;
        let inner = text.get(start..end)?;
        let cmds = walk_command_words(inner);
        if cmds.len() != 1 {
            return None;
        }
        let words = &cmds[0];
        if words.len() < 4 {
            return None;
        }
        if word_raw(inner, &words[0]) != "file" || word_raw(inner, &words[1]) != "join" {
            return None;
        }
        if !matches!(word_raw(inner, &words[2]), "$dir" | "${dir}") {
            return None;
        }
        // `file join $dir a b c` joins path *components* with the directory
        // separator, not a space: the tail is `a/b/c`, so
        // `[file join $dir src impl.tcl]` resolves `src/impl.tcl` (issue 177).
        // Each component's surrounding quotes/braces are stripped individually
        // so a quoted component with no separator survives intact.
        let tail = words[3..]
            .iter()
            .map(|w| {
                word_raw(inner, w)
                    .trim()
                    .trim_matches(|c| c == '"' || c == '{' || c == '}')
            })
            .collect::<Vec<_>>()
            .join("/");
        return Some(tail);
    }

    // `$dir/X` — bare variable substitution immediately followed by `/tail`.
    for prefix in ["$dir/", "${dir}/"] {
        if let Some(rest) = raw.strip_prefix(prefix) {
            return Some(rest.trim().trim_matches('"').to_owned());
        }
    }
    None
}

/// Cap on `[...]`/`{...}`/`"..."` wrapper-word nesting depth
/// [`collect_source_targets`] will descend into — pathologically deep
/// nesting in a `pkgIndex.tcl` `package ifneeded` body could otherwise
/// blow the native stack when the workspace indexer scans it. See
/// `docs/design/compiler/recursive-descent-depth-limits.md`.
const MAX_SOURCE_TARGET_SCAN_DEPTH: tcl_core_types::RecursionLimit =
    tcl_core_types::RecursionLimit(256);

/// Walk `commands` collecting `source <arg>` targets that exist under
/// `pkg_dir` (per `exists`), descending into `[...]` / `{...}` / `"..."`
/// wrapper words.
///
/// `depth` is the nesting level of this call (0 at the top); past
/// [`MAX_SOURCE_TARGET_SCAN_DEPTH`] this stops descending into wrapper
/// words rather than recursing further.
fn collect_source_targets(
    text: &str,
    commands: &[Vec<Vec<Token>>],
    pkg_dir: &Path,
    exists: &dyn Fn(&Path) -> bool,
    out: &mut Vec<PathBuf>,
    depth: u32,
) {
    if MAX_SOURCE_TARGET_SCAN_DEPTH.exceeded(depth) {
        return;
    }
    for words in commands {
        for (i, word) in words.iter().enumerate() {
            if word_raw(text, word) == "source"
                && let Some(next) = words.get(i + 1)
                && let Some(filename) = source_filename(text, next)
            {
                let full = pkg_dir.join(&filename);
                if exists(&full) {
                    out.push(full);
                }
            }
        }
        for word in words {
            if let Some(inner) = word_unwrap(text, word) {
                collect_source_targets(
                    &inner,
                    &walk_command_words(&inner),
                    pkg_dir,
                    exists,
                    out,
                    depth + 1,
                );
            }
        }
    }
}

/// A package version token's accepted *format*: digits/dots with an optional
/// alpha/beta suffix (`1.0`, `2.1`, `1.0b1`). A narrow gate on an
/// already-tokenised word.
fn is_version_word(word: &str) -> bool {
    let (head, suffix) = match word.find(['a', 'b']) {
        Some(i) => (&word[..i], &word[i..]),
        None => (word, ""),
    };
    if head.is_empty() || !head.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return false;
    }
    if suffix.is_empty() {
        return true;
    }
    // `[ab]\d+`
    let mut it = suffix.bytes();
    let first = it.next();
    if !matches!(first, Some(b'a' | b'b')) {
        return false;
    }
    let digits = &suffix[1..];
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

// Public parsers.

/// Parse a `pkgIndex.tcl`'s `content`, returning a [`PackageInfo`] per literal
/// `package ifneeded NAME VERSION …` declaration.
///
/// `pkg_dir` is the directory the index lives in (`$dir` in the script);
/// `exists` decides whether a candidate implementation file is real (pass
/// `|p| p.is_file()` for the filesystem; a closure for tests). When an
/// `ifneeded` body names no source file, this falls back to every `*.tcl`
/// (other than `pkgIndex.tcl`) reported by `list_tcl_files` — matching C
/// Tcl-era `pkg_mkIndex` output, where the index always sources concrete
/// files but hand-written indices sometimes don't.  When *that* finds nothing
/// either the declaration is still returned, with an empty `source_files` —
/// see [`PackageInfo::source_files`] for what that state means and why the
/// declaration must not be dropped.
///
/// Declarations are found through the [`reachability`] scan, so a declaration
/// nested inside an `if` branch is found (the TEA "pick a Tcl 8 or Tcl 9
/// library" shape) and each one carries the guard conditions standing in
/// front of it. The resolver can filter these registrations for a specific
/// Tcl release using [`PackageInfo::availability`].
pub fn parse_pkg_index(
    content: &str,
    pkg_dir: &Path,
    pkg_index_path: &Path,
    exists: &dyn Fn(&Path) -> bool,
    list_tcl_files: &dyn Fn(&Path) -> Vec<PathBuf>,
) -> Vec<PackageInfo> {
    // A `pkgIndex.tcl` is plain Tcl whatever dialect the workspace's own
    // documents are in — `tclPkgUnknown` sources it in the ordinary
    // interpreter — so the guard vocabulary (`package`, `if`, `return`) comes
    // from the core registry, not the document's.  The lookup is cached and
    // returns a `&'static`, so this costs nothing per file.
    let registry = crate::registry_for_dialect("tcl");
    let mut out = Vec::new();
    reachability::scan(content, registry, &mut |reached| {
        let reachability::Reached {
            text,
            words,
            conditions,
        } = reached;
        if words.len() < 5 {
            return;
        }
        let name = word_raw(text, &words[2]);
        let version = word_raw(text, &words[3]);
        if !is_version_word(version) {
            return;
        }
        let body = &words[4..];
        let mut source_files = Vec::new();
        collect_source_targets(
            text,
            &[body.to_vec()],
            pkg_dir,
            exists,
            &mut source_files,
            0,
        );
        if source_files.is_empty() {
            for f in list_tcl_files(pkg_dir) {
                if f.file_name().is_some_and(|n| n != "pkgIndex.tcl") {
                    source_files.push(f);
                }
            }
        }
        // A declaration with no implementation *file* is still a declaration.
        // The `load`-only C extension (`package ifneeded pix 0.8 [list apply
        // {dir {… load [file join $dir $os $lib] Pix}} $dir]`, whose directory
        // holds nothing but `pkgIndex.tcl` and the shared object) is the
        // shape that must not be dropped: parsing the name and version and
        // then throwing them away makes `provides("pix")` false for a
        // package plainly declared in the workspace, and every W120 in any
        // document requiring it is then suppressed as "unknowable".
        //
        // Recording it with an empty `source_files` is the honest state: the
        // package **exists**, its command set is **not statically
        // enumerable**.  Consumers already distinguish the two — `resolve`
        // answers an empty file list, so nothing tries to read a shared object
        // as Tcl, while `provides` answers `true`.
        out.push(PackageInfo {
            name: name.to_owned(),
            version: version.to_owned(),
            source_files,
            pkg_index_path: pkg_index_path.to_owned(),
            origin: PackageOrigin::PkgIndex,
            conditions,
        });
    });
    out
}

/// The packages a Tcl module file provides, or empty when `path` is not one.
///
/// A module is `NAME-VERSION.tm`; `tcl::tm` finds `a::b` at `ROOT/a/b-V.tm`
/// for whichever directory `ROOT` the program added with `tcl::tm::path add`.
/// That root is not known statically, so every enclosing directory up to
/// `scan_root` is taken as a possible one: `ROOT/a/b-1.0.tm` provides `b`,
/// `a::b` and so on. A name the program never asks for costs nothing.
#[must_use]
pub fn tcl_module_packages(path: &Path, scan_root: &Path) -> Vec<PackageInfo> {
    let Some(stem) = path
        .extension()
        .filter(|ext| *ext == "tm")
        .and_then(|_| path.file_stem())
        .and_then(|stem| stem.to_str())
    else {
        return Vec::new();
    };
    let Some((leaf, version)) = stem.rsplit_once('-') else {
        return Vec::new();
    };
    if leaf.is_empty() || !is_version_word(version) {
        return Vec::new();
    }
    let mut segments: Vec<String> = path
        .parent()
        .and_then(|dir| dir.strip_prefix(scan_root).ok())
        .map_or_else(Vec::new, |rel| {
            rel.components()
                .filter_map(|c| c.as_os_str().to_str().map(str::to_owned))
                .collect()
        });
    let mut out = Vec::new();
    loop {
        let mut name = segments.join("::");
        if !name.is_empty() {
            name.push_str("::");
        }
        name.push_str(leaf);
        out.push(PackageInfo {
            name,
            version: version.to_owned(),
            source_files: vec![path.to_path_buf()],
            pkg_index_path: path.to_path_buf(),
            origin: PackageOrigin::Module,
            conditions: reachability::Conditions::default(),
        });
        if segments.is_empty() {
            break;
        }
        segments.remove(0);
    }
    out.reverse();
    out
}

/// The packages a `tclpkg.tcl` manifest declares: its `name` and every name
/// it `provides`, at its `version`, implemented by its `entry` file. Empty for
/// a manifest with no version, no entry, or that does not evaluate.
#[must_use]
pub fn manifest_packages(content: &str, manifest_path: &Path) -> Vec<PackageInfo> {
    let Ok(manifest) = tcl_pkg_model::manifest::load_manifest_text(content, manifest_path.to_str())
    else {
        return Vec::new();
    };
    let (Some(version), Some(dir)) = (manifest.version.as_ref(), manifest_path.parent()) else {
        return Vec::new();
    };
    if manifest.entry.is_empty() {
        return Vec::new();
    }
    let entry = dir.join(&manifest.entry);
    std::iter::once(manifest.name.clone())
        .chain(manifest.provides.iter().cloned())
        .filter(|name| !name.is_empty())
        .map(|name| PackageInfo {
            name,
            version: version.to_string(),
            source_files: vec![entry.clone()],
            pkg_index_path: manifest_path.to_path_buf(),
            origin: PackageOrigin::Manifest,
            conditions: reachability::Conditions::default(),
        })
        .collect()
}

/// Parse a `tclIndex` auto-load index's `content` into proc→file mappings.
///
/// Handles both formats `auto_load_index` reads (`library/init.tcl:446`):
///
/// * **version 2.0** — `set auto_index(NAME) [list source [file join $dir F]]`
///   (also `::tcl::Pkg::source` and an `-encoding utf-8` flag), and
/// * **old format** — `# Tcl autoload index file: each line identifies a Tcl`
///   followed by `NAME FILE` lines.
///
/// `index_dir` is the directory the index lives in; `exists` gates referenced
/// files (pass `|p| p.is_file()`).
pub fn parse_tcl_index(
    content: &str,
    index_dir: &Path,
    exists: &dyn Fn(&Path) -> bool,
) -> Vec<AutoIndexEntry> {
    let mut entries = Vec::new();
    let first_line = content.lines().next().unwrap_or("");
    let old_format = first_line == "# Tcl autoload index file: each line identifies a Tcl";

    if old_format {
        for line in content.lines().skip(1) {
            let line = line.trim();
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            // `NAME FILE` — exactly two whitespace-separated words.
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() != 2 {
                continue;
            }
            push_auto_entry(parts[0], parts[1], index_dir, exists, &mut entries);
        }
        return entries;
    }

    // Version 2.0: structurally match each `set auto_index(NAME) [list … source
    // … [file join $dir FILE]]` command via the tokeniser.
    for words in walk_command_words(content) {
        if words.len() != 3 {
            continue;
        }
        if word_raw(content, &words[0]) != "set" {
            continue;
        }
        let Some(proc_name) = auto_index_key(word_raw(content, &words[1])) else {
            continue;
        };
        let Some(inner) = word_unwrap(content, &words[2]) else {
            continue;
        };
        // `[list ?::tcl::Pkg::?source ?-encoding utf-8? [file join $dir FILE]]`.
        let cmds = walk_command_words(&inner);
        if cmds.len() != 1 {
            continue;
        }
        let lw = &cmds[0];
        let Some(src_arg) = list_source_file_arg(&inner, lw) else {
            continue;
        };
        if let Some(filename) = source_filename(&inner, src_arg) {
            push_auto_entry(proc_name, &filename, index_dir, exists, &mut entries);
        }
    }
    entries
}

/// Extract `NAME` from an `auto_index(NAME)` array-element word.
fn auto_index_key(raw: &str) -> Option<&str> {
    let inner = raw.strip_prefix("auto_index(")?.strip_suffix(')')?;
    Some(inner.trim())
}

/// In a `[list …]` body, find the argument word that names the source file:
/// the word *after* a `source` / `::tcl::Pkg::source` word, skipping an
/// `-encoding <enc>` option pair.
fn list_source_file_arg<'w>(inner: &str, words: &'w [Vec<Token>]) -> Option<&'w Vec<Token>> {
    let mut i = 0;
    // Find the `source` verb.
    while i < words.len() {
        let w = word_raw(inner, &words[i]);
        if w == "source" || w == "::tcl::Pkg::source" {
            break;
        }
        i += 1;
    }
    i += 1; // step past the source verb
    // Optional `-encoding <enc>` pair.
    if words.get(i).map(|w| word_raw(inner, w)) == Some("-encoding") {
        i += 2;
    }
    words.get(i)
}

fn push_auto_entry(
    proc_name: &str,
    filename: &str,
    index_dir: &Path,
    exists: &dyn Fn(&Path) -> bool,
    out: &mut Vec<AutoIndexEntry>,
) {
    let filename = filename.trim().trim_matches('"');
    let full = index_dir.join(filename);
    if exists(&full) {
        out.push(AutoIndexEntry {
            proc_name: proc_name.trim().to_owned(),
            source_file: full,
        });
    }
}

/// The package names a file makes available: every literal `package require
/// NAME` (with optional `-exact`) plus every `package provide NAME`.
///
/// Used to chase the *transitive* closure of a `package require` — a package
/// whose implementation does `package require Tk` (transitively) makes `Tk`
/// available, exactly as C Tcl would once that package's `ifneeded` script
/// runs. A non-literal name (`package require $x`) is skipped: its provided
/// set is unknowable statically, and the caller treats that conservatively.
#[must_use]
pub fn package_requires_in(content: &str) -> Vec<String> {
    let mut names = Vec::new();
    for words in walk_command_words(content) {
        if words.len() < 3 || word_raw(content, &words[0]) != "package" {
            continue;
        }
        let sub = word_raw(content, &words[1]);
        let name = match sub {
            "require" => {
                // `package require ?-exact? NAME ?version?`
                let idx = if word_raw(content, &words[2]) == "-exact" {
                    3
                } else {
                    2
                };
                words.get(idx).map(|w| word_raw(content, w))
            }
            "provide" => Some(word_raw(content, &words[2])),
            _ => None,
        };
        if let Some(name) = name
            && !name.is_empty()
            && !name.contains(['$', '[', '{'])
        {
            names.push(name.to_owned());
        }
    }
    names
}

// Name qualification (exact port of C Tcl's auto_qualify).

/// Faithful port of C Tcl's `auto_qualify` (`library/init.tcl:488`).
///
/// Returns the candidate fully-qualified names an auto-load lookup tries for
/// command `cmd` used in namespace `namespace` (a canonical namespace as from
/// `namespace current`, e.g. `::` or `::sub`). For historical reasons a global
/// command has *no* leading `::` in its `auto_index` key, so `::global` →
/// `global`. A relative name in a non-global namespace yields two candidates
/// (namespace-qualified, then global-relative).
#[must_use]
pub fn auto_qualify(cmd: &str, namespace: &str) -> Vec<String> {
    // `regsub -all {::+} $cmd :: cmd` — collapse runs of >=2 colons to `::`
    // and count how many such runs there were.
    let (cmd, n) = collapse_colons(cmd);

    if let Some(without_prefix) = cmd.strip_prefix("::").map(str::to_owned) {
        return if n > 1 {
            // (::foo::bar, *) -> ::foo::bar
            vec![cmd]
        } else {
            // (::global, *) -> global
            vec![without_prefix]
        };
    }

    if n == 0 {
        if namespace == "::" {
            // (nocolons, ::) -> nocolons
            vec![cmd]
        } else {
            // (nocolons, ::sub) -> ::sub::nocolons nocolons
            vec![format!("{namespace}::{cmd}"), cmd]
        }
    } else if namespace == "::" {
        // (foo::bar, ::) -> ::foo::bar
        vec![format!("::{cmd}")]
    } else {
        // (foo::bar, ::sub) -> ::sub::foo::bar ::foo::bar
        vec![format!("{namespace}::{cmd}"), format!("::{cmd}")]
    }
}

/// Collapse maximal runs of two-or-more `:` to `::`, returning the normalised
/// string and the number of runs collapsed (the `regsub -all {::+}` count).
fn collapse_colons(cmd: &str) -> (String, usize) {
    let bytes = cmd.as_bytes();
    let mut out = String::with_capacity(cmd.len());
    let mut n = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b':' {
            let mut j = i;
            while j < bytes.len() && bytes[j] == b':' {
                j += 1;
            }
            let run = j - i;
            if run >= 2 {
                out.push_str("::");
                n += 1;
            } else {
                out.push(':');
            }
            i = j;
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    (out, n)
}

// PackageResolver — ties the parsers to a set of search paths (auto_path).

/// Resolves `package require` and auto-loaded command names to the files C
/// Tcl would load, by scanning `pkgIndex.tcl` / `tclIndex` files across a set
/// of search paths (an `auto_path`).
///
/// Every provider discovered for a name is kept, in discovery order (each
/// search path in turn, its subdirectories sorted by name). Which one a
/// `package require` picks is decided by [`PackageResolver::resolve_require`]
/// with C Tcl's own selection rule — the highest acceptable version, not the
/// first discovered — and *ties are broken by discovery order*, so listing a
/// workspace-local copy first still shadows an equally-versioned installed
/// one.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PackageResolver {
    packages: HashMap<String, Vec<PackageInfo>>,
    auto_index: HashMap<String, Vec<PathBuf>>,
    /// The `tclIndex` that first named each auto-loadable file.
    tcl_index_of: HashMap<PathBuf, PathBuf>,
    scanned_dirs: HashSet<PathBuf>,
    #[serde(skip, default = "next_resolver_revision")]
    revision: u64,
}

/// Source of [`PackageResolver::revision`] values.
///
/// Drawn from one process-wide counter (rather than a per-resolver `+= 1`) so a
/// revision identifies *which* database state, not just how many mutations it
/// has seen: the server replaces the resolver wholesale on a rescan
/// (`*package_resolver.write().await = resolver`), and a per-instance counter
/// would let a fresh resolver's low revision collide with an older, already-
/// cached one. Every value handed out here is unique for the process lifetime,
/// so "same revision" means "same resolver contents" for any consumer caching
/// a derived view.
static RESOLVER_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn next_resolver_revision() -> u64 {
    RESOLVER_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Default for PackageResolver {
    fn default() -> Self {
        Self {
            packages: HashMap::new(),
            auto_index: HashMap::new(),
            tcl_index_of: HashMap::new(),
            scanned_dirs: HashSet::new(),
            revision: next_resolver_revision(),
        }
    }
}

impl PackageResolver {
    /// Stable encoding of the package and autoload answers, including their order.
    #[must_use]
    pub fn diagnostic_inputs(&self) -> Option<Vec<u8>> {
        use std::collections::BTreeMap;
        let packages: BTreeMap<_, _> = self.packages.iter().collect();
        let auto_index: BTreeMap<_, _> = self.auto_index.iter().collect();
        let tcl_indexes: BTreeMap<_, _> = self.tcl_index_of.iter().collect();
        serde_json::to_vec(&(packages, auto_index, tcl_indexes)).ok()
    }

    /// A new, empty resolver.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An opaque token identifying this resolver's current contents.
    ///
    /// Bumped by every mutation of the package database
    /// ([`Self::add_pkg_index`] and [`Self::add_tcl_index`], including the
    /// calls [`Self::scan_path`] / [`Self::scan_tree`] make when they discover
    /// index files) and unique across resolver instances, so a consumer
    /// caching something derived from the package database (the recovery
    /// known-command widening in `tcl-lsp-server`) can tell whether its cache
    /// is still valid without diffing the database. A scan that discovers no
    /// index files records the directory as visited but leaves the revision
    /// unchanged — nothing a consumer can derive differs, so its caches stay
    /// valid.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Note a mutation: take a fresh, process-unique revision.
    fn invalidate(&mut self) {
        self.revision = next_resolver_revision();
    }

    /// Record a parsed `pkgIndex.tcl`'s declarations, appended in discovery
    /// order (selection among them is
    /// [`Self::resolve_require`]'s job, not this one's).
    pub fn add_pkg_index(&mut self, infos: Vec<PackageInfo>) {
        self.invalidate();
        for info in infos {
            self.packages
                .entry(info.name.clone())
                .or_default()
                .push(info);
        }
    }

    /// Record a parsed `tclIndex`'s declarations.
    pub fn add_tcl_index(&mut self, entries: Vec<AutoIndexEntry>) {
        self.invalidate();
        for entry in entries {
            self.auto_index
                .entry(entry.proc_name)
                .or_default()
                .push(entry.source_file);
        }
    }

    /// Whether this directory has already contributed package metadata.
    #[must_use]
    pub fn scanned_path(&self, path: &Path) -> bool {
        self.scanned_dirs.contains(path)
    }

    /// Scan one directory and its **immediate subdirectories** for
    /// `pkgIndex.tcl` and `tclIndex` files, mirroring `tclPkgUnknown`'s
    /// `glob -directory $dir -join * pkgIndex.tcl` plus the `$dir/pkgIndex.tcl`
    /// case (`library/package.tcl:486-534`). Idempotent per directory.
    ///
    /// Reads the real filesystem; [`Self::scan_path_in`] is the same scan over
    /// a caller-supplied [`SourceStore`].
    pub fn scan_path(&mut self, dir: &Path) {
        self.scan_path_in(&NativeStore, dir);
    }

    /// [`Self::scan_path`] against `store` rather than `std::fs`, so a host
    /// that has the bytes but no filesystem (the browser worker) builds the
    /// same package database from them. See [`crate::vfs`].
    pub fn scan_path_in(&mut self, store: &dyn SourceStore, dir: &Path) {
        if !store.is_dir(dir) {
            return;
        }
        // The directory itself, then each immediate subdirectory in name
        // order — `read_dir` order is filesystem-dependent, and discovery
        // order decides which provider an unconstrained `resolve` answers, so
        // it must not vary across machines.
        for path in self.scan_directory(store, dir, dir, true) {
            self.scan_directory(store, &path, dir, false);
        }
    }

    /// Recursively scan a directory tree (bounded to `max_dirs` directories)
    /// for `pkgIndex.tcl` / `tclIndex` files.
    ///
    /// Unlike [`Self::scan_path`] — which follows C Tcl's `auto_path` rule of
    /// scanning a directory and its *immediate* subdirectories — this walks
    /// the whole tree, the right behaviour for an IDE workspace root where a
    /// project may nest its packages arbitrarily deep (a full recursive walk).
    /// The `max_dirs` cap keeps a huge tree from stalling the scan.
    ///
    /// Reads the real filesystem; [`Self::scan_tree_in`] is the same walk over
    /// a caller-supplied [`SourceStore`].
    pub fn scan_tree(&mut self, root: &Path, max_dirs: usize) {
        self.scan_tree_in(&NativeStore, root, max_dirs);
    }

    /// [`Self::scan_tree`] against `store` rather than `std::fs`. See
    /// [`Self::scan_path_in`].
    pub fn scan_tree_in(&mut self, store: &dyn SourceStore, root: &Path, max_dirs: usize) {
        let mut stack = vec![root.to_path_buf()];
        let mut visited = 0usize;
        while let Some(dir) = stack.pop() {
            if visited >= max_dirs {
                break;
            }
            if !store.is_dir(&dir) {
                continue;
            }
            visited += 1;
            // Reverse-sorted push so the LIFO pop visits children in name
            // order, keeping discovery order machine-independent.
            stack.extend(
                self.scan_directory(store, &dir, root, true)
                    .into_iter()
                    .rev(),
            );
        }
    }

    /// Scan package declarations on the first visit and optionally collect
    /// sorted children from the same listing. Module names are relative to
    /// `tm_root` (see [`tcl_module_packages`]).
    fn scan_directory(
        &mut self,
        store: &dyn SourceStore,
        dir: &Path,
        tm_root: &Path,
        collect_subdirs: bool,
    ) -> Vec<PathBuf> {
        let first_visit = self.scanned_dirs.insert(dir.to_path_buf());
        if first_visit {
            let pkg_index = dir.join("pkgIndex.tcl");
            if store.is_file(&pkg_index)
                && let Ok(content) = store.read_to_string(&pkg_index)
            {
                let infos =
                    parse_pkg_index(&content, dir, &pkg_index, &|p| store.is_file(p), &|d| {
                        list_tcl_files(store, d)
                    });
                self.add_pkg_index(infos);
            }
            let manifest = dir.join(tcl_pkg_model::manifest::MANIFEST_FILENAME);
            if store.is_file(&manifest)
                && let Ok(content) = store.read_to_string(&manifest)
            {
                let infos = manifest_packages(&content, &manifest);
                if !infos.is_empty() {
                    self.add_pkg_index(infos);
                }
            }
        }
        let mut subdirs = Vec::new();
        // `tclIndex` is matched case-insensitively (`tclIndex` / `tclindex`).
        if (first_visit || collect_subdirs)
            && let Ok(mut entries) = store.read_dir(dir)
        {
            entries.sort_by(|a, b| a.path.cmp(&b.path));
            for entry in entries {
                if first_visit {
                    if entry
                        .path
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("tclindex"))
                        && let Ok(content) = store.read_to_string(&entry.path)
                    {
                        let directory = entry.path.parent().unwrap_or(dir);
                        let declarations =
                            parse_tcl_index(&content, directory, &|path| store.is_file(path));
                        for declared in &declarations {
                            self.tcl_index_of
                                .entry(declared.source_file.clone())
                                .or_insert_with(|| entry.path.clone());
                        }
                        self.add_tcl_index(declarations);
                    } else {
                        let modules = tcl_module_packages(&entry.path, tm_root);
                        if !modules.is_empty() && store.is_file(&entry.path) {
                            self.add_pkg_index(modules);
                        }
                    }
                }
                // Regular entries already carry their type. Ask the store
                // about symlinks to match C Tcl's auto_path walk.
                if collect_subdirs && (entry.is_dir || !entry.is_file && store.is_dir(&entry.path))
                {
                    subdirs.push(entry.path);
                }
            }
        }
        subdirs
    }

    /// Resolve a `package require NAME ?VERSION?` to its implementation files.
    ///
    /// Shorthand for [`Self::resolve_require`] with `exact` false and the
    /// interpreter's default `package prefer` mode; see there for the
    /// selection rule and its oracle.
    #[must_use]
    pub fn resolve(&self, name: &str, version: Option<&str>) -> Vec<PathBuf> {
        self.resolve_require(name, version, false, PackagePrefer::default())
    }

    /// Resolve a `package require ?-exact? NAME ?VERSION?` to its
    /// implementation files, empty when nothing acceptable is on the scanned
    /// paths (which includes the "constraint no provider satisfies" case —
    /// never a silent fallback to some other release).
    ///
    /// The selection is [`tcl_dialect::select_package_version`], a port of C
    /// Tcl's `SelectPackage`: among the providers satisfying the requirement,
    /// the **highest** version wins, preferring the highest *stable* one
    /// unless `prefer` says otherwise ([`PackagePrefer::Stable`] is the
    /// interpreter default on 8.6.14 and 9.0.4 alike; the caller derives the
    /// mode in force at its own `package require` with
    /// [`package_prefer_at`]).
    ///
    /// | Written | Means | picks, from 1.5 + 2.3 |
    /// |---------|-------|-----------------------|
    /// | *(none)* | `0-` — every version is acceptable | 2.3 |
    /// | `1.2` | `[1.2, 2)` — up to but excluding the next major | 1.5 |
    /// | `2.0` | `[2.0, 3)` | 2.3 |
    /// | `2.0-` | `[2.0, ∞)` | 2.3 |
    /// | `2.0-2.2` | `[2.0, 2.2)` | *nothing* |
    /// | `-exact 2.0` | the degenerate range `2.0-2.0` | *nothing* |
    ///
    /// `-exact` is the requirement `VERSION-VERSION`
    /// ([`tcl_dialect::exact_requirement`]) — the same shape `tclPkg.c` builds
    /// — so it accepts a trailing-zero spelling of the same release (`2.0.0`)
    /// and rejects both a later release and that release's alpha (`2.0a1`).
    /// `-exact` with no version is `package require -exact NAME`, which real
    /// Tcl rejects as a syntax error; it is treated here as unconstrained.
    ///
    /// **Equal-comparing duplicate providers contribute every one of their
    /// files**. C Tcl collapses two `package ifneeded`
    /// registrations whose versions compare equal (`1.0` / `1.0.0`, `5` /
    /// `0005`) into one entry, keeping the *first* registration's version
    /// string and the *last* one's script — and the registration order is
    /// `glob` order, i.e. filesystem order, so which script that is varies by
    /// machine and no oracle can pin it. [`Self::select_provider`] keeps the
    /// first-discovered provider, which is deterministic and is also the one
    /// whose version string C Tcl reports; this returns the union of the
    /// equal-comparing providers' files, in discovery order, because the
    /// question it answers is "which files may hold this package's
    /// definitions" and the honest answer names all of them rather than
    /// betting on a filesystem order. Navigation then finds a symbol in
    /// whichever copy really loaded, instead of silently missing it half the
    /// time.
    #[must_use]
    pub fn resolve_require(
        &self,
        name: &str,
        version: Option<&str>,
        exact: bool,
        prefer: PackagePrefer,
    ) -> Vec<PathBuf> {
        self.resolve_require_for_tcl(name, version, exact, prefer, None)
    }

    /// Resolve a requirement for a known Tcl release, excluding registry
    /// entries whose `pkgIndex.tcl` guards rule out that interpreter.
    /// Unknown target releases keep conditional entries eligible.
    #[must_use]
    pub fn resolve_require_for_tcl(
        &self,
        name: &str,
        version: Option<&str>,
        exact: bool,
        prefer: PackagePrefer,
        target: Option<tcl_dialect::TclVersion>,
    ) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = Vec::new();
        for info in self.select_providers(name, version, exact, prefer, target) {
            for file in &info.source_files {
                if !files.contains(file) {
                    files.push(file.clone());
                }
            }
        }
        files
    }

    /// Implementation files registered for any release of a package.
    pub fn provider_files(&self, name: &str) -> impl Iterator<Item = &Path> {
        self.declarations(name)
            .iter()
            .flat_map(|provider| provider.source_files.iter().map(PathBuf::as_path))
    }

    /// The single `package ifneeded` declaration a
    /// `package require ?-exact? NAME ?VERSION?` would evaluate, or `None`
    /// when no scanned provider is acceptable.  The full-fidelity form of
    /// [`Self::resolve_require`], for a caller that needs the chosen release's
    /// version or index file rather than just its sources.
    ///
    /// With several providers whose versions compare *equal*, this is the
    /// **first-discovered** one — the entry whose version string C Tcl keeps
    /// when it collapses them (see [`Self::resolve_require`] for why the file
    /// list is nonetheless the union).
    #[must_use]
    pub fn select_provider(
        &self,
        name: &str,
        version: Option<&str>,
        exact: bool,
        prefer: PackagePrefer,
    ) -> Option<&PackageInfo> {
        self.select_providers(name, version, exact, prefer, None)
            .into_iter()
            .next()
    }

    /// Every provider of `name` whose version compares **equal** to the one
    /// `package require ?-exact? NAME ?VERSION?` selects, in discovery order —
    /// the first is the one C Tcl reports the version of, and the set is what
    /// its collapsed `ifneeded` entry could be running.
    ///
    /// Empty when no scanned provider is acceptable (which includes the
    /// "constraint no provider satisfies" case — never a silent fallback to
    /// some other release).
    #[must_use]
    fn select_providers(
        &self,
        name: &str,
        version: Option<&str>,
        exact: bool,
        prefer: PackagePrefer,
        target: Option<tcl_dialect::TclVersion>,
    ) -> Vec<&PackageInfo> {
        let infos: Vec<_> = self
            .declarations(name)
            .iter()
            .filter(|info| info.availability(target) != reachability::Availability::Unavailable)
            .collect();
        let requirement = version.map(|v| {
            if exact {
                tcl_dialect::exact_requirement(v)
            } else {
                v.to_owned()
            }
        });
        let requirements: Vec<&str> = requirement.as_deref().into_iter().collect();
        let versions: Vec<&str> = infos.iter().map(|i| i.version.as_str()).collect();
        let Some(chosen) = tcl_dialect::select_package_version(&versions, &requirements, prefer)
        else {
            return Vec::new();
        };
        let chosen_version = versions[chosen];
        infos
            .into_iter()
            .filter(|info| {
                // Acceptable in its own right — an unparseable version string
                // is skipped by `SelectPackage` and must not be dragged in by
                // the lenient comparison `compare_versions` falls back to for
                // one.
                tcl_dialect::select_package_version(&[info.version.as_str()], &requirements, prefer)
                    .is_some()
                    && tcl_dialect::compare_versions(&info.version, chosen_version)
                        == core::cmp::Ordering::Equal
            })
            .collect()
    }

    /// Whether the scanned paths know how to provide `name`.
    #[must_use]
    pub fn provides(&self, name: &str) -> bool {
        self.packages.contains_key(name)
    }

    /// Every declaration of `name` the scanned paths hold, in discovery
    /// order, whatever its version.
    #[must_use]
    pub fn declarations(&self, name: &str) -> &[PackageInfo] {
        self.packages.get(name).map_or(&[], Vec::as_slice)
    }

    /// The transitive set of package names available once `roots` are
    /// required.
    ///
    /// Starts from `roots` (a document's own `package require` names) and, for
    /// each *resolvable* package, reads its implementation files (`read_file`)
    /// and folds in the packages they `require` / `provide`, to a fixpoint.
    /// This mirrors C Tcl evaluating each `ifneeded` script, which may itself
    /// `package require` further packages: e.g. a wrapper whose body does
    /// `package require Tk` makes `Tk` available transitively. The returned
    /// set includes `roots`. Unresolvable roots simply contribute only
    /// themselves (their provided set is unknowable here — the caller decides
    /// how to treat that).
    #[must_use]
    pub fn transitive_available_packages(
        &self,
        roots: &[String],
        read_file: &dyn Fn(&Path) -> Option<String>,
    ) -> HashSet<String> {
        let mut available: HashSet<String> = HashSet::new();
        let mut work: Vec<String> = roots.to_vec();
        while let Some(pkg) = work.pop() {
            if !available.insert(pkg.clone()) {
                continue;
            }
            for file in self.resolve(&pkg, None) {
                if let Some(content) = read_file(&file) {
                    for req in package_requires_in(&content) {
                        if !available.contains(&req) {
                            work.push(req);
                        }
                    }
                }
            }
        }
        available
    }

    /// Resolve an auto-loaded command `cmd` (used in `namespace`) to the files
    /// that would define it, trying each [`auto_qualify`] candidate in order —
    /// the same lookup `auto_load` performs against `auto_index`.
    #[must_use]
    pub fn resolve_auto_command(&self, cmd: &str, namespace: &str) -> Vec<PathBuf> {
        for candidate in auto_qualify(cmd, namespace) {
            if let Some(files) = self.auto_index.get(&candidate) {
                return files.clone();
            }
        }
        Vec::new()
    }

    /// The commands `namespace import PATTERN`, run in `namespace`, would
    /// auto-load, each with the files that define it: C Tcl's `auto_import`.
    ///
    /// A pattern with no namespace qualifier imports nothing. Each
    /// [`auto_qualify`] candidate of the pattern is glob-matched against the
    /// `auto_index` keys that share its qualifiers. Sorted by command name.
    #[must_use]
    pub fn resolve_auto_import(&self, pattern: &str, namespace: &str) -> Vec<(&str, &[PathBuf])> {
        if !pattern.contains("::") {
            return Vec::new();
        }
        let qualifiers = |name: &str| name.rsplit_once("::").map_or("", |(ns, _)| ns).to_owned();
        let mut hits: Vec<(&str, &[PathBuf])> = Vec::new();
        for candidate in auto_qualify(pattern, namespace) {
            let wanted = qualifiers(&candidate);
            for (name, files) in &self.auto_index {
                if qualifiers(name) == wanted
                    && tcl_syntax::glob::string_match(&candidate, name)
                    && !hits.iter().any(|(seen, _)| *seen == name.as_str())
                {
                    hits.push((name.as_str(), files.as_slice()));
                }
            }
        }
        hits.sort_by(|a, b| a.0.cmp(b.0));
        hits
    }

    /// The `tclIndex` that declared `file` auto-loadable, if one did.
    #[must_use]
    pub fn tcl_index_for(&self, file: &Path) -> Option<&Path> {
        self.tcl_index_of.get(file).map(PathBuf::as_path)
    }

    /// Every package name known to the scanned paths.
    #[must_use]
    pub fn package_names(&self) -> Vec<&str> {
        self.packages.keys().map(String::as_str).collect()
    }

    /// All declarations, including alternate versions and guarded registrations.
    pub fn registrations(&self) -> impl Iterator<Item = &PackageInfo> {
        self.packages.values().flatten()
    }

    /// Every auto-loadable command name known to the scanned paths.
    #[must_use]
    pub fn auto_command_names(&self) -> Vec<&str> {
        self.auto_index.keys().map(String::as_str).collect()
    }

    /// Whether the scanned `auto_path` can auto-load the bare command `cmd`
    /// (used in `namespace`) — i.e. some `tclIndex` on the path maps one of its
    /// [`auto_qualify`] candidates to a defining file.
    ///
    /// This is the package-database analogue of the built-in command registry:
    /// a command an installed library makes available through its auto-load
    /// index is as *resolvable* as a built-in, so the unknown-command (W123)
    /// check must treat it as known rather than flag it. The
    /// decision is data-driven — it never matches on a specific command name.
    #[must_use]
    pub fn auto_loads_command(&self, cmd: &str, namespace: &str) -> bool {
        !self.resolve_auto_command(cmd, namespace).is_empty()
    }

    /// The union of command names defined by the implementation files of every
    /// package in `available`, each resolved to its source files (via
    /// [`Self::resolve`]) and then read + parsed by the caller-supplied
    /// `defined_commands` extractor.
    ///
    /// The extractor is injected (rather than parsing here) so the command-name
    /// discovery can run through the compiler's registry-driven symbol-definer
    /// machinery — the same `proc` / `oo::class` / `interp alias` set the
    /// analyser records — instead of a hand-rolled `proc`-name scan. Keeping it
    /// out of the resolver also keeps this crate's package database free of a
    /// compile dependency on the analyser and makes the method unit-testable
    /// with a stub extractor.
    ///
    /// Used by the W123 refinement for a command provided by a `pkgIndex.tcl`
    /// package with no `tclIndex` (so [`Self::auto_loads_command`] can't see it)
    /// that the document's requires — or the requires it inherits from a
    /// `source` ancestor / entry point — pull in.
    #[must_use]
    pub fn package_defined_commands(
        &self,
        available: &[String],
        target: Option<tcl_dialect::TclVersion>,
        defined_commands: &dyn Fn(&Path) -> Vec<String>,
    ) -> HashSet<String> {
        let mut out = HashSet::new();
        for pkg in available {
            for file in self.reachable_files(pkg, target) {
                out.extend(defined_commands(&file));
            }
        }
        out
    }

    /// The implementation files of `name` that a Tcl release `target` would
    /// actually load, skipping any `package ifneeded` its `pkgIndex.tcl`
    /// guards out ([`reachability`]).
    ///
    /// A declaration whose guards cannot be decided
    /// ([`reachability::Availability::Conditional`]) counts as loadable: the
    /// scan does not know it *won't* run, and treating "unsure" as "absent"
    /// would resurrect exactly the false unknown-command reports this
    /// modelling exists to remove.
    #[must_use]
    pub fn reachable_files(
        &self,
        name: &str,
        target: Option<tcl_dialect::TclVersion>,
    ) -> Vec<PathBuf> {
        let Some(infos) = self.packages.get(name) else {
            return Vec::new();
        };
        infos
            .iter()
            .filter(|i| i.availability(target) != reachability::Availability::Unavailable)
            .flat_map(|i| i.source_files.iter().cloned())
            .collect()
    }
}

/// List the `*.tcl` files directly in `dir` (the `pkg_mkIndex` fallback),
/// sorted by name for machine-independent output.
fn list_tcl_files(store: &dyn SourceStore, dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Ok(entries) = store.read_dir(dir) {
        for entry in entries {
            if entry.path.extension().is_some_and(|e| e == "tcl") {
                files.push(entry.path);
            }
        }
    }
    files.sort();
    files
}

pub mod reachability;

#[cfg(test)]
mod tests;
