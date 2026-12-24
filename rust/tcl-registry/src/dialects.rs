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

//! Dialect detection heuristics.
//!
//! The dialect *types* — `SpecSurface`, the `DialectProfile` catalogue — live
//! in the foundational `tcl-dialect` crate (dialect-profile-model.md §3) so
//! layers below the registry (tcl-lexer, tcl-syntax) consume the same source
//! of truth.
//!
//! What lives here is dialect *detection*: the directive /
//! shebang / content-signature / version-guard heuristics, which tokenise
//! source text and therefore need `tcl_lexer` — they sit above the lexer,
//! unlike the vocabulary itself.

use tcl_dialect::{CorePackageRole, TclVersion};

/// Number of leading lines scanned for a `# tcl-dialect:` directive.
pub const DIALECT_DIRECTIVE_SCAN_LINES: usize = 5;

/// `true` when the ASCII byte is a `\w` word character.
fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// The oldest Tcl release line admitted by these written alternatives.
fn version_requirement(words: &[ScanWord], exact: bool) -> Option<TclVersion> {
    crate::version::alternatives_lower_bound(
        words.iter().map(|word| Some(word.text.as_str())),
        exact,
    )
    .and_then(TclVersion::from_package_version)
}

/// Maximum nesting depth `scan_tokens_for_tcl_version` descends into command
/// substitutions / braced words. The version guard is always near the top of a
/// file at shallow nesting (`if { [package vsatisfies …] }` is depth 2), so a
/// small bound keeps the scan cheap while covering every real idiom.
const VERSION_SCAN_DEPTH: u8 = 8;

/// One word of a tokenised command: its lexer kind and delimiter-stripped text.
struct ScanWord {
    kind: tcl_lexer::TokenType,
    text: String,
}

/// Tokenise `script` and search its *command structure* for a Tcl version
/// requirement, descending into command substitutions (`[…]`) and braced words
/// (`{…}`) so a guard nested inside `if { … }` is found too. Recognises both:
///
/// - `package require ?-exact? Tcl <x.y>` — the direct minimum-version require;
/// - `package vsatisfies [package require Tcl] <x.y>` — the idiomatic runtime
///   guard (Tcl 9's own `tclshrc` uses exactly this).
///
/// Working from tokens rather than raw text means a commented-out or
/// string-literal `package require` never matches (the lexer classes those as
/// `Comment` / a single quoted word), and bracket / brace nesting is handled
/// structurally instead of by fragile delimiter counting. Returns the first
/// `<major.minor>` found in reading order, or `None`.
fn scan_tokens_for_tcl_version(script: &str, depth: u8) -> Option<TclVersion> {
    if depth >= VERSION_SCAN_DEPTH {
        return None;
    }
    // dialect-drift-ok: this *is* dialect detection — it runs before any
    // dialect is resolved, so no document grammar exists yet to take.
    let tokens = tcl_lexer::Lexer::new(script).tokenise_all().ok()?;
    let sm = tcl_lexer::SourceMap::new(script);
    let mut cmd: Vec<ScanWord> = Vec::new();
    for tok in tokens {
        match tok.kind {
            // Command boundary: match the accumulated words, then reset.
            tcl_lexer::TokenType::Eol | tcl_lexer::TokenType::Eof => {
                if let Some(v) = match_version_command(&cmd, depth) {
                    return Some(v);
                }
                cmd.clear();
            }
            // Non-word tokens carry no command word.
            tcl_lexer::TokenType::Sep
            | tcl_lexer::TokenType::Comment
            | tcl_lexer::TokenType::Expand => {}
            _ => cmd.push(ScanWord {
                kind: tok.kind,
                text: sm.token_text(tok).to_string(),
            }),
        }
    }
    match_version_command(&cmd, depth)
}

/// Whether a command evaluates its *braced / quoted* word arguments as script or
/// expression bodies — the gate for whether the version scan may recurse into
/// them. Command substitutions (`[…]`) are always genuine scripts and are
/// recursed into regardless of the command; this gate applies only to braced /
/// quoted words, so inert data such as `set msg {package require Tcl 8.4}` is
/// never mis-tokenised as a script and used to select a bogus dialect. The name
/// uses written-name geometry so fully qualified builtins are recognised.
fn is_script_body_command(name: &str) -> bool {
    matches!(
        tcl_syntax::naming::unroot_rooted_key(
            &tcl_syntax::naming::canonical_written_command(name),
        ).unwrap_or(name),
        "if" | "while"
            | "for"
            | "foreach"
            | "catch"
            | "try"
            | "eval"
            | "namespace"
            | "uplevel"
            | "apply"
            | "expr"
            | "subst"
            | "proc"
            | "time"
            | "coroutine"
    )
}

/// Match one tokenised command against the two Tcl-version idioms, first
/// descending into any command-substitution / script-body argument so a guard
/// nested inside this command (e.g. `if { [package vsatisfies …] }`) is found.
fn match_version_command(cmd: &[ScanWord], depth: u8) -> Option<TclVersion> {
    // Recurse into command substitutions unconditionally (they are always real
    // scripts), but into braced / quoted words only when this command evaluates
    // them as script / expression bodies. The gate is applied at *every* nesting
    // level, so even `if {$c} {set msg {package require Tcl 8.4}}` leaves the
    // inner `set` data untouched. (Reading order.)
    let descend_braced = cmd.first().is_some_and(|w| is_script_body_command(&w.text));
    for w in cmd {
        let recurse = match w.kind {
            tcl_lexer::TokenType::Cmd => true,
            tcl_lexer::TokenType::Str => descend_braced,
            _ => false,
        };
        if recurse && let Some(v) = scan_tokens_for_tcl_version(&w.text, depth + 1) {
            return Some(v);
        }
    }
    // This command's own shape must start with `package`.
    if cmd.first().map(|w| w.text.as_str()) != Some("package") {
        return None;
    }
    match cmd.get(1).map(|w| w.text.as_str()) {
        // `package require ?-exact? Tcl <x.y>`. C Tcl 9 also registers its
        // core package under the lower-case `tcl` alias; that spelling was not
        // accepted by Tcl 8.x, so it is only a version signal from 9.0 onward.
        Some("require") => {
            let exact = cmd.get(2).is_some_and(|word| word.text == "-exact");
            let i = 2 + usize::from(exact);
            let version = version_requirement(cmd.get(i + 1..)?, exact)?;
            if !is_tcl_core_package(cmd.get(i).map(|w| w.text.as_str()), version) {
                return None;
            }
            Some(version)
        }
        // `package vsatisfies [package require Tcl] <x.y>` — the subject must be
        // a `[package require Tcl]` substitution so a `vsatisfies` over some
        // other package can't select a Tcl dialect.
        Some("vsatisfies") => {
            let subject = cmd.get(2)?;
            let version = version_requirement(cmd.get(3..)?, false)?;
            if subject.kind != tcl_lexer::TokenType::Cmd
                || !is_package_require_tcl(&subject.text, version)
            {
                return None;
            }
            Some(version)
        }
        _ => None,
    }
}

/// Whether the requested release publishes this exact core-package spelling.
fn is_tcl_core_package(name: Option<&str>, version: TclVersion) -> bool {
    version.core_provided_packages().iter().any(|package| {
        package.role == CorePackageRole::InterpreterRelease && name == Some(package.name)
    })
}

/// Whether `s` tokenises to exactly `package require Tcl` (or Tcl 9's lower
/// `tcl` alias) — the subject of a `vsatisfies` Tcl-version guard.
fn is_package_require_tcl(s: &str, requested_version: TclVersion) -> bool {
    // dialect-drift-ok: a detection-time probe of a `[package require Tcl]`
    // substitution, run before any dialect is resolved.
    let Ok(tokens) = tcl_lexer::Lexer::new(s).tokenise_all() else {
        return false;
    };
    let sm = tcl_lexer::SourceMap::new(s);
    let words: Vec<&str> = tokens
        .iter()
        .filter(|t| {
            matches!(
                t.kind,
                tcl_lexer::TokenType::Esc
                    | tcl_lexer::TokenType::Str
                    | tcl_lexer::TokenType::Var
                    | tcl_lexer::TokenType::Cmd
            )
        })
        .map(|t| sm.token_text(*t))
        .collect();
    words.first().copied() == Some("package")
        && words.get(1).copied() == Some("require")
        && words.len() == 3
        && is_tcl_core_package(words.get(2).copied(), requested_version)
}

