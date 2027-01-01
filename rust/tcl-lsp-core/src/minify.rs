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

//! Tcl code minifier.
//!
//! Pure function: source in, minified source out.  The **default
//! tier** ([`minify_tcl`]) is complete and preserves semantic
//! equivalence by:
//!
//! 1. Stripping all comments.
//! 2. Collapsing inter-command whitespace to `;`.
//! 3. Collapsing intra-command whitespace to single spaces.
//! 4. Recursively minifying braced body arguments (and `[…]`
//!    command substitutions).
//! 5. Preserving string literals verbatim, dropping redundant
//!    double quotes when safe.
//! 6. Compressing whitespace inside `expr` bodies and applying
//!    AST-level shrinking (comparison inversion, De Morgan,
//!    double-negation) when it shortens the expression.
//! 7. Replacing `${var}` with `$var` when safe.
//! 8. Minifying the braced clause-list argument of registry
//!    `case_list` commands (`switch`, Expect's `expect`) with the
//!    Tcl **list** grammar — a braced case list is a list, not a
//!    script, so `#` is an ordinary pattern there, never a comment.
//! 9. Abbreviating ensemble subcommands for fixed-ensemble
//!    dialects (`f5-irules` / `f5-iapps` / `f5-bigip`).
//!
//! The default tier never introduces variables, writes, or any other
//! observable behaviour — its output is frame-transparent.  That rules
//! out `[subst $alias]` template deduplication, whose `set alias {…}`
//! preamble can clobber a live variable, fire traces, and change
//! `info vars`.
//!
//! Note: the expression tokeniser adds a catch-all so no character
//! is dropped — naively dropping unmatched characters (e.g. commas
//! in `atan2($a,$b)` and braces in `$x ni {a b}`) would corrupt
//! those expressions.
//!
//! The **`compact_names` tier** ([`minify_tcl_compact`]) renames
//! proc-local variables and parameters to short identifiers and
//! returns a [`SymbolMap`].  It relies on the analyser tracking
//! `$var` references inside `[…]` command substitutions and braced
//! `expr` bodies so a rename never rewrites a declaration without
//! its body references.  Renaming is fenced by the observability facts
//! of the document's command surface — the catalogue's, and the ones a
//! `# tcl-lsp: stub` declaration's flags state:
//!
//! * Scopes containing a dynamic-barrier command (`upvar`, `eval`,
//!   `trace`, a `-barrier` stub, … —
//!   [`Traits::CREATES_DYNAMIC_BARRIER`]) or a
//!   variable-name introspection ([`Traits::INTROSPECTS_BY_NAME`],
//!   e.g. `info locals` / `info vars` / `info exists`) are left
//!   untouched.
//! * A caller-frame command (`upvar` —
//!   [`Traits::ALIASES_CALLER_FRAME`], `uplevel` —
//!   [`Traits::EVALUATES_IN_SHIFTED_FRAME`]) anywhere blocks
//!   variable renaming in **every** scope: the observed frame is
//!   statically unknowable.
//! * So does code the analyser cannot see anywhere in the script (a
//!   command defined elsewhere, a computed head, a sourced file), read
//!   as every rewrite reads it
//!   ([`tcl_compiler::unseen_effects::Policy::Sound`]): it may run
//!   `uplevel` itself, or add a trace that does.
//! * **Procedure names are public identities** — `info procs`,
//!   `rename`, `namespace export`, external callers, and `unknown`
//!   can all observe or invoke them — so procs are renamed only
//!   under `isolated` (the caller asserts a self-contained,
//!   closed-world script), and even then only when no
//!   command-name-reflecting command
//!   ([`Traits::REFLECTS_COMMAND_NAMES`]) and no computed command
//!   name is present.
//! * Array member keys (`arr(member)`) are Tcl **data**, never
//!   compacted: `array get` / `array names` / serialisation observe
//!   them.
//!
//! `isolated` also compacts global-scope variables.
//!
//! The **`aggressive` tier** ([`minify_tcl_aggressive`]) applies the
//! compiler's optimiser rewrites, compacts names, aliases repeated
//! commands / arguments / quoted-string substrings (the last via a
//! suffix array), then minifies whitespace, returning a
//! [`MinifyResult`].  **Aggressive output is deliberately not
//! frame-transparent**: the aliasing phases inject `set alias …`
//! preambles, which create real Tcl variables (visible to `info
//! vars`, traces, and any pre-existing same-named variable).  The
//! alias generators avoid every name the compiler can see — the
//! compacted shorts, every variable name in any analysed scope or
//! SSA table, and every textual `$name` reference — but a name that
//! only exists in the *hosting interpreter* (a variable set before
//! the minified script is sourced) cannot be proven absent; use the
//! default or compact tier where frame transparency is required.
//!
//! [`unminify_error`] translates compacted names in an error
//! message back to the originals via a [`SymbolMap`] (round-tripped
//! through [`SymbolMap::format`] / [`SymbolMap::parse`]).  Both the
//! `tcl-lsp.minifyDocument` and `tcl-lsp.unminifyError`
//! `workspace/executeCommand` handlers are wired in the server.
//!
//! SCCP static-substring folding ([`fold_static_substrings`]) runs
//! between the optimiser rewrites and name compaction, and replaces
//! `$var` interpolations inside
//! quoted strings with the literal the compiler's SCCP pass proves
//! them to be (integer / string constants), taint-guarded.
//! `unminify_error` also remaps minified line references back to
//! original lines ([`remap_line_references`]) when both sources are
//! supplied.
//!
//! Static-substring folding does not do compile-time evaluation of
//! pure command substitutions (`[string …]` / `[format …]` /
//! `[expr …]`), boolean / float constants, or dead-`set`
//! elimination (leaving the now-unused `set` is harmless, just
//! larger).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use rustc_hash::{FxHashMap, FxHashSet};

use tcl_compiler::analyser::{Analyser, AnalysisResult, ProcDef, Scope, ScopeKind};
use tcl_compiler::analyses::{ConstValue, LatticeValue};
use tcl_compiler::compilation_unit::{CompilationUnit, FunctionUnit, UnitBuildOptions};
use tcl_compiler::expr_ast::render_expr;
use tcl_compiler::ir::Statement;
use tcl_compiler::lambda_literal::{split_lambda_literal, split_lambda_literal_decoded};
use tcl_compiler::other_irules::OtherIrules;
use tcl_compiler::signature_scan::arity::is_variadic_binding;
use tcl_compiler::ssa::Version;
use tcl_compiler::taint::{TaintColour, TaintLattice};
use tcl_compiler::unseen_effects::Policy;
use tcl_compiler::{BinOp, ExprNode, UnaryOp, parse_expr_for_profile};
use tcl_dialect::model::{Family, SurfaceQuery, surface_nearness};
use tcl_lexer::{LexerConfig, SourceMap, Span, Token, TokenType, close_quote_offset};
use tcl_registry::abbrev::{KeywordTable, PrefixMatching};

use tcl_registry::hover::OptionValue;
use tcl_registry::{ArgRole, CommandRegistry, Traits};

use crate::formatting::script_layout::closed_tokens;

/// Depth cap for [`minify_body`]'s recursion over nested control-flow
/// bodies, `[…]` command substitutions, and `expr` bodies.
/// Threaded through every function on the path back to `minify_body`
/// (`render_command`, `reconstruct_arg`/`reconstruct_raw`,
/// `minify_switch_case_list`, `minify_lambda_literal`,
/// `compress_expr`/`tokenise_expr`).
///
/// Same reasoning and value as
/// [`crate::formatting::engine::MAX_FORMAT_DEPTH`] (this crate is also
/// reachable from a WASM host with no stack-size guarantee, via
/// `bigip-query-wasm`) — see that constant's doc comment.
const MAX_MINIFY_DEPTH: tcl_core_types::RecursionLimit = tcl_core_types::RecursionLimit(128);

/// One argument accumulated while parsing a command.
struct Arg {
    tokens: Vec<Token>,
    is_braced: bool,
    is_quoted: bool,
}

/// Map of original names to compacted names, grouped by scope
/// (only the fields the active tiers populate).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SymbolMap {
    /// Per-scope `{original_var: short}` maps, keyed by scope label.
    pub variables: BTreeMap<String, BTreeMap<String, String>>,
    /// `{original_proc: short}`.
    pub procs: BTreeMap<String, String>,
    /// `{original_command: alias_var}` (aggressive tier).
    pub command_aliases: BTreeMap<String, String>,
    /// `{original_argument: alias_var}` (aggressive tier).
    pub argument_aliases: BTreeMap<String, String>,
    /// `{original_literal: alias_var}` (aggressive tier).
    pub string_aliases: BTreeMap<String, String>,
    /// `{original_dynamic_string: folded_static_value}` (aggressive
    /// tier, SCCP static-substring folding).
    pub static_folds: BTreeMap<String, String>,
}

impl SymbolMap {
    /// Human-readable symbol map.
    #[must_use]
    pub fn format(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        if !self.procs.is_empty() {
            lines.push("# Procs".to_owned());
            for (original, short) in &self.procs {
                lines.push(format!("  {short} <- {original}"));
            }
        }
        for (scope_name, var_map) in &self.variables {
            lines.push(format!("# Variables in {scope_name}"));
            let mut entries: Vec<(&String, &String)> = var_map.iter().collect();
            entries.sort_by(|a, b| a.1.cmp(b.1));
            for (original, short) in entries {
                lines.push(format!("  {short} <- {original}"));
            }
        }
        if !self.command_aliases.is_empty() {
            lines.push("# Command aliases".to_owned());
            for (original, alias) in &self.command_aliases {
                lines.push(format!("  ${alias} <- {original}"));
            }
        }
        if !self.argument_aliases.is_empty() {
            lines.push("# Argument aliases".to_owned());
            for (original, alias) in &self.argument_aliases {
                lines.push(format!("  ${alias} <- {original}"));
            }
        }
        if !self.string_aliases.is_empty() {
            lines.push("# String literal aliases".to_owned());
            let mut entries: Vec<(&String, &String)> = self.string_aliases.iter().collect();
            entries.sort_by(|a, b| a.1.cmp(b.1));
            for (original, alias) in entries {
                lines.push(format!("  ${alias} <- {original:?}"));
            }
        }
        if !self.static_folds.is_empty() {
            lines.push("# Static substring folds (SCCP)".to_owned());
            for (original, folded) in &self.static_folds {
                lines.push(format!("  {folded:?} <- {original:?}"));
            }
        }
        lines.join("\n")
    }

    /// Reverse lookup: compacted name → original.  Variables also
    /// get a `scope:short` → `scope:original` entry; the bare entry
    /// keeps the first scope seen.
    #[must_use]
    pub fn reverse(&self) -> BTreeMap<String, String> {
        let mut rev: BTreeMap<String, String> = BTreeMap::new();
        for (original, short) in &self.procs {
            rev.entry(short.clone()).or_insert_with(|| original.clone());
        }
        for (scope, var_map) in &self.variables {
            for (original, short) in var_map {
                rev.insert(format!("{scope}:{short}"), format!("{scope}:{original}"));
                rev.entry(short.clone()).or_insert_with(|| original.clone());
            }
        }
        for aliases in [
            &self.command_aliases,
            &self.argument_aliases,
            &self.string_aliases,
        ] {
            for (original, alias) in aliases {
                rev.entry(alias.clone()).or_insert_with(|| original.clone());
            }
        }
        rev
    }

    /// Parse a symbol map from the [`Self::format`] text (only the
    /// sections the active tiers emit).
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut sm = SymbolMap::default();
        let mut section = "";
        let mut section_name = String::new();
        for line in text.lines() {
            let stripped = line.trim();
            if stripped.is_empty() {
                continue;
            }
            if let Some(rest) = stripped.strip_prefix("# Variables in ") {
                section = "variables";
                section_name.clear();
                section_name.push_str(rest);
                continue;
            }
            if stripped.starts_with("# Procs") {
                section = "procs";
                continue;
            }
            if stripped.starts_with('#') {
                section = "";
                continue;
            }
            // Entry line: `short <- original`.
            let Some((short, original)) = stripped.split_once(" <- ") else {
                continue;
            };
            let (short, original) = (short.trim().to_owned(), original.trim().to_owned());
            // registry-axis-ok: irreducible — `section` is this parser's own
            // section tag, set a few lines up from *this format's own*
            // `# Procs` / `# Variables in …` headers (the `Self::format`
            // writer's own vocabulary for its symbol-map file), not a
            // dispatch on `info procs` / `info variables`; the spelling
            // coincides with `info`'s subcommand names only; until never
            match section {
                "procs" => {
                    sm.procs.insert(original, short);
                }
                "variables" => {
                    sm.variables
                        .entry(section_name.clone())
                        .or_default()
                        .insert(original, short);
                }
                _ => {}
            }
        }
        sm
    }
}

/// Translate a Tcl / iRule error message from minified names back
/// to the originals using `symbol_map`.  Replaces `$short` and
/// `"short"` occurrences; the source-correlated line remapping is
/// handled separately by [`remap_line_references`].
#[must_use]
pub fn unminify_error(error_message: &str, symbol_map: &SymbolMap) -> String {
    let rev = symbol_map.reverse();
    if rev.is_empty() {
        return error_message.to_owned();
    }
    let bytes = error_message.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;
    while i < n {
        let c = bytes[i];
        // `$short` variable reference.
        if c == b'$' {
            let start = i + 1;
            // dialect-drift-ok: an interpreter's error message, not document
            // text; the minifier's short names are plain ASCII identifiers,
            // which every release's name rule ends at the same byte.
            let j = tcl_lexer::bare_var_name_end(bytes, start, LexerConfig::default().var_syntax);
            if j > start {
                let ident = &error_message[start..j];
                if let Some(orig) = rev.get(ident) {
                    out.push('$');
                    out.push_str(orig);
                    i = j;
                    continue;
                }
            }
            out.push('$');
            i += 1;
            continue;
        }
        // `"short"` quoted identifier.
        if c == b'"' {
            let start = i + 1;
            let mut j = start;
            while j < n && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            if j < n && bytes[j] == b'"' && j > start {
                let ident = &error_message[start..j];
                if let Some(orig) = rev.get(ident) {
                    out.push('"');
                    out.push_str(orig);
                    out.push('"');
                    i = j + 1;
                    continue;
                }
            }
            out.push('"');
            i += 1;
            continue;
        }
        let ch_len = utf8_len(c);
        out.push_str(&error_message[i..i + ch_len]);
        i += ch_len;
    }
    out
}

/// Remap `line N` / `(procedure "X" line N)` references in `message`
/// from minified positions to approximate original lines, using the
/// proportional heuristic from `_remap_line_references`.  Single
/// pass (no double-application).
#[must_use]
pub fn remap_line_references(
    message: &str,
    minified_source: &str,
    original_source: &str,
) -> String {
    let min_commands = minified_source.matches(';').count() + 1;
    let orig_non_empty: Vec<usize> = original_source
        .lines()
        .enumerate()
        .filter(|(_, l)| {
            let t = l.trim();
            !t.is_empty() && !t.starts_with('#')
        })
        .map(|(i, _)| i + 1)
        .collect();
    if orig_non_empty.is_empty() {
        return message.to_owned();
    }
    let map_line = |line_no: usize| -> Option<usize> {
        // Reject `line_no == 0` as well as out-of-range high values: the
        // proportional map below computes `line_no - 1`, which underflows
        // at zero (`(procedure "f" line 0)` is untrusted error text) — a
        // debug panic / silent garbage line in release (F2b).
        if line_no == 0 || line_no > min_commands {
            return None;
        }
        // Integer proportional map: (line_no-1)/(min_commands-1) of the
        // non-empty original lines.
        let denom = min_commands.saturating_sub(1).max(1);
        let last = orig_non_empty.len() - 1;
        let idx = ((line_no - 1) * last / denom).min(last);
        Some(orig_non_empty[idx])
    };

    let bytes = message.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;
    while i < n {
        // `(procedure "NAME" line N)` form.
        if message[i..].starts_with("(procedure \"")
            && let Some(rewritten) = try_remap_procline(&message[i..], &map_line)
        {
            out.push_str(&rewritten.0);
            i += rewritten.1;
            continue;
        }
        // Standalone `line N` (word-bounded).
        if message[i..].starts_with("line ")
            && (i == 0 || !is_word_byte(Some(bytes[i - 1])))
            && let Some((rewritten, consumed)) = try_remap_line(&message[i..], &map_line)
        {
            out.push_str(&rewritten);
            i += consumed;
            continue;
        }
        let ch_len = utf8_len(bytes[i]);
        out.push_str(&message[i..i + ch_len]);
        i += ch_len;
    }
    out
}

/// Parse a leading `line N` (digits, then a word boundary) and remap
/// it.  Returns `(replacement, bytes_consumed)`.
fn try_remap_line(s: &str, map_line: &impl Fn(usize) -> Option<usize>) -> Option<(String, usize)> {
    let rest = s.strip_prefix("line ")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let after = rest.as_bytes().get(digits.len()).copied();
    if is_word_byte(after) {
        return None;
    }
    let line_no: usize = digits.parse().ok()?;
    if line_no == 1 {
        // Line 1 of minified code = whole script; not useful.
        return None;
    }
    let orig = map_line(line_no)?;
    let consumed = "line ".len() + digits.len();
    Some((format!("line {orig} (minified line {line_no})"), consumed))
}

/// Parse a leading `(procedure "NAME" line N)` and remap the line.
fn try_remap_procline(
    s: &str,
    map_line: &impl Fn(usize) -> Option<usize>,
) -> Option<(String, usize)> {
    let rest = s.strip_prefix("(procedure \"")?;
    let name_end = rest.find('"')?;
    let name = &rest[..name_end];
    let tail = &rest[name_end + 1..];
    let tail = tail.strip_prefix(" line ")?;
    let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let rest_after = &tail[digits.len()..];
    let close = rest_after.strip_prefix(')')?;
    let _ = close;
    let line_no: usize = digits.parse().ok()?;
    let orig = map_line(line_no)?;
    let consumed = s.len() - rest_after.len() + 1; // up to and including ')'
    Some((
        format!("(procedure \"{name}\" line {orig}, minified line {line_no})"),
        consumed,
    ))
}

/// Full result from aggressive minification.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MinifyResult {
    /// The minified source.
    pub source: String,
    /// Compaction symbol map.
    pub symbol_map: SymbolMap,
    /// Number of optimiser rewrites applied.
    pub optimisations_applied: usize,
    /// Length of the original source (bytes).
    pub original_length: usize,
}

impl MinifyResult {
    /// Length of the minified source.
    #[must_use]
    pub fn minified_length(&self) -> usize {
        self.source.len()
    }

    /// Percentage size reduction versus the original.
    #[must_use]
    pub fn savings_pct(&self) -> f64 {
        if self.original_length == 0 {
            return 0.0;
        }
        let min = f64::from(u32::try_from(self.source.len()).unwrap_or(u32::MAX));
        let orig = f64::from(u32::try_from(self.original_length).unwrap_or(u32::MAX));
        (1.0 - min / orig) * 100.0
    }
}

/// Minify a Tcl source string for the given dialect (default tier).
#[must_use]
pub fn minify_tcl(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> String {
    let identities =
        tcl_compiler::realm::document_realm_bindings_for_rewrites(source, dialect, registry);
    end_script(minify_body(
        source,
        MinifyEnv {
            dialect,
            registry,
            identities: &identities,
        },
        0,
    ))
}

/// A backslash that ends a script stands for itself, but would escape the
/// newline a writer puts after it. Two backslashes mean the same in both.
fn end_script(mut script: String) -> String {
    let backslashes = script.bytes().rev().take_while(|&b| b == b'\\').count();
    if backslashes % 2 == 1 {
        script.push('\\');
    }
    script
}

/// Aggressive minification: apply the compiler's optimiser
/// rewrites, compact names, alias repeated commands / arguments /
/// string substrings, then minify whitespace.  Returns a
/// [`MinifyResult`].
///
/// **Not frame-transparent**: the aliasing phases
/// inject `set alias …` preambles, which create real Tcl variables
/// — observable via `info vars`, variable traces, and any
/// same-named variable in the hosting interpreter.  The alias
/// generators avoid every name the compiler can see (compacted
/// shorts, every analysed / SSA-known variable name, every textual
/// `$name` reference — [`collect_live_names`]), so a collision with
/// a name *present in the script* cannot happen, but names that
/// exist only in the hosting interpreter's frames cannot be proven
/// absent.  Use the default or compact tier where the script must
/// not add variables.
#[must_use]
pub fn minify_tcl_aggressive(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    isolated: bool,
    registry: &CommandRegistry,
) -> MinifyResult {
    minify_tcl_aggressive_with(source, dialect, isolated, registry, true)
}

/// [`minify_tcl_aggressive`] with the keyword-abbreviation phase
/// switchable.
///
/// `abbreviations = false` is the CLI's `--no-abbreviations`: abbreviated
/// output is correct but harder to eyeball-diff, so the emitter can be turned
/// off without giving up the rest of the tier.
#[must_use]
pub fn minify_tcl_aggressive_with(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    isolated: bool,
    registry: &CommandRegistry,
    abbreviations: bool,
) -> MinifyResult {
    let original_length = source.len();
    let rebound = rebindable_commands(source, dialect, registry);

    // Apply the optimiser's semantic-preserving rewrites.
    let profile = dialect;
    let beside = if isolated {
        OtherIrules::none()
    } else {
        OtherIrules::Unknown
    };
    let optimisations = tcl_compiler::optimiser::manager::optimise_declaring(
        source,
        tcl_compiler::optimiser::DocumentFacts {
            other_irules: Some(&beside),
            ..Default::default()
        },
        registry,
        Some(profile),
    );
    let opt_count = optimisations.iter().filter(|o| !o.hint_only).count();
    let opt_edits: Vec<Edit> = optimisations
        .iter()
        .filter(|o| !o.hint_only)
        .map(|o| {
            (
                o.span.start() as usize,
                (o.span.end() - o.span.start()) as usize,
                o.replacement.clone(),
            )
        })
        .collect();
    let optimised = apply_edits(source, opt_edits);

    // Fold static substrings (SCCP-proven constants).
    let (folded, fold_count, static_folds) = fold_static_substrings(&optimised, dialect, registry);

    // Compact names.
    let (renamed, mut symbol_map) = compact_names(&folded, dialect, isolated, registry);
    symbol_map.static_folds = static_folds;

    // An iRule's top level only declares, so it cannot set an alias.
    let renamed = if dialect.is_irules() {
        renamed
    } else {
        let tag = if isolated {
            String::new()
        } else {
            file_tag(source)
        };
        alias_repeats(&renamed, dialect, registry, &tag, &mut symbol_map)
    };

    // Emit unique-prefix keyword abbreviations.
    let (renamed, abbrev_count) = if abbreviations {
        abbreviate_keywords(&renamed, dialect, registry, &rebound)
    } else {
        (renamed, 0)
    };

    // Minify whitespace.
    // The identity facts come from the *renamed* text, which is what the
    // recursion below actually sees.
    let identities =
        tcl_compiler::realm::document_realm_bindings_for_rewrites(&renamed, dialect, registry);
    let minified = end_script(minify_body(
        &renamed,
        MinifyEnv {
            dialect,
            registry,
            identities: &identities,
        },
        0,
    ));

    MinifyResult {
        source: minified,
        symbol_map,
        optimisations_applied: opt_count + fold_count + abbrev_count,
        original_length,
    }
}

/// Four characters that tell the global aliases of one file from those of
/// another loaded into the same interpreter.
fn file_tag(source: &str) -> String {
    let mut hash = xxhash_rust::xxh3::xxh3_64(source.as_bytes());
    (0..4)
        .map(|_| {
            let digit = char::from_digit((hash % 36) as u32, 36).unwrap_or('0');
            hash /= 36;
            digit
        })
        .collect()
}

/// Alias repeated commands, arguments and strings of `renamed`. An alias that
/// a procedure reads outlives the load, so its name ends in `tag`.
///
/// Every compacted short name is claimed first so aliases never shadow a local
/// variable, and so is every live name the compiler can see (analysed scopes,
/// SSA symbol tables, textual `$refs`), so a preamble `set alias …` never
/// clobbers a variable the script reads through a name-taking command like
/// `[set a]`.
fn alias_repeats(
    renamed: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
    tag: &str,
    symbol_map: &mut SymbolMap,
) -> String {
    let analysis = Analyser::new().analyse(renamed, dialect.name);
    let mut claimed_names = collect_symbol_shorts(symbol_map);
    claimed_names.extend(collect_live_names(renamed, &analysis, dialect, registry));
    // A computed name (`set ::$n 1`) is built from words the script holds.
    if uses_computed_names(renamed, dialect, registry) {
        claimed_names.extend(
            renamed
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .map(ToOwned::to_owned),
        );
    }
    let (renamed, cmd_aliases) = alias_repeated_commands(
        renamed,
        &analysis,
        dialect,
        &mut claimed_names,
        registry,
        tag,
    );
    symbol_map.command_aliases = cmd_aliases;
    let (renamed, arg_aliases) =
        alias_repeated_arguments(&renamed, dialect, &mut claimed_names, registry, tag);
    symbol_map.argument_aliases = arg_aliases;
    let (renamed, str_aliases) =
        alias_string_literals(&renamed, dialect, &mut claimed_names, registry, tag);
    symbol_map.string_aliases = str_aliases;
    renamed
}

/// Minify with local-name compaction: rename proc-local variables,
/// parameters, and proc names to short identifiers, then run the
/// default minifier.  Returns the minified source plus a
/// [`SymbolMap`].
///
/// `isolated` also compacts global-scope variables (safe for
/// self-contained scripts like iRules event handlers).
#[must_use]
pub fn minify_tcl_compact(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    isolated: bool,
    registry: &CommandRegistry,
) -> (String, SymbolMap) {
    let (renamed, symbol_map) = compact_names(source, dialect, isolated, registry);
    // The identity facts come from the *renamed* text, which is what the
    // recursion below actually sees.
    let identities =
        tcl_compiler::realm::document_realm_bindings_for_rewrites(&renamed, dialect, registry);
    let minified = end_script(minify_body(
        &renamed,
        MinifyEnv {
            dialect,
            registry,
            identities: &identities,
        },
        0,
    ));
    (minified, symbol_map)
}

/// The document-wide context every step of the minify recursion carries
/// unchanged.
///
/// Bundled rather than passed as three parameters because the recursion is
/// deep (`minify_body` → `render_command` → `reconstruct_raw` → `minify_body`)
/// and one of its steps was already at the argument limit.
#[derive(Clone, Copy)]
struct MinifyEnv<'a> {
    /// The document's dialect, for the lexer and the abbreviation tables.
    dialect: &'static tcl_dialect::DialectProfile,
    /// The registry the argument roles and clause-list shapes come from.
    registry: &'a CommandRegistry,
    /// The document's statically proven command-identity facts
    /// ([`tcl_compiler::realm`]), so a body / lambda / expression /
    /// clause-list argument is recognised by the command a head *is* rather
    /// than the one it is spelled as.
    ///
    /// Read *unpositioned*: this recursion re-minifies each nested body from
    /// its own slice, segmented at offset 0, so no document-absolute offset
    /// exists at the point of the query.
    identities: &'a tcl_compiler::realm::CommandBindingRealm,
}