/// Return the environment named by a `# tcl-dialect: <name>` comment
/// directive in the first [`DIALECT_DIRECTIVE_SCAN_LINES`] lines, or `None`.
///
/// The directive keyword is matched case-insensitively; the name resolves
/// through the one environment resolver
/// ([`crate::model::resolve_known_environment`]) exactly as a settings
/// string or `tcl-lsp.setDialect` does — a canonical id, an alias (`wish`
/// → `tk`, `irules` → `f5-irules`), a contributed editor identity, or an
/// environment a loaded pack declares — and the answer is the resolved
/// **canonical id**. A name no environment carries makes the tier abstain,
/// so detection falls through rather than erroring (redesign §5.1, E8).
#[must_use]
pub fn detect_dialect_directive(source: &str) -> Option<&'static str> {
    const KEY: &str = "tcl-dialect:";
    for line in source.lines().take(DIALECT_DIRECTIVE_SCAN_LINES) {
        let Some(rest) = line.strip_prefix('#') else {
            continue;
        };
        let rest = rest.trim_start();
        // The prefix length may cross a Unicode boundary in an unrelated comment.
        let Some(prefix) = rest.get(..KEY.len()) else {
            continue;
        };
        if !prefix.eq_ignore_ascii_case(KEY) {
            continue;
        }
        let candidate = rest[KEY.len()..]
            .split_whitespace()
            .next()
            .unwrap_or_default();
        return crate::model::resolve_known_environment(candidate)
            .map(|environment| intern_environment_id(environment.id()));
    }
    None
}

/// The `&'static` spelling of a resolved environment id, for the detection
/// table's static-string shape. Bounded by the number of distinct
/// environment ids a process ever resolves through a directive — the
/// compiled catalogue plus whatever packs declare — so it leaks nothing a
/// reload can grow.
fn intern_environment_id(id: &str) -> &'static str {
    static INTERNED: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut interned = match INTERNED.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(known) = interned.iter().find(|known| **known == id) {
        return known;
    }
    let leaked: &'static str = Box::leak(id.to_owned().into_boxed_str());
    interned.push(leaked);
    leaked
}

/// Maximum bytes of a file inspected by [`detect_dialect`]. Detection reads
/// only the head of a document — enough to catch a directive / shebang /
/// signature line without scanning a large file.
pub const DETECT_SCAN_BYTES: usize = 8192;

/// Every filename extension that names a Tcl-family **source** file the
/// toolchain indexes and analyses.
///
/// The single source of truth for that set. The LSP server's workspace scan,
/// watched-file filter and rename filter read it; the `tcl` CLI's directory
/// discovery reads it; and `cargo xtask gen-vscode-package` generates the VS
/// Code extension's `workspaceContains` activation glob from it. Each of those
/// risks keeping its own list and drifting out of sync with it — an
/// activation glob naming only nine of the twelve is exactly that failure mode.
///
/// Lower-case by convention; every consumer compares case-insensitively (a
/// glob consumer folds case per character, since `workspaceContains` matches
/// case-sensitively on Linux).
///
/// This is deliberately **not** the same question as
/// [`dialect_from_extension`], which maps an extension to a *dialect* and
/// covers vendor extensions (`.sdc`, `.do`, `.xdc`) that are Tcl but are not
/// project source we index.
pub const TCL_SOURCE_EXTENSIONS: &[&str] = &[
    "tcl", "tk", "itcl", "itk", "tm", "irul", "irule", "iapp", "iappimpl", "impl", "exp", "apl",
    "test",
    // The long spellings of the two extensions above that every editor
    // registers: `.irules` is owned by `f5-irules` and `.expect` by `expect`
    // in the profile catalogue, so a file with either name opens as project
    // source in VS Code / JetBrains / Sublime / Zed. Without an entry here,
    // `is_tcl_source`, the watched-file glob, the rename filter and the CLI
    // directory walk would all skip them, so cross-file references and
    // rename would silently miss such files until one happened to be opened.
    "irules", "expect",
    // `.tmsh` is an F5 tmsh *script* — Tcl the user writes and keeps beside
    // the rest of a project, in the same sense `.exp` is, and unlike the EDA
    // vendor suffixes below. Without it here, the `workspaceContains`
    // activation glob would omit it: a workspace whose only Tcl files were
    // `.tmsh` would never be indexed.
    "tmsh",
    // SpecTcl packs (`spec-packs.md`): a `.tclspec` is one Tcl script, sits
    // beside the code it describes, and is indexed like any other source.
    "tclspec",
    // SslicTcl TLS declarations: a `.sslictcl` is one Tcl script that
    // is read and never evaluated, kept beside the deployment it describes,
    // and indexed like any other source.
    "sslictcl",
];

/// Build, dependency and scratch directories omitted from workspace source walks.
pub const SKIP_SCAN_DIRS: &[&str] = &[
    "__pycache__",
    "build",
    "dist",
    "node_modules",
    "target",
    "tmp",
];

/// Whether a directory is hidden, generated, or has no representable name.
#[must_use]
pub fn is_skipped_scan_dir(path: &std::path::Path) -> bool {
    path.file_name()
        .and_then(std::ffi::OsStr::to_str)
        .is_none_or(|name| name.starts_with('.') || SKIP_SCAN_DIRS.contains(&name))
}

/// Whether the path has a Tcl-family source extension, including live pack claims.
/// Compare ASCII extensions without a per-file allocation.
#[must_use]
pub fn is_tcl_source(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|ext| {
            TCL_SOURCE_EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(ext))
                || is_pack_source_extension(ext)
        })
}

/// The `**/*.{…}` glob naming exactly [`TCL_SOURCE_EXTENSIONS`], written so it
/// matches **any casing** — `**/*.{[tT][cC][lL],…}`.
///
/// Glob consumers that have no case-insensitivity option match against the
/// platform file system: case-insensitively on Windows and macOS,
/// case-**sensitively** on Linux. That is true of LSP
/// `workspace/didChangeWatchedFiles` registrations and of VS
/// Code's `workspaceContains` activation events alike, so both
/// build their glob here.
///
/// Brace-expanding the casings (`{tcl,TCL}`) does not fix it — `Upper.Tcl` is
/// neither — but a per-character class does, exactly and with no extra
/// matches: `[]` ranges are part of the LSP `GlobPattern` grammar and of VS
/// Code's own glob matcher, so this stays one precise pattern rather than a
/// broad `**/*` filtered afterwards.
#[must_use]
pub fn tcl_source_glob_any_case() -> String {
    extension_glob_any_case(TCL_SOURCE_EXTENSIONS.iter().copied())
}

/// One literal spelled so a glob matches it in **any** casing —
/// `bigip.conf` → `[bB][iI][gG][iI][pP].[cC][oO][nN][fF]`.
///
/// The per-character-class trick [`tcl_source_glob_any_case`] documents,
/// factored out because the same problem appears wherever a *name* rather
/// than an extension has to be matched case-insensitively by a consumer with
/// no case-insensitivity option — VS Code's contributed `filenamePatterns`
/// being the case that motivated splitting it out.
#[must_use]
pub fn fold_case_in_glob(literal: &str) -> String {
    literal_basename_glob_any_case(literal)
        .expect("static basename must be representable by the editor glob grammar")
}

/// Why an exact editor filename glob cannot represent the supplied literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiteralEditorGlobError {
    /// A path separator or NUL cannot belong to one filename component.
    InvalidFilenameCharacter,
    /// A leading negation/comment directive differs between editor glob consumers.
    LeadingPatternDirective,
    /// An empty extension is not an extension claim.
    EmptyExtension,
}

fn editor_glob_literal_fragment(literal: &str) -> Result<String, LiteralEditorGlobError> {
    let mut out = String::new();
    for c in literal.chars() {
        match c {
            '/' | '\\' | '\0' => return Err(LiteralEditorGlobError::InvalidFilenameCharacter),
            '[' => out.push_str("[[]"),
            ']' => out.push_str("[]]"),
            '*' => out.push_str("[*]"),
            '?' => out.push_str("[?]"),
            '{' => out.push_str("[{]"),
            '}' => out.push_str("[}]"),
            ',' => out.push_str("[,]"),
            c if c.is_ascii_alphabetic() => {
                out.push('[');
                out.push(c.to_ascii_lowercase());
                out.push(c.to_ascii_uppercase());
                out.push(']');
            }
            c => out.push(c),
        }
    }
    Ok(out)
}

/// Exact literal basename in the shared VSCode/LSP glob grammar, folding only
/// ASCII case. This is target encoding, not Tcl glob or source quoting.
/// Leading `!`/`#` is refused because the language-client matcher treats it as
/// negation/comment syntax; separators and NUL are not filename components.
pub fn literal_basename_glob_any_case(literal: &str) -> Result<String, LiteralEditorGlobError> {
    if literal.starts_with(['!', '#']) {
        return Err(LiteralEditorGlobError::LeadingPatternDirective);
    }
    editor_glob_literal_fragment(literal)
}

/// Exact case-folded filename-extension patterns. Empty input is `Ok([])`;
/// unsupported filename components are `Err`, never an empty successful set.
///
/// `VSCode`'s brace parser cannot nest literal brace/comma classes inside an outer
/// alternative group. Emit one precise pattern per extension in that case;
/// otherwise preserve the existing compact alternative representation for two or more entries.
pub fn extension_globs_any_case<'a>(
    extensions: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<String>, LiteralEditorGlobError> {
    let mut alternatives = Vec::new();
    let mut needs_separate_patterns = false;
    for extension in extensions {
        if extension.is_empty() {
            return Err(LiteralEditorGlobError::EmptyExtension);
        }
        needs_separate_patterns |= extension.contains(['{', '}', ',']);
        alternatives.push(editor_glob_literal_fragment(extension)?);
    }
    if alternatives.is_empty() {
        return Ok(Vec::new());
    }
    if needs_separate_patterns || alternatives.len() == 1 {
        Ok(alternatives
            .into_iter()
            .map(|literal| format!("**/*.{literal}"))
            .collect())
    } else {
        Ok(vec![format!("**/*.{{{}}}", alternatives.join(","))])
    }
}

/// The `**/*.{…}` any-casing glob over an arbitrary extension set.
///
/// [`tcl_source_glob_any_case`] is this over the static set; the LSP server's
/// compatibility single-pattern projection is this over
/// [`pack_source_extensions`]. Arbitrary loaded claims must use the checked
/// plural [`extension_globs_any_case`] API. This compatibility wrapper panics
/// for unsupported or plural representations. Returns `None` for an empty set, since `**/*.{}`
/// matches nothing and registering it would be a silent no-op.
#[must_use]
pub fn extension_glob_any_case_opt<'a>(
    extensions: impl IntoIterator<Item = &'a str>,
) -> Option<String> {
    let mut patterns = extension_globs_any_case(extensions)
        .expect("single-pattern compatibility caller must supply representable extensions");
    assert!(
        patterns.len() <= 1,
        "literal delimiters require the plural glob API"
    );
    patterns.pop()
}

/// [`extension_glob_any_case_opt`] for a set known to be non-empty.
fn extension_glob_any_case<'a>(extensions: impl IntoIterator<Item = &'a str>) -> String {
    extension_glob_any_case_opt(extensions).unwrap_or_else(|| "**/*.{}".to_owned())
}

/// Extension-to-dialect routing declared by loaded `SpecTcl` packs
/// (`file_extension upf -dialect synopsys-eda-tcl`), published by the pack
/// merge so a pack — bundled or private — is the source of truth for its
/// own extensions. Inserted additively: a later registration for the same
/// extension wins, and nothing here ever removes the static fallback arms
/// below, which keep working for consumers that load no packs.
static PACK_EXTENSION_DIALECTS: std::sync::RwLock<
    Option<std::collections::HashMap<String, Option<&'static str>>>,
> = std::sync::RwLock::new(None);

/// Publish extension routing declared by loaded packs. Keys are lower-case
/// extensions without the leading dot; values must be canonical profile
/// names (the loader validates them against the profile catalogue). A `None`
/// value is a claim with no `-dialect`: the extension is a source extension
/// to index and advertise, and content detection decides the dialect.
///
/// **Snapshot semantics**: each call replaces the whole routing table with
/// the new generation, so a workspace-pack reload that dropped a
/// `file_extension` row retires that route immediately — an insert-merge
/// would pin the stale dialect until the process restarted. Callers
/// therefore always pass the *complete* pack set's pairs, which
/// `PackSet::extension_dialects` (the one producer) does by construction.
pub fn register_pack_extension_dialects(
    pairs: impl IntoIterator<Item = (String, Option<&'static str>)>,
) {
    let map: std::collections::HashMap<String, Option<&'static str>> = pairs.into_iter().collect();
    let mut guard = match PACK_EXTENSION_DIALECTS.write() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = Some(map);
}

/// Every extension currently claimed by a loaded pack that the shipped
/// catalogue does **not** already account for, sorted.
///
/// The indexing counterpart of [`dialect_from_extension`]'s pack tier. A pack
/// claiming `.irulex` made an *opened* `.irulex` file analyse correctly from
/// the first release of that tier, but every predicate that decides which
/// files the toolchain reaches on its own — the LSP workspace scan, the
/// watched-file admission filter, the rename filter, the CLI directory walk —
/// read the static constant alone, so closed files stayed unindexed and
/// external edits never refreshed references or definitions.
///
/// Two kinds of extension are filtered out, for different reasons.
/// [`TCL_SOURCE_EXTENSIONS`] entries, because a consumer unions this with that
/// set and returning them would make a caller building a glob emit each one
/// twice. And extensions the **profile catalogue** owns, because those are a
/// decision the catalogue has already taken: `.upf` is catalogued as Synopsys
/// Tcl *and* deliberately left out of the indexed set (it is Tcl, but it is
/// not project source we walk), so a bundled pack restating
/// `file_extension upf` must not quietly overturn that. The rule is the same
/// one the server's `pack_file_extensions` advertisement applies, which keeps
/// "what a pack adds" one answer rather than two.
///
/// A **snapshot**, not a subscription: the answer changes whenever a pack
/// reload republishes routing, so a consumer that caches a derived value
/// (a glob, a watcher registration) has to recompute it on reload rather than
/// once at startup.
#[must_use]
pub fn pack_source_extensions() -> Vec<String> {
    let guard = match PACK_EXTENSION_DIALECTS.read() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let Some(map) = guard.as_ref() else {
        return Vec::new();
    };
    let mut out: Vec<String> = map
        .keys()
        .filter(|ext| {
            !TCL_SOURCE_EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(ext))
                && catalog_extension_dialect(&ext.to_ascii_lowercase()).is_none()
        })
        .cloned()
        .collect();
    out.sort();
    out
}

/// Whether `ext` is one [`pack_source_extensions`] would list — asked per
/// **file**, so it allocates nothing.
///
/// The list form is for building a glob, which happens once per pack reload.
/// This is for `is_tcl_source`, which the workspace scan calls on every path
/// it walks; building and sorting a `Vec<String>` there would put an
/// allocation and a sort on the hot path of a scan that runs on every
/// configuration change.
///
/// Returns `false` immediately when no pack has registered anything, which is
/// the overwhelmingly common case and costs one lock-free-ish read.
#[must_use]
pub fn is_pack_source_extension(ext: &str) -> bool {
    let guard = match PACK_EXTENSION_DIALECTS.read() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let Some(map) = guard.as_ref() else {
        return false;
    };
    if map.is_empty() {
        return false;
    }
    // The map is keyed lower-case; only pay for a lowercased copy when the
    // caller's spelling is not already one.
    let lowered;
    let key = if ext.bytes().any(|b| b.is_ascii_uppercase()) {
        lowered = ext.to_ascii_lowercase();
        lowered.as_str()
    } else {
        ext
    };
    map.contains_key(key)
        && !TCL_SOURCE_EXTENSIONS.contains(&key)
        && catalog_extension_dialect(key).is_none()
}