impl<'a> MinifyEnv<'a> {
    /// The registry name a head spelling effectively resolves to.
    fn resolve<'h>(&'h self, head: &'h str) -> &'h str
    where
        'a: 'h,
    {
        self.identities.head_words_unpositioned(head).resolved
    }
}

/// Minify a Tcl script body (top-level or inside braces). `depth` is this
/// body's nesting level — see [`MAX_MINIFY_DEPTH`].
fn minify_body(source: &str, env: MinifyEnv<'_>, depth: u32) -> String {
    let dialect = env.dialect;
    // Native-stack safety net — see `MAX_MINIFY_DEPTH`'s doc comment.
    // Past the cap, leave this (deeply nested) body unminified rather than
    // recursing further, matching the give-up-gracefully fallback just below
    // for an unparseable body.
    if MAX_MINIFY_DEPTH.exceeded(depth) {
        return source.to_owned();
    }
    let sm = SourceMap::new(source);
    let Some(tokens) = closed_tokens(source, LexerConfig::for_profile(Some(dialect))) else {
        return source.to_owned();
    };

    let commands = parse_commands(source, &tokens);
    if commands.is_empty() {
        return String::new();
    }

    // Render each command, abbreviating ensemble subcommands.
    let mut rendered: Vec<Vec<String>> = Vec::with_capacity(commands.len());
    for cmd_args in &commands {
        let mut arg_strs = render_command(&sm, cmd_args, env, depth);
        if arg_strs.len() >= 2 {
            arg_strs[1] = abbreviated_subcommand(&arg_strs[0], &arg_strs[1], dialect, env.registry);
        }
        rendered.push(arg_strs);
    }

    // NB: no template deduplication here.  The former `[subst $alias]`
    // rewrite injected a `set alias {…}` preamble — a real Tcl variable
    // write that could clobber a live variable read through a
    // name-taking command (`puts [set a]`), fire traces, and change
    // `info vars` — so it is banned from this semantics-preserving tier.
    // Aggressive aliasing (an explicitly
    // behaviour-changing tier) covers the same compression ground.
    let is_irules = dialect.is_irules();
    let mut parts: Vec<String> = Vec::new();
    for arg_strs in &rendered {
        if is_irules && arg_strs.len() > 1 {
            // In iRules, `}{` is a valid word boundary after a braced word —
            // omit the space to save bytes, but not at the top level: the
            // REST service refuses `proc p {n}{…}` there (#3498).
            let mut piece = arg_strs[0].clone();
            for w in arg_strs.windows(2) {
                let (prev, cur) = (&w[0], &w[1]);
                if depth > 0 && prev.starts_with('{') && prev.ends_with('}') && cur.starts_with('{')
                {
                    piece.push_str(cur);
                } else {
                    piece.push(' ');
                    piece.push_str(cur);
                }
            }
            parts.push(piece);
        } else {
            parts.push(arg_strs.join(" "));
        }
    }
    parts.join(";")
}

/// Lazy generator of short identifier names: `a`, `b`, …, `z`,
/// `aa`, `ab`, ….
struct NameGenerator {
    indices: Vec<usize>,
}

impl NameGenerator {
    fn new() -> Self {
        Self { indices: vec![0] }
    }

    fn next_name(&mut self) -> String {
        let name: String = self
            .indices
            .iter()
            .map(|&i| (b'a' + u8::try_from(i).unwrap_or(0)) as char)
            .collect();
        self.advance();
        name
    }

    fn advance(&mut self) {
        let mut pos = self.indices.len();
        loop {
            if pos == 0 {
                // All positions wrapped — grow the length.
                self.indices = vec![0; self.indices.len() + 1];
                return;
            }
            pos -= 1;
            if self.indices[pos] + 1 < 26 {
                self.indices[pos] += 1;
                return;
            }
            self.indices[pos] = 0;
        }
    }
}

// Local-name compaction (compact_names tier)

/// A text edit: replace `length` bytes at `offset` with `text`.
type Edit = (usize, usize, String);

/// Apply non-overlapping `(offset, length, new_text)` edits in
/// reverse offset order, deduplicating identical `(offset, length)`
/// pairs.
fn apply_edits(source: &str, mut edits: Vec<Edit>) -> String {
    if edits.is_empty() {
        return source.to_owned();
    }
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.0));
    let mut seen: FxHashSet<(usize, usize)> = FxHashSet::default();
    let mut result = source.to_owned();
    for (offset, length, new_text) in edits {
        if !seen.insert((offset, length)) {
            continue;
        }
        if offset + length <= result.len() {
            result.replace_range(offset..offset + length, &new_text);
        }
    }
    result
}

/// Scope label: `::` for the root, then `parent::child`.
fn child_scope_label(parent_label: &str, child_name: &str) -> String {
    if parent_label == "::" {
        format!("::{child_name}")
    } else {
        format!("{parent_label}::{child_name}")
    }
}

/// Deepest scope label whose body span contains `offset`
/// (byte-offset based).
fn scope_label_at_offset(
    scope: &Scope,
    offset: u32,
    prefix: &str,
    include_global: bool,
) -> Option<String> {
    for child in &scope.children {
        let label = child_scope_label(prefix, &child.name);
        if let Some(body) = child.body_span
            && body.start() <= offset
            && offset <= body.end()
        {
            if let Some(deeper) = scope_label_at_offset(child, offset, &label, include_global) {
                return Some(deeper);
            }
            return Some(label);
        }
    }
    match scope.kind {
        ScopeKind::Proc => Some(prefix.to_owned()),
        ScopeKind::Global if include_global => Some(prefix.to_owned()),
        _ => None,
    }
}

/// Where renaming is unsafe, as proven by registry-declared
/// observability facts over the script's command invocations.
#[derive(Debug, Default)]
struct RenameBarriers {
    /// Scope labels where variable renaming is barred (a
    /// dynamic-barrier or variable-introspection command runs there).
    scopes: FxHashSet<String>,
    /// Variable renaming is barred in **every** scope: a caller-frame
    /// command (`upvar` / `uplevel`) or a cross-proc parameter
    /// introspection (`info args PROC`) can observe any frame.
    all_variable_scopes: bool,
    /// Variable renaming is barred in the global scope specifically —
    /// a scope-alias command (`global` / `variable`) or a global
    /// introspection links / enumerates global cells by name.
    global_variables: bool,
    /// Procedure renaming is barred: a command-name-reflecting
    /// command or a computed command name is present, so proc names
    /// are observable data.
    procs: bool,
    /// The literal variable names each scope's commands spell, with the span of
    /// the word: a new name must not take one, and a rename must reach every
    /// word that spells the old one.
    spelled: FxHashMap<String, FxHashMap<String, Vec<Span>>>,
    /// Per scope, the names that code the analyser reads in another scope may
    /// use here: these are neither renamed nor taken.
    kept: FxHashMap<String, FxHashSet<String>>,
    /// The scopes that hand a package's command a computed word its registry
    /// entry says nothing about. The word can hold any name the document
    /// spells as data, so no variable of such a name is renamed there.
    passes_computed_names: FxHashSet<String>,
    /// The words that an alias puts before the arguments of a call. The call
    /// can stand in any scope, so none of them renames such a variable.
    aliased: PassedWords,
    /// The words that the document spells as data, read only where a command
    /// can use one of them as a name or as code.
    data_words: FxHashSet<String>,
    /// The text of every command outside the scripts nested in it, less the
    /// words that spell variables, from start to end offset.
    written: BTreeMap<usize, usize>,
}

impl RenameBarriers {
    /// Whether variables in the scope with the given label may be renamed.
    fn allows_scope(&self, label: &str) -> bool {
        !self.all_variable_scopes
            && !self.scopes.contains(label)
            && (label != "::" || !self.global_variables)
    }
}

/// The literal subcommand word following a command head at `inv`, or
/// `None` when the next word is dynamic (`$var` / `[…]` / quoted) or
/// absent.  A dynamic subcommand word means the invocation could be
/// *any* subcommand, so callers must assume the worst-case traits.
fn static_subcommand_word<'s>(
    source: &'s str,
    inv: &tcl_compiler::signature_scan::types::SignatureCommandInvocation,
) -> Option<&'s str> {
    let bytes = source.as_bytes();
    let mut pos = inv.range.end() as usize;
    while bytes.get(pos).is_some_and(|b| matches!(b, b' ' | b'\t')) {
        pos += 1;
    }
    let start = pos;
    while bytes
        .get(pos)
        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-' || *b == b':')
    {
        pos += 1;
    }
    if pos == start {
        return None;
    }
    source.get(start..pos)
}

/// Compute every rename barrier the script's invocations impose.
///
/// All observability knowledge is command-surface data — traits on command
/// and subcommand specs, and the traits a document's `# tcl-lsp: stub`
/// flags state for the commands it declares (`-barrier` is
/// `CREATES_DYNAMIC_BARRIER`, `-scope_alias` is `CREATES_SCOPE_ALIAS`) —
/// never a spelled command name. A declared name answers from its
/// declaration (nearest wins; a declaration has no subcommands):
///
/// * [`Traits::CREATES_DYNAMIC_BARRIER`] (command level) bars the
///   containing scope, as before.
/// * [`Traits::CREATES_SCOPE_ALIAS`] (`global` / `variable` /
///   `upvar`) additionally bars the global scope — the alias links a
///   global / namespace cell by name from elsewhere.
/// * [`Traits::ALIASES_CALLER_FRAME`] (`upvar`) and
///   [`Traits::EVALUATES_IN_SHIFTED_FRAME`] (`uplevel`) bar **every**
///   scope: the observed frame is chosen at runtime.
/// * [`Traits::REFLECTS_COMMAND_NAMES`] (command or subcommand
///   level) bars proc renaming, as does any computed command name
///   (`inv.indirect`).
/// * [`Traits::INTROSPECTS_BY_NAME`] / [`Traits::TARGETS_VARIABLE_BY_NAME`]
///   subcommands (`info locals` / `info exists` / `trace add
///   variable`) bar the containing scope and the global scope; a
///   subcommand that *also* reflects command names (`info args PROC`
///   — another proc's parameter list) bars every scope.
/// * A **dynamic** subcommand word on a command that has any flagged
///   subcommand is assumed to be the worst-case subcommand.
/// * Code or a variable name that is not written in place bars what it can
///   reach, which is **every** scope where the document's data spells a
///   caller-frame command ([`add_computed_word_barriers`]).
fn find_rename_barriers(
    source: &str,
    analysis: &AnalysisResult,
    env: MinifyEnv<'_>,
    include_global: bool,
) -> RenameBarriers {
    let MinifyEnv {
        registry,
        identities,
        ..
    } = env;
    let mut out = RenameBarriers::default();
    let scope_at =
        |offset: u32| scope_label_at_offset(&analysis.global_scope, offset, "::", include_global);
    add_computed_word_barriers(source, analysis, env, &scope_at, &mut out);
    // A carrier, not a consumer: this holds the set `build_declared_surface`
    // returns only to hand it to `DocumentCommandSurface` below, and never
    // spells `DeclaredSurface` itself (`rust/xtask/src/retired_api_gate.rs`
    // relies on that to keep this file off the type's owner list).
    let declared = tcl_compiler::analyser::types::build_declared_surface(&analysis.stub_commands);
    let surface = tcl_registry::model::DocumentCommandSurface::new(registry, Some(&declared));
    for inv in &analysis.command_invocations {
        if inv.indirect {
            // A computed command head can spell any proc name at runtime.
            out.procs = true;
            continue;
        }
        // The head's *effective command identity*: an observability trait
        // belongs to the command a head really names.  A proven
        // `interp alias {} peek {} upvar` still bars every variable scope, and
        // a `proc upvar …` that takes the name over does not.
        // The invocation carries its own absolute offset, so this is the
        // positioned read.
        let written = inv.name.trim_start_matches(':');
        let head = identities.head_words(written, inv.range.start()).resolved;
        let Some(traits) = surface.traits(head) else {
            continue;
        };
        if traits.contains(Traits::CREATES_DYNAMIC_BARRIER)
            && let Some(label) = scope_at(inv.range.start())
        {
            out.scopes.insert(label);
        }
        if traits.contains(Traits::CREATES_SCOPE_ALIAS) {
            out.global_variables = true;
        }
        if traits.contains(Traits::ALIASES_CALLER_FRAME)
            || traits.contains(Traits::EVALUATES_IN_SHIFTED_FRAME)
        {
            out.all_variable_scopes = true;
        }
        if traits.contains(Traits::REFLECTS_COMMAND_NAMES) {
            out.procs = true;
        }
        if surface.declares(head) {
            continue;
        }
        let Some(spec) = registry.get(head) else {
            continue;
        };

        // Subcommand-level observability.
        let var_subs = Traits::INTROSPECTS_BY_NAME | Traits::TARGETS_VARIABLE_BY_NAME;
        let flagged: Vec<&tcl_registry::SubCommand> = spec
            .subcommands
            .iter()
            .filter(|s| {
                s.creates_scope_alias
                    || s.traits.intersects(var_subs)
                    || s.traits.contains(Traits::REFLECTS_COMMAND_NAMES)
            })
            .collect();
        if flagged.is_empty() {
            continue;
        }
        let possible: Vec<&tcl_registry::SubCommand> = match static_subcommand_word(source, inv) {
            Some(word) => spec
                .resolve_subcommand(word)
                .into_iter()
                .filter(|sub| flagged.iter().any(|s| s.name == sub.name))
                .collect(),
            // Dynamic subcommand word — assume the worst flagged one.
            None => flagged,
        };
        let reflects_vars = possible.iter().any(|s| s.traits.intersects(var_subs));
        let reflects_cmds = possible
            .iter()
            .any(|s| s.traits.contains(Traits::REFLECTS_COMMAND_NAMES));
        // `dict with` binds a local for each key the dictionary holds.
        if possible.iter().any(|s| s.creates_scope_alias)
            && let Some(label) = scope_at(inv.range.start())
        {
            out.scopes.insert(label);
        }
        if reflects_cmds {
            out.procs = true;
        }
        if reflects_vars {
            if let Some(label) = scope_at(inv.range.start()) {
                out.scopes.insert(label);
            }
            // `info globals` (and a dynamic `info $sub`) can enumerate the
            // global frame from anywhere.
            out.global_variables = true;
            if reflects_cmds {
                // `info args PROC` / `info default PROC` reflect *another*
                // proc's parameter names — any scope may be observed.
                out.all_variable_scopes = true;
            }
        }
    }
    out
}

/// Bar renames that a word not written in place can observe.
///
/// A script, expression or variable name that a command receives through a
/// substitution, an escape or `{*}` can use any name of its scope, and any
/// global or procedure name. So can one in quotes: the rename pass edits only
/// the words it can read as code.
fn add_computed_word_barriers(
    source: &str,
    analysis: &AnalysisResult,
    env: MinifyEnv<'_>,
    scope_at: &impl Fn(u32) -> Option<String>,
    out: &mut RenameBarriers,
) {
    let procedures = procedure_labels(&analysis.global_scope, "::");
    let mut runs_data = false;
    for_each_command(
        source,
        env,
        Reach::EveryScript,
        &mut |sm, command, place| {
            let base = place.base;
            let roles = WordRoles::of(sm, command, env);
            let offset = base + command[0].tokens[0].span.start();
            let names = NameWords::of(sm, command, &roles);
            let computed = ComputedCode::of(sm, command, &roles);
            runs_data |= computed.any;
            out.procs |= computed.any;
            out.global_variables |= computed.any || names.computed || names.qualified;
            let text = command_span(command);
            let text = (base + text.start()) as usize..(base + text.end()) as usize;
            let mut skipped: Vec<std::ops::Range<usize>> =
                nested_scripts(sm, command, env, Reach::EveryScript)
                    .into_iter()
                    .map(|(script, _)| script)
                    .collect();
            for &index in roles.variable_names.iter().chain(&roles.parameters) {
                if let Some(arg) = command.get(index) {
                    skipped.push(command_span(std::slice::from_ref(arg)).as_range());
                }
            }
            skipped.sort_by_key(|range| range.start);
            let mut at = text.start;
            for range in skipped {
                let (start, end) = (base as usize + range.start, base as usize + range.end);
                if at < start {
                    out.written.insert(at, start);
                }
                at = at.max(end);
            }
            if at < text.end {
                out.written.insert(at, text.end);
            }

            let label = scope_at(offset);
            // An unqualified name in `namespace eval` can be a global, and an
            // `after` script runs in the global frame though the analyser reads
            // it in the scope of its command.
            let foreign = place
                .frame
                .is_some_and(|(caller, start)| scope_at(caller) == scope_at(start));
            let in_namespace = label
                .as_ref()
                .is_some_and(|label| label != "::" && !procedures.contains(label));
            if foreign || in_namespace {
                let used: FxHashSet<String> = dollar_names(&source[text], env.dialect)
                    .map(ToOwned::to_owned)
                    .chain(names.literal.iter().map(|(name, _)| name.clone()))
                    .collect();
                if foreign && let Some(label) = &label {
                    out.kept
                        .entry(label.clone())
                        .or_default()
                        .extend(used.iter().cloned());
                }
                out.kept.entry("::".to_owned()).or_default().extend(used);
            }
            out.aliased.add_alias(sm, command, env);
            let passed = PassedWords::of(sm, command, &roles, env);
            if !passed.words.is_empty() {
                // The command can use `upvar 1` or `upvar #0`.
                let scopes = label.iter().map(String::as_str).chain(["::"]);
                for scope in scopes {
                    let kept = out.kept.entry(scope.to_owned()).or_default();
                    kept.extend(passed.words.iter().cloned());
                }
            }
            if passed.computed {
                out.passes_computed_names.insert("::".to_owned());
                out.passes_computed_names.extend(label.clone());
            }
            let Some(label) = label else {
                return;
            };
            if computed.in_scope || names.computed {
                out.scopes.insert(label.clone());
            }
            let spelled = out.spelled.entry(label).or_default();
            for (name, word) in names.literal {
                let word = Span::new(base + word.start(), base + word.end());
                spelled.entry(name).or_default().push(word);
            }
        },
    );
    if !out.passes_computed_names.is_empty() || out.aliased.computed || runs_data {
        out.data_words = data_words(source, env.dialect, &out.written);
    }
    // `set s {upvar 1 $n v; set v}; eval $s` reaches a caller's variable.
    out.all_variable_scopes |= runs_data
        && [
            Traits::ALIASES_CALLER_FRAME,
            Traits::EVALUATES_IN_SHIFTED_FRAME,
        ]
        .into_iter()
        .flat_map(|reach| env.registry.commands_with_trait(reach))
        .any(|command| out.data_words.contains(command));
}

/// The words of `written` text that are not part of a `$variable`, with their
/// escapes decoded.
fn data_words(
    source: &str,
    dialect: &tcl_dialect::DialectProfile,
    written: &BTreeMap<usize, usize>,
) -> FxHashSet<String> {
    let mut out = escaped_words(source, dialect, written);
    for (&start, &end) in written {
        let Some(text) = source.get(start..end.min(source.len())) else {
            continue;
        };
        let mut at = 0;
        for word in text.split(|c: char| !is_name_char(c)) {
            let before = text[..at].trim_end_matches(is_path_char);
            if !word.is_empty() && !before.ends_with('$') && !before.ends_with("${") {
                out.insert(word.to_owned());
            }
            at += word.len();
            at += text[at..].chars().next().map_or(0, char::len_utf8);
        }
    }
    out
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_path_char(c: char) -> bool {
    is_name_char(c) || c == ':'
}

/// The words a command of a package receives that its registry entry says
/// nothing about. The command can use any of them as the name of a variable of
/// its caller, or run it as code. The entry of a core command states every
/// variable it takes, and a command with no entry is code the analyser cannot
/// see ([`unseen_code_may_run`]).
#[derive(Debug, Default)]
struct PassedWords {
    /// Every name the literal text spells.
    words: FxHashSet<String>,
    /// Some of the text is computed.
    computed: bool,
}

impl PassedWords {
    fn of(sm: &SourceMap, command: &[Arg], roles: &WordRoles, env: MinifyEnv<'_>) -> Self {
        let mut out = Self::default();
        let head = token_text(sm, &command[0]);
        let head = env.resolve(&head);
        let args: Vec<String> = command[1..].iter().map(|arg| token_text(sm, arg)).collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let pure = Traits::PURE | Traits::PURE_EVALUATION;
        let may_use_names = env.registry.get(head).is_some_and(|spec| {
            spec.owning_package().is_some()
                && !env
                    .registry
                    .invocation_traits(head, &args, None)
                    .intersects(pure)
        });
        if !may_use_names {
            return out;
        }
        for (index, arg) in command.iter().enumerate().skip(1) {
            if roles.describes(index) {
                continue;
            }
            out.add(sm, arg, env);
        }
        out
    }

    /// Add the arguments that `command` bakes into an alias.
    fn add_alias(&mut self, sm: &SourceMap, command: &[Arg], env: MinifyEnv<'_>) {
        let head = token_text(sm, &command[0]);
        let head = env.resolve(&head);
        let subcommand = command.get(1).map(|arg| token_text(sm, arg));
        let binds = env.registry.get(head).is_some_and(|spec| {
            let subcommand = subcommand.and_then(|word| spec.resolve_subcommand(&word));
            spec.state_transitions.is_some()
                || subcommand.is_some_and(|sub| sub.state_transitions.is_some())
        });
        if !binds {
            return;
        }
        let words: Vec<String> = command[1..]
            .iter()
            .map(|arg| {
                literal_text(sm, arg).map_or_else(
                    || slice(sm.source(), command_span(std::slice::from_ref(arg))).to_owned(),
                    ToOwned::to_owned,
                )
            })
            .collect();
        let baked = tcl_compiler::alias::alias_argument_count(env.registry, head, &words);
        for arg in command.iter().rev().take(baked) {
            self.add(sm, arg, env);
        }
    }

    fn add(&mut self, sm: &SourceMap, arg: &Arg, env: MinifyEnv<'_>) {
        for &token in &arg.tokens {
            if !matches!(token.kind, TokenType::Esc | TokenType::Str) {
                self.computed = true;
                continue;
            }
            let text = sm.token_text(token);
            let text = tcl_lexer::backslash_subst_in(text, env.dialect.grammar.escapes);
            let words = text.split(|c: char| !is_name_char(c));
            self.words.extend(
                words
                    .chain([&*text])
                    .filter(|word| !word.is_empty())
                    .map(ToOwned::to_owned),
            );
        }
    }
}

/// The labels of the procedure scopes below `scope`.
fn procedure_labels(scope: &Scope, label: &str) -> FxHashSet<String> {
    let mut out = FxHashSet::default();
    for child in &scope.children {
        let label = child_scope_label(label, &child.name);
        out.extend(procedure_labels(child, &label));
        if child.kind == ScopeKind::Proc {
            out.insert(label);
        }
    }
    out
}

/// The span of `args`, from the first token to the last with its delimiter.
fn command_span(args: &[Arg]) -> Span {
    let tokens = || args.iter().flat_map(|arg| &arg.tokens);
    let start = tokens().map(|tok| tok.span.start()).min().unwrap_or(0);
    let end = tokens().map(|tok| tok.span.end()).max().unwrap_or(start);
    Span::new(start, end)
}

/// Code a command runs that is not written in place.
struct ComputedCode {
    any: bool,
    /// Some of it runs in the frame of the command.
    in_scope: bool,
}

impl ComputedCode {
    fn of(sm: &SourceMap, command: &[Arg], roles: &WordRoles) -> Self {
        let word = |&index: &usize| command.get(index).filter(|arg| !arg.is_braced);
        let computed = |arg: &Arg| literal_text(sm, arg).is_none();
        let script = |index: &usize| word(index).is_some_and(|arg| arg.is_quoted || computed(arg));
        let clauses = roles.clause_list.map(|(index, _)| index);
        let scripts = roles.scripts.iter().any(script);
        let expanded = |head: &Arg| head.tokens[0].kind == TokenType::Expand;
        let in_scope = roles.hides_code
            || command.first().is_some_and(expanded)
            || (scripts && roles.same_frame)
            || clauses.iter().any(script)
            || roles.exprs.iter().filter_map(word).any(computed);
        Self {
            any: in_scope || scripts || roles.lambdas.iter().any(script),
            in_scope,
        }
    }
}

/// Whether `source` can use a variable whose name it does not spell in place.
fn uses_computed_names(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> bool {
    let identities =
        tcl_compiler::realm::document_realm_bindings_for_rewrites(source, dialect, registry);
    let env = MinifyEnv {
        dialect,
        registry,
        identities: &identities,
    };
    let mut found = false;
    for_each_command(source, env, Reach::EveryScript, &mut |sm, command, _| {
        let roles = WordRoles::of(sm, command, env);
        let names = NameWords::of(sm, command, &roles);
        found |= names.computed || names.qualified || ComputedCode::of(sm, command, &roles).any;
    });
    found
}

/// The text of a word that is one literal with no escape in it.
fn literal_text<'a>(sm: &SourceMap<'a>, arg: &Arg) -> Option<&'a str> {
    let [token] = arg.tokens.as_slice() else {
        return None;
    };
    matches!(token.kind, TokenType::Esc | TokenType::Str)
        .then(|| sm.token_text(*token))
        .filter(|text| arg.is_braced || !text.contains('\\'))
}

/// What the variable-name words of one command can name.
#[derive(Default)]
struct NameWords {
    /// Each literal name, and the word that spells it.
    literal: Vec<(String, Span)>,
    /// A word can name any variable.
    computed: bool,
    /// A word can name any namespace variable, but no local (`${ns}::x`).
    qualified: bool,
}

impl NameWords {
    fn of(sm: &SourceMap, command: &[Arg], roles: &WordRoles) -> Self {
        let mut out = Self::default();
        for arg in roles.variable_names.iter().filter_map(|&i| command.get(i)) {
            out.add(sm, arg);
        }
        out
    }