/// The pack-declared dialect for `ext`, if any pack registered one.
fn pack_extension_dialect(ext: &str) -> Option<&'static str> {
    let guard = match PACK_EXTENSION_DIALECTS.read() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.as_ref()?.get(ext).copied().flatten()
}

/// The dialect owning the whole basename `base` per the catalogue's
/// `filenames` axis (`bigip.conf` → `f5-bigip`), or `None`.
///
/// A basename claim is the more specific of the two static tiers — the files
/// it names have no useful extension — so [`dialect_from_extension`] asks
/// this before the extension tier.
fn catalog_filename_dialect(base: &str) -> Option<&'static str> {
    static MAP: std::sync::OnceLock<std::collections::HashMap<&'static str, &'static str>> =
        std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        let mut map = std::collections::HashMap::new();
        for profile in tcl_dialect::DialectProfile::all() {
            for name in profile.filenames {
                map.insert(*name, profile.name);
            }
        }
        map
    })
    .get(base)
    .copied()
}

/// The dialect owning `ext` per the [`tcl_dialect::DialectProfile`] catalogue —
/// the `file_extensions` axis each profile declares (`xdc` →
/// `xilinx-eda-tcl`). Built once; the catalogue's invariant tests guarantee
/// one owner per extension.
fn catalog_extension_dialect(ext: &str) -> Option<&'static str> {
    static MAP: std::sync::OnceLock<std::collections::HashMap<&'static str, &'static str>> =
        std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        let mut map = std::collections::HashMap::new();
        for profile in tcl_dialect::DialectProfile::all() {
            for row in profile.file_extensions {
                map.insert(row.extension, profile.name);
            }
        }
        map
    })
    .get(ext)
    .copied()
}

/// The dialect implied by a filename extension, or `None` when the extension
/// is generic (`.tcl`) or unknown — in which case content heuristics decide.
///
/// Pack-declared routing ([`register_pack_extension_dialects`]) is consulted
/// first, so a loaded pack owns its extensions; the
/// [`tcl_dialect::DialectProfile`] catalogue's per-profile `file_extensions`
/// are the no-packs fallback and the home of everything no pack declares.
/// Deliberate non-mappings stay deliberate: `.svrf` (Calibre rule decks) is
/// a declarative DSL, not Tcl, so it falls through to content/default; the
/// generic `.tcl` and HDL extensions let content decide.
#[must_use]
pub fn dialect_from_extension(filename: &str) -> Option<&'static str> {
    let base = filename
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(filename)
        .to_ascii_lowercase();
    // Vendor filename *conventions* that are not a single trailing extension:
    // the Synopsys `.synopsys_{dc,pt}.setup` dotfiles and the Cadence
    // Genus→Innovus handoff scripts are near-certain vendor signals by name
    // alone (eda-library-packages.md).
    if base.ends_with(".synopsys_dc.setup") || base.ends_with(".synopsys_pt.setup") {
        return Some("synopsys-eda-tcl");
    }
    if base.ends_with(".invs_setup.tcl") || base.ends_with(".genus_setup.tcl") {
        return Some("cadence-eda-tcl");
    }
    // The catalogue's whole-basename tier (`bigip.conf`), ahead of the
    // extension tier: a file claimed by name has no extension worth
    // claiming.
    if let Some(dialect) = catalog_filename_dialect(base.as_str()) {
        return Some(dialect);
    }
    let ext = base.rsplit('.').next()?;
    if let Some(dialect) = pack_extension_dialect(ext) {
        return Some(dialect);
    }
    catalog_extension_dialect(ext)
}

/// Truncate `source` to at most [`DETECT_SCAN_BYTES`] on a UTF-8 char boundary.
fn scan_head(source: &str) -> &str {
    if source.len() <= DETECT_SCAN_BYTES {
        return source;
    }
    let mut end = DETECT_SCAN_BYTES;
    while end > 0 && !source.is_char_boundary(end) {
        end -= 1;
    }
    &source[..end]
}

/// Whether `head` contains an iRules `when EVENT {` handler (the strongest
/// iRules signal). Mirrors `^\s*when\s+[A-Z][A-Z0-9_]{2,}\s*\{`.
fn has_irules_when(head: &str) -> bool {
    for line in head.lines() {
        let t = line.trim_start();
        let Some(rest) = t.strip_prefix("when") else {
            continue;
        };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let name = rest.trim_start();
        let mut chars = name.chars();
        // `[A-Z]` then `[A-Z0-9_]{2,}`.
        if !matches!(chars.next(), Some(c) if c.is_ascii_uppercase()) {
            continue;
        }
        let ident: String = name
            .chars()
            .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_')
            .collect();
        if ident.len() >= 3 && name[ident.len()..].trim_start().starts_with('{') {
            return true;
        }
    }
    false
}

/// Textual substrings that a plausible in-source dialect hint would contain:
/// the directive key, a shebang marker, the `package`/`vsatisfies`
/// version-guard vocabulary, and every [`CONTENT_SIGNATURES`] marker word
/// (plus `has_irules_when`'s `when` keyword).
///
/// A conservative *superset* filter for "could this text change what
/// [`detect_dialect`] returns" — it does not replicate the word-boundary or
/// tokenisation rules those heuristics apply, so it can false-positive (a
/// comment mentioning "package" re-triggers a detect that then confirms
/// nothing changed), but nothing that changes the detected dialect can
/// appear in a diff without containing one of these substrings. Intended for
/// a caller that wants to skip a full re-detect on an edit that plainly
/// cannot touch the hint (see the LSP server's `did_change`), not as a
/// detector in its own right.
pub fn dialect_hint_markers() -> impl Iterator<Item = &'static str> {
    const EXTRA: &[&str] = &["tcl-dialect:", "#!", "package", "vsatisfies", "when"];
    EXTRA
        .iter()
        .copied()
        .chain(CONTENT_SIGNATURES.iter().flat_map(|(_, signature)| {
            match signature {
                Signature::Words(markers) => *markers,
                // A header signature can only fire on a line whose first word
                // is the head, so the head is still the substring nothing can
                // change the answer without.
                Signature::Header { head, .. } => std::slice::from_ref(head),
            }
            .iter()
            .copied()
        }))
}

/// The shape of a content signature — how a marker has to appear before it
/// speaks for a dialect.
enum Signature {
    /// Any of these marker words appearing anywhere in the scanned head, at a
    /// word boundary (see [`contains_token`]). The right signal for a dialect
    /// identified by *proprietary vocabulary*: an EDA script that calls
    /// `synth_design` is a Vivado script wherever the call sits.
    Words(&'static [&'static str]),
    /// `head` appearing as a **command head** — the first word of a
    /// non-comment line — followed by an argument word of the declared shape.
    ///
    /// The right signal for a declarative dialect whose marker is an ordinary
    /// English word: `sslictcl` is a header *statement*, and `set format
    /// sslictcl` or `puts "sslictcl"` in an ordinary script must stay Tcl. It
    /// deliberately does not require the statement to be the *first* one (a
    /// document may open with comments or blank lines) and it accepts leading
    /// whitespace, so a header indented inside a braced body would also match;
    /// that is a far smaller false-positive surface than a bare word, and
    /// bounded by the argument shape.
    Header {
        /// The command word.
        head: &'static str,
        /// The shape the word after `head` must have.
        arg: HeaderArg,
    },
}

/// The shape a [`Signature::Header`] argument word must have.
enum HeaderArg {
    /// One or more ASCII digits — `sslictcl 1`, never `sslictcl foo`.
    Integer,
}

impl HeaderArg {
    fn admits(&self, word: &str) -> bool {
        match self {
            Self::Integer => !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit()),
        }
    }
}

impl Signature {
    /// Whether this signature fires over `code` — the scanned head with its
    /// full-line comments already removed.
    fn matches(&self, code: &str) -> bool {
        match self {
            Self::Words(markers) => markers.iter().any(|marker| contains_token(code, marker)),
            Self::Header { head, arg } => code.lines().any(|line| {
                let mut words = line.split_ascii_whitespace();
                words.next() == Some(*head) && words.next().is_some_and(|word| arg.admits(word))
            }),
        }
    }
}

/// Content signatures for the non-Tcl-core dialects, checked in priority order.
/// Each entry is `(dialect, signature)`; see [`Signature`] for the two shapes a
/// signature can take. Ordered most-specific first so an EDA-tool script never
/// falls through to a weaker signal.
const CONTENT_SIGNATURES: &[(&str, Signature)] = &[
    // SslicTcl TLS declarations. The mandatory `sslictcl VERSION` header is
    // the document's first declaration, and it is the signature that catches a
    // document saved under a `.tcl` name. `sslictcl` is an ordinary word,
    // though, so this is a *structural* signature rather than a word one: it
    // fires only where the word is a command head followed by an integer, and
    // never for `set format sslictcl` or `puts "sslictcl"`.
    (
        "sslictcl",
        Signature::Header {
            head: "sslictcl",
            arg: HeaderArg::Integer,
        },
    ),
    // SpecTcl command packs. `speclib` is the DSL's one loader directive and
    // its only possible top-level word, so it is both the most specific
    // signature here and the one that catches a pack saved under a `.tcl`
    // name — the case the extension tier below cannot reach.
    ("spectcl", Signature::Words(&["speclib"])),
    // F5 tmsh / iApp management scripts.
    (
        "f5-iapps",
        Signature::Words(&["iapp::", "tmsh::create_app", "sys application template"]),
    ),
    (
        "f5-tmsh",
        Signature::Words(&["tmsh::", "tmsh create", "tmsh modify", "tmsh list"]),
    ),
    // EDA-tool Tcl (synthesis / P&R / simulation). Markers are the vendors'
    // *proprietary* commands only — shared SDC verbs (create_clock,
    // set_input_delay, link_design, set_max_area, get_ports, …) are excluded,
    // as they appear in every vendor's constraint files and would misclassify
    // a portable `.sdc` (eda-library-packages.md; the July-2026 EDA study).
    (
        "xilinx-eda-tcl",
        Signature::Words(&[
            "synth_design",
            "launch_runs",
            "create_bd_design",
            "write_bitstream",
            "create_project",
            "read_xdc",
        ]),
    ),
    (
        "synopsys-eda-tcl",
        Signature::Words(&[
            "compile_ultra",
            "dc_shell",
            "pt_shell",
            "icc2_shell",
            "fm_shell",
            "set_svf",
            "set_app_var",
        ]),
    ),
    (
        "cadence-eda-tcl",
        Signature::Words(&[
            "set_db",
            "get_db",
            "syn_generic",
            "place_opt_design",
            "innovus",
            "genus",
            "init_design",
        ]),
    ),
    (
        "intel-quartus-eda-tcl",
        Signature::Words(&[
            "quartus_",
            "::quartus::",
            "project_new",
            "set_global_assignment",
            "set_location_assignment",
            "execute_flow",
        ]),
    ),
    (
        "mentor-eda-tcl",
        Signature::Words(&["vsim", "vlog", "vcom", "vlib", "vmap", "vopt", "questa"]),
    ),
    // Microchip (Microsemi) Libero SoC project/flow scripting. Markers are
    // Libero-proprietary command spellings only — the SmartTime SDC verbs are
    // excluded for the same portable-`.sdc` reason as the vendors above.
    (
        "microchip-libero-eda-tcl",
        Signature::Words(&[
            "run_designer",
            "select_libero_design_device",
            "smartpower_report_power",
            "export_prog_job",
            "pin_fix_all",
            "configure_tool",
        ]),
    ),
    // Expect automation.
    (
        "expect",
        Signature::Words(&["spawn", "expect_before", "send_user", "interact"]),
    ),
];

/// Whether `marker` appears in `haystack` at a word boundary on its **left**
/// (start-of-string or a non-word byte before it). A marker whose final
/// character is itself a word byte (`interact`, `spawn`, `vsim`) also
/// requires a word boundary on its **right** — `interactive` must not match
/// `interact`. A marker ending in a non-word byte (`tmsh::`, `iapp::`) is a
/// command-*prefix* form: the identifier that follows is expected, so no
/// right constraint applies. The one prefix marker ending in a word byte,
/// `quartus_` (`_` is a word byte), keeps prefix semantics by ending in `_`
/// — treat a trailing `_` as an explicit "identifier continues" marker.
fn contains_token(haystack: &str, marker: &str) -> bool {
    let hbytes = haystack.as_bytes();
    let whole_word = marker
        .as_bytes()
        .last()
        .is_some_and(|&b| is_word_byte(b) && b != b'_');
    let mut i = 0;
    while let Some(off) = haystack[i..].find(marker) {
        let start = i + off;
        let left_ok = start == 0 || !is_word_byte(hbytes[start - 1]);
        let end = start + marker.len();
        let right_ok = !whole_word || end >= hbytes.len() || !is_word_byte(hbytes[end]);
        if left_ok && right_ok {
            return true;
        }
        i = start + 1;
    }
    false
}

/// `source` with full-line comments removed (lines whose first non-blank
/// byte is `#`), so a dialect marker mentioned in prose — a header like
/// `# Source: user-reported interactive session` — can never flip the
/// detected dialect. Mid-line `;# …` tails are left in place: they are rare
/// in practice and a structural strip would need a full lex, which
/// [`scan_tokens_for_tcl_version`] already provides for the version guard.
fn strip_comment_lines(source: &str) -> String {
    source
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Detect a dialect from a script's *content* signatures (iRules `when`,
/// F5 tmsh/iApp, EDA-tool commands, expect), over the scanned `head`.
fn detect_from_content(head: &str) -> Option<&'static str> {
    if has_irules_when(head) {
        return Some("f5-irules");
    }
    let code = strip_comment_lines(head);
    for (dialect, signature) in CONTENT_SIGNATURES {
        if signature.matches(&code) {
            return Some(dialect);
        }
    }
    None
}

/// The interpreter a `#!` line names: the basename of its first token or,
/// when that is `env`, of the first token after it that is neither a flag
/// (`-S`, `-i`) nor a `NAME=value` assignment. `None` when the line names no
/// interpreter.
fn shebang_interpreter(line: &str) -> Option<&str> {
    fn basename(path: &str) -> &str {
        path.rsplit(['/', '\\']).next().unwrap_or(path)
    }
    let mut tokens = line.strip_prefix("#!")?.split_whitespace();
    let mut program = tokens.next()?;
    if basename(program).eq_ignore_ascii_case("env") {
        program = tokens.find(|token| {
            let assignment = token
                .split_once('=')
                .is_some_and(|(name, _)| !name.is_empty() && !name.contains('/'));
            !token.starts_with('-') && !assignment
        })?;
    }
    Some(basename(program))
}

/// The environment a `#!…` shebang on the first line names, or `None`.
///
/// Every environment declares the interpreter words that select it
/// (`DetectionFacts::shebang_words`: `jimsh`, `wish`, `expect`,
/// `tclsh8.6`, `wish9.0`). The line's interpreter ([`shebang_interpreter`])
/// selects the environment that declares it exactly, ignoring ASCII case, so
/// `wish` does not match `wish8.6`, `tclsh8.6` does not match `tclsh8.60`, and
/// a directory named for another shell (`/home/wish/bin/jimsh`) never
/// selects.
///
/// The lenient `tcl` environment names its unversioned shell `tclsh`, but a
/// bare `tclsh` says nothing about the release, so that word selects
/// nothing here and the content tiers decide.
fn shebang_dialect(source: &str) -> Option<&'static str> {
    let interpreter = shebang_interpreter(source.lines().next()?)?;
    crate::model::environments()
        .definitions()
        .iter()
        .filter(|definition| definition.id.as_str() != tcl_dialect::model::LENIENT_ENVIRONMENT_ID)
        .find(|definition| {
            definition
                .server_detection
                .shebang_words
                .iter()
                .any(|word| word.eq_ignore_ascii_case(interpreter))
        })
        .map(|definition| intern_environment_id(definition.id.as_str()))
}