    fn add(&mut self, sm: &SourceMap, arg: &Arg) {
        let word = Span::new(
            arg.tokens[0].span.start(),
            arg.tokens[arg.tokens.len() - 1].span.end() + 1,
        );
        if let Some(text) = literal_text(sm, arg) {
            // One name, or a list of them where the command takes a list.
            self.literal.push((text.to_owned(), word));
            if text.contains(|c: char| c.is_ascii_whitespace()) {
                let names = text.split_ascii_whitespace();
                self.literal
                    .extend(names.map(|name| (name.to_owned(), word)));
            }
            return;
        }
        // Only the text before an array index names the variable.
        let mut dynamic = false;
        let mut qualified = false;
        for &token in &arg.tokens {
            if token.kind != TokenType::Esc {
                dynamic = true;
                continue;
            }
            let text = sm.token_text(token);
            let (name, index) = text
                .split_once('(')
                .map_or((text, false), |(n, _)| (n, true));
            dynamic |= name.contains('\\');
            qualified |= name.contains("::");
            if index {
                if !dynamic && !qualified {
                    self.literal.push((name.to_owned(), word));
                }
                break;
            }
        }
        self.qualified |= dynamic && qualified;
        self.computed |= dynamic && !qualified;
    }
}

/// Next short name avoiding existing and claimed names.
fn next_unused_name(
    r#gen: &mut NameGenerator,
    existing: &FxHashSet<String>,
    claimed: &FxHashSet<String>,
) -> Option<String> {
    for _ in 0..1000 {
        let short = r#gen.next_name();
        if !existing.contains(&short) && !claimed.contains(&short) {
            return Some(short);
        }
    }
    None
}

/// Where the proc's parameter list spells each parameter *name*, by the text
/// written there.
///
/// Only each parameter's name counts — the first word of a
/// `{name default}` pair, or a bare `name`. A raw word-boundary byte scan over
/// the whole region also rewrote occurrences inside *other* parameters' default
/// values (`proc f {{x 1} {y x}}` renamed `y`'s default `x` too), changing the
/// default the proc receives.
fn param_name_offsets<'s>(source: &'s str, proc_def: &ProcDef) -> FxHashMap<&'s str, Vec<usize>> {
    let mut out: FxHashMap<&str, Vec<usize>> = FxHashMap::default();
    let region_start = proc_def.name_span.end() as usize;
    let region_end = proc_def.body_span.start() as usize;
    if region_start > region_end || region_end > source.len() {
        return out;
    }
    let Some(region) = source.get(region_start..region_end) else {
        return out;
    };
    let bytes = region.as_bytes();
    let is_ws = |b: u8| matches!(b, b' ' | b'\t' | b'\n' | b'\r');
    let is_sep = |b: u8| is_ws(b) || matches!(b, b'{' | b'}');

    // A bare (unbraced) param list is a single word (`proc f args …`).
    let Some(open) = bytes.iter().position(|&b| b == b'{') else {
        let trimmed_start = bytes.iter().position(|&b| !is_ws(b));
        if let Some(s) = trimmed_start {
            let mut e = s;
            while e < bytes.len() && !is_sep(bytes[e]) {
                e += 1;
            }
            out.entry(&region[s..e]).or_default().push(region_start + s);
        }
        return out;
    };

    // Braced list: walk top-level elements between the outer `{ … }`.
    let mut i = open + 1;
    while i < bytes.len() {
        while i < bytes.len() && is_ws(bytes[i]) {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'}' {
            break;
        }
        if bytes[i] == b'{' {
            // `{name default…}` — the name is the first inner word.
            let mut j = i + 1;
            while j < bytes.len() && is_ws(bytes[j]) {
                j += 1;
            }
            let name_start = j;
            while j < bytes.len() && !is_sep(bytes[j]) {
                j += 1;
            }
            out.entry(&region[name_start..j])
                .or_default()
                .push(region_start + name_start);
            // Skip to the end of this balanced braced element.
            let mut depth = 1u32;
            let mut k = i + 1;
            while k < bytes.len() && depth > 0 {
                match bytes[k] {
                    b'{' => depth += 1,
                    b'}' => depth -= 1,
                    _ => {}
                }
                k += 1;
            }
            i = k;
        } else {
            // Bare-word param (no default).
            let name_start = i;
            while i < bytes.len() && !is_sep(bytes[i]) {
                i += 1;
            }
            out.entry(&region[name_start..i])
                .or_default()
                .push(region_start + name_start);
        }
    }
    out
}

/// Whether `b` is `[A-Za-z0-9_]`.
fn is_word_byte(b: Option<u8>) -> bool {
    matches!(b, Some(c) if c.is_ascii_alphanumeric() || c == b'_')
}

/// Whether the suffix would extend a bare `$name` reference, so a
/// preceding `${name}` cannot safely drop its braces.
///
/// Beyond the `[A-Za-z0-9_]` name characters this includes `(` (an array
/// index — `${x}(k)` is scalar `$x` + literal `(k)`, but `$x(k)` is an array
/// element) and `:` (a namespace separator — `$x` + `::y` vs the variable
/// `x::y`). A dialect whose bare names accept high bytes also needs braces
/// before any non-ASCII character; C Tcl 8.4 tests a decoded low byte.
fn extends_dollar_ref(suffix: &[u8], syntax: tcl_dialect::VarSyntax) -> bool {
    matches!(suffix.first(), Some(b'(' | b':'))
        || tcl_lexer::bare_var_name_end(&suffix[..suffix.len().min(3)], 0, syntax) != 0
}

/// Byte-span slice of `source`.
fn slice(source: &str, span: Span) -> &str {
    let (s, e) = (span.start() as usize, span.end() as usize);
    if s <= e && e <= source.len() {
        &source[s..e]
    } else {
        ""
    }
}

/// Call sites of the proc `name` / `qualified_name`.
fn find_proc_call_sites(name: &str, qualified_name: &str, analysis: &AnalysisResult) -> Vec<Span> {
    let qn_no_prefix = qualified_name.strip_prefix("::").unwrap_or(qualified_name);
    let mut out = Vec::new();
    let mut seen: FxHashSet<(u32, u32)> = FxHashSet::default();
    for inv in &analysis.command_invocations {
        // An indirect site (a constant `$cmd` head) carries no written name
        // at its span — the minifier must not rewrite it.
        if inv.indirect {
            continue;
        }
        let matches = match &inv.resolved_qualified_name {
            Some(resolved) => resolved == qualified_name,
            None => inv.name == name || inv.name == qualified_name || inv.name == qn_no_prefix,
        };
        if matches && seen.insert((inv.range.start(), inv.range.end())) {
            out.push(inv.range);
        }
    }
    out
}

/// Compact proc-local (and, when `isolated`, global) variable and
/// parameter names — plus, under `isolated` only, proc names —
/// returning `(renamed_source, symbol_map)`.
///
/// Array member keys are **never** compacted: `arr(member)` is Tcl
/// data observable through `array get` / `array names` / traces /
/// serialisation, not a private compiler symbol.
fn compact_names(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    isolated: bool,
    registry: &CommandRegistry,
) -> (String, SymbolMap) {
    let analysis = Analyser::new().analyse(source, dialect.name).clone();
    let mut symbol_map = SymbolMap::default();
    let mut edits: Vec<Edit> = Vec::new();

    let identities =
        tcl_compiler::realm::document_realm_bindings_for_rewrites(source, dialect, registry);
    // The document's own stub declarations reach the CFG builder, so a stub
    // that states its frame effect is no code the analyser cannot see.
    let declared = tcl_compiler::analyser::types::build_declared_surface(&analysis.stub_commands);
    let cu = CompilationUnit::build_with_options(
        source,
        UnitBuildOptions {
            registry,
            defer_top_level: false,
            config: LexerConfig::from_grammar(dialect.grammar),
            dialect: Some(dialect),
            external_call_sites: None,
            declared_commands: Some(&declared),
            source_binding_files: None,
            other_irules: None,
        },
    );
    let env = MinifyEnv {
        dialect,
        registry,
        identities: &identities,
    };
    let mut barriers = find_rename_barriers(source, &analysis, env, isolated);
    barriers.all_variable_scopes |= unseen_code_may_run(&cu, registry);

    let scope_ctx = ScopeCtx {
        source,
        dialect,
        analysis: &analysis,
        isolated,
        barriers: &barriers,
        jim_formals: crate::document_context_for_profile(dialect)
            .authoring_query()
            .core
            .nearest()
            .is_some_and(|(family, _)| family == tcl_dialect::model::Family::Jim),
    };
    process_scope(
        scope_ctx,
        &analysis.global_scope,
        "::",
        &mut ScopeOut {
            symbol_map: &mut symbol_map,
            edits: &mut edits,
        },
    );

    if isolated && !barriers.procs {
        compact_procs(
            source,
            &analysis,
            env,
            &barriers.written,
            &mut ScopeOut {
                symbol_map: &mut symbol_map,
                edits: &mut edits,
            },
        );
    }

    let result = apply_edits(source, edits);
    (result, symbol_map)
}

/// Rename procedures.
///
/// A proc name is a *public command identity* — observable via `info procs` /
/// `info commands`, `rename`, `namespace export`, `unknown`, traces, and
/// callable by code outside this script — so the caller must have asserted a
/// closed world (`isolated`) with no command-name reflection and no computed
/// command name. A name is kept when any other word in `written` spells it, in
/// place or through an escape: a callback, a word of a list, a math function. A new name is never one of those
/// words either, so a call that failed still fails.
fn compact_procs(
    source: &str,
    analysis: &AnalysisResult,
    env: MinifyEnv<'_>,
    written: &BTreeMap<usize, usize>,
    out: &mut ScopeOut<'_>,
) {
    let registry = env.registry;
    let mut names = NameGenerator::new();
    let escaped = escaped_words(source, env.dialect, written);
    let builtin_names: FxHashSet<&str> = registry.command_names().collect();
    let used_names: FxHashSet<String> = analysis
        .all_procs
        .keys()
        .map(|name| tcl_syntax::naming::key_tail(name).to_owned())
        .chain(
            analysis
                .command_invocations
                .iter()
                .map(|inv| inv.name.clone()),
        )
        .collect();
    // Procedures of one name in several namespaces share the new name, so a
    // call resolves among them as before.
    let mut by_name: BTreeMap<&str, Vec<&ProcDef>> = BTreeMap::new();
    for proc_def in analysis.all_procs.values() {
        by_name.entry(&proc_def.name).or_default().push(proc_def);
    }
    for (name, definitions) in by_name {
        // A proc that overrides a registry-known command (`proc unknown …`, an
        // `auto_*` replacement, a shadowed builtin) is invoked by the
        // interpreter or library through that exact spelling.
        if name.len() <= 1
            || name.contains("::")
            || builtin_names.contains(name)
            || escaped.contains(name)
        {
            continue;
        }
        let mut sites: BTreeSet<usize> = BTreeSet::new();
        for proc_def in definitions {
            if slice(source, proc_def.name_span) == name {
                sites.insert(proc_def.name_span.start() as usize);
            }
            for call in find_proc_call_sites(name, &proc_def.qualified_name, analysis) {
                let call_text = slice(source, call);
                let tail = tcl_syntax::naming::written_command_tail(call_text.as_bytes());
                if tail == name.as_bytes() {
                    sites.insert(call.start() as usize + call_text.len() - tail.len());
                }
            }
        }
        if source
            .match_indices(name)
            .any(|(at, _)| !sites.contains(&at) && spells_word(source, written, at, name))
        {
            continue;
        }
        let taken = |short: &str| {
            builtin_names.contains(short)
                || used_names.contains(short)
                || escaped.contains(short)
                || source
                    .match_indices(short)
                    .any(|(at, _)| spells_word(source, written, at, short))
        };
        let mut short = names.next_name();
        while taken(&short) {
            short = names.next_name();
        }
        if short.len() >= name.len() {
            continue;
        }
        let edits = sites.into_iter().map(|at| (at, name.len(), short.clone()));
        out.edits.extend(edits);
        out.symbol_map.procs.insert(name.to_owned(), short);
    }
}

/// The words of `written` text that only its decoded escapes spell
/// (`hi\x64`).
fn escaped_words(
    source: &str,
    dialect: &tcl_dialect::DialectProfile,
    written: &BTreeMap<usize, usize>,
) -> FxHashSet<String> {
    written
        .iter()
        .filter_map(|(&start, &end)| source.get(start..end.min(source.len())))
        .filter(|text| text.contains('\\'))
        .flat_map(|text| {
            tcl_lexer::backslash_subst_in(text, dialect.grammar.escapes)
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether `name` at `at` is a whole word in `written` text, not part of a
/// `$variable`.
fn spells_word(source: &str, written: &BTreeMap<usize, usize>, at: usize, name: &str) -> bool {
    let bytes = source.as_bytes();
    let inside = written
        .range(..=at)
        .next_back()
        .is_some_and(|(_, &end)| at < end);
    let whole = !is_word_byte(at.checked_sub(1).map(|before| bytes[before]))
        && !is_word_byte(bytes.get(at + name.len()).copied());
    let path = source[..at].trim_end_matches(is_path_char);
    inside && whole && !path.ends_with('$') && !path.ends_with("${")
}

/// Read-only context for the recursive scope rename walk: the document
/// `source`, the analyser result, the `isolated` flag, and the precomputed
/// rename barriers.
#[derive(Clone, Copy)]
struct ScopeCtx<'a> {
    source: &'a str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &'a AnalysisResult,
    isolated: bool,
    barriers: &'a RenameBarriers,
    jim_formals: bool,
}

/// Mutable outputs accumulated by [`process_scope`]: the symbol map and the
/// edit list.
struct ScopeOut<'a> {
    symbol_map: &'a mut SymbolMap,
    edits: &'a mut Vec<Edit>,
}

/// Indexed reads are recorded as one reference to the array. Names used by
/// substitutions within the index can be missing from the scope's read sites.
fn scope_has_substituted_array_index(source: &str, scope: &Scope) -> bool {
    scope.variables.values().any(|variable| {
        variable.references.iter().any(|&span| {
            let text = slice(source, span);
            text.starts_with('$')
                && !text.starts_with("${")
                && tcl_syntax::naming::split_array_name(text)
                    .1
                    .is_some_and(tcl_syntax::naming::is_dynamic_word)
        })
    })
}

/// Every variable name a scope defines, spells or reads as `$name`, defined or
/// not: a new name must not capture one.
fn names_in_use(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    scope: &Scope,
    spelled: Option<&FxHashMap<String, Vec<Span>>>,
) -> FxHashSet<String> {
    let body = scope.body_span.map_or(source, |span| slice(source, span));
    scope
        .variables
        .keys()
        .chain(spelled.into_iter().flat_map(FxHashMap::keys))
        .cloned()
        .chain(dollar_names(body, dialect).map(ToOwned::to_owned))
        .collect()
}

/// Recursively rename variables (and params) in a scope, mirroring
/// `_process_scope`.
fn process_scope(ctx: ScopeCtx<'_>, scope: &Scope, scope_label: &str, out: &mut ScopeOut<'_>) {
    let ScopeCtx {
        source,
        dialect,
        analysis,
        isolated,
        barriers,
        jim_formals,
    } = ctx;
    let rename_scope = (scope.kind == ScopeKind::Proc
        || (isolated && scope.kind == ScopeKind::Global))
        && barriers.allows_scope(scope_label)
        && !scope_has_substituted_array_index(source, scope);

    if rename_scope {
        // Identify the proc this scope belongs to by its body span — unique per
        // proc — not a namespace-blind `pd.name == scope.name` scan.  The scope
        // name is the proc name *as written* (a bare `dup` inside two different
        // namespaces), so the simple-name scan matched an arbitrary same-named
        // proc in `HashMap` order and handed `rename_params_in_list` the wrong
        // declaration's parameter region, corrupting the output on a collision
        // (renaming one proc's `$use` sites while leaving its parameter — or a
        // colliding local — under the other proc's name).  The body span keys
        // straight to this proc regardless of name collisions.
        let proc_def = if scope.kind == ScopeKind::Proc {
            scope
                .body_span
                .and_then(|bs| analysis.all_procs.values().find(|pd| pd.body_span == bs))
        } else {
            None
        };
        let names: FxHashSet<&str> =
            proc_def.map_or_default(|pd| pd.params.iter().map(|p| p.name.as_str()).collect());

        let params = ParamNames {
            offsets: proc_def.map_or_default(|pd| param_name_offsets(source, pd)),
            names,
        };

        let mut var_gen = NameGenerator::new();
        let spelled = barriers.spelled.get(scope_label);
        let kept = barriers.kept.get(scope_label);
        let mut existing = names_in_use(source, dialect, scope, spelled);
        existing.extend(kept.into_iter().flatten().cloned());
        existing.extend(barriers.aliased.words.iter().cloned());
        let mut var_map: BTreeMap<String, String> = BTreeMap::new();

        let mut var_names: Vec<&String> = scope.variables.keys().collect();
        var_names.sort();
        for var_name in var_names {
            if var_name.len() <= 1
                || var_name.contains("::")
                || has_several_spellings(var_name)
                || proc_def.is_some_and(|proc_def| {
                    is_variadic_binding(&proc_def.params, var_name, jim_formals)
                })
            {
                continue;
            }
            let Some(offsets) = rename_offsets(ctx, scope, scope_label, var_name, &params) else {
                continue;
            };
            let claimed: FxHashSet<String> = var_map.values().cloned().collect();
            let Some(short) = next_unused_name(&mut var_gen, &existing, &claimed) else {
                continue;
            };
            if short.len() >= var_name.len() {
                continue;
            }
            out.edits.extend(
                offsets
                    .into_iter()
                    .map(|offset| (offset, var_name.len(), short.clone())),
            );
            var_map.insert(var_name.clone(), short);
        }

        if !var_map.is_empty() {
            out.symbol_map
                .variables
                .insert(scope_label.to_owned(), var_map);
        }
    }

    for child in &scope.children {
        let label = child_scope_label(scope_label, &child.name);
        process_scope(ctx, child, &label, out);
    }
}

/// Whether the text around a word can change how `name` is spelled there, or
/// needs the name to keep its own braces balanced: `{a\<newline>b}` and
/// `{a b}` are one name.
fn has_several_spellings(name: &str) -> bool {
    name.contains(|c: char| c.is_whitespace() || matches!(c, '\\' | '{' | '}' | '"' | '[' | ']'))
}

/// The parameters of a procedure: their names, and where its parameter list
/// spells each one.
struct ParamNames<'a> {
    names: FxHashSet<&'a str>,
    offsets: FxHashMap<&'a str, Vec<usize>>,
}

/// Where every use of `var_name` in `scope` spells it, or `None` when it must
/// keep its name. A partially rewritten variable would split the cell.
fn rename_offsets(
    ctx: ScopeCtx<'_>,
    scope: &Scope,
    scope_label: &str,
    var_name: &str,
    params: &ParamNames<'_>,
) -> Option<Vec<usize>> {
    let ScopeCtx {
        source, barriers, ..
    } = ctx;
    let var_def = &scope.variables[var_name];
    // A local that aliases a namespace / global cell (`global v`, `variable v`,
    // `namespace upvar …`) shares that cell's public name — renaming the local
    // spelling would detach it from the cell.  (Scopes containing the aliasing
    // command are already barred; this guards the same variable observed from a
    // scope that is not.)
    if var_def.link_target.is_some()
        || barriers
            .kept
            .get(scope_label)
            .is_some_and(|names| names.contains(var_name))
        || barriers.aliased.words.contains(var_name)
        || ((barriers.aliased.computed || barriers.passes_computed_names.contains(scope_label))
            && barriers.data_words.contains(var_name))
        || (scope.kind == ScopeKind::Global
            && tcl_registry::special_vars::special_var(var_name).is_some())
    {
        return None;
    }
    let is_param = params.names.contains(var_name);
    let declaration = (!is_param).then_some(var_def.definition_span);
    let spans = || {
        std::iter::once(var_def.definition_span)
            .chain(var_def.references.iter().copied())
            .map(|span| tcl_syntax::naming::split_array_name(slice(source, span)))
    };
    // Element sites carry the array suffix, which the scalar edit pass cannot
    // rewrite. Keep the same array name at name-word sites.
    if !var_def.array_indices.is_empty() || spans().any(|(_, index)| index.is_some()) {
        return None;
    }
    let mut offsets = declaration
        .into_iter()
        .chain(var_def.references.iter().copied())
        .map(|span| compacted_variable_name_offset(source, span, var_name))
        .collect::<Option<Vec<_>>>()?;
    // A word the analyser records no reference for (`incr x`) keeps its name,
    // so the variable does too.
    let sites = barriers
        .spelled
        .get(scope_label)
        .and_then(|names| names.get(var_name));
    let covered = |word: &Span| {
        let word = word.as_range();
        offsets.iter().any(|offset| word.contains(offset))
    };
    if !sites.into_iter().flatten().all(covered) {
        return None;
    }
    if is_param {
        offsets.extend(params.offsets.get(var_name)?);
    }
    Some(offsets)
}

/// Find the literal name within a scalar name word or substitution. Leave
/// delimiters in place so adjacent literal text still parses the same way.
fn compacted_variable_name_offset(source: &str, span: Span, name: &str) -> Option<usize> {
    let written = slice(source, tcl_lexer::word_span_at(source, span));
    let start = span.start() as usize;
    if written == name {
        return Some(start);
    }
    for (opening, closing) in [("${", "}"), ("$", ""), ("{", "}"), ("\"", "\"")] {
        if written
            .strip_prefix(opening)
            .and_then(|inner| inner.strip_suffix(closing))
            == Some(name)
        {
            return Some(start + opening.len());
        }
    }
    None
}

/// Whether code the analyser cannot see may run anywhere in `cu`, read as
/// every rewrite reads it ([`Policy::Sound`]): such code may run `upvar` or
/// `uplevel` itself, or install a trace that does, and reach a frame chosen at
/// runtime, as a caller-frame command does, so no variable is renamed.
fn unseen_code_may_run(cu: &CompilationUnit, registry: &CommandRegistry) -> bool {
    let cu = cu.for_rewrites(registry);
    std::iter::once(&cu.top_level)
        .chain(cu.procedures.values())
        .chain(cu.methods.values())
        .chain(cu.body_units.values())
        .any(|fu| fu.unseen_effects.view(Policy::Sound).may_run())
}

// Aggressive-tier aliasing (command / argument / string-literal)

/// Whether `word` is a clause word an `if`/`try` grammar matches by literal
/// value, so it must stay literal — aliasing it to `$var` would break the
/// clause parsing (body/expr index detection checks these by value).  The
/// set is the registry's clause-keyword vocabulary: the highlighted clause
/// keywords (`else` / `elseif` / `on` / `trap` / `finally`) plus the
/// non-highlighted clause noise word (`then`).
fn is_clause_keyword(word: &str) -> bool {
    tcl_registry::traits::clause_keywords_without_command_spec().contains(&word)
        || tcl_registry::traits::clause_noise_keywords().contains(&word)
}

/// Every compacted short name across the symbol map, so aggressive
/// aliases avoid colliding with a (possibly proc-local) compacted
/// name — a `$alias` used in command position must not resolve to a
/// local variable.
fn collect_symbol_shorts(sm: &SymbolMap) -> HashSet<String> {
    let mut out = HashSet::new();
    out.extend(sm.procs.values().cloned());
    for m in sm.variables.values() {
        out.extend(m.values().cloned());
    }
    out
}

/// Every variable name the compiler can see in `source`, for seeding
/// the aggressive tier's alias generators: the
/// analyser's per-scope variable tables (recursively), the SSA
/// symbol tables of every function unit (which include names only
/// *read* through name-taking commands, e.g. `[set a]`), and every
/// textual `$name` / `${name}` reference.  Conservative superset —
/// an alias name is rejected on any hit.
fn collect_live_names(
    source: &str,
    analysis: &AnalysisResult,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> HashSet<String> {
    let mut out: HashSet<String> = HashSet::new();

    // Analyser scope tables.
    let mut stack: Vec<&Scope> = vec![&analysis.global_scope];
    while let Some(scope) = stack.pop() {
        out.extend(scope.variables.keys().cloned());
        stack.extend(scope.children.iter());
    }

    // SSA symbol tables (per function unit).
    let cu = CompilationUnit::build_for_profile(source, registry, false, dialect);
    let mut units: Vec<&FunctionUnit> = vec![&cu.top_level];
    units.extend(cu.procedures.values());
    for fu in units {
        out.extend(fu.ssa.var_names().iter().cloned());
    }

    out.extend(dollar_names(source, dialect).map(ToOwned::to_owned));
    out
}

/// Every `$name` / `${name}` written in `source`, inside data and quotes too.
fn dollar_names<'a>(
    source: &'a str,
    dialect: &'static tcl_dialect::DialectProfile,
) -> impl Iterator<Item = &'a str> {
    let syntax = (dialect.grammar.braced_var, dialect.grammar.var_syntax);
    source
        .match_indices('$')
        .filter_map(move |(at, _)| parse_var_ref(source, at, syntax).1)
}

/// The scripts that do not run in the global frame, where the aliases live.
fn other_frame_scripts(source: &str, env: MinifyEnv<'_>) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for_each_command(source, env, Reach::EveryScript, &mut |sm, _, place| {
        let start = place.base as usize;
        let script = start..start + sm.source().len();
        if place.frame.is_some() && out.last() != Some(&script) {
            out.push(script);
        }
    });
    out
}

/// The qualifier for an alias used at `sites`. One that any other frame reads
/// is a global, written and read as one, so the script also works when a
/// procedure sources it. Otherwise it stays in the frame the script runs in.
fn alias_namespace(other_frames: &[std::ops::Range<usize>], sites: &[usize]) -> &'static str {
    let elsewhere = |at: &usize| other_frames.iter().any(|script| script.contains(at));
    if sites.iter().any(elsewhere) {
        "::"
    } else {
        ""
    }
}

/// The next alias name nothing in the script uses, with `tag` after one that
/// is global.
fn next_alias(
    r#gen: &mut NameGenerator,
    claimed: &HashSet<String>,
    namespace: &str,
    tag: &str,
) -> String {
    loop {
        let mut alias = r#gen.next_name();
        if !namespace.is_empty() {
            alias.push_str(tag);
        }
        if !claimed.contains(&alias) {
            return alias;
        }
    }
}