/// The *content-borne* dialect signals, in the priority the project wants:
/// a `package require` / `vsatisfies` Tcl-version guard (tokenised, so comments
/// and string literals never match) first, then the command / `when`-clause
/// content signatures (iRules, F5 tmsh / iApp, EDA tools, expect). Returns the
/// dialect for the first signal found in `head`, or `None`.
///
/// Split out from [`detect_dialect`] so it can be applied to a cheap head
/// first and — only on a miss — the full source, catching a signal that a very
/// large script reveals only near its end without paying that cost on the
/// common (signal-near-the-top) path.
fn detect_content_signals(head: &str) -> Option<(&'static str, DetectionTier)> {
    if let Some(version) = scan_tokens_for_tcl_version(head, 0) {
        return Some((version.dialect_profile_name(), DetectionTier::VersionGuard));
    }
    detect_from_content(head).map(|dialect| (dialect, DetectionTier::ContentSignature))
}

/// The canonical dialect detector shared by the LSP, editors, CLI tooling, and
/// AI integrations. Given a document's `source` and optional `filename`,
/// returns a best-guess dialect (never fails — falls back to `default` when no
/// heuristic fires).
///
/// Heuristics are applied in this priority order, most-trusted first:
/// 1. an explicit `# tcl-dialect: <name>` directive (first
///    [`DIALECT_DIRECTIVE_SCAN_LINES`] lines);
/// 2. the `#!…` shebang, read against every environment's `shebang_words`
///    (`expect`, `jimsh`, `wish`, `tclsh<x.y>`, `wish<x.y>`);
/// 3. a tokenised `package require ?-exact? Tcl <x.y>` or `package vsatisfies
///    [package require Tcl] <x.y>` version guard;
/// 4. content signatures — iRules `when EVENT {`, F5 `tmsh::` / iApp, EDA-tool
///    commands (Xilinx / Synopsys / Cadence / Quartus / Mentor), `expect`;
/// 5. the filename extension ([`dialect_from_extension`]) — a fallback, since a
///    `.tcl` file's *content* is a stronger signal than its name;
/// 6. the caller's `default` (the editor / LSP / XDG configuration).
///
/// The `BigIP` config-object tier (tier between content and extension in the
/// project's model) is applied by the `tcl-bigip` layer, which wraps this
/// detector — it isn't reachable from the registry crate.
///
/// Tiers 3–4 (the *content-borne* signals) are scanned streaming-style: the
/// cheap [`DETECT_SCAN_BYTES`]-byte head is tried first and, only if it is
/// inconclusive, the full source — so a signal that a very large script reveals
/// only near its end is still caught without paying that cost when a signal
/// sits near the top (the common case).
///
/// An explicit editor / workspace-folder dialect is applied by the caller
/// *above* this function and overrides everything here.
#[must_use]
pub fn detect_dialect(source: &str, filename: Option<&str>, default: &'static str) -> &'static str {
    detect_dialect_with_tier(source, filename).map_or(default, |(dialect, _)| dialect)
}

/// Which of [`detect_dialect`]'s heuristics chose the dialect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectionTier {
    /// A `# tcl-dialect: <name>` comment directive.
    Directive,
    /// The `#!…` interpreter line.
    Shebang,
    /// A `package require Tcl` or `package vsatisfies` version guard.
    VersionGuard,
    /// A content signature: an iRules `when` handler, a vendor command.
    ContentSignature,
    /// The file name or extension.
    Filename,
}

impl DetectionTier {
    /// The tier's name as the issue-report bundle spells it. Both content
    /// signals are the one `content` tier; [`Self::describe`] tells them apart.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Directive => "directive",
            Self::Shebang => "shebang",
            Self::VersionGuard | Self::ContentSignature => "content",
            Self::Filename => "filename",
        }
    }

    /// A plain description of the signal the tier read.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::Directive => "a `# tcl-dialect:` directive",
            Self::Shebang => "the `#!` interpreter line",
            Self::VersionGuard => "a `package require Tcl` version guard",
            Self::ContentSignature => "a content signature",
            Self::Filename => "the file name",
        }
    }
}

/// [`detect_dialect`] with the tier that decided it, or `None` when no
/// heuristic fired and the caller's default applies.
#[must_use]
pub fn detect_dialect_with_tier(
    source: &str,
    filename: Option<&str>,
) -> Option<(&'static str, DetectionTier)> {
    // 1. Explicit directive always wins.
    if let Some(d) = detect_dialect_directive(source) {
        return Some((d, DetectionTier::Directive));
    }
    // 2. Shebang.
    if let Some(d) = shebang_dialect(source) {
        return Some((d, DetectionTier::Shebang));
    }
    // 3-4. Content-borne signals (package/vsatisfies version, then content
    //       signatures). Try the cheap head first; on a miss, scan the whole
    //       source so a late signal in a huge script is still caught.
    let head = scan_head(source);
    if let Some(found) = detect_content_signals(head).or_else(|| {
        (source.len() > head.len())
            .then(|| detect_content_signals(source))
            .flatten()
    }) {
        return Some(found);
    }
    // 5. Filename extension — only when the content gave nothing away.
    // 6. Otherwise the caller's default (editor / LSP / XDG config).
    filename
        .and_then(dialect_from_extension)
        .map(|d| (d, DetectionTier::Filename))
}

/// Detect a Tcl dialect from a script's *content* — used when no explicit
/// dialect is configured. Checks, in priority order: a `# tcl-dialect:`
/// directive (first [`DIALECT_DIRECTIVE_SCAN_LINES`] lines), a shebang
/// (first line) naming one of the environments' interpreter words, then a
/// tokenised
/// `package require ?-exact? Tcl <x.y>` or `package vsatisfies [package require
/// Tcl] <x.y>` version guard over the first [`DETECT_SCAN_BYTES`] bytes.
/// Returns `None` when no hint is found.
///
/// (Conf-wrapped-iRules detection is an additional fallback; it depends on
/// the BIG-IP layer and is handled there.)
#[must_use]
pub fn detect_dialect_from_source(source: &str) -> Option<&'static str> {
    if let Some(d) = detect_dialect_directive(source) {
        return Some(d);
    }
    if let Some(d) = shebang_dialect(source) {
        return Some(d);
    }
    let head = scan_head(source);
    let scan = |s: &str| scan_tokens_for_tcl_version(s, 0).map(TclVersion::dialect_profile_name);
    // Head first (cheap); on a miss, the full source so a late guard in a huge
    // script is still caught.
    scan(head).or_else(|| (source.len() > head.len()).then(|| scan(source)).flatten())
}

#[cfg(test)]
mod detect_tests {
    use super::{detect_dialect, detect_dialect_directive};

    const DEF: &str = "tcl9.0";

    #[test]
    fn package_requirement_detection_uses_the_tcl_version_grammar() {
        assert_eq!(
            detect_dialect("package require Tcl 8.6b1\n", None, DEF),
            "tcl8.6"
        );
        assert_eq!(
            detect_dialect("package require Tcl 8.6bad\n", None, DEF),
            DEF
        );
    }

    #[test]
    fn package_requirement_detection_preserves_older_alternatives() {
        assert_eq!(
            detect_dialect("package require Tcl 9.0 8.6\n", None, DEF),
            "tcl8.6"
        );
    }

    #[test]
    fn version_scan_recognises_written_root_separator_runs() {
        for head in ["if", "::if", ":::if", "::::if"] {
            let source = format!("{head} 1 {{package require Tcl 8.5}}");
            assert_eq!(detect_dialect(&source, None, DEF), "tcl8.5");
        }
        for head in [":if", "::::if:", "vendor::if"] {
            let source = format!("{head} 1 {{package require Tcl 8.5}}");
            assert_eq!(detect_dialect(&source, None, DEF), DEF);
        }
    }

    #[test]
    fn directive_wins() {
        assert_eq!(
            detect_dialect("# tcl-dialect: tcl8.5\nputs hi\n", None, DEF),
            "tcl8.5"
        );
    }

    #[test]
    fn multibyte_comment_before_directive_key_does_not_panic() {
        // An unrelated Unicode comment cannot supply a directive prefix.
        assert_eq!(
            detect_dialect_directive("# Issue #806 — report::defstyle\nputs hi\n"),
            None
        );
        // The directive itself still resolves once past any such comment.
        assert_eq!(
            detect_dialect_directive("# Issue #806 — report::defstyle\n# tcl-dialect: tcl8.5\n"),
            Some("tcl8.5")
        );
    }

    #[test]
    fn extension_is_the_fallback_for_generic_content() {
        // With no content signal, the extension decides.
        assert_eq!(
            detect_dialect("puts hi\n", Some("x.irule"), DEF),
            "f5-irules"
        );
        assert_eq!(
            detect_dialect("spawn ssh host\n", Some("y.exp"), DEF),
            "expect"
        );
        assert_eq!(
            detect_dialect("read_xdc c.xdc\n", Some("c.xdc"), DEF),
            "xilinx-eda-tcl"
        );
    }

    #[test]
    fn content_signals_beat_extension() {
        // A `package require Tcl` guard outranks the filename extension …
        assert_eq!(
            detect_dialect("package require Tcl 9.0\n", Some("x.exp"), DEF),
            "tcl9.0"
        );
        // … and so does a `when`-clause content signature.
        assert_eq!(
            detect_dialect("when HTTP_REQUEST {\n  pool web\n}\n", Some("x.tcl"), DEF),
            "f5-irules"
        );
    }

    #[test]
    fn late_signal_in_large_script_is_caught() {
        // A version guard past the head-scan window is still found by the
        // full-source fallback pass.
        let mut s = "set x 1\n".repeat(2000); // ~16 KB of filler > DETECT_SCAN_BYTES
        s.push_str("if {[package vsatisfies [package require Tcl] 9.0]} { x }\n");
        assert_eq!(detect_dialect(&s, None, DEF), "tcl9.0");
    }

    #[test]
    fn shebang_detected() {
        assert_eq!(
            detect_dialect("#!/usr/bin/expect -f\nspawn ssh\n", None, DEF),
            "expect"
        );
        assert_eq!(
            detect_dialect("#!/usr/bin/tclsh8.6\nputs hi\n", None, DEF),
            "tcl8.6"
        );
    }

    #[test]
    fn irules_when_detected() {
        assert_eq!(
            detect_dialect("when HTTP_REQUEST {\n  pool web\n}\n", None, DEF),
            "f5-irules"
        );
    }

    #[test]
    fn eda_and_f5_content_signatures() {
        assert_eq!(
            detect_dialect("synth_design -top foo\n", None, DEF),
            "xilinx-eda-tcl"
        );
        assert_eq!(
            detect_dialect("compile_ultra -gate_clock\n", None, DEF),
            "synopsys-eda-tcl"
        );
        assert_eq!(
            detect_dialect("set_db init_design\ninit_design\n", None, DEF),
            "cadence-eda-tcl"
        );
        assert_eq!(
            detect_dialect("tmsh::create ltm pool p\n", None, DEF),
            "f5-tmsh"
        );
    }

    #[test]
    fn expect_content_without_shebang() {
        assert_eq!(
            detect_dialect("spawn ssh host\nexpect_before timeout\n", None, DEF),
            "expect"
        );
    }

    #[test]
    fn plain_tcl_falls_back_to_default() {
        assert_eq!(detect_dialect("set x 1\nputs $x\n", None, DEF), "tcl9.0");
        assert_eq!(
            detect_dialect("package require Tcl 8.6\n", None, DEF),
            "tcl8.6"
        );
    }

    #[test]
    fn eda_extension_and_filename_conventions() {
        // High-confidence Tcl-syntax EDA file extensions.
        assert_eq!(
            detect_dialect("run -all\n", Some("sim.do"), DEF),
            "mentor-eda-tcl"
        );
        assert_eq!(
            detect_dialect("x\n", Some("top.qsf"), DEF),
            "intel-quartus-eda-tcl"
        );
        assert_eq!(
            detect_dialect("x\n", Some("design.globals"), DEF),
            "cadence-eda-tcl"
        );
        // Synopsys setup dotfile + Cadence handoff, by filename convention.
        assert_eq!(
            detect_dialect("set x 1\n", Some(".synopsys_dc.setup"), DEF),
            "synopsys-eda-tcl"
        );
        assert_eq!(
            detect_dialect("x\n", Some("/p/genus.invs_setup.tcl"), DEF),
            "cadence-eda-tcl"
        );
        // IEEE 1801 UPF power intent — cross-vendor Tcl, same representative
        // profile as `.sdc`.
        assert_eq!(
            detect_dialect("create_power_domain PD_top\n", Some("soc.upf"), DEF),
            "synopsys-eda-tcl"
        );
        // `.svrf` (Calibre rule decks) is NOT Tcl — falls to the caller default.
        assert_eq!(
            detect_dialect("LAYOUT PATH x\n", Some("drc.svrf"), DEF),
            DEF
        );
    }

    #[test]
    fn eda_proprietary_content_signatures() {
        // Cadence set_db/get_db + Genus/Innovus verbs.
        assert_eq!(
            detect_dialect("get_db insts -if {.is_macro}\n", None, DEF),
            "cadence-eda-tcl"
        );
        assert_eq!(
            detect_dialect("place_opt_design\n", None, DEF),
            "cadence-eda-tcl"
        );
        // Quartus package idiom + flow verbs.
        assert_eq!(
            detect_dialect("package require ::quartus::flow\n", None, DEF),
            "intel-quartus-eda-tcl"
        );
        assert_eq!(
            detect_dialect("execute_flow -compile\n", None, DEF),
            "intel-quartus-eda-tcl"
        );
        // Synopsys proprietary shell/app-var (not the shared-SDC verbs).
        assert_eq!(
            detect_dialect("set_svf -off\n", None, DEF),
            "synopsys-eda-tcl"
        );
        assert_eq!(
            detect_dialect("set_app_var target_library foo\n", None, DEF),
            "synopsys-eda-tcl"
        );
        // Xilinx IP integrator.
        assert_eq!(
            detect_dialect("create_bd_design system\n", None, DEF),
            "xilinx-eda-tcl"
        );
        // Mentor/Questa compile verbs.
        assert_eq!(
            detect_dialect("vlib work\nvmap work work\n", None, DEF),
            "mentor-eda-tcl"
        );
        // Microchip Libero flow verbs.
        assert_eq!(
            detect_dialect("open_project {a.prjx}\nrun_designer\n", None, DEF),
            "microchip-libero-eda-tcl"
        );
        assert_eq!(
            detect_dialect(
                "configure_tool -name {PLACEROUTE} -params {EFFORT_LEVEL:false}\n",
                None,
                DEF
            ),
            "microchip-libero-eda-tcl"
        );
    }

    /// A versioned Tk shell names its Tcl release exactly as `tclsh` does;
    /// a bare `wish` is the Tk environment, and a bare `tclsh` names no
    /// release and so falls through to the content tiers.
    #[test]
    fn a_wish_shebang_names_the_tk_shell_or_its_tcl_version() {
        for (source, expected) in [
            ("#!/usr/bin/wish8.6\nbutton .b\n", "tcl8.6"),
            ("#!/usr/bin/env wish9.0\nbutton .b\n", "tcl9.0"),
            ("#!/usr/bin/wish\nbutton .b\n", "tk"),
            ("#!/usr/bin/env wish\nbutton .b\n", "tk"),
            ("#!/usr/bin/tclsh8.4\nputs hi\n", "tcl8.4"),
            ("#!/usr/bin/tclsh\nputs hi\n", DEF),
        ] {
            assert_eq!(detect_dialect(source, None, DEF), expected, "{source}");
        }
    }