/// Shared cost-benefit + apply for command / argument aliasing:
/// each name used ≥ 2 times becomes `$alias` with a `set alias name`
/// preamble when that saves bytes.  `used` accumulates claimed alias
/// names across phases.
fn alias_by_uses(
    source: &str,
    order: &[String],
    uses: &HashMap<String, Vec<usize>>,
    claimed: &mut HashSet<String>,
    other_frames: &[std::ops::Range<usize>],
    tag: &str,
) -> (String, BTreeMap<String, String>) {
    if order.is_empty() {
        return (source.to_owned(), BTreeMap::new());
    }
    let mut cands = order.to_vec();
    cands.sort_by(|a, b| {
        let (ka, kb) = (uses[a].len() * a.len(), uses[b].len() * b.len());
        kb.cmp(&ka).then_with(|| {
            order
                .iter()
                .position(|x| x == a)
                .cmp(&order.iter().position(|x| x == b))
        })
    });
    let mut r#gen = NameGenerator::new();
    let mut aliases: Vec<(String, String)> = Vec::new();
    for name in &cands {
        let count = uses[name].len();
        if count < 2 {
            continue;
        }
        let namespace = alias_namespace(other_frames, &uses[name]);
        let alias = next_alias(&mut r#gen, claimed, namespace, tag);
        let original_cost = count * name.len();
        let namespace = namespace.len();
        let preamble_cost = 4 + namespace + alias.len() + 1 + name.len() + 1;
        let aliased_cost = preamble_cost + count * (namespace + alias.len() + 1);
        if aliased_cost >= original_cost {
            continue;
        }
        claimed.insert(alias.clone());
        aliases.push((name.clone(), alias));
    }
    if aliases.is_empty() {
        return (source.to_owned(), BTreeMap::new());
    }
    let mut edits: Vec<Edit> = Vec::new();
    let mut preamble = String::new();
    let mut map = BTreeMap::new();
    for (name, alias) in &aliases {
        let namespace = alias_namespace(other_frames, &uses[name]);
        let _ = writeln!(preamble, "set {namespace}{alias} {name}");
        for &off in &uses[name] {
            edits.push((off, name.len(), format!("${namespace}{alias}")));
        }
        map.insert(name.clone(), alias.clone());
    }
    let body = apply_edits(source, edits);
    (format!("{preamble}{body}"), map)
}

/// Whether `text` is worth an alias and means the same when `set` stores it:
/// nothing in it substitutes or ends a word.
fn is_aliasable_word(text: &str) -> bool {
    text.len() > 2 && !text.contains([' ', '\t', '\n', '"', '{', '}', '[', ']', '$', '\\', ';'])
}

/// Alias repeated long command names (`HTTP::uri` → `$a`) — the first of the
/// three aliasing passes.
fn alias_repeated_commands(
    source: &str,
    analysis: &AnalysisResult,
    dialect: &'static tcl_dialect::DialectProfile,
    claimed: &mut HashSet<String>,
    registry: &CommandRegistry,
    tag: &str,
) -> (String, BTreeMap<String, String>) {
    let identities =
        tcl_compiler::realm::document_realm_bindings_for_rewrites(source, dialect, registry);
    let env = MinifyEnv {
        dialect,
        registry,
        identities: &identities,
    };
    let mut heads: HashSet<usize> = HashSet::new();
    for_each_command(
        source,
        env,
        Reach::SameInterpreter,
        &mut |_, command, place| {
            heads.insert((place.base + command[0].tokens[0].span.start()) as usize);
        },
    );
    let found = analysis
        .command_invocations
        .iter()
        .filter(|inv| {
            !inv.indirect && is_aliasable_word(&inv.name) && !registry.is_byte_compiled(&inv.name)
        })
        .map(|inv| (inv.range.start() as usize, inv.name.clone()))
        .filter(|(start, name)| heads.contains(start) && source[*start..].starts_with(name))
        .collect();
    let (order, uses) = group_uses(found);
    let other_frames = other_frame_scripts(source, env);
    alias_by_uses(source, &order, &uses, claimed, &other_frames, tag)
}

/// Emit unique-prefix keyword abbreviations, after the aliasing passes.
///
/// Tcl's `Tcl_GetIndexFromObj` accepts any unique prefix of an ensemble
/// subcommand or an `-option`, so `string equal -nocase` can be written
/// `string eq -noc`.
///
/// Every abbreviation is computed by the registry
/// ([`tcl_registry::abbrev`]); the minifier never pattern-matches a command
/// name. These rules keep the rewrite invisible:
///
/// * **Version-range safety.** A prefix unique today can become ambiguous
///   when a later release adds a keyword (`string cat` in 8.6.2 shortened
///   what `string c…` could mean). The abbreviation is computed against the
///   target dialect's table *and every later core-Tcl table*, so minified
///   output stays correct if it is later run on a newer interpreter.
/// * **Only dispatch-consumed words.** A subcommand or option word is
///   consumed by dispatch and never observable as a string, so only the words
///   the command reads as options are shortened: `lsearch $l -exact` searches
///   for `-exact`. Boolean *values* are not abbreviated at all: the bytes of
///   `set flag true` may be observed.
/// * **Only scripts.** A braced word is entered only when its command runs it.
/// * **Only core tables.** A library package reads its options with its own
///   Tcl code, which may accept nothing but the full spelling.
///
/// * **Only commands the document leaves alone** ([`rebindable_commands`]).
///
/// Abstains on strict tables, dynamic and `{*}`-expanded words, and anything
/// the registry does not resolve `Unique`.
fn abbreviate_keywords(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
    rebound: &HashSet<String>,
) -> (String, usize) {
    let identities =
        tcl_compiler::realm::document_realm_bindings_for_rewrites(source, dialect, registry);
    let env = MinifyEnv {
        dialect,
        registry,
        identities: &identities,
    };
    let later = later_core_registries(dialect);
    let surface = crate::document_context_for_profile(dialect).authoring_query();
    let mut edits: Vec<Edit> = Vec::new();
    for_each_command(
        source,
        env,
        Reach::EveryScript,
        &mut |sm, command, place| {
            let base = place.base;
            let head = token_text(sm, &command[0]);
            if rebound.contains(tcl_syntax::naming::key_tail(&head)) {
                return;
            }
            let words: Vec<CommandWord<'_>> = command
                .iter()
                .map(|arg| CommandWord::new(sm, arg))
                .collect();
            abbreviate_command(
                &words,
                registry,
                &later,
                AbbrevSite {
                    base,
                    identities: &identities,
                    surface,
                },
                &mut edits,
            );
        },
    );
    if edits.is_empty() {
        return (source.to_owned(), 0);
    }
    let count = edits.len();
    (apply_edits(source, edits), count)
}

/// The command names `source` passes as an argument, so `proc`, `rename`,
/// `interp alias` or `namespace ensemble configure` may give the command
/// another meaning by the time a call runs. Words that spell a variable or a
/// parameter name no command.
fn rebindable_commands(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> HashSet<String> {
    let identities =
        tcl_compiler::realm::document_realm_bindings_for_rewrites(source, dialect, registry);
    let env = MinifyEnv {
        dialect,
        registry,
        identities: &identities,
    };
    let mut out = HashSet::new();
    for_each_command(source, env, Reach::EveryScript, &mut |sm, command, _| {
        let roles = WordRoles::of(sm, command, env);
        for (index, arg) in command.iter().enumerate().skip(1) {
            if roles.variable_names.contains(&index) || roles.parameters.contains(&index) {
                continue;
            }
            // The last token holds the tail of a computed `${ns}::name`.
            let Some(&token) = arg.tokens.last() else {
                continue;
            };
            let name = tcl_syntax::naming::key_tail(sm.token_text(token));
            if registry.get(name).is_some() {
                out.insert(name.to_owned());
            }
        }
    });
    out
}

/// Which scripts [`for_each_command`] enters.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    EveryScript,
    /// Not a script such as `interp eval child {…}` runs, which cannot see
    /// this interpreter's variables.
    SameInterpreter,
}

/// Where the script that holds a visited command sits.
#[derive(Clone, Copy)]
struct ScriptPlace {
    /// The offset of the script's text within the document.
    base: u32,
    /// The innermost script around this one that runs in a frame other than
    /// its command's: the offsets of that command and of the script. `None` in
    /// the global frame.
    frame: Option<(u32, u32)>,
}

/// Visit every command of `source` that is written in place: the top level,
/// `[…]` substitutions, and the braced words the registry says a command runs
/// as a script. `visit` receives the text the command was read from, its
/// words, and the place of that text within `source`.
///
/// A braced word with no such role is data and is not entered. `reach` says
/// whether a script that runs in another interpreter is entered too.
fn for_each_command(
    source: &str,
    env: MinifyEnv<'_>,
    reach: Reach,
    visit: &mut impl FnMut(&SourceMap, &[Arg], ScriptPlace),
) {
    let mut stack = vec![(0..source.len(), 0, None)];
    while let Some((range, depth, frame)) = stack.pop() {
        if MAX_MINIFY_DEPTH.exceeded(depth) {
            continue;
        }
        let Ok(base) = u32::try_from(range.start) else {
            continue;
        };
        let start = range.start;
        let text = &source[range];
        let sm = SourceMap::new(text);
        let Some(tokens) = closed_tokens(text, LexerConfig::for_profile(Some(env.dialect))) else {
            continue;
        };
        for command in parse_commands(text, &tokens) {
            visit(&sm, &command, ScriptPlace { base, frame });
            for (script, same_frame) in nested_scripts(&sm, &command, env, reach) {
                let script = start + script.start..start + script.end;
                let frame = if same_frame {
                    frame
                } else {
                    let caller = base + command[0].tokens[0].span.start();
                    u32::try_from(script.start).ok().map(|at| (caller, at))
                };
                stack.push((script, depth + 1, frame));
            }
        }
    }
}

/// The byte ranges of the scripts one command holds in place, and whether
/// each runs in the command's own frame.
fn nested_scripts(
    sm: &SourceMap,
    command: &[Arg],
    env: MinifyEnv<'_>,
    reach: Reach,
) -> Vec<(std::ops::Range<usize>, bool)> {
    let mut out = Vec::new();
    let substitutions = command
        .iter()
        .flat_map(|arg| &arg.tokens)
        .filter(|tok| tok.kind == TokenType::Cmd)
        .map(|&tok| (inner_range(sm, tok), true));
    out.extend(substitutions);
    for arg in command {
        for &tok in &arg.tokens {
            if tok.kind == TokenType::ExprSugar {
                let start = inner_range(sm, tok).start;
                out.extend(expr_scripts(sm.token_text(tok), start, env));
            }
        }
    }
    let roles = WordRoles::of(sm, command, env);
    for (i, arg) in command.iter().enumerate() {
        if !(arg.is_braced && arg.tokens.len() == 1) {
            continue;
        }
        let tok = arg.tokens[0];
        let inner = inner_range(sm, tok);
        let text = sm.token_text(tok);
        match roles.role(i) {
            Some(WordRole::Script) if reach == Reach::SameInterpreter && roles.runs_elsewhere => {}
            Some(WordRole::Script) => out.push((inner, roles.same_frame)),
            Some(WordRole::Clauses(spec)) => {
                for clause in case_list_bodies(text, spec) {
                    out.push((inner.start + clause.start..inner.start + clause.end, true));
                }
            }
            Some(WordRole::Lambda) => {
                let body = split_lambda_literal(sm.source(), tok).and_then(|l| l.braced_body());
                if let Some(body) = body {
                    out.push((body.start() as usize..body.end() as usize, false));
                }
            }
            Some(WordRole::Expr) => out.extend(expr_scripts(text, inner.start, env)),
            None => {}
        }
    }
    out
}

/// The scripts in the `[…]` of the expression `text`, written at `at`. Each
/// runs in the frame of the command that holds it.
fn expr_scripts(text: &str, at: usize, env: MinifyEnv<'_>) -> Vec<(std::ops::Range<usize>, bool)> {
    tcl_lexer::tokenise_expr_for_profile(text, env.dialect)
        .into_iter()
        .filter(|token| {
            token.kind == tcl_lexer::ExprTokenType::Command
                && token.text.len() >= 2
                && token.text.ends_with(']')
        })
        .map(|token| {
            let start = at + token.start as usize;
            (start + 1..start + token.text.len() - 1, true)
        })
        .collect()
}

/// The byte range of a delimited token's content.
fn inner_range(sm: &SourceMap, tok: Token) -> std::ops::Range<usize> {
    let start = (tok.span.start() + u32::from(tok.content_offset)) as usize;
    start..start + sm.token_text(tok).len()
}

/// The braced body elements of a clause list, or none when the list is
/// malformed.
fn case_list_bodies(inner: &str, spec: &tcl_registry::CaseListSpec) -> Vec<std::ops::Range<usize>> {
    let Some(elements) = case_list_elements(inner) else {
        return Vec::new();
    };
    case_list_clauses(inner, &elements, spec).map_or_default(|clauses| {
        clauses
            .into_iter()
            .map(|(_, body)| &elements[body])
            .filter(|body| body.braced)
            .map(|body| body.value.clone())
            .collect()
    })
}

/// Where an abbreviation candidate sits, and what the document has proven
/// about the command it belongs to.
///
/// Bundled so [`abbreviate_command`] keeps a small signature — the scan
/// re-enters nested scripts with a shifted `base`, and both fields travel
/// together.
#[derive(Clone, Copy)]
struct AbbrevSite<'a> {
    /// Byte offset of the scanned slice within the whole document, so a head's
    /// own span resolves to a document-absolute offset.
    base: u32,
    /// The document's proven command-identity facts.
    identities: &'a tcl_compiler::realm::CommandBindingRealm,
    surface: SurfaceQuery<'a>,
}

/// One word of a command as the abbreviation pass reads it.
struct CommandWord<'a> {
    /// Offset of the word within the scanned text.
    start: u32,
    /// The word's text, or `None` when it is not one bare literal.
    literal: Option<&'a str>,
    /// The word is a `{*}` expansion.
    expanded: bool,
}

impl<'a> CommandWord<'a> {
    fn new(sm: &SourceMap<'a>, arg: &Arg) -> Self {
        let first = arg.tokens[0];
        let bare = arg.tokens.len() == 1 && first.kind == TokenType::Esc && !arg.is_quoted;
        Self {
            start: first.span.start(),
            literal: bare
                .then(|| sm.token_text(first))
                .filter(|text| !text.contains('\\')),
            expanded: first.kind == TokenType::Expand,
        }
    }
}

/// The core-Tcl registries for every release *after* `dialect`, so a prefix
/// that a later Tcl makes ambiguous is never emitted.
///
/// The range and its packs come from
/// [`tcl_registry::version_range`] — the one helper the formatter and the
/// analyser share — rather than a release list kept here. The
/// target's own pack is dropped because the caller already holds it and
/// [`keyword_tables`] puts it first.
fn later_core_registries(
    dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<&'static CommandRegistry> {
    use tcl_registry::version_range::{forward_range, registries_over_range};
    let mut packs = registries_over_range(forward_range(dialect.name));
    if !packs.is_empty() {
        packs.remove(0);
    }
    packs
}

/// Shorten every abbreviable keyword word of one command.
fn abbreviate_command(
    words: &[CommandWord<'_>],
    registry: &CommandRegistry,
    later: &[&'static CommandRegistry],
    site: AbbrevSite<'_>,
    edits: &mut Vec<Edit>,
) {
    let AbbrevSite {
        base,
        identities,
        surface,
    } = site;
    let Some(head) = words.first() else { return };
    let Some(head_text) = head.literal else {
        return;
    };
    // Which subcommands and options a head has is registry data about the
    // command it *is*: abbreviating `myfmt`'s words under `format`'s tables
    // when `myfmt` is not `format` would rewrite live text.
    // `base` makes the head's offset document-absolute even inside a
    // nested script, so this is the positioned read.
    let head_name = identities.head_words(head_text, base + head.start).resolved;
    let Some(spec) = registry.get(head_name) else {
        return;
    };
    if spec.required_package.is_some_and(|package| package != "Tk") {
        return;
    }
    // Jim inherits Tcl's command shape. Generating a prefix for Jim needs
    // a table authored for its own dispatch, which varies across releases.
    if surface
        .core
        .nearest()
        .is_some_and(|(family, _)| family == Family::Jim)
        && spec
            .surface
            .is_some_and(|rows| surface_nearness(rows, &surface) != Some(0))
    {
        return;
    }
    let mut args = &words[1..];
    let mut subcommand: Option<&'static str> = None;
    let mut rename = |word: &CommandWord<'_>, text: &str, short: &str| {
        if short.len() < text.len() {
            edits.push(((base + word.start) as usize, text.len(), short.to_owned()));
        }
    };
    if !spec.subcommands.is_empty() {
        let Some(word) = args.first() else { return };
        let Some(text) = word.literal else { return };
        let Some(canonical) = spec
            .resolve_subcommand_word(text, None, None, None)
            .unique()
        else {
            return;
        };
        let tables = keyword_tables(head_name, TableScope::Subcommands, registry, later);
        if let Some(short) = shortest_spelling(&tables, canonical) {
            rename(word, text, short);
        }
        subcommand = Some(canonical);
        args = &args[1..];
    }
    // An expansion can supply any number of words, so nothing says which
    // written words the command reads as options.
    if args.iter().any(|word| word.expanded) {
        return;
    }
    let texts: Vec<&str> = args
        .iter()
        .map(|word| word.literal.unwrap_or_default())
        .collect();
    let scope = subcommand.map_or(TableScope::CommandOptions, TableScope::SubcommandOptions);
    let option_tables = keyword_tables(head_name, scope, registry, later);
    for site in spec.option_words(subcommand, &texts) {
        let option = site.option;
        if let Some(short) = shortest_spelling(&option_tables, option.name)
            && texts[site.index] == option.name
        {
            rename(&args[site.index], option.name, short);
        }
        // An enumerated value with a declared numeric code (`return -code
        // error`) can be written as the number.
        if let [value] = option.value_indices(&texts, site.index).as_slice()
            && let Some(text) = texts.get(*value)
            && let Some(code) = option.value_code(text)
        {
            rename(&args[*value], text, &code.to_string());
        }
    }
}

/// The keyword tables for `cmd` in the target registry followed by every
/// later core-Tcl registry — the subcommand table when `subcommand` is
/// `None`, otherwise that subcommand's option table.
///
/// The target's table is always first; the rest are what the version-range
/// check consults. A later release that no longer carries the command (or
/// the subcommand) contributes an empty table, which can never vouch for a
/// prefix, so the abbreviation is abandoned.
fn keyword_tables(
    cmd: &str,
    scope: TableScope<'_>,
    registry: &CommandRegistry,
    later: &[&'static CommandRegistry],
) -> Vec<KeywordTable<'static>> {
    let table_for = |reg: &CommandRegistry| -> KeywordTable<'static> {
        let empty = KeywordTable::new(std::iter::empty(), PrefixMatching::Enabled);
        let Some(spec) = reg.get(cmd) else {
            return empty;
        };
        match scope {
            TableScope::Subcommands => spec.subcommand_table(None, None, None),
            TableScope::CommandOptions => spec.option_table(None, None, None),
            TableScope::SubcommandOptions(name) => spec
                .subcommands
                .iter()
                .find(|s| s.name == name)
                .map_or(empty, |sub| sub.option_table(None, None, None)),
        }
    };
    std::iter::once(table_for(registry))
        .chain(later.iter().map(|reg| table_for(reg)))
        .collect()
}

/// Which keyword table of a command [`keyword_tables`] should build.
#[derive(Debug, Clone, Copy)]
enum TableScope<'a> {
    /// The ensemble's subcommand words.
    Subcommands,
    /// The command's own option words (a command with no subcommands).
    CommandOptions,
    /// The named subcommand's option words.
    SubcommandOptions(&'a str),
}

/// The shortest spelling of `canonical` that resolves to it in **every**
/// table, or `None` when no abbreviation is safe across the whole range.
fn shortest_spelling(
    tables: &[KeywordTable<'static>],
    canonical: &'static str,
) -> Option<&'static str> {
    let short = tables.first()?.minimal_unique_prefix(canonical)?;
    tables[1..]
        .iter()
        .all(|t| t.resolve(short).unique() == Some(canonical))
        .then_some(short)
}

/// Alias repeated literal arguments (`-normalized` → `$a`) — the second
/// aliasing pass.
///
/// A variable name stays literal: the bytecode compiler takes the local it
/// links from the spelling, so `global $::a` in a procedure links `a`. So does
/// a name a command defines, which later passes read to learn what a call
/// runs.
fn alias_repeated_arguments(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    claimed: &mut HashSet<String>,
    registry: &CommandRegistry,
    tag: &str,
) -> (String, BTreeMap<String, String>) {
    let identities =
        tcl_compiler::realm::document_realm_bindings_for_rewrites(source, dialect, registry);
    let env = MinifyEnv {
        dialect,
        registry,
        identities: &identities,
    };
    let mut found: Vec<(usize, String)> = Vec::new();
    for_each_command(
        source,
        env,
        Reach::SameInterpreter,
        &mut |sm, command, place| {
            let base = place.base;
            let roles = WordRoles::of(sm, command, env);
            let last_code = roles.last_code();
            for (i, arg) in command.iter().enumerate().skip(1) {
                if arg.is_quoted || roles.variable_names.contains(&i) || roles.names.contains(&i) {
                    continue;
                }
                // Options and subcommands decide which later word is code.
                let places_code = last_code.is_some_and(|last| i < last)
                    && (i == 1 || token_text(sm, arg).starts_with('-'));
                if places_code {
                    continue;
                }
                for &tok in arg.tokens.iter().filter(|tok| tok.kind == TokenType::Esc) {
                    let val = sm.token_text(tok);
                    if !is_aliasable_word(val) || is_clause_keyword(val) {
                        continue;
                    }
                    found.push(((base + tok.span.start()) as usize, val.to_owned()));
                }
            }
        },
    );
    let (order, uses) = group_uses(found);
    let other_frames = other_frame_scripts(source, env);
    alias_by_uses(source, &order, &uses, claimed, &other_frames, tag)
}

/// Group `(offset, text)` sites by text, both in source order.
fn group_uses(mut found: Vec<(usize, String)>) -> (Vec<String>, HashMap<String, Vec<usize>>) {
    found.sort();
    let mut order: Vec<String> = Vec::new();
    let mut uses: HashMap<String, Vec<usize>> = HashMap::new();
    for (offset, text) in found {
        uses.entry(text)
            .or_insert_with_key(|text| {
                order.push(text.clone());
                Vec::new()
            })
            .push(offset);
    }
    (order, uses)
}

/// Build a suffix array for `text` (naive sort of byte suffixes).
fn build_suffix_array(text: &[u8]) -> Vec<usize> {
    let mut sa: Vec<usize> = (0..text.len()).collect();
    sa.sort_by(|&a, &b| text[a..].cmp(&text[b..]));
    sa
}

/// Kasai's LCP array from a suffix array.
fn build_lcp_array(text: &[u8], sa: &[usize]) -> Vec<usize> {
    let n = text.len();
    if n == 0 {
        return Vec::new();
    }
    let mut rank = vec![0usize; n];
    for (i, &s) in sa.iter().enumerate() {
        rank[s] = i;
    }
    let mut lcp = vec![0usize; n];
    let mut k = 0usize;
    for i in 0..n {
        if rank[i] == n - 1 {
            k = 0;
            continue;
        }
        let j = sa[rank[i] + 1];
        while i + k < n && j + k < n && text[i + k] == text[j + k] {
            k += 1;
        }
        lcp[rank[i]] = k;
        k = k.saturating_sub(1);
    }
    lcp
}