    #[test]
    fn a_jimsh_shebang_names_jim() {
        for line in [
            "#!/usr/bin/jimsh",
            "#!/usr/bin/env jimsh",
            "#!/usr/local/bin/jimsh -",
        ] {
            assert_eq!(
                detect_dialect(&format!("{line}\nputs hi\n"), None, DEF),
                "jim",
                "{line}"
            );
        }
        assert_eq!(
            super::detect_dialect_from_source("#!/usr/bin/jimsh\n"),
            Some("jim")
        );
        // The interpreter word is delimited: a longer name is another program.
        assert_eq!(
            detect_dialect("#!/usr/bin/jimshell\nputs hi\n", None, DEF),
            DEF
        );
    }

    /// The interpreter is the line's program (or the program `env` runs), so
    /// a directory, an argument or a flag that spells another shell selects
    /// nothing.
    #[test]
    fn the_shebang_interpreter_is_the_program_the_line_runs() {
        for (line, expected) in [
            ("#!/home/wish/bin/jimsh", "jim"),
            ("#!/usr/bin/env -S jimsh -e", "jim"),
            ("#!/usr/bin/env -i FOO=1 jimsh", "jim"),
            ("#! /usr/bin/jimsh", "jim"),
            ("#!/opt/jimsh/bin/tclsh8.6", "tcl8.6"),
            ("#!/usr/bin/env wish9.0 -f", "tcl9.0"),
            ("#!/usr/bin/JimSH", "jim"),
        ] {
            assert_eq!(
                detect_dialect(&format!("{line}\nputs hi\n"), None, DEF),
                expected,
                "{line}"
            );
        }
        for line in [
            "#!/usr/bin/tclsh8.3",
            "#!/bin/sh -c 'exec jimsh'",
            "#!/usr/bin/env",
            "#!/usr/bin/env -S",
            "#!",
            "#!/usr/bin/tclsh8.60",
        ] {
            assert_eq!(
                detect_dialect(&format!("{line}\nputs hi\n"), None, DEF),
                DEF,
                "{line}"
            );
        }
        assert_eq!(super::shebang_interpreter("#!/usr/bin/env"), None);
        assert_eq!(super::shebang_interpreter("puts hi"), None);
    }

    /// A shebang outranks a version guard, and a directive outranks the
    /// shebang.
    #[test]
    fn the_shebang_tier_sits_between_the_directive_and_the_content_tiers() {
        assert_eq!(
            detect_dialect("#!/usr/bin/jimsh\npackage require Tcl 8.6\n", None, DEF),
            "jim"
        );
        assert_eq!(
            detect_dialect(
                "#!/usr/bin/jimsh\n# tcl-dialect: tcl8.5\nputs hi\n",
                None,
                DEF
            ),
            "tcl8.5"
        );
    }

    /// The catalogue's whole-basename axis routes the BIG-IP
    /// config files, which have no extension worth claiming — a bare `.conf`
    /// belongs to every unrelated config file on the machine.
    #[test]
    fn a_bigip_config_basename_routes_by_name() {
        use super::dialect_from_extension;
        assert_eq!(dialect_from_extension("bigip.conf"), Some("f5-bigip"));
        assert_eq!(
            dialect_from_extension("/config/BiGiP_base.CONF"),
            Some("f5-bigip")
        );
        assert_eq!(
            dialect_from_extension("C:\\tmp\\bigip_gtm.conf"),
            Some("f5-bigip")
        );
        // NEGATIVE control: the extension itself is still nobody's.
        assert_eq!(dialect_from_extension("httpd.conf"), None);
        assert_eq!(dialect_from_extension("bigip.conf.bak"), None);
    }

    /// The long spellings every editor registers are indexed
    /// too, and so is the tmsh script extension — they were registered but
    /// never walked, so cross-file references silently missed them.
    #[test]
    fn the_long_extension_spellings_are_indexed_source() {
        use super::TCL_SOURCE_EXTENSIONS;
        for ext in ["irules", "expect", "tmsh", "irule", "exp"] {
            assert!(
                TCL_SOURCE_EXTENSIONS.contains(&ext),
                ".{ext} must be indexed as project source",
            );
        }
        // NEGATIVE control: the EDA vendor suffixes stay out — they are Tcl
        // but are not project source we walk.
        for ext in ["sdc", "xdc", "do", "qsf"] {
            assert!(
                !TCL_SOURCE_EXTENSIONS.contains(&ext),
                ".{ext} must not be indexed",
            );
        }
    }

    /// The two views of "what a pack adds" must agree.
    ///
    /// One builds the watcher glob, the other decides per file whether the
    /// scan indexes it. If they could disagree, a file would be indexed but
    /// not watched (so external edits never refresh it) or watched but not
    /// indexed (so its events are admitted and then dropped) — the exact
    /// half-wired state this guards against.
    ///
    /// Asserts nothing about *which* packs are loaded, so it is safe beside
    /// the process-global routing table other tests share.
    #[test]
    fn the_two_pack_source_views_agree() {
        use super::{is_pack_source_extension, pack_source_extensions};
        for ext in pack_source_extensions() {
            assert!(
                is_pack_source_extension(&ext),
                ".{ext} is listed as pack source but the per-file predicate says no",
            );
            // Case-folded, since the scan meets any spelling on disk.
            assert!(is_pack_source_extension(&ext.to_ascii_uppercase()));
        }
        // NEGATIVE control: neither view ever admits what the shipped
        // catalogue already accounts for — `.upf` is catalogued Synopsys Tcl
        // *and* deliberately not indexed, and a pack restating it must not
        // overturn that.
        for ext in ["tcl", "irule", "upf", "sdc", "xdc"] {
            assert!(
                !is_pack_source_extension(ext),
                ".{ext} is the catalogue's, not a pack's addition",
            );
            assert!(!pack_source_extensions().iter().any(|e| e == ext));
        }
    }

    #[test]
    fn shared_sdc_verbs_do_not_misclassify_as_a_vendor() {
        // A portable constraint file using only shared SDC verbs must not be
        // forced to a specific vendor by content — `link_design` / `set_max_area`
        // were dropped as Synopsys markers. With no filename it falls to the
        // caller default rather than a wrong vendor dialect.
        assert_eq!(
            detect_dialect(
                "create_clock -period 10 [get_ports clk]\nset_max_area 0\n",
                None,
                DEF
            ),
            DEF
        );
    }
}

#[cfg(test)]
mod literal_editor_glob_tests {
    use super::*;

    #[test]
    fn literal_metacharacters_are_not_glob_operators() {
        assert_eq!(
            literal_basename_glob_any_case("A[,]*?{}é").unwrap(),
            "[aA][[][,][]][*][?][{][}]é"
        );
        assert_eq!(
            extension_globs_any_case(["a,b", "x*y?"]).unwrap(),
            vec!["**/*.[aA][,][bB]", "**/*.[xX][*][yY][?]"]
        );
        assert_eq!(
            extension_globs_any_case(["{x}", "tcl"]).unwrap(),
            vec!["**/*.[{][xX][}]", "**/*.[tT][cC][lL]"]
        );
    }

    #[test]
    fn empty_and_unrepresentable_extension_sets_are_distinct() {
        assert_eq!(extension_globs_any_case([]), Ok(Vec::new()));
        for extension in ["/", "a\\b", "a\0b"] {
            assert_eq!(
                extension_globs_any_case([extension]),
                Err(LiteralEditorGlobError::InvalidFilenameCharacter)
            );
        }
        assert_eq!(
            extension_globs_any_case([""]),
            Err(LiteralEditorGlobError::EmptyExtension)
        );
        assert_eq!(
            literal_basename_glob_any_case("!x"),
            Err(LiteralEditorGlobError::LeadingPatternDirective)
        );
        assert_eq!(
            extension_globs_any_case(["!x"]).unwrap(),
            vec!["**/*.![xX]"]
        );
    }
}