/// Find repeated substrings (≥ 3 bytes, ≥ 2 sentinel-free
/// occurrences) across the quoted-string segments of `source`,
/// returning `substring -> source byte offsets`.  Steps 1–5 of
/// `_alias_string_literals`.
fn string_alias_candidates(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> BTreeMap<Vec<u8>, Vec<usize>> {
    let segments = collect_string_literals(source, dialect, registry);
    if segments.is_empty() {
        return BTreeMap::new();
    }
    // Concatenate segments with a `\0` sentinel; map concat byte →
    // source byte offset (`usize::MAX` for sentinels).
    let mut concat: Vec<u8> = Vec::new();
    let mut concat_to_src: Vec<usize> = Vec::new();
    for &(src_offset, ref seg) in &segments {
        for (j, b) in seg.bytes().enumerate() {
            concat.push(b);
            concat_to_src.push(src_offset + j);
        }
        concat.push(0);
        concat_to_src.push(usize::MAX);
    }

    let sa = build_suffix_array(&concat);
    let lcp = build_lcp_array(&concat, &sa);
    let min_len = 3;

    let mut candidates: HashSet<Vec<u8>> = HashSet::new();
    for i in 0..sa.len().saturating_sub(1) {
        if lcp[i] < min_len {
            continue;
        }
        let (p1, p2) = (sa[i], sa[i + 1]);
        if concat_to_src[p1] == usize::MAX || concat_to_src[p2] == usize::MAX {
            continue;
        }
        let mut actual = 0;
        for k in 0..lcp[i] {
            if p1 + k >= concat_to_src.len()
                || p2 + k >= concat_to_src.len()
                || concat_to_src[p1 + k] == usize::MAX
                || concat_to_src[p2 + k] == usize::MAX
            {
                break;
            }
            actual = k + 1;
        }
        if actual >= min_len {
            candidates.insert(concat[p1..p1 + actual].to_vec());
        }
    }

    let mut occ: BTreeMap<Vec<u8>, Vec<usize>> = BTreeMap::new();
    for sub in &candidates {
        let mut offsets = Vec::new();
        let mut start = 0;
        while let Some(idx) = find_subslice(&concat, sub, start) {
            if !(0..sub.len()).any(|k| concat_to_src[idx + k] == usize::MAX) {
                offsets.push(concat_to_src[idx]);
            }
            start = idx + 1;
        }
        if offsets.len() >= 2 {
            occ.insert(sub.clone(), offsets);
        }
    }
    occ
}

/// Alias repeated substrings inside double-quoted strings — the last
/// aliasing pass. (+ `_collect_string_literals`).
fn alias_string_literals(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    claimed: &mut HashSet<String>,
    registry: &CommandRegistry,
    tag: &str,
) -> (String, BTreeMap<String, String>) {
    let occ = string_alias_candidates(source, dialect, registry);
    if occ.is_empty() {
        return (source.to_owned(), BTreeMap::new());
    }
    let identities =
        tcl_compiler::realm::document_realm_bindings_for_rewrites(source, dialect, registry);
    let env = MinifyEnv {
        dialect,
        registry,
        identities: &identities,
    };
    let other_frames = &other_frame_scripts(source, env);

    // Step 6: score, then greedily select non-overlapping aliases.
    let mut scored: Vec<(usize, Vec<u8>, Vec<usize>)> = Vec::new();
    for (sub, offsets) in &occ {
        let count = offsets.len();
        let original_cost = count * sub.len();
        let preamble_cost = 4 + 1 + 1 + 1 + sub.len() + 1 + 1;
        let aliased_cost = preamble_cost + count * 2;
        let savings = original_cost.saturating_sub(aliased_cost);
        if savings > 0 {
            scored.push((savings, sub.clone(), offsets.clone()));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.len().cmp(&a.1.len())));

    let src_bytes = source.as_bytes();
    let mut r#gen = NameGenerator::new();
    let mut claimed_bytes: HashSet<usize> = HashSet::new();
    let mut aliases: Vec<(String, String, Vec<usize>)> = Vec::new();
    for (_, sub, offsets) in scored {
        let Ok(sub) = String::from_utf8(sub) else {
            continue;
        };
        if !braces_nested(&sub) {
            continue;
        }
        let mut free: Vec<usize> = Vec::new();
        for off in offsets {
            let clear = free.last().is_none_or(|last| last + sub.len() <= off)
                && !(off..off + sub.len()).any(|p| claimed_bytes.contains(&p));
            if clear {
                free.push(off);
            }
        }
        if free.len() < 2 {
            continue;
        }
        let namespace = alias_namespace(other_frames, &free);
        let alias = next_alias(&mut r#gen, claimed, namespace, tag);
        let count = free.len();
        let original_cost = count * sub.len();
        let namespace = namespace.len();
        let preamble_cost = 4 + namespace + alias.len() + 1 + 1 + sub.len() + 1 + 1;
        let mut aliased_cost = preamble_cost;
        for &off in &free {
            let end = off + sub.len();
            aliased_cost += namespace;
            if extends_dollar_ref(&src_bytes[end..], dialect.grammar.var_syntax) {
                aliased_cost += alias.len() + 3;
            } else {
                aliased_cost += alias.len() + 1;
            }
        }
        if aliased_cost >= original_cost {
            continue;
        }
        claimed.insert(alias.clone());
        for &off in &free {
            for p in off..off + sub.len() {
                claimed_bytes.insert(p);
            }
        }
        aliases.push((sub, alias, free));
    }
    if aliases.is_empty() {
        return (source.to_owned(), BTreeMap::new());
    }

    // Step 7: build preamble + edits.
    let mut preamble = String::new();
    let mut edits: Vec<Edit> = Vec::new();
    let mut map = BTreeMap::new();
    for (sub, alias, offsets) in &aliases {
        let namespace = alias_namespace(other_frames, offsets);
        let _ = writeln!(preamble, "set {namespace}{alias} {{{sub}}}");
        for &off in offsets {
            let end = off + sub.len();
            let replacement = if extends_dollar_ref(&src_bytes[end..], dialect.grammar.var_syntax) {
                format!("${{{namespace}{alias}}}")
            } else {
                format!("${namespace}{alias}")
            };
            edits.push((off, sub.len(), replacement));
        }
        map.insert(sub.clone(), alias.clone());
    }
    let body = apply_edits(source, edits);
    (format!("{preamble}{body}"), map)
}

/// The `(offset, text)` literal segments of the double-quoted words of every
/// command in `source`. A backslash escape ends a segment: the alias preamble
/// braces the text, where an escape is not decoded.
fn collect_string_literals(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> Vec<(usize, String)> {
    let identities =
        tcl_compiler::realm::document_realm_bindings_for_rewrites(source, dialect, registry);
    let env = MinifyEnv {
        dialect,
        registry,
        identities: &identities,
    };
    let mut segments: Vec<(usize, String)> = Vec::new();
    for_each_command(
        source,
        env,
        Reach::SameInterpreter,
        &mut |sm, command, place| {
            let base = place.base;
            for arg in command.iter().skip(1).filter(|arg| arg.is_quoted) {
                for &tok in arg.tokens.iter().filter(|tok| tok.kind == TokenType::Esc) {
                    let start = base as usize + inner_range(sm, tok).start;
                    let text = sm.token_text(tok);
                    if !source[start..].starts_with(text) {
                        continue;
                    }
                    let runs = tcl_lexer::split_backslash_escapes_in(text, dialect.grammar.escapes)
                        .into_iter()
                        .filter(|run| !run.is_escape && run.end - run.start >= 2)
                        .map(|run| (start + run.start, text[run.start..run.end].to_owned()));
                    segments.extend(runs);
                }
            }
        },
    );
    segments.sort();
    segments
}

/// Whether braces in `s` are properly nested (depth never negative,
/// ends at zero).
fn braces_nested(s: &str) -> bool {
    let mut depth: i64 = 0;
    for c in s.bytes() {
        match c {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

/// First index ≥ `from` where `needle` occurs in `haystack`.
fn find_subslice(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || from + needle.len() > haystack.len() {
        return None;
    }
    (from..=haystack.len() - needle.len()).find(|&i| &haystack[i..i + needle.len()] == needle)
}

// Static-substring folding: the aggressive tier's pass between the
// optimiser rewrites and name compaction.

/// Taint colours that prove a fixed-form value, so folding stays
/// safe even when the underlying value is tainted.
fn safe_taint_colours() -> TaintColour {
    TaintColour::IP_ADDRESS
        | TaintColour::PORT
        | TaintColour::FQDN
        | TaintColour::LIST_CANONICAL
        | TaintColour::REGEX_LITERAL
}

/// Replace dynamic quoted strings with their static values where the
/// compiler's SCCP pass proves every `$var` substitution is a
/// compile-time constant and no unsanitised tainted value is
/// involved.  Folds `$var` interpolations resolving to integer /
/// string constants; bails on command substitutions (`[…]`) and on
/// boolean / float constants.  Returns `(folded_source, fold_count,
/// fold_map)`.
fn fold_static_substrings(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> (String, usize, BTreeMap<String, String>) {
    let cu = CompilationUnit::build_for_profile(source, registry, false, dialect);
    let mut edits: Vec<Edit> = Vec::new();
    let mut fold_map: BTreeMap<String, String> = BTreeMap::new();

    let mut scopes: Vec<&FunctionUnit> = vec![&cu.top_level];
    scopes.extend(cu.procedures.values());
    for fu in scopes {
        let cx = FoldContext {
            fu,
            style: dialect.grammar.braced_var,
            var_syntax: dialect.grammar.var_syntax,
            escapes: dialect.grammar.escapes,
            lexer: LexerConfig::for_profile(Some(dialect)),
        };
        collect_folds_for_scope(source, cx, &mut edits, &mut fold_map);
    }
    if edits.is_empty() {
        return (source.to_owned(), 0, fold_map);
    }
    // Deduplicate by (offset, length).
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let mut unique: Vec<Edit> = Vec::new();
    for e in edits {
        if seen.insert((e.0, e.1)) {
            unique.push(e);
        }
    }
    let fold_count = unique.len();
    let result = apply_edits(source, unique);
    (result, fold_count, fold_map)
}

/// The read-only context a constant-fold decision needs: the scope's
/// analysed unit and the document's `${…}` close and bare-name rules
/// (which decide where a reference's name ends) and its escapes.
#[derive(Clone, Copy)]
struct FoldContext<'a> {
    fu: &'a FunctionUnit,
    style: tcl_dialect::BracedVarStyle,
    var_syntax: tcl_dialect::VarSyntax,
    escapes: tcl_dialect::EscapeSyntax,
    lexer: LexerConfig,
}

/// Collect static-fold edits for one function scope.
fn collect_folds_for_scope(
    source: &str,
    cx: FoldContext<'_>,
    edits: &mut Vec<Edit>,
    fold_map: &mut BTreeMap<String, String>,
) {
    let (fu, style, var_syntax, escapes) = (cx.fu, cx.style, cx.var_syntax, cx.escapes);
    for (block_id, block) in &fu.cfg.blocks {
        let Some(ssa_block) = fu.ssa.blocks.get(block_id) else {
            continue;
        };
        if !fu.sccp.executable_blocks.contains(block_id) {
            continue;
        }
        let mut block_vars: HashMap<String, Version> = ssa_block
            .entry_versions
            .iter()
            .map(|(sym, ver)| (fu.ssa.var_name(*sym).to_owned(), *ver))
            .collect();
        for (stmt_idx, stmt) in block.statements.iter().enumerate() {
            let Some(ssa_stmt) = ssa_block.statements.get(stmt_idx) else {
                continue;
            };
            let mut uses = block_vars.clone();
            for (name, ver) in &ssa_stmt.uses {
                uses.insert(fu.ssa.var_name(*name).to_owned(), *ver);
            }
            match stmt {
                Statement::AssignValue {
                    span,
                    value,
                    value_needs_backsubst: true,
                    ..
                } if value.contains('$') || value.contains('[') => {
                    try_fold_region(source, *span, value, &uses, cx, edits, fold_map);
                }
                Statement::Call {
                    tokens: Some(toks), ..
                } => {
                    for i in 1..toks.argv.len() {
                        let arg_off = toks.argv[i].start() as usize;
                        if source.as_bytes().get(arg_off) != Some(&b'"') {
                            continue;
                        }
                        let content = &toks.argv_texts[i];
                        if !(content.contains('$') || content.contains('[')) {
                            continue;
                        }
                        if let Some(folded) = fold_string_via_sccp(
                            content,
                            &uses,
                            &fu.sccp.values,
                            &fu.ssa,
                            (style, var_syntax),
                            escapes,
                        )
                        .filter(|folded| can_stand_in(source, folded))
                        {
                            if has_unsafe_tainted_inputs(
                                content,
                                &uses,
                                &fu.taints,
                                &fu.ssa,
                                (style, var_syntax),
                            ) {
                                continue;
                            }
                            if let Some(close) = close_quote_offset(source, arg_off, cx.lexer) {
                                edits.push((
                                    arg_off,
                                    close - arg_off + 1,
                                    build_replacement(&folded),
                                ));
                                fold_map.insert(content.clone(), folded);
                            }
                        }
                    }
                }
                _ => {}
            }
            for (name, ver) in &ssa_stmt.defs {
                block_vars.insert(fu.ssa.var_name(*name).to_owned(), *ver);
            }
        }
    }
}

/// Fold the quoted string inside the `span` region of an
/// `AssignValue` (`set x "…"`).
fn try_fold_region(
    source: &str,
    span: Span,
    value: &str,
    uses: &HashMap<String, Version>,
    cx: FoldContext<'_>,
    edits: &mut Vec<Edit>,
    fold_map: &mut BTreeMap<String, String>,
) {
    let (fu, style, var_syntax, escapes) = (cx.fu, cx.style, cx.var_syntax, cx.escapes);
    let Some(folded) = fold_string_via_sccp(
        value,
        uses,
        &fu.sccp.values,
        &fu.ssa,
        (style, var_syntax),
        escapes,
    )
    .filter(|folded| can_stand_in(source, folded)) else {
        return;
    };
    if has_unsafe_tainted_inputs(value, uses, &fu.taints, &fu.ssa, (style, var_syntax)) {
        return;
    }
    let (start, end) = (span.start() as usize, span.end() as usize);
    let region = &source[start..end.min(source.len())];
    let Some(q) = region.find('"') else {
        return;
    };
    let abs_start = start + q;
    let Some(close) = close_quote_offset(source, abs_start, cx.lexer) else {
        return;
    };
    let inner = &source[abs_start + 1..close];
    if !(inner.contains('$') || inner.contains('[')) {
        return;
    }
    edits.push((abs_start, close - abs_start + 1, build_replacement(&folded)));
    fold_map.insert(inner.to_owned(), folded);
}

/// Resolve a quoted-string body to a static value via SCCP, or
/// `None` when any substitution is non-constant.  `$var` only;
/// command substitutions (`[…]`) bail out.
fn fold_string_via_sccp(
    content: &str,
    uses: &HashMap<String, Version>,
    values: &HashMap<(tcl_compiler::ssa::Symbol, Version), LatticeValue>,
    ssa: &tcl_compiler::ssa::SsaFunction,
    syntax: (tcl_dialect::BracedVarStyle, tcl_dialect::VarSyntax),
    escapes: tcl_dialect::EscapeSyntax,
) -> Option<String> {
    let bytes = content.as_bytes();
    let n = bytes.len();
    let mut out = String::new();
    let mut has_dynamic = false;
    let mut pos = 0;
    while pos < n {
        match bytes[pos] {
            b'$' => {
                let (end, name) = parse_var_ref(content, pos, syntax);
                let name = name?;
                let ver = uses.get(name).copied().unwrap_or(0);
                if ver == 0 {
                    return None;
                }
                let lv = values.get(&(ssa.var_symbol(name)?, ver))?;
                let LatticeValue::Const(cv) = lv else {
                    return None;
                };
                out.push_str(&const_to_string(cv)?);
                has_dynamic = true;
                pos = end;
            }
            b'[' => return None, // command substitution — not handled.
            b'\\' if pos + 1 < n => {
                let end = tcl_lexer::backslash_escape_end_in(content, pos, escapes);
                out.push_str(&tcl_lexer::backslash_subst_in(&content[pos..end], escapes));
                pos = end;
            }
            _ => {
                let len = utf8_len(bytes[pos]);
                out.push_str(&content[pos..pos + len]);
                pos += len;
            }
        }
    }
    has_dynamic.then_some(out)
}

/// Whether `text` can stand in the file that holds `source`: `source` reads
/// some control characters as others, and the encoding of the file is only
/// known to hold the characters already there.
fn can_stand_in(source: &str, text: &str) -> bool {
    text.chars().all(|c| match c {
        '\n' | '\t' | ' '..='~' => true,
        _ => !c.is_ascii() && source.contains(c),
    })
}

/// Render an integer / string SCCP constant; `None` for boolean /
/// float (rendering is ambiguous, so folding bails for safety).
fn const_to_string(cv: &ConstValue) -> Option<String> {
    match cv {
        ConstValue::Int(n) => Some(n.to_string()),
        ConstValue::String(s) => Some(s.clone()),
        ConstValue::Bool(_) | ConstValue::Float(_) => None,
    }
}

/// Whether any `$var` in `content` is tainted without a
/// fixed-form mitigation colour.
fn has_unsafe_tainted_inputs(
    content: &str,
    uses: &HashMap<String, Version>,
    taints: &HashMap<(tcl_compiler::ssa::Symbol, Version), TaintLattice>,
    ssa: &tcl_compiler::ssa::SsaFunction,
    syntax: (tcl_dialect::BracedVarStyle, tcl_dialect::VarSyntax),
) -> bool {
    let safe = safe_taint_colours();
    let mut pos = 0;
    let bytes = content.as_bytes();
    while pos < bytes.len() {
        if bytes[pos] == b'$' {
            let (end, name) = parse_var_ref(content, pos, syntax);
            if let Some(name) = name {
                let ver = uses.get(name).copied().unwrap_or(0);
                if ver > 0
                    && let Some(sym) = ssa.var_symbol(name)
                    && let Some(t) = taints.get(&(sym, ver))
                    && t.is_tainted()
                    && !t.colours.intersects(safe)
                {
                    return true;
                }
                pos = end;
            } else {
                pos += 1;
            }
        } else {
            pos += 1;
        }
    }
    false
}

/// Parse a `$var` / `${var}` reference at `pos`, returning
/// `(end, name)`.  Rejects array (`$a(i)`) and namespaced
/// (`$a::b`) forms.
///
/// The braced form is delimited by [`tcl_lexer::braced_var_name_end`] under
/// the document's own `${…}` close rule: on a Tcl 9 document `${a{b}c}` is
/// one variable named `a{b}c`, where the 8.x first-`}` rule reads `a{b` and
/// leaves `c}` as word text. Minify rewrites these spans, so reading the
/// wrong one changes what the output program means.
fn parse_var_ref(
    text: &str,
    pos: usize,
    (style, var_syntax): (tcl_dialect::BracedVarStyle, tcl_dialect::VarSyntax),
) -> (usize, Option<&str>) {
    let bytes = text.as_bytes();
    if pos >= bytes.len() || bytes[pos] != b'$' {
        return (pos + 1, None);
    }
    let start = pos + 1;
    if start >= bytes.len() {
        return (start, None);
    }
    if bytes[start] == b'{' {
        return match tcl_lexer::braced_var_name_end(bytes, start + 1, style) {
            tcl_lexer::BracedVarEnd::Closed(close) => (close + 1, Some(&text[start + 1..close])),
            tcl_lexer::BracedVarEnd::Unterminated => (start, None),
        };
    }
    let end = tcl_lexer::bare_var_name_end(bytes, start, var_syntax);
    let name = &text[start..end];
    if name.is_empty() || name.contains("::") || bytes.get(end) == Some(&b'(') {
        return (start, None);
    }
    (end, Some(name))
}

/// Build a replacement token for a folded static string: bare when
/// no quoting is needed, braced when safe, else escaped double
/// quotes. A brace is escaped too: it would end the body around the word.
fn build_replacement(folded: &str) -> String {
    let needs_quoting = folded.is_empty()
        || folded.contains([' ', '\t', '\n', '"', '{', '}', '[', ']', '$', '\\', ';']);
    if !needs_quoting {
        return folded.to_owned();
    }
    if !folded.contains('\\') && braces_nested(folded) {
        return format!("{{{folded}}}");
    }
    let escaped = folded
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
        .replace('[', "\\[")
        .replace('{', "\\{")
        .replace('}', "\\}");
    format!("\"{escaped}\"")
}

/// Return the abbreviated subcommand text when safe for `dialect`.
fn abbreviated_subcommand(
    command_name: &str,
    subcommand_name: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> String {
    if !tcl_dialect::DialectProfile::name_has_fixed_ensembles(Some(dialect.name)) {
        return subcommand_name.to_owned();
    }
    subcommand_abbreviation(command_name, subcommand_name, registry)
        .unwrap_or(subcommand_name)
        .to_owned()
}

/// Shortest unambiguous abbreviation for `sub` of ensemble `command`, read
/// off the registry's own subcommand table (the same one
/// [`keyword_tables`]/[`abbreviate_keywords`] use for the aggressive tier),
/// rather than a hand-kept copy of a handful of ensembles' subcommands —
/// every ensemble the registry knows gets the same treatment here.
/// `KeywordTable::minimal_unique_prefix` already requires `sub` to be an
/// exact canonical spelling, so (as before) a subcommand not written out in
/// full is left alone.
fn subcommand_abbreviation(
    command: &str,
    sub: &str,
    registry: &CommandRegistry,
) -> Option<&'static str> {
    let table = registry.get(command)?.subcommand_table(None, None, None);
    let short = table.minimal_unique_prefix(sub)?;
    (short.len() < sub.len()).then_some(short)
}

/// Group a token stream into commands (lists of arguments),
/// dropping comments and whitespace.
fn parse_commands(source: &str, tokens: &[Token]) -> Vec<Vec<Arg>> {
    let mut commands: Vec<Vec<Arg>> = Vec::new();
    let mut current: Vec<Arg> = Vec::new();
    let mut prev_type = TokenType::Eol;

    for &tok in tokens {
        match tok.kind {
            TokenType::Eof => break,
            TokenType::Comment => continue,
            TokenType::Sep => {
                prev_type = TokenType::Sep;
                continue;
            }
            TokenType::Eol => {
                if !current.is_empty() {
                    commands.push(std::mem::take(&mut current));
                }
                prev_type = TokenType::Eol;
                continue;
            }
            _ => {}
        }

        // segmentation-drift-ok: the minifier's own `parse_commands` is a
        // word grouper, distinct from the formatter's segmenter.
        let is_start = matches!(prev_type, TokenType::Sep | TokenType::Eol);
        let detected_quoted = source.as_bytes().get(tok.span.start() as usize) == Some(&b'"');

        if is_start || current.is_empty() {
            current.push(Arg {
                tokens: vec![tok],
                is_braced: tok.kind == TokenType::Str,
                is_quoted: detected_quoted,
            });
        } else {
            let word = current.last_mut().expect("non-empty");
            word.is_quoted |= prev_type == TokenType::Expand && detected_quoted;
            word.tokens.push(tok);
        }
        prev_type = tok.kind;
    }
    if !current.is_empty() {
        commands.push(current);
    }
    commands
}

/// Render one command's arguments to their minified string forms.
fn render_command(sm: &SourceMap, cmd_args: &[Arg], env: MinifyEnv<'_>, depth: u32) -> Vec<String> {
    let roles = WordRoles::of(sm, cmd_args, env);
    cmd_args
        .iter()
        .enumerate()
        .map(|(i, arg)| {
            let single_braced = arg.is_braced && arg.tokens.len() == 1;
            let role = roles.role(i).filter(|_| single_braced);
            let Some(role) = role else {
                return reconstruct_arg(sm, arg, env, depth);
            };
            let tok = arg.tokens[0];
            let inner = sm.token_text(tok);
            match role {
                WordRole::Clauses(spec) => {
                    format!("{{{}}}", minify_case_list(inner, spec, env, depth + 1))
                }
                WordRole::Script => format!("{{{}}}", minify_body(inner, env, depth + 1)),
                WordRole::Lambda => minify_lambda_literal(sm, tok, env, depth + 1),
                WordRole::Expr => format!("{{{}}}", compress_expr(inner, env, depth + 1)),
            }
        })
        .collect()
}

/// How a command reads one of its words.
#[derive(Clone, Copy)]
enum WordRole {
    /// The clause list of a `case_list` command (`switch … { pat body … }`).
    Clauses(&'static tcl_registry::CaseListSpec),
    Script,
    Lambda,
    Expr,
}

/// The words of one command that hold code, by registry data.
struct WordRoles {
    clause_list: Option<(usize, &'static tcl_registry::CaseListSpec)>,
    scripts: Vec<usize>,
    lambdas: Vec<usize>,
    exprs: Vec<usize>,
    /// The words that spell variable names.
    variable_names: Vec<usize>,
    /// The words that name what the command defines.
    names: Vec<usize>,
    parameters: Vec<usize>,
    /// The command can run code that no other field here lists: it substitutes
    /// a string (`subst`), its clause list is not readable, or a `{*}` word
    /// supplies code or a variable name.
    hides_code: bool,
    /// The scripts run in another interpreter.
    runs_elsewhere: bool,
    /// The scripts run in the frame of the command.
    same_frame: bool,
}

/// The roles whose word spells a variable name, or a list of them.
const VARIABLE_NAME_ROLES: [ArgRole; 4] = [
    ArgRole::VarWrite,
    ArgRole::VarRead,
    ArgRole::VarCell,
    ArgRole::LoopVarList,
];

/// The indices of the words that spell variable names, counting the command
/// name: those with such a role, the names a clause binds (`try … on error
/// {msg opts}`), and the values of options that name a variable.
fn variable_name_indices(registry: &CommandRegistry, head: &str, post: &[&str]) -> Vec<usize> {
    let mut out: Vec<usize> = VARIABLE_NAME_ROLES
        .into_iter()
        .flat_map(|role| registry.arg_indices_for_role(head, post, role))
        .collect();
    out.extend(
        registry
            .case_action_bindings(head, post)
            .into_iter()
            .flatten(),
    );
    if let Some(plan) = registry.clause_plan(head, post) {
        for clause in &plan.clauses {
            out.extend(clause.operands(ArgRole::LoopVarList));
        }
    }
    if let Some(spec) = registry.get(head) {
        let subcommand = post.first().and_then(|word| spec.resolve_subcommand(word));
        let skip = usize::from(subcommand.is_some());
        let args = &post[skip..];
        for word in spec.option_words(subcommand.map(|sub| sub.name), args) {
            if let OptionValue::Takes(value) = &word.option.value
                && VARIABLE_NAME_ROLES.contains(&value.role)
            {
                let values = word.option.value_indices(args, word.index);
                out.extend(values.iter().map(|index| index + skip));
            }
        }
    }
    for index in &mut out {
        *index += 1;
    }
    out
}

/// Whether a `{*}` word of the command, or a word after it, takes a role that
/// holds code or a variable name for some number of expanded words.
fn expansion_fills_role(
    registry: &CommandRegistry,
    head: &str,
    post: &[&str],
    cmd_args: &[Arg],
) -> bool {
    let Some(at) = cmd_args
        .iter()
        .skip(1)
        .position(|arg| arg.tokens[0].kind == TokenType::Expand)
    else {
        return false;
    };
    // The words of a clause command decide where its later words sit.
    if registry
        .get(head)
        .is_some_and(|spec| spec.clause_grammar.is_some() || spec.case_list.is_some())
    {
        return true;
    }
    (0..=3).any(|count| {
        let mut words = post[..at].to_vec();
        words.extend(std::iter::repeat_n("x", count));
        words.extend(&post[at + 1..]);
        VARIABLE_NAME_ROLES
            .into_iter()
            .chain([ArgRole::Body, ArgRole::Expr, ArgRole::LambdaLiteral])
            .any(|role| {
                registry
                    .arg_indices_for_role(head, &words, role)
                    .into_iter()
                    .any(|index| index >= at)
            })
    })
}

impl WordRoles {
    /// The index of the last word that holds code.
    fn last_code(&self) -> Option<usize> {
        let clauses = self.clause_list.map(|(index, _)| index);
        [&self.scripts, &self.lambdas, &self.exprs]
            .into_iter()
            .flatten()
            .copied()
            .chain(clauses)
            .max()
    }

    fn of(sm: &SourceMap, cmd_args: &[Arg], env: MinifyEnv<'_>) -> Self {
        let registry = env.registry;
        let cmd_name = cmd_args.first().map_or_default(|a| token_text(sm, a));
        // The head's *effective command identity*: which registry command the
        // spelling really names once the document's `namespace import` / `interp
        // alias` / `rename` / built-in-shadowing `proc` statements are folded in
        // Without it a rebound command's body / lambda / expression /
        // clause-list arguments are re-minified as the grammar of the command it
        // no longer is.
        let head = env.resolve(&cmd_name);
        let post: Vec<String> = cmd_args.iter().skip(1).map(|a| token_text(sm, a)).collect();
        let post_refs: Vec<&str> = post.iter().map(String::as_str).collect();

        let body_indices = role_indices(registry, head, &post_refs, ArgRole::Body);
        let lambda_indices = role_indices(registry, head, &post_refs, ArgRole::LambdaLiteral);
        let expr_indices = role_indices(registry, head, &post_refs, ArgRole::Expr);
        // The braced clause-list form of a registry `case_list` command
        // (`switch … { pat body … }`, Expect's `expect { … }`).  Registry
        // data, never a spelled command name.
        let case_list_spec = registry.get(head).and_then(|s| s.case_list);
        let dialect = Some(crate::document_context_for_profile(env.dialect).authoring_query());
        let case_invocation = registry.case_invocation(head, &post_refs, dialect);
        let clause_list_index = case_invocation
            .as_ref()
            .and_then(|(_, invocation)| invocation.clause_list_index)
            .map(|index| index + 1);
        let inline_body_indices: Vec<usize> = case_invocation
            .as_ref()
            .and_then(|(spec, invocation)| {
                invocation
                    .inline_clause_start
                    .and_then(|start| spec.inline_clauses(&post_refs, start))
            })
            .map_or_default(|clauses| {
                clauses
                    .into_iter()
                    .filter_map(|clause| clause.body_index.map(|index| index + 1))
                    .collect()
            });
        let (body_kind, body_interpreter) = registry.get(head).map_or_default(|spec| {
            post_refs
                .first()
                .and_then(|word| spec.resolve_subcommand(word))
                .map_or((spec.body_kind, spec.body_interpreter), |sub| {
                    (sub.body_kind, sub.body_interpreter)
                })
        });
        let mut scripts = body_indices;
        scripts.extend(inline_body_indices);
        Self {
            clause_list: clause_list_index.zip(case_list_spec),
            scripts,
            lambdas: lambda_indices,
            exprs: expr_indices,
            variable_names: variable_name_indices(registry, head, &post_refs),
            names: role_indices(registry, head, &post_refs, ArgRole::Name),
            parameters: role_indices(registry, head, &post_refs, ArgRole::ParamList),
            hides_code: (case_list_spec.is_some() && case_invocation.is_none())
                || registry
                    .get(head)
                    .is_some_and(|spec| spec.traits.contains(Traits::PERFORMS_SUBSTITUTION))
                || expansion_fills_role(registry, head, &post_refs, cmd_args),
            runs_elsewhere: body_interpreter != tcl_registry::BodyInterpreter::Current
                || registry
                    .get(head)
                    .and_then(|spec| spec.definition_body)
                    .is_some_and(|grammar| grammar.family.evaluates_definition_apart()),
            same_frame: body_kind == tcl_registry::BodyKind::Plain,
        }
    }

    /// Whether the registry says that the word at `index` holds code, or names
    /// a variable or a parameter.
    fn describes(&self, index: usize) -> bool {
        self.role(index).is_some()
            || self.variable_names.contains(&index)
            || self.parameters.contains(&index)
    }

    fn role(&self, index: usize) -> Option<WordRole> {
        if let Some((at, spec)) = self.clause_list
            && at == index
        {
            Some(WordRole::Clauses(spec))
        } else if self.scripts.contains(&index) {
            Some(WordRole::Script)
        } else if self.lambdas.contains(&index) {
            Some(WordRole::Lambda)
        } else if self.exprs.contains(&index) {
            Some(WordRole::Expr)
        } else {
            None
        }
    }
}

/// Minify an `ArgRole::LambdaLiteral` argument (`apply`'s `{argList body
/// ?ns?}` shape): only the body element is recursively minified as a
/// script; the parameter list and optional namespace elements are copied
/// through untouched (`ArgRole::ParamList` isn't itself minified anywhere in
/// this file). Re-segmenting the whole literal as a script would misread the
/// parameter word as a command name and never reach the real body at all.
///
/// Each element is decoded (backslash escapes collapsed for a bare/quoted
/// element — [`split_lambda_literal_decoded`]) before use and re-quoted with
/// [`tcl_syntax::list::list_element`] on reassembly, rather than pasted back
/// as raw source spelling wrapped in a bare `{}`: a non-literal body's
/// backslash escapes would otherwise survive into the "minified" text and
/// change what it runs (`apply {{} puts\ hi}`'s real body is `puts hi`, not
/// `puts\ hi`), and a multi-word
/// parameter list (`apply {{x y} …}`) would otherwise lose the braces that
/// group it into one list element.
fn minify_lambda_literal(sm: &SourceMap, tok: Token, env: MinifyEnv<'_>, depth: u32) -> String {
    let source = sm.source();
    let fallback = || format!("{{{}}}", sm.token_text(tok));
    let Some(elems) = split_lambda_literal_decoded(source, tok) else {
        return fallback();
    };
    let Some(body) = elems.body.as_deref() else {
        return fallback();
    };
    let minified_body = minify_body(body, env, depth);
    let mut parts = vec![
        tcl_syntax::list::list_element(&elems.params),
        tcl_syntax::list::list_element(&minified_body),
    ];
    if let Some(ns) = elems.namespace.as_deref() {
        parts.push(tcl_syntax::list::list_element(ns));
    }
    format!("{{{}}}", parts.join(" "))
}

/// Registry role indices, offset by 1 for the command-name slot.
fn role_indices(
    registry: &CommandRegistry,
    name: &str,
    post_args: &[&str],
    role: ArgRole,
) -> Vec<usize> {
    if name.is_empty() {
        return Vec::new();
    }
    registry
        .arg_indices_for_role(name, post_args, role)
        .into_iter()
        .map(|i| i + 1)
        .collect()
}

/// Text of an argument's first token.
fn token_text(sm: &SourceMap, arg: &Arg) -> String {
    arg.tokens
        .first()
        .map_or_default(|&t| sm.token_text(t).to_owned())
}

/// First character a token will render as.
fn first_rendered_char(sm: &SourceMap, tok: Token) -> Option<char> {
    match tok.kind {
        TokenType::Str | TokenType::Expand => Some('{'),
        TokenType::Cmd => Some('['),
        TokenType::Var => Some('$'),
        _ => sm.token_text(tok).chars().next(),
    }
}

/// Rebuild source text from a single token, re-adding delimiters
/// and recursively minifying `[…]` substitutions.
fn reconstruct_raw(
    sm: &SourceMap,
    tok: Token,
    next_tok: Option<Token>,
    env: MinifyEnv<'_>,
    in_quotes: bool,
    depth: u32,
) -> String {
    match tok.kind {
        // A literal `$` has no brace opener, including inside a bare word.
        TokenType::Str if in_quotes || tok.content_offset == 0 => sm.text(tok.span).to_owned(),
        TokenType::Str => format!("{{{}}}", sm.token_text(tok)),
        TokenType::Cmd => format!("[{}]", minify_body(sm.token_text(tok), env, depth + 1)),
        TokenType::Var => {
            let name = sm.token_text(tok);
            // A bare array reference substitutes its index. Bracing the
            // name instead would make the index literal.
            if tok.content_offset == 1 && tcl_syntax::naming::split_array_name(name).1.is_some() {
                return format!("${name}");
            }
            // An index with no `)` is an error that braces would hide.
            if tok.content_offset == 1 && name.contains('(') {
                return format!("${name}");
            }
            // A name that is not a bare `$name` word can only ever be written
            // braced: `${a{b}c}` names the variable `a{b}c`, but `$a{b}c` is
            // the variable `a` followed by the literal `{b}c`. The predicate
            // is the shared one quick fixes use for exactly this `${x}` ↔
            // `$x` equivalence.
            if !tcl_syntax::naming::is_bare_var_name(name) {
                return format!("${{{name}}}");
            }
            // Keep `${var}` when the next token would otherwise extend the
            // variable name.  Beyond name characters, `(` (array index) and `:`
            // (namespace separator) also extend a `$` reference, so dropping
            // the braces before them changes the read (`${x}(k)` scalar-plus-
            // literal vs `$x(k)` array element).
            if let Some(next) = next_tok
                && let Some(c) = first_rendered_char(sm, next)
                && (c.is_alphanumeric()
                    || extends_dollar_ref(
                        c.encode_utf8(&mut [0; 4]).as_bytes(),
                        env.dialect.grammar.var_syntax,
                    ))
            {
                return format!("${{{name}}}");
            }
            format!("${name}")
        }
        TokenType::Expand => "{*}".to_owned(),
        TokenType::ExprSugar => format!("$({})", sm.token_text(tok)),
        _ => sm.token_text(tok).to_owned(),
    }
}

/// Characters that would change semantics if they appear unquoted.
const NEEDS_QUOTING: &[char] = &[' ', '\t', '\n', '\r', '\u{0b}', '\u{0c}', ';', '"', '\0'];

/// Whether a quoted argument can safely drop its double quotes.
fn can_strip_quotes(raw: &str, style: tcl_dialect::BracedVarStyle) -> bool {
    if raw.is_empty() {
        return false;
    }
    let first = raw.chars().next().unwrap();
    if matches!(first, '"' | '{' | '#') {
        return false;
    }
    if raw == "{*}" {
        return false;
    }
    if raw.chars().any(|c| NEEDS_QUOTING.contains(&c)) {
        return false;
    }
    // Any `{` / `}` outside `${var}` references blocks stripping.
    let stripped = strip_braced_var_refs(raw, style);
    !(stripped.contains('{') || stripped.contains('}'))
}

/// Remove `${…}` references from `raw` so the residual brace check
/// in [`can_strip_quotes`] only sees bare braces.
///
/// Delimited by the document's own `${…}` close rule: under 8.x `${a{b}c}`
/// ends at the first `}`, so `c}` is a *real* residual brace and the quotes
/// must stay; under 9.x the whole thing is one reference and they may go.
/// Scanning by the wrong rule strips quotes that were load-bearing, or
/// keeps ones that were not.
fn strip_braced_var_refs(raw: &str, style: tcl_dialect::BracedVarStyle) -> String {
    let bytes = raw.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;
    while i < n {
        if bytes[i] == b'$'
            && i + 1 < n
            && bytes[i + 1] == b'{'
            && let tcl_lexer::BracedVarEnd::Closed(close) =
                tcl_lexer::braced_var_name_end(bytes, i + 2, style)
        {
            i = close + 1;
            continue;
        }
        let ch_len = utf8_len(bytes[i]);
        out.push_str(&raw[i..i + ch_len]);
        i += ch_len;
    }
    out
}

/// Byte length of the UTF-8 char whose lead byte is `b`.
fn utf8_len(b: u8) -> usize {
    if b < 0x80 {
        1
    } else if b >> 5 == 0b110 {
        2
    } else if b >> 4 == 0b1110 {
        3
    } else {
        4
    }
}

/// Rebuild the source text of an argument from its tokens.
fn reconstruct_arg(sm: &SourceMap, arg: &Arg, env: MinifyEnv<'_>, depth: u32) -> String {
    // The quotation marks of `{*}"…"` open after the `{*}`.
    let (expand, tokens) = match arg.tokens.split_first() {
        Some((first, rest)) if first.kind == TokenType::Expand => ("{*}", rest),
        _ => ("", arg.tokens.as_slice()),
    };
    let mut raw = String::new();
    for (idx, &tok) in tokens.iter().enumerate() {
        // The next token within the *same* word can extend a preceding
        // `${var}` reference whether the word is quoted or bare
        // (`"${a}jumps"` and bare `${a}jumps` both read `ajumps` if the braces
        // are dropped), so the name-extension guard must see it in both cases.
        let next = tokens.get(idx + 1).copied();
        raw.push_str(&reconstruct_raw(sm, tok, next, env, arg.is_quoted, depth));
    }
    if arg.is_quoted
        && (!can_strip_quotes(&raw, env.dialect.grammar.braced_var)
            || has_literal_close_bracket(sm, arg, env.dialect.grammar.escapes))
    {
        format!("{expand}\"{raw}\"")
    } else {
        format!("{expand}{raw}")
    }
}

/// A literal `]` in a quoted fragment could close the surrounding command
/// substitution when the quotes are removed. A command token has its own
/// matching opener, and a backslash escape already protects its bracket.
fn has_literal_close_bracket(
    sm: &SourceMap,
    arg: &Arg,
    escapes: tcl_dialect::EscapeSyntax,
) -> bool {
    arg.tokens
        .iter()
        .filter(|tok| tok.kind == TokenType::Esc)
        .any(|&tok| {
            let text = sm.token_text(tok);
            text.contains(']')
                && tcl_lexer::split_backslash_escapes_in(text, escapes)
                    .iter()
                    .any(|segment| {
                        !segment.is_escape && text[segment.start..segment.end].contains(']')
                    })
        })
}

// case-list (clause list) handling

/// One element of a braced clause list, with enough shape to re-emit
/// it exactly as written.
struct CaseElement {
    /// Interior byte range in the list content (delimiters stripped).
    value: std::ops::Range<usize>,
    /// Written `{…}`-braced.
    braced: bool,
    /// Written `"…"`-quoted.
    quoted: bool,
}

/// Split the content of a braced clause list into elements with the
/// central Tcl **list** grammar ([`tcl_syntax::list::find_element`]).
/// Returns `None` when the content is not a well-formed list — the
/// caller must then leave the original text untouched.
fn case_list_elements(inner: &str) -> Option<Vec<CaseElement>> {
    let bytes = inner.as_bytes();
    let mut out = Vec::new();
    let mut scan = 0usize;
    loop {
        match tcl_syntax::list::find_element(inner, scan) {
            Ok(Some(el)) => {
                let quoted = !el.braced
                    && el.value.start > 0
                    && bytes.get(el.value.start - 1) == Some(&b'"');
                let next = el.next;
                out.push(CaseElement {
                    value: el.value,
                    braced: el.braced,
                    quoted,
                });
                if next <= scan {
                    break;
                }
                scan = next;
            }
            Ok(None) => break,
            Err(_) => return None,
        }
    }
    Some(out)
}

/// Re-emit a clause-list element exactly as written (original
/// delimiters and interior spelling preserved).
fn case_element_text<'s>(inner: &'s str, el: &CaseElement) -> &'s str {
    if el.braced || el.quoted {
        // `value` strips the delimiters; the closer sits at `value.end`.
        &inner[(el.value.start - 1)..=el.value.end]
    } else {
        &inner[el.value.clone()]
    }
}

/// Minify the content of a `case_list` command's braced clause list.
///
/// A braced case list is a Tcl **list**, not a script: `#` and `;`
/// are ordinary pattern characters there (C Tcl's
/// `TclNRSwitchObjCmd` splits it with `TclListObjGetElements`,
/// `generic/tclCmdMZ.c`), so the content is decoded with the central
/// list grammar, never the script lexer: a script lexer drops a valid `#`
/// pattern and its body as a "comment" (tclsh 9.0.4: `switch # { # {puts
/// matched} default {puts default} }` prints `matched`).
///
/// Only `{…}`-braced **body** elements are recursively minified (their
/// content is literal script text); every flag, pattern, fall-through
/// `-`, and non-braced body is re-emitted exactly as written.  The
/// original text is preserved untouched when the content is not a
/// well-formed list or when any clause is missing its body (Tcl
/// errors on the odd-length list and the error message quotes the
/// original).
fn minify_case_list(
    inner: &str,
    cl: &tcl_registry::CaseListSpec,
    env: MinifyEnv<'_>,
    depth: u32,
) -> String {
    let Some(elements) = case_list_elements(inner) else {
        return inner.to_owned();
    };
    if elements.is_empty() {
        return String::new();
    }

    let Some(clauses) = case_list_clauses(inner, &elements, cl) else {
        return inner.to_owned();
    };
    let bodies: HashSet<usize> = clauses.into_iter().map(|(_, body)| body).collect();
    let parts: Vec<String> = elements
        .iter()
        .enumerate()
        .map(|(i, element)| {
            if element.braced && bodies.contains(&i) {
                let body = &inner[element.value.clone()];
                format!("{{{}}}", minify_body(body, env, depth))
            } else {
                case_element_text(inner, element).to_owned()
            }
        })
        .collect();
    parts.join(" ")
}

/// The `(pattern, body)` element indices of a clause list's clauses, or
/// `None` when the command would reject the list.
fn case_list_clauses(
    inner: &str,
    elements: &[CaseElement],
    cl: &tcl_registry::CaseListSpec,
) -> Option<Vec<(usize, usize)>> {
    // Walk clauses with the shared registry-derived shape (clause flags may
    // precede a pattern — Expect's `-re` / `-timeout 5`).  In particular,
    // this resolves the same unique abbreviations as the compiler, folding,
    // and semantic-token walkers.
    let shape = tcl_syntax::case_list::CaseListShape {
        clause_flags: cl.clause_flags,
        clause_value_flags: cl.clause_value_flags,
    };
    let mut clauses = Vec::new();
    let mut i = 0usize;
    while i < elements.len() {
        let mut options_ended = false;
        // Leading clause flags (and their value words).
        while !shape.clause_flags.is_empty()
            && i < elements.len()
            && !options_ended
            && !elements[i].braced
        {
            let word = &inner[elements[i].value.clone()];
            if !word.starts_with('-') {
                break;
            }
            // An option-shaped word that is neither canonical nor a unique
            // abbreviation is an Expect error, not a pattern.
            let canonical_flag = shape.resolve_flag(word)?;
            i += 1;
            // Read off `cl`'s own descriptor, like `CaseListSpec::inline_clauses`
            // does for the compiler — a future case-list command's own
            // end-of-clause-options flag (if it even has one) is whatever its
            // pack declares, not necessarily "--".
            if cl.clause_end_options_flag == Some(canonical_flag) {
                options_ended = true;
            } else if shape.flag_takes_value(canonical_flag) && i < elements.len() {
                i += 1;
            }
        }
        if i >= elements.len() {
            break;
        }
        // A trailing pattern with no body is an error that quotes the list.
        if i + 1 >= elements.len() {
            return None;
        }
        clauses.push((i, i + 1));
        i += 2;
    }
    Some(clauses)
}

// expr whitespace compression

/// One token of an `expr` body for whitespace compression.
enum ExprTok {
    /// A `[…]` command substitution (already minified).
    Cmd(String),
    /// Any other token (string, var, word, operator, punctuation).
    Other(String),
    /// A run of whitespace.
    Space,
}

/// Remove unnecessary whitespace inside an `expr` body, keeping
/// spaces only around word-operators and between adjacent word
/// tokens. (no AST shrinking).
fn strip_expr_whitespace(text: &str, env: MinifyEnv<'_>, depth: u32) -> String {
    let toks = tokenise_expr(text, env, depth);
    let rendered: Vec<String> = toks
        .iter()
        .filter_map(|t| match t {
            ExprTok::Space => None,
            ExprTok::Cmd(s) | ExprTok::Other(s) => Some(s.clone()),
        })
        .collect();
    if rendered.is_empty() {
        return text.to_owned();
    }
    let mut out = String::new();
    out.push_str(&rendered[0]);
    for w in rendered.windows(2) {
        let (prev, cur) = (&w[0], &w[1]);
        if is_word_op(prev) || is_word_op(cur) || (is_word_token(prev) && is_word_token(cur)) {
            out.push(' ');
        }
        out.push_str(cur);
    }
    out
}

/// Compress and shrink an `expr` body: strip whitespace, then try
/// AST transforms (De Morgan / comparison inversion / double
/// negation) and keep whichever is shorter.
///
/// Text that is not an expression keeps its spaces: `1 . 5` is an error and
/// `1.5` is not.
fn compress_expr(text: &str, env: MinifyEnv<'_>, depth: u32) -> String {
    if matches!(
        parse_expr_for_profile(text, Some(env.dialect)),
        ExprNode::Raw { .. }
    ) {
        return text.to_owned();
    }
    let compressed = strip_expr_whitespace(text, env, depth);
    let shrunk = shrink_expr_ast(&compressed, env, depth);
    if shrunk.len() < compressed.len() {
        shrunk
    } else {
        compressed
    }
}

/// AST-based expression shrinking.
fn shrink_expr_ast(text: &str, env: MinifyEnv<'_>, depth: u32) -> String {
    let node = parse_expr_for_profile(text, Some(env.dialect));
    if matches!(node, ExprNode::Raw { .. }) {
        return text.to_owned();
    }
    let shrunk = shrink_node(&node);
    if shrunk == node {
        return text.to_owned();
    }
    let rendered = render_expr(&shrunk);
    strip_expr_whitespace(&rendered, env, depth)
}

/// The logical complement of a comparison / membership operator the minifier
/// may safely substitute, or `None` when there is none it can use.
///
/// The table itself is [`BinOp::inverse`] (`tcl_syntax::expr::operators`), so
/// the minifier cannot disagree with the shared evaluator about those 14 rows.
///
/// The four *ordered numeric* rows are refused outright. Their identity holds
/// only when neither operand can be NaN (`expr {!(NaN < 1)}` is 1 while
/// `expr {NaN >= 1}` is 0 — [`BinOp::inverse_needs_non_nan`]), and the minifier
/// rewrites source text with no type information whatsoever, so it can never
/// discharge that precondition for an operand like `$x`. `==`/`!=` are exact
/// complements even for NaN, and the string / membership operators never
/// compare numerically, so those rows stay available.
fn comparison_inversion(op: BinOp) -> Option<BinOp> {
    if op.inverse_needs_non_nan() {
        return None;
    }
    op.inverse()
}

/// Build a `!operand` node.
fn negate(operand: ExprNode) -> ExprNode {
    ExprNode::Unary {
        op: UnaryOp::Not,
        operand: Box::new(operand),
    }
}

/// Pick `candidate` over `original` when its rendering is shorter.
fn pick_shorter(candidate: ExprNode, original: &ExprNode) -> ExprNode {
    if render_expr(&candidate).len() < render_expr(original).len() {
        candidate
    } else {
        original.clone()
    }
}

/// Recursively try size-reducing transforms on an expression node.
fn shrink_node(node: &ExprNode) -> ExprNode {
    match node {
        ExprNode::Unary {
            op: UnaryOp::Not,
            operand,
        } => shrink_not(node, operand),
        ExprNode::Binary { op, left, right }
            if matches!(op, BinOp::Or | BinOp::WordOr) && both_negations(left, right) =>
        {
            // De Morgan reverse: !a || !b → !(a && b) (if shorter).
            let (a, b) = (unwrap_not(left), unwrap_not(right));
            let dual = if *op == BinOp::Or {
                BinOp::And
            } else {
                BinOp::WordAnd
            };
            let combined = negate(ExprNode::Binary {
                op: dual,
                left: Box::new(shrink_node(a)),
                right: Box::new(shrink_node(b)),
            });
            pick_shorter(combined, node)
        }
        ExprNode::Binary { op, left, right }
            if matches!(op, BinOp::And | BinOp::WordAnd) && both_negations(left, right) =>
        {
            // De Morgan reverse: !a && !b → !(a || b) (if shorter).
            let (a, b) = (unwrap_not(left), unwrap_not(right));
            let dual = if *op == BinOp::And {
                BinOp::Or
            } else {
                BinOp::WordOr
            };
            let combined = negate(ExprNode::Binary {
                op: dual,
                left: Box::new(shrink_node(a)),
                right: Box::new(shrink_node(b)),
            });
            pick_shorter(combined, node)
        }
        ExprNode::Binary { op, left, right } => {
            let new_left = shrink_node(left);
            let new_right = shrink_node(right);
            ExprNode::Binary {
                op: *op,
                left: Box::new(new_left),
                right: Box::new(new_right),
            }
        }
        ExprNode::Unary { op, operand } => ExprNode::Unary {
            op: *op,
            operand: Box::new(shrink_node(operand)),
        },
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => ExprNode::Ternary {
            condition: Box::new(shrink_node(condition)),
            true_branch: Box::new(shrink_node(true_branch)),
            false_branch: Box::new(shrink_node(false_branch)),
        },
        other => other.clone(),
    }
}

/// Whether both operands are `!`-negations.
fn both_negations(left: &ExprNode, right: &ExprNode) -> bool {
    matches!(
        left,
        ExprNode::Unary {
            op: UnaryOp::Not,
            ..
        }
    ) && matches!(
        right,
        ExprNode::Unary {
            op: UnaryOp::Not,
            ..
        }
    )
}

/// The operand of a `!`-negation (caller guarantees the shape).
fn unwrap_not(node: &ExprNode) -> &ExprNode {
    match node {
        ExprNode::Unary {
            op: UnaryOp::Not,
            operand,
        } => operand,
        _ => node,
    }
}

/// Handle the `!`-prefixed shrink cases (double negation,
/// comparison inversion, De Morgan forward), falling back to a
/// generic operand recurse.
fn shrink_not(node: &ExprNode, operand: &ExprNode) -> ExprNode {
    // NB: `!!x → x` is deliberately NOT folded. It is only sound when the whole
    // expression is consumed as a boolean (`if {!!$x}` ≡ `if {$x}`); in a value
    // context or as a subexpression operand it changes the result, since `!!x`
    // yields the 0/1 boolean coercion while `x` yields x's value (tclsh:
    // `expr {!!5}` → 1, `expr {5}` → 5). The minifier processes Expr-role
    // arguments without knowing whether the result is consumed as a boolean, so
    // the fold is unsafe here. The De Morgan rewrite below preserves the 0/1
    // result for any operand values and remains unconditional; the
    // comparison-inversion rewrite preserves it only for the operators
    // `comparison_inversion` still offers — the ordered numeric four (`<`,
    // `<=`, `>`, `>=`) are excluded there because their identity fails on a
    // NaN operand and the minifier cannot rule one out.
    if let ExprNode::Binary { op, left, right } = operand {
        // Comparison inversion: !($a == $b) → $a != $b.
        if let Some(inv) = comparison_inversion(*op) {
            let inverted = ExprNode::Binary {
                op: inv,
                left: Box::new(shrink_node(left)),
                right: Box::new(shrink_node(right)),
            };
            return pick_shorter(inverted, node);
        }
        // De Morgan forward.
        if matches!(op, BinOp::And | BinOp::WordAnd | BinOp::Or | BinOp::WordOr) {
            let neg_l = negate(shrink_node(left));
            let neg_r = negate(shrink_node(right));
            let dual = match op {
                BinOp::And => BinOp::Or,
                BinOp::WordAnd => BinOp::WordOr,
                BinOp::Or => BinOp::And,
                _ => BinOp::WordAnd,
            };
            let demorgan = ExprNode::Binary {
                op: dual,
                left: Box::new(shrink_node(&neg_l)),
                right: Box::new(shrink_node(&neg_r)),
            };
            return pick_shorter(demorgan, node);
        }
    }
    // Generic recurse into the operand.
    negate(shrink_node(operand))
}

/// Tokenise an `expr` body, with a catch-all so no character is
/// dropped.
fn tokenise_expr(text: &str, env: MinifyEnv<'_>, nest_depth: u32) -> Vec<ExprTok> {
    let bytes = text.as_bytes();
    // Strings, commands and variable references are taken whole from the
    // expression lexer, so each ends exactly where the lexer ends it.
    let tokens = tcl_lexer::tokenise_expr_for_profile(text, env.dialect);
    let mut comments: HashMap<usize, usize> = tokens
        .iter()
        .filter(|token| token.kind == tcl_lexer::ExprTokenType::Comment)
        .map(|token| (token.start as usize, token.text.len()))
        .collect();
    let mut whole_operands: HashMap<usize, String> = tokens
        .into_iter()
        .filter(|token| {
            matches!(
                token.kind,
                tcl_lexer::ExprTokenType::String
                    | tcl_lexer::ExprTokenType::Variable
                    | tcl_lexer::ExprTokenType::Command
            )
        })
        .map(|token| (token.start as usize, token.text))
        .collect();
    let n = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let c = bytes[i];
        if matches!(c, b'{' | b'$' | b'"' | b'[')
            && let Some(literal) = whole_operands.remove(&i)
        {
            i += literal.len();
            let script = literal
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'));
            out.push(match script {
                Some(script) => {
                    ExprTok::Cmd(format!("[{}]", minify_body(script, env, nest_depth + 1)))
                }
                None => ExprTok::Other(literal),
            });
        } else if let Some(length) = comments.remove(&i) {
            i += length;
            out.push(ExprTok::Space);
        } else if c.is_ascii_whitespace() {
            while i < n && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push(ExprTok::Space);
        } else if let Some(line_end) = ["\\\n", "\\\r\n"]
            .into_iter()
            .find(|line_end| text[i..].starts_with(line_end))
        {
            i += line_end.len();
            out.push(ExprTok::Space);
        } else if c == b'$' {
            // The lexer read no reference here, so the `$` is text: keep the
            // word it was written against attached, so no space separates
            // them.
            let start = i;
            i += 1;
            while let Some(ch) = text[i..].chars().next()
                && (ch.is_alphanumeric() || ch == '_')
            {
                i += ch.len_utf8();
            }
            out.push(ExprTok::Other(text[start..i].to_owned()));
        } else if c.is_ascii_alphanumeric() || c == b'.' || c == b'_' {
            let start = i;
            while i < n
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            out.push(ExprTok::Other(text[start..i].to_owned()));
        } else if is_expr_op_byte(c) {
            let start = i;
            while i < n && is_expr_op_byte(bytes[i]) {
                i += 1;
            }
            out.push(ExprTok::Other(text[start..i].to_owned()));
        } else {
            // Catch-all single char (`(`, `)`, `,`, etc.).
            let ch_len = utf8_len(c);
            out.push(ExprTok::Other(text[i..i + ch_len].to_owned()));
            i += ch_len;
        }
    }
    out
}

/// Whether `b` is a byte that forms a symbolic `expr` operator.
fn is_expr_op_byte(b: u8) -> bool {
    matches!(
        b,
        b'+' | b'-'
            | b'*'
            | b'/'
            | b'%'
            | b'<'
            | b'>'
            | b'='
            | b'!'
            | b'&'
            | b'|'
            | b'^'
            | b'?'
            | b':'
            | b'~'
    )
}

/// Whether `tok` is a Tcl expr word-operator needing surrounding
/// whitespace (`eq`, `ne`, `in`, `ni`, the TIP 461 `lt`/`le`/`gt`/`ge`, the
/// iRules word operators, …).
///
/// Derived from `tcl_syntax::expr::operators`
/// rather than a hand-typed list, which would miss the word-form operators —
/// `lt`/`le`/`gt`/`ge` in particular. Not a confirmed corruption bug today
/// (the `is_word_token(prev) && is_word_token(cur)` branch at this
/// function's call site already independently forces the needed space for
/// every operand-adjacent case), but this function's own contract — "is
/// this a word operator" — was simply wrong for those spellings, and
/// relying on a second, unstated heuristic to paper over it is fragile.
fn is_word_op(tok: &str) -> bool {
    static OPS: std::sync::OnceLock<std::collections::HashSet<&'static str>> =
        std::sync::OnceLock::new();
    OPS.get_or_init(|| {
        tcl_syntax::expr::operators::ALL_BIN_OPS
            .iter()
            .map(|op| op.spec().spelling)
            .chain(
                tcl_syntax::expr::operators::ALL_UNARY_OPS
                    .iter()
                    .map(|op| op.spec().spelling),
            )
            .filter(|s| s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic))
            .collect()
    })
    .contains(tok)
}

/// Whether `tok` is a "word" (identifier / number / variable /
/// string / command-substitution).
fn is_word_token(tok: &str) -> bool {
    let Some(c) = tok.chars().next() else {
        return false;
    };
    c == '$' || c == '"' || c == '[' || c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn min(src: &str) -> String {
        let registry = CommandRegistry::build_default();
        minify_tcl(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            &registry,
        )
    }

    /// A `${…}` whose name is not a bare `$name` word may never shed its
    /// braces, whatever follows it: `${a{b}c}` reads the variable `a{b}c`,
    /// while `$a{b}c` reads `a` and appends the literal `{b}c`.
    ///
    /// Found while pinning the plumb above — minify dropped the braces
    /// because it only asked whether the *next* token would extend the
    /// reference, never whether the name itself could be written bare.
    #[test]
    fn a_non_bare_braced_name_keeps_its_braces() {
        let registry = CommandRegistry::build_default();
        for release in ["tcl9.0", "tcl8.6"] {
            let out = minify_tcl(
                "set {a b} 1\nputs ${a b}\n",
                tcl_registry::model::ingress::resolve_environment(release).analyser_profile(),
                &registry,
            );
            assert!(
                out.contains("${a b}"),
                "a name with a space must stay braced on {release}: {out}"
            );
        }
        // A plain name still sheds them.
        let out = minify_tcl(
            "set plain 1\nputs ${plain}\n",
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            &registry,
        );
        assert!(out.contains("$plain"), "{out}");
        assert!(!out.contains("${plain}"), "{out}");
    }

    /// The **plumb**: minify must take the `${…}` rule from the document's
    /// own dialect, not a constant. A quoted `"${a{b}c}"` may shed its
    /// quotes on 9.x (the whole word is one variable reference) but not on
    /// 8.x, where the reference stops at the first `}` and the residual `c}`
    /// is a bare brace.
    #[test]
    fn quote_stripping_follows_the_documents_dialect() {
        let registry = CommandRegistry::build_default();
        let src = "puts \"${a{b}c}\"\n";
        let nine = minify_tcl(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            &registry,
        );
        let eight = minify_tcl(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            &registry,
        );
        assert!(
            !nine.contains('"'),
            "9.x reads one reference, so the quotes may go: {nine}"
        );
        assert!(
            eight.contains('"'),
            "8.x leaves a bare `c}}`, so the quotes must stay: {eight}"
        );
    }

    /// Minify decides whether a quoted word may drop its
    /// quotes by checking for braces left over after `${…}` references are
    /// removed, so the removal must use the document's own `${…}` close
    /// rule.
    ///
    /// Oracle: `puts ${a{b}c}` prints `NINE` on tclsh 9.0.4 (the whole thing
    /// is one reference, so nothing brace-like remains) and `EIGHTc}` on
    /// 8.6.16 (the reference ends at the first `}` and the residual `c}`
    /// really is a bare brace).
    #[test]
    fn braced_var_stripping_follows_the_documents_release() {
        use tcl_dialect::BracedVarStyle;
        // 9.x: one reference, nothing left behind.
        assert_eq!(
            strip_braced_var_refs("${a{b}c}", BracedVarStyle::Tcl9Nesting),
            ""
        );
        // 8.x: the reference is `${a{b}`, so `c}` survives as a bare brace.
        assert_eq!(
            strip_braced_var_refs("${a{b}c}", BracedVarStyle::FirstClose),
            "c}"
        );
        // …which is exactly what decides whether the quotes may go.
        assert!(can_strip_quotes("${a{b}c}", BracedVarStyle::Tcl9Nesting));
        assert!(!can_strip_quotes("${a{b}c}", BracedVarStyle::FirstClose));
    }

    /// The `$var` reader behind constant folding and the live-name sweep
    /// splits the same bytes at the same release-dependent point.
    #[test]
    fn parse_var_ref_reads_braced_names_by_the_documents_release() {
        use tcl_dialect::BracedVarStyle;
        let text = "${a{b}c}";
        assert_eq!(
            parse_var_ref(
                text,
                0,
                (BracedVarStyle::Tcl9Nesting, tcl_dialect::VarSyntax::Tcl)
            ),
            (8, Some("a{b}c"))
        );
        assert_eq!(
            parse_var_ref(
                text,
                0,
                (BracedVarStyle::FirstClose, tcl_dialect::VarSyntax::Tcl)
            ),
            (6, Some("a{b"))
        );
        // An unterminated `${` yields no name under either rule.
        assert_eq!(
            parse_var_ref(
                "${abc",
                0,
                (BracedVarStyle::Tcl9Nesting, tcl_dialect::VarSyntax::Tcl)
            ),
            (1, None)
        );
    }

    /// `minify_body`'s recursive
    /// descent (shared with `render_command`, `reconstruct_arg`/
    /// `reconstruct_raw`, `minify_switch_case_list`, `minify_lambda_literal`,
    /// `compress_expr`/`tokenise_expr`) is capped at `MAX_MINIFY_DEPTH`
    /// (128), mirroring `formatting::engine`'s `MAX_FORMAT_DEPTH` and the
    /// same empirical crash-range reasoning documented there (this
    /// recursion's per-level shape is close enough not to warrant a
    /// separate calibration run). 2000 is comfortably past the cap; the
    /// assertion is that minifying returns at all, not what it returns.
    #[test]
    fn deeply_nested_if_survives_minify() {
        const DEPTH: usize = 2000;
        let mut src = String::new();
        for _ in 0..DEPTH {
            src.push_str("if {1} {\n");
        }
        src.push_str("set done 1\n");
        for _ in 0..DEPTH {
            src.push_str("}\n");
        }
        let _ = min(&src);
    }

    /// A moderately nested body (well under `MAX_MINIFY_DEPTH`) still
    /// minifies normally — the safety net must not fire on realistic
    /// nesting depths.
    #[test]
    fn moderately_nested_if_still_minifies() {
        let out = min("if {1} {\nif {2} {\nset x 1\n}\n}\n");
        assert!(out.contains("set x 1"), "{out:?}");
    }

    #[test]
    fn bare_dollar_in_quoted_string_not_brace_wrapped() {
        // Minifying a lone `$` inside a double-quoted string
        // must keep it literal, not emit `{$}`.
        let out = min("puts \"cost: $\"\n");
        assert!(out.contains("\"cost: $\""), "{out:?}");
        assert!(!out.contains("{$}"), "bare $ was brace-wrapped: {out:?}");
    }

    fn check(input: &str, expected: &str) {
        let got = min(input);
        assert_eq!(
            got, expected,
            "\ninput:    {input:?}\ngot:      {got:?}\nexpected: {expected:?}"
        );
    }

    #[test]
    fn strips_comments() {
        check("# a comment\nputs hi\n", "puts hi");
    }

    #[test]
    fn keeps_braces_when_next_token_extends_bare_word() {
        // A bare word `${a}jumps` must keep its braces — dropping
        // them yields `$ajumps`, reading a different variable.
        let out = min("set a 1\nputs ${a}jumps\n");
        assert!(
            out.contains("${a}jumps"),
            "bare-word ${{a}}jumps was unbraced unsafely:\n{out}"
        );
        assert!(
            !out.contains("$ajumps"),
            "unsafe unbrace produced $ajumps:\n{out}"
        );
    }

    #[test]
    fn keeps_braces_before_paren_in_quoted_word() {
        // `"${x}(k)"` must not become `"$x(k)"` (array element).
        let out = min("set x 1\nputs \"${x}(k)\"\n");
        assert!(
            out.contains("${x}(k)"),
            "`(` after ${{x}} must keep braces (array-element hazard):\n{out}"
        );
    }

    #[test]
    fn keeps_braces_before_namespace_separator() {
        // `${x}::y` unbraced reads variable `x::y`, not `$x` + literal `::y`.
        let out = min("set x 1\nputs \"${x}::y\"\n");
        assert!(
            out.contains("${x}::y"),
            "`::` after ${{x}} must keep braces:\n{out}"
        );
    }

    #[test]
    fn still_unbraces_when_safe() {
        // A following non-extending char (`.`) is safe to unbrace.
        let out = min("set a 1\nputs ${a}.txt\n");
        assert!(
            out.contains("$a.txt"),
            "safe unbrace did not happen:\n{out}"
        );
    }

    fn min_dialect(src: &str, dialect: &'static tcl_dialect::DialectProfile) -> String {
        let registry = CommandRegistry::build_default();
        minify_tcl(src, dialect, &registry)
    }

    fn min_compact(src: &str) -> String {
        let registry = CommandRegistry::build_default();
        minify_tcl_compact(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            false,
            &registry,
        )
        .0
    }

    fn min_compact_isolated(src: &str) -> String {
        let registry = CommandRegistry::build_default();
        minify_tcl_compact(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            true,
            &registry,
        )
        .0
    }

    #[test]
    fn compact_renames_proc_local_vars_and_params() {
        // Param `name`→`b`, local `message`→`a`.  The PROC name is a public
        // command identity: non-isolated compaction must keep
        // `greet` callable by external code.
        assert_eq!(
            min_compact(
                "proc greet {name} {\n    set message \"hi $name\"\n    return $message\n}\n"
            ),
            "proc greet {b} {set a \"hi $b\";return $a}",
        );
    }

    #[test]
    fn compact_isolated_renames_procs() {
        // Under `isolated` the caller asserts a closed world, so the proc
        // name may be compacted (definition + call sites in lock-step).
        assert_eq!(
            min_compact_isolated("proc greet {name} {\n    return $name\n}\nputs [greet world]\n"),
            "proc a {a} {return $a};puts [a world]",
        );
    }

    #[test]
    fn compact_isolated_keeps_procs_when_reflection_present() {
        // `info procs` reflects proc names (registry
        // REFLECTS_COMMAND_NAMES), so even `isolated` must keep them.
        // tclsh 9.0.4: renaming only the definition+call leaves
        // `info procs longprocedure` returning an empty list — an
        // observable change.
        let out = min_compact_isolated(
            "proc longprocedure {} {return ok}\nputs [info procs longprocedure]\nputs [longprocedure]\n",
        );
        assert!(out.contains("proc longprocedure {}"), "{out}");
        assert!(out.contains("info procs longprocedure"), "{out}");
    }

    #[test]
    fn compact_keeps_locals_when_info_locals_present() {
        // `info locals` reflects local variable names (registry
        // INTROSPECTS_BY_NAME), so the scope must not be renamed.
        // tclsh 9.0.4: the original prints `longvariable`; a compacted
        // `set a 1` would print `a`.
        let out = min_compact("proc f {} {\n    set longvariable 1\n    return [info locals]\n}\n");
        assert_eq!(out, "proc f {} {set longvariable 1;return [info locals]}");
    }

    #[test]
    fn compact_keeps_locals_when_info_exists_present() {
        // `info exists NAME` reads a variable by bare name; renaming the
        // `set` site but not the introspection flips the result 1 → 0.
        let out = min_compact("proc f {} {\n    set myvar 1\n    return [info exists myvar]\n}\n");
        assert_eq!(out, "proc f {} {set myvar 1;return [info exists myvar]}");
    }

    #[test]
    fn compact_renames_repeated_set_sites_in_lock_step() {
        // A re-definition (`set myvar 2`) is a bare-name reference site;
        // it must be renamed together with the declaration and the `$`
        // reads, or one variable silently splits into two and this
        // returns 1 instead of 2 after compaction.
        assert_eq!(
            min_compact("proc f {} {\n    set myvar 1\n    set myvar 2\n    return $myvar\n}\n"),
            "proc f {} {set a 1;set a 2;return $a}",
        );
    }

    #[test]
    fn compact_never_splits_unset_from_its_variable() {
        // Renaming only the `set` site would unset a different variable.
        let out = min_compact(
            "proc f {} {\n    set myvar 1\n    unset myvar\n    set other 2\n    return $other\n}\n",
        );
        assert_eq!(out, "proc f {} {set a 1;unset a;set b 2;return $b}");
    }

    #[test]
    fn compact_keeps_names_that_a_script_kept_as_data_can_link_3721() {
        let caller = "proc use {} {\n    set callervar 5\n    return [get callervar]\n}\n";
        for get in [
            "proc get n {set s {upvar 1 $n v; set v}; eval $s}",
            "proc get n {set s {uplevel 1 [list set $n]}; eval $s}",
            "proc get n {set s {::upvar 1 $n v; set v}; catch $s r; return $r}",
            "proc get n {foreach s {{upvar 1 $n v} {set v}} {set r [eval $s]}; return $r}",
        ] {
            let out = min_compact(&format!("{get}\n{caller}"));
            assert!(out.contains("set callervar 5"), "{out}");
        }
        // Data that nothing runs, or that reaches no caller, bars no rename.
        for get in [
            "proc get n {puts {see upvar}; return 1}",
            "proc get n {set s {puts $n}; eval $s}",
        ] {
            let out = min_compact(&format!("{get}\n{caller}"));
            assert!(!out.contains("set callervar 5"), "{out}");
        }
    }

    #[test]
    fn compact_upvar_blocks_all_scopes() {
        // `upvar` aliases a caller frame chosen at runtime (registry
        // ALIASES_CALLER_FRAME): any proc could be the caller, so no
        // scope may rename its locals while one exists.  tclsh 9.0.4:
        // renaming `callervar` in `use` breaks `get`'s upvar target.
        let out = min_compact(
            "proc get {} {\n    upvar 1 callervar m\n    return $m\n}\nproc use {} {\n    set callervar 5\n    return [get]\n}\n",
        );
        assert!(out.contains("set callervar 5"), "{out}");
    }

    #[test]
    fn compact_unseen_code_blocks_all_scopes() {
        // Code the analyser cannot see may run `uplevel 1 {set longname 2}`,
        // or add an execution trace that does, so it reaches a frame chosen at
        // runtime as `upvar` does. With `foo` defined in another file as
        // `uplevel 1 {set longname 2}`, tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5
        // and 9.1.0 return 2 from each `p` (the last with `foo` adding an
        // execution trace on `string` that does); the renamed `p` returned 1.
        for src in [
            "proc p {} {\n    set longname 1\n    foo\n    return $longname\n}\n",
            "proc p {c} {\n    set longname 1\n    $c\n    return $longname\n}\n",
            "proc p {} {\n    set longname 1\n    string length x\n    return $longname\n}\nfoo\nputs [p]\n",
        ] {
            let out = min_compact(src);
            assert!(out.contains("set longname 1"), "{out}");
        }
        let out = min_compact(
            "proc p {} {\n    set longname 1\n    string length x\n    return $longname\n}\nputs [p]\n",
        );
        assert!(!out.contains("longname"), "{out}");
    }

    #[test]
    fn compact_renames_param_name_not_other_defaults() {
        // Renaming param `x` must touch only its NAME, not a
        // literal `x` sitting in another param's default value. Here `{y x}`
        // gives `y` the default string `x`; that `x` must survive the `x`→…
        // rename, otherwise the proc's default silently changes.
        let out =
            min_compact("proc f {{alpha 1} {beta alpha}} {\n    return [list $alpha $beta]\n}\n");
        // The name `alpha` is renamed; `beta`'s default literal `alpha` is
        // left intact (it is the string value `alpha`, not the parameter).
        assert!(out.contains("{a 1}"), "alpha name renamed: {out:?}");
        assert!(out.contains("{b alpha}"), "beta default intact: {out:?}");
        assert!(
            !out.contains("{b a}"),
            "default must not be renamed: {out:?}"
        );
    }

    #[test]
    fn compact_renames_refs_inside_expr_and_command_subst() {
        // The `$value` ref lives inside `[expr {...}]`; it must be
        // renamed in lock-step with the param declaration (relies on
        // the analyser tracking expr/command-subst references).  Proc
        // names stay — public identities in the non-isolated tier.
        assert_eq!(
            min_compact(
                "proc helper {value} {\n    return [expr {$value * 2}]\n}\nproc main {} {\n    set result [helper 21]\n    puts $result\n}\n"
            ),
            "proc helper {a} {return [expr {$a*2}]};proc main {} {set a [helper 21];puts $a}",
        );
    }

    #[test]
    fn compact_returns_symbol_map() {
        let registry = CommandRegistry::build_default();
        // Non-isolated: variables compact, procs do not.
        let (_, sym) = minify_tcl_compact(
            "proc greet {name} {\n    return $name\n}\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            false,
            &registry,
        );
        assert!(sym.procs.is_empty(), "{:?}", sym.procs);
        assert!(
            sym.variables
                .values()
                .any(|m| m.get("name").map(String::as_str) == Some("a"))
        );
        // Isolated: the proc is renamed and reported.
        let (_, sym) = minify_tcl_compact(
            "proc greet {name} {\n    return $name\n}\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            true,
            &registry,
        );
        assert_eq!(sym.procs.get("greet").map(String::as_str), Some("a"));
    }

    #[test]
    fn compact_isolated_renames_global_vars() {
        let registry = CommandRegistry::build_default();
        let (out, _) = minify_tcl_compact(
            "set globalvar 1\nputs $globalvar\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            true,
            &registry,
        );
        assert_eq!(out, "set a 1;puts $a");
    }

    #[test]
    fn unminify_error_round_trips_via_symbol_map() {
        let registry = CommandRegistry::build_default();
        // Isolated so the proc is renamed too — the non-isolated tier keeps
        // proc names.
        let (_, sym) = minify_tcl_compact(
            "proc greet {name} {\n    return $name\n}\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            true,
            &registry,
        );
        // Procs win the bare-name reverse entry, so `a` -> `greet`.
        assert_eq!(
            unminify_error("can't read \"a\": no such variable", &sym),
            "can't read \"greet\": no such variable",
        );
        assert_eq!(
            unminify_error("invalid command name \"a\"", &sym),
            "invalid command name \"greet\"",
        );
    }

    #[test]
    fn remap_line_references_maps_proportionally() {
        let orig = "proc f {} {\n    set x 1\n    set y 2\n    set z 3\n}\n";
        let mini = "proc f {} {set x 1;set y 2;set z 3}";
        // min_commands = 3; line 2 -> proportional original line 3.
        assert_eq!(
            remap_line_references("error at line 2", mini, orig),
            "error at line 3 (minified line 2)",
        );
    }

    #[test]
    fn remap_line_references_procline_single_pass() {
        let orig = "proc f {} {\n    set x 1\n    set y 2\n    set z 3\n}\n";
        let mini = "proc f {} {set x 1;set y 2;set z 3}";
        // Single pass: line 3 -> 5.
        assert_eq!(
            remap_line_references("(procedure \"f\" line 3)", mini, orig),
            "(procedure \"f\" line 5, minified line 3)",
        );
    }

    #[test]
    fn unminify_error_parse_round_trip() {
        let mut sym = SymbolMap::default();
        sym.procs.insert("greet".to_owned(), "a".to_owned());
        let text = sym.format();
        let parsed = SymbolMap::parse(&text);
        assert_eq!(parsed.procs.get("greet").map(String::as_str), Some("a"));
        assert_eq!(
            unminify_error("calling $a now", &parsed),
            "calling $greet now"
        );
    }

    fn agg(src: &str) -> String {
        let registry = CommandRegistry::build_default();
        minify_tcl_aggressive(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            false,
            &registry,
        )
        .source
    }

    #[test]
    fn static_fold_folds_sccp_constant_interpolation() {
        let registry = CommandRegistry::build_default();
        // `$x` is a proven integer constant; fold `"n=$x"` -> `n=5`.
        let (out, count, map) = fold_static_substrings(
            "set x 5\nputs \"n=$x\"\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            &registry,
        );
        assert_eq!(out, "set x 5\nputs n=5\n");
        assert_eq!(count, 1);
        assert!(map.values().any(|v| v == "n=5"), "{map:?}");
    }

    /// The quoted word embeds a command substitution whose own
    /// argument is quoted. The shared close-quote scanner skips the whole
    /// `[…]`, so no edit is ever anchored on the inner `"b"` — a scanner
    /// stopping there would splice a replacement over `"a[string toupper "`
    /// and leave `b"] $x"` dangling.
    #[test]
    fn static_fold_keeps_a_quoted_command_substitution_well_formed() {
        let registry = CommandRegistry::build_default();
        let src = "set x 5\nputs \"a[string toupper \"b\"] $x\"\n";
        let (out, count, _) = fold_static_substrings(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            &registry,
        );
        assert_eq!(count, 0, "a command substitution is not SCCP-foldable");
        assert_eq!(out, src, "source must come back untouched, not truncated");
    }

    /// The multiline shape: the `]` sitting in a command-position comment
    /// inside the substitution is inert in C Tcl (verified against tclsh
    /// 8.6/9.0), so the quoted word runs to the final `"`.  A scanner that
    /// stopped at that `]` would report the quote opening the inner `"b"` as
    /// the closer, and any fold edge anchored there would splice over the
    /// middle of valid source.
    #[test]
    fn static_fold_keeps_a_commented_command_substitution_well_formed() {
        let registry = CommandRegistry::build_default();
        let src = "set x 5\nputs \"a[\n# ] comment\nset y \"b\"\n]c $x\"\n";
        let (out, count, _) = fold_static_substrings(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            &registry,
        );
        assert_eq!(count, 0, "a command substitution is not SCCP-foldable");
        assert_eq!(out, src, "source must come back untouched, not truncated");
    }

    #[test]
    fn static_fold_skips_non_constant() {
        let registry = CommandRegistry::build_default();
        // `[HTTP::uri]` is dynamic — nothing folds.
        let (out, count, _) = fold_static_substrings(
            "set u [HTTP::uri]\nputs \"got $u\"\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            &registry,
        );
        assert_eq!(count, 0);
        assert!(out.contains("$u"));
    }

    #[test]
    fn aggressive_aliases_repeated_commands() {
        assert_eq!(
            agg("mylongcommand a\nmylongcommand b\nmylongcommand c\n"),
            "set a mylongcommand;$a a;$a b;$a c",
        );
    }

    #[test]
    fn aggressive_aliases_repeated_arguments() {
        assert_eq!(
            agg("foo --somelongflag\nbar --somelongflag\nbaz --somelongflag\n"),
            "set a --somelongflag;foo $a;bar $a;baz $a",
        );
    }

    #[test]
    fn aggressive_aliases_string_substrings() {
        assert_eq!(
            agg("puts \"the quick brown fox jumps\"\nputs \"the quick brown fox runs\"\n"),
            "set a {the quick brown fox };puts ${a}jumps;puts ${a}runs",
        );
    }

    #[test]
    fn aggressive_aliases_avoid_compacted_local_collisions() {
        // #2627: C Tcl 8.6.18 and 9.0.4 report `can't read "b": no such
        // variable` for a bare alias in this proc. `$::amcy9` reads the preamble
        // value and dispatches all four calls with the compacted argument.
        // `mymuchlongercommand` is the script's own: one the analyser cannot see would
        // keep `request` from compacting at all.
        assert_eq!(
            agg(
                "proc mymuchlongercommand {x} {return $x}\nproc handler {request} {\n    mymuchlongercommand $request\n    mymuchlongercommand $request\n    mymuchlongercommand $request\n    mymuchlongercommand $request\n}\n"
            ),
            "set ::amcy9 mymuchlongercommand;proc mymuchlongercommand {x} {return $x};proc handler {a} {$::amcy9 $a;$::amcy9 $a;$::amcy9 $a;$::amcy9 $a}",
        );
    }

    #[test]
    fn aggressive_aliases_avoid_live_variable_names() {
        // The alias generator must not claim a name the
        // script reads through a name-taking command (`[set a]` has no
        // `$a` spelling anywhere).  tclsh 9.0.4: with `a` pre-set to
        // SENTINEL, an alias preamble `set a mylongcmd` changes what
        // `[set a]` returns.
        let out = agg("mylongcmd x\nmylongcmd y\nmylongcmd z\nputs [set a]\n");
        assert!(
            !out.contains("set a mylongcmd"),
            "alias clobbered live variable `a`: {out}"
        );
        assert!(out.contains("puts [set a]"), "{out}");
    }

    #[test]
    fn aggressive_runs_optimise_compact_minify() {
        let registry = CommandRegistry::build_default();
        let src = "proc greet {name} {\n    set message \"hi $name\"\n    return $message\n}\n";
        let res = minify_tcl_aggressive(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            false,
            &registry,
        );
        // With no applicable optimisations this equals the compact tier
        // (proc name preserved — public identity).
        assert_eq!(res.source, "proc greet {b} {set a \"hi $b\";return $a}");
        assert_eq!(res.original_length, src.len());
        assert_eq!(res.minified_length(), res.source.len());
        assert!(res.savings_pct() > 0.0);
    }

    #[test]
    fn compact_two_namespace_same_proc_name_is_deterministic_and_intact() {
        // Two namespaces define a `dup` proc.  `::a::dup` has a local
        // (`collidevar`) whose name equals `::b::dup`'s *parameter*.  Keying the
        // proc by simple name matched whichever `dup` came first in `HashMap`
        // order, so `rename_params_in_list` was handed the wrong declaration's
        // parameter region — renaming one proc's `$use` sites while leaving its
        // definition (or the colliding local) under the other proc's name.  The
        // corruption surfaced non-deterministically, so drive it many times and
        // require every run to produce the same intact output.
        let registry = CommandRegistry::build_default();
        let src = "namespace eval a {\n    proc dup {arg} { set collidevar [expr {$arg + 1}]; return $collidevar }\n}\nnamespace eval b {\n    proc dup {collidevar} { return $collidevar }\n}\n";
        // `namespace ev` is the aggressive tier's keyword abbreviation:
        // `ev` is the minimal unique prefix of `eval` in the
        // `namespace` table.  tclsh-proof (8.6.16): `namespace ev a { proc
        // dup {x} { return $x } }` then `a::dup 7` -> 7.
        let expected = "namespace ev a {proc dup {a} {set b [expr {$a+1}];return $b}};namespace ev b {proc dup {a} {return $a}}";
        for _ in 0..32 {
            let res = minify_tcl_aggressive(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                false,
                &registry,
            );
            assert_eq!(res.source, expected, "collision corrupted the output");
        }
    }

    #[test]
    fn compact_never_renames_array_members() {
        // Array member names are Tcl DATA, not private symbols: `array
        // get` / `array names` / traces / serialisation observe them, so
        // no tier may rename them.  tclsh 9.0.4: the original prints
        // `longmember 1`, so a compaction that renames the key prints `a 1`
        // instead.
        let out = min_compact(
            "proc f {} {\n    set arr(longmember) 1\n    return [array get arr]\n}\nputs [f]\n",
        );
        assert!(out.contains("arr(longmember)"), "{out}");
        // And even in isolated mode — observability does not depend on
        // the closed-world assertion.
        let out = min_compact_isolated(
            "proc f {} {\n    set arr(longmember) 1\n    return [array get arr]\n}\nputs [f]\n",
        );
        assert!(out.contains("arr(longmember)"), "{out}");
    }

    #[test]
    fn compact_symbol_map_has_no_array_member_section() {
        let registry = CommandRegistry::build_default();
        let (_, sym) = minify_tcl_compact(
            "proc f {} {\n    set config(database) 1\n    puts $config(database)\n}\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            false,
            &registry,
        );
        assert!(!sym.format().contains("Array members"), "{}", sym.format());
    }

    #[test]
    fn compact_non_isolated_keeps_global_vars() {
        assert_eq!(
            min_compact("set globalvar 1\nputs $globalvar\n"),
            "set globalvar 1;puts $globalvar"
        );
    }

    #[test]
    fn default_tier_never_introduces_variables() {
        // Template deduplication would emit a `set a {…}` preamble +
        // `[subst $a]` — a real variable write that clobbers any live `a`
        // (tclsh 9.0.4: `puts [set a]` then stops printing the pre-existing
        // value), fires traces, and changes `info vars`.  The default tier
        // must stay frame-transparent: no `set`, no `subst`, strings
        // verbatim.
        check(
            "puts \"value is $longvariablename here\"\nputs \"value is $longvariablename here\"\nputs [set a]\n",
            "puts \"value is $longvariablename here\";puts \"value is $longvariablename here\";puts [set a]",
        );
    }

    #[test]
    fn abbreviates_ensemble_subcommand_in_irules() {
        assert_eq!(
            min_dialect("string length $x\n", tcl_dialect::DialectProfile::irules()),
            "string le $x"
        );
        // `info e` would also prefix `info errorstack` (Tcl 8.6+) — reading
        // the abbreviation from `info`'s own registry table (rather than a
        // hand-kept copy that only knew of `exists`) surfaces that and picks
        // the shortest spelling actually safe against the whole table:
        // `ex`, not the old table's `e`.
        assert_eq!(
            min_dialect("info exists $x\n", tcl_dialect::DialectProfile::irules()),
            "info ex $x"
        );
    }

    #[test]
    fn no_subcommand_abbreviation_in_plain_tcl() {
        assert_eq!(
            min_dialect(
                "string length $x\n",
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
            ),
            "string length $x"
        );
    }

    #[test]
    fn expr_comparison_inversion() {
        check("if {!($a == $b)} {puts x}\n", "if {$a!=$b} {puts x}");
        check("if {!($a != $b)} {puts x}\n", "if {$a==$b} {puts x}");
    }

    /// `!($a < $b)` is not `$a >= $b` when an operand may be NaN
    /// (`expr {!(NaN < 1)}` is 1, `expr {NaN >= 1}` is 0). The minifier rewrites
    /// source text with no type information, so it can never prove an operand
    /// NaN-free and must leave the ordered four alone — the parenthesised form
    /// survives verbatim even though inverting would be shorter.
    #[test]
    fn expr_ordered_comparison_inversion_is_declined() {
        check("if {!($a < $b)} {puts x}\n", "if {!($a<$b)} {puts x}");
        check("if {!($a <= $b)} {puts x}\n", "if {!($a<=$b)} {puts x}");
        check("if {!($a > $b)} {puts x}\n", "if {!($a>$b)} {puts x}");
        check("if {!($a >= $b)} {puts x}\n", "if {!($a>=$b)} {puts x}");
    }

    /// The string and membership operators never compare numerically, so no NaN
    /// rule reaches them and their inversions remain available.
    #[test]
    fn expr_string_and_membership_inversion_still_applies() {
        check(
            "if {!($a eq \"x\")} {puts x}\n",
            "if {$a ne \"x\"} {puts x}",
        );
        check(
            "if {!($a ne \"x\")} {puts x}\n",
            "if {$a eq \"x\"} {puts x}",
        );
        check("if {!($a in $b)} {puts x}\n", "if {$a ni $b} {puts x}");
        check("if {!($a ni $b)} {puts x}\n", "if {$a in $b} {puts x}");
    }

    #[test]
    fn expr_de_morgan_forward() {
        check("if {!($a && $b)} {puts x}\n", "if {!$a||!$b} {puts x}");
    }

    #[test]
    fn expr_de_morgan_reverse() {
        check("if {!$a || !$b} {puts x}\n", "if {!$a||!$b} {puts x}");
    }

    #[test]
    fn expr_double_negation_not_folded() {
        // `!!x → x` is unsound outside a top-level boolean condition (it drops
        // the 0/1 coercion), and the minifier can't tell the context apart, so
        // `!!$x` is left intact rather than risk changing a value-context result.
        check("if {!!$x} {puts x}\n", "if {!!$x} {puts x}");
    }

    #[test]
    fn expr_no_change_when_already_minimal() {
        check("if {$a < $b} {puts x}\n", "if {$a<$b} {puts x}");
    }

    #[test]
    fn expr_shrink_nested_in_command_subst() {
        check(
            "set y [expr {!($a==1 && $b==2)}]\n",
            "set y [expr {$a!=1||$b!=2}]",
        );
    }

    #[test]
    fn collapses_commands_to_semicolons() {
        check("set x 1\nset y 2\n", "set x 1;set y 2");
    }

    #[test]
    fn collapses_intra_command_whitespace() {
        check("set    x     1\n", "set x 1");
    }

    #[test]
    fn recurses_into_proc_body() {
        check(
            "proc f {} {\n    # c\n    set x 1\n}\n",
            "proc f {} {set x 1}",
        );
    }

    #[test]
    fn recurses_into_command_substitution() {
        check("set y [ expr {1 + 2} ]\n", "set y [expr {1+2}]");
    }

    #[test]
    fn strips_redundant_quotes() {
        check("puts \"hello\"\n", "puts hello");
    }

    #[test]
    fn keeps_quotes_when_needed() {
        check("puts \"hello world\"\n", "puts \"hello world\"");
    }

    #[test]
    fn compresses_expr_whitespace() {
        check("if {$a == 1} {\n    puts hi\n}\n", "if {$a==1} {puts hi}");
    }

    #[test]
    fn keeps_word_operator_spacing() {
        check(
            "if {$a eq $b} {\n    puts hi\n}\n",
            "if {$a eq $b} {puts hi}",
        );
    }

    /// `is_word_op` recognises the TIP 461 comparisons as well as
    /// `eq`/`ne`/`in`/`ni`, so a `lt` does not depend on the separate
    /// `is_word_token(prev) && is_word_token(cur)` heuristic to keep its
    /// surrounding whitespace.  This pins that spacing.
    #[test]
    fn keeps_tip461_word_operator_spacing() {
        check(
            "if {$a lt $b} {\n    puts hi\n}\n",
            "if {$a lt $b} {puts hi}",
        );
    }

    #[test]
    fn minifies_switch_case_bodies() {
        check(
            "switch $x {\n    a {\n        puts 1\n    }\n    b {\n        puts 2\n    }\n}\n",
            "switch $x {a {puts 1} b {puts 2}}",
        );
    }

    #[test]
    fn switch_fallthrough_preserved() {
        check(
            "switch $x {\n    a -\n    b {\n        puts 2\n    }\n}\n",
            "switch $x {a - b {puts 2}}",
        );
    }

    #[test]
    fn switch_hash_pattern_is_not_a_comment() {
        // A braced case list is a Tcl LIST, so `#` is an ordinary pattern
        // there, never a comment.  tclsh 9.0.4: `switch # { # {puts matched}
        // default {puts default} }` prints `matched`, so a minifier that
        // drops the `#` arm changes the output to `default`.
        check(
            "switch # {\n    # {puts matched}\n    default {puts default}\n}\n",
            "switch # {# {puts matched} default {puts default}}",
        );
    }

    #[test]
    fn switch_hash_prefixed_pattern_and_semicolon_pattern_survive() {
        // `#foo` and `;` are ordinary list elements too.
        check(
            "switch $x {\n    #foo {puts a}\n    {;} {puts b}\n    default {puts c}\n}\n",
            "switch $x {#foo {puts a} {;} {puts b} default {puts c}}",
        );
    }

    #[test]
    fn switch_backslash_escaped_pattern_survives_verbatim() {
        // A bare element with backslash escapes (`a\ b` — one pattern
        // word containing a space) must be re-emitted exactly as
        // written, not decoded or re-quoted.
        check(
            "switch $x {\n    a\\ b {puts one}\n    default {puts two}\n}\n",
            "switch $x {a\\ b {puts one} default {puts two}}",
        );
    }

    #[test]
    fn switch_odd_length_case_list_preserved_verbatim() {
        // An odd-length list is a runtime error ("extra switch pattern
        // with no body") whose message quotes the original text — the
        // minifier must not restructure it.
        check(
            "switch $x {\n    a {puts 1}\n    b\n}\n",
            "switch $x {\n    a {puts 1}\n    b\n}",
        );
    }

    #[test]
    fn switch_dynamic_case_list_not_treated_as_case_list() {
        // A non-braced final arg (`$cases`) is not the braced clause-list
        // form; nothing to recurse into.
        check("switch $x $cases\n", "switch $x $cases");
    }

    #[test]
    fn renamed_switch_lookalike_user_command_untouched() {
        // A same-named USER command in a namespace (`::my::switch`) is not
        // the registry `switch`; its braced arg is not a case list.  The
        // registry lookup is by resolved head, so the qualified spelling
        // does not match and the argument body is left as an opaque word.
        let out = min("my::switch x {\n    # {puts matched}\n}\n");
        assert!(out.contains("# {puts matched}"), "{out}");
    }

    #[test]
    fn switch_braced_and_quoted_multiword_patterns_keep_delimiters() {
        // A braced `{a b}` / quoted `"c d"` pattern must keep its
        // delimiters so the case list stays balanced and re-parses as one word
        // per pattern.  Dropping the quotes turned `"c d"` into two bare words.
        check(
            "switch $x {\n  {a b} { puts one }\n  \"c d\" { puts two }\n  default { puts def }\n}\n",
            "switch $x {{a b} {puts one} \"c d\" {puts two} default {puts def}}",
        );
    }

    #[test]
    fn nested_body_recursion() {
        check(
            "proc f {} {\n    if {$x} {\n        set y 1\n    }\n}\n",
            "proc f {} {if {$x} {set y 1}}",
        );
    }

    #[test]
    fn empty_source_minifies_to_empty() {
        check("\n\n# only a comment\n", "");
    }

    /// `apply`'s lambda-literal argument (`ArgRole::LambdaLiteral`,
    /// not `Body`) must have its real body element minified — not the whole
    /// `{argList} {body}` blob re-segmented as one script (which misreads
    /// the parameter word as a command name and never reaches the real
    /// body, leaving comments / extra whitespace inside it untouched). The
    /// parameter-list element itself stays verbatim, matching how a plain
    /// `proc` parameter list is never specially minified either.
    #[test]
    fn apply_lambda_body_minifies() {
        check(
            "apply {dir {\n    # a comment\n    puts    $dir\n}} /tmp\n",
            "apply {dir {puts $dir}} /tmp",
        );
    }

    /// A bare body element's backslash
    /// escape must be decoded before minification, not pasted through raw —
    /// `puts\ hi`'s real runtime body is the two-word command `puts hi`, and
    /// the minified output must preserve that (not keep the backslash, which
    /// would change what `apply` actually runs).
    #[test]
    fn apply_lambda_body_with_backslash_escape_decodes() {
        check(r"apply {{} puts\ hi}", "apply {{} {puts hi}}");
    }

    /// A multi-word parameter list is itself a *nested* list element
    /// (`{x y}`) — reassembling it without its own braces would collapse it
    /// into separate top-level elements and corrupt the lambda's arity.
    #[test]
    fn apply_lambda_multi_word_param_list_keeps_its_braces() {
        check(
            "apply {{x y} {\n    return [expr {$x + $y}]\n}} 1 2",
            "apply {{x y} {return [expr {$x+$y}]}} 1 2",
        );
    }

    // Keyword abbreviations.
    //
    // tclsh ground truth (8.6.16): `string le abc` → `3`, `string eq a a` → `1`,
    // `lsearch -noc {A b} a` → `0`; `string l abc` → `unknown or ambiguous
    // subcommand "l"`, so an ambiguous prefix must never be emitted.
    mod abbreviations {
        use super::*;

        fn aggressive(src: &str) -> String {
            let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
            minify_tcl_aggressive(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                false,
                registry,
            )
            .source
        }

        fn aggressive_no_abbrev(src: &str) -> String {
            let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
            minify_tcl_aggressive_with(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                false,
                registry,
                false,
            )
            .source
        }

        #[test]
        fn subcommand_words_shorten_to_their_minimal_unique_prefix() {
            let out = aggressive("puts [string length $x]\n");
            assert!(out.contains("string le "), "{out}");
            assert!(!out.contains("string length"), "{out}");
        }

        // tclsh-proof (8.6.16): `string equal -n ABC abc` -> 1 -- `-n` is the
        // minimal unique prefix in `string equal`'s two-option table
        // (`-nocase`, `-length`).
        #[test]
        fn option_words_shorten_too() {
            let out = aggressive("puts [string equal -nocase $a $b]\n");
            assert!(out.contains("-n "), "{out}");
            assert!(!out.contains("-nocase"), "{out}");
        }

        #[test]
        fn the_emitter_can_be_turned_off() {
            let out = aggressive_no_abbrev("puts [string length $x]\n");
            assert!(out.contains("string length"), "{out}");
        }

        #[test]
        fn a_keyword_with_no_shorter_unique_spelling_is_left_alone() {
            // `trim` is a proper prefix of `trimleft`/`trimright`, so it can only
            // be written in full.
            let out = aggressive("puts [string trim $x]\n");
            assert!(out.contains("string trim"), "{out}");
        }

        #[test]
        fn dynamic_and_expanded_words_are_never_abbreviated() {
            for src in ["puts [string $sub $x]\n", "puts [string {*}$words $x]\n"] {
                let out = aggressive(src);
                assert!(!out.contains("string le"), "{src} -> {out}");
            }
        }

        #[test]
        fn command_names_are_never_abbreviated() {
            // Tcl does not prefix-match command names.
            let out = aggressive("puts hello\n");
            assert!(out.contains("puts"), "{out}");
            assert!(!out.contains("put "), "{out}");
        }

        #[test]
        fn a_boolean_value_definition_keeps_its_bytes() {
            // `set flag true` is a value-definition site: `$flag` may later meet
            // `eq "true"`, so `t` and `true` are not interchangeable.
            let out = aggressive("set flag true\nputs $flag\n");
            assert!(out.contains("true"), "{out}");
        }

        #[test]
        fn a_prefix_a_later_release_makes_ambiguous_is_not_emitted_for_an_older_target() {
            // `string compare` is `co` in 8.5 but `string cat` (8.6.2) collides
            // at `c`; the emitter checks every later core-Tcl table, so whatever
            // it emits must still resolve to `compare` under 9.0.
            let registry = tcl_registry::model::ingress::static_context_for("tcl8.5").commands();
            let out = minify_tcl_aggressive(
                "puts [string compare $a $b]\n",
                tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile(),
                false,
                registry,
            )
            .source;
            let emitted = out.split_whitespace().find(|w| "compare".starts_with(*w));
            if let Some(word) = emitted {
                let t90 = tcl_registry::model::ingress::static_context_for("tcl9.0")
                    .commands()
                    .get("string")
                    .expect("string in 9.0")
                    .subcommand_table(None, None, None);
                assert_eq!(
                    t90.resolve(word).unique(),
                    Some("compare"),
                    "emitted {word:?} is not `compare` under Tcl 9.0: {out}"
                );
            }
        }
    }

    /// Minification must resolve a command head's *effective
    /// identity*, not its written spelling.
    ///
    /// A body-role argument is re-minified as the script it is (comments
    /// stripped, whitespace collapsed); an unrecognised command's braced word
    /// is emitted verbatim.  That difference is the witness.
    ///
    /// tclsh oracle (8.6.16 and 9.0.4, byte-identical): `interp alias {} maybe
    /// {} if` makes `maybe` run `if`; `rename if maybe` moves it and leaves
    /// `if` gone; a top-level `proc if …` takes the name over.
    fn body_was_minified(src: &str) -> bool {
        !min(src).contains("# c")
    }

    const BODY_CALL: &str = " {$x} {\n    # c\n    puts a\n}\n";

    #[test]
    fn minify_follows_an_aliased_body_command() {
        assert!(body_was_minified(&format!(
            "interp alias {{}} maybe {{}} if\nmaybe{BODY_CALL}"
        )));
        // The `::`-qualified spelling of the alias classifies alike.
        assert!(body_was_minified(&format!(
            "interp alias {{}} maybe {{}} if\n::maybe{BODY_CALL}"
        )));
        // Guard: an unbound `maybe` has no body argument to descend into.
        assert!(!body_was_minified(&format!("set y 1\nmaybe{BODY_CALL}")));
    }

    #[test]
    fn minify_follows_a_renamed_body_command() {
        assert!(body_was_minified(&format!(
            "rename if maybe\nmaybe{BODY_CALL}"
        )));
        assert!(
            !body_was_minified(&format!("rename if maybe\nif{BODY_CALL}")),
            "a renamed-away `if` must not keep the built-in's body grammar"
        );
    }

    #[test]
    fn minify_abstains_for_a_builtin_shadowed_by_a_user_proc() {
        assert!(
            !body_was_minified(&format!("proc if {{c b}} {{return 1}}\nif{BODY_CALL}")),
            "a user `proc if` takes the name over; its braced word is opaque data"
        );
        // Guard: the unshadowed built-in still descends.
        assert!(body_was_minified(&format!("set y 1\nif{BODY_CALL}")));
    }

    #[test]
    fn minify_abstains_for_a_dynamic_binding() {
        assert!(
            !body_was_minified(&format!("rename $old maybe\nmaybe{BODY_CALL}")),
            "a dynamic rename must not give `maybe` a body grammar"
        );
        assert!(
            body_was_minified(&format!("rename $old maybe\nif{BODY_CALL}")),
            "a dynamic rename must not take `if`'s body grammar away either"
        );
    }

    /// The aggressive tier's keyword-abbreviation phase reads the resolved
    /// head too: the subcommand table it shortens against belongs to the
    /// command the head *is*.
    #[test]
    fn keyword_abbreviation_follows_an_aliased_head() {
        let registry = CommandRegistry::build_default();
        let aliased = minify_tcl_aggressive(
            "interp alias {} str {} string\nstr toupper $::env(HOME)\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            true,
            &registry,
        );
        assert!(
            aliased.source.contains("str tou "),
            "an alias of `string` must abbreviate against `string`'s subcommand \
             table; got {:?}",
            aliased.source
        );
        // Guard: an unbound `str` has no subcommand table, so `toupper` is
        // ordinary data and must survive untouched.
        let unbound = minify_tcl_aggressive(
            "set y 1\nstr toupper $::env(HOME)\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            true,
            &registry,
        );
        assert!(
            unbound.source.contains("str toupper"),
            "{:?}",
            unbound.source
        );
    }

    /// The aggressive tier's rename-*barrier* scan reads the resolved head:
    /// `upvar`'s "aliases the caller's frame" trait bars local-name compaction
    /// in every scope, and that trait belongs to the command a head *is*.
    ///
    /// A head that names code the analyser cannot see bars every scope too.
    ///
    /// The witness is whether `set local 1` survives: barred, the local keeps
    /// its name; unbarred, it compacts to a single letter.
    #[test]
    fn rename_barriers_follow_the_resolved_head() {
        const UPVAR_BODY: &str =
            "proc p {v} {\n    set local 1\n    upvar 1 $v alias\n    return $local\n}\n";
        const PEEK_BODY: &str =
            "proc p {v} {\n    set local 1\n    peek 1 $v alias\n    return $local\n}\n";
        let registry = CommandRegistry::build_default();
        let minify = |src: &str| {
            minify_tcl_aggressive(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                true,
                &registry,
            )
            .source
        };
        let barred = |src: &str| minify(src).contains("set local 1");

        // Baseline: the built-in bars compaction.
        assert!(barred(&format!("set y 1\n{UPVAR_BODY}")));

        // A user `proc upvar` takes the name over, so the built-in's trait no
        // longer applies and the local compacts.
        assert!(
            !barred(&format!("proc upvar {{a b c}} {{return 1}}\n{UPVAR_BODY}")),
            "a shadowed `upvar` must not keep barring compaction"
        );
        // Renamed away, the name no longer bars as `upvar`, but a call to it
        // dispatches to `unknown`, code the analyser cannot see, which bars
        // every scope as `uplevel` does: with `proc unknown args {uplevel 1
        // {set local 2}}` defined elsewhere, tclsh 8.4.20 to 9.1.0 return 2
        // from `p`, and returned 1 once `local` was renamed.
        assert!(
            barred(&format!("rename upvar peek\n{UPVAR_BODY}")),
            "a renamed-away `upvar` runs code the analyser cannot see"
        );
        // An alias of `upvar` bars exactly as `upvar` does.
        assert!(barred(&format!(
            "interp alias {{}} peek {{}} upvar\n{PEEK_BODY}"
        )));
        // A dynamic rename proves nothing about either name, so `peek` may
        // be any command: with `$old` a procedure that runs `uplevel 1 {set
        // local 2}`, tclsh 8.4.20 to 9.1.0 return 2 from `p`, and returned 1
        // once `local` was renamed.
        assert!(
            barred(&format!("rename $old peek\n{PEEK_BODY}")),
            "after a dynamic rename `peek` may be code the analyser cannot see"
        );
        assert!(
            barred(&format!("rename $old peek\n{UPVAR_BODY}")),
            "a dynamic rename must not take `upvar`'s barrier away either"
        );
    }

    /// `$a::b` names the one variable `a::b` (tclsh 8.4.20–9.1.0), so a
    /// short name `a` inside it is not a minified reference to translate.
    #[test]
    fn unminify_error_reads_a_qualified_name_whole() {
        let mut sym = SymbolMap::default();
        sym.procs.insert("greet".to_owned(), "a".to_owned());
        assert_eq!(unminify_error("bad $a::b", &sym), "bad $a::b");
        assert_eq!(unminify_error("bad $a:b", &sym), "bad $greet:b");
    }

    /// An array index is part of the reference: `$a(1 + 2)` reads the
    /// element `1 + 2` (tclsh 8.4.20–9.1.0), so stripping expression
    /// whitespace inside it would read a different element.
    #[test]
    fn expr_minify_keeps_an_array_index_verbatim() {
        let out = min("set a(1 + 2) 5\nputs [expr {$a(1 + 2) * 2}]\n");
        assert!(out.contains("$a(1 + 2)*2"), "{out}");
    }
}
