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

//! Regex-source tracking: find the def-site string literal(s) that flow into a
//! `regexp` / `regsub` pattern via a variable, so the semantic-token layer can
//! highlight the *originating* literal as a regex.
//!
//! Example — `set my_re ".*abc"; regexp $my_re $s` — the `.*abc` at the `set`
//! is the pattern's real text, and this module returns its source span so it
//! reads as a regex rather than a plain string.
//!
//! # How it works
//!
//! This is a dataflow query over an already-built [`CompilationUnit`] (the SSA
//! tier), using the exact reaching definition visible at the pattern word:
//!
//! 1. Walk every function's CFG statements in parallel with its SSA statements
//!    (keyed by [`BlockId`]), maintaining the in-scope SSA version of each
//!    variable (`entry_versions` + per-statement `uses`/`defs`, exactly as
//!    `minify::collect_folds_for_scope`).
//! 2. Record, per SSA value `(name, version)`:
//!    * the source span of the assigned **value word** for a literal
//!      assignment (`AssignConst` / `AssignValue`), and
//!    * the incoming versions of a φ (control-flow merge), so a conditionally
//!      / re-assigned pattern resolves to *all* its reaching literals.
//! 3. Record every `regexp` / `regsub` call whose pattern argument is a bare
//!    `$var`, with the variable's SSA version at that use.
//! 4. For each such use, require every reaching definition to be a lexical
//!    source literal, then resolve its def-site spans (recursing through φs).
//!    This point-in-time proof remains valid when a callback-bearing command
//!    conservatively widens SCCP after its arguments have already substituted.
//!
//! The pattern grammar is version-invariant across Tcl 8.4–9.0, and `set` /
//! variable resolution are identical across versions, so this query needs no
//! dialect gating (the `dialect` argument only configures the segmenter that
//! recovers a value word's boundaries).
//!
//! # Scope
//!
//! The query covers every function the [`CompilationUnit`] lowers: the
//! top-level script, each `proc` body, each `TclOO` method / constructor /
//! destructor body (lowered to its own `FunctionUnit` under
//! [`CompilationUnit::methods`]), and each synthetic *body unit* — `apply`
//! lambda bodies and `namespace eval` blocks (under
//! [`CompilationUnit::body_units`]).  So a `set`/`regexp` flow is tracked inside
//! a method, a lambda, or a namespace-eval body exactly as inside a proc.

use std::collections::{HashMap, HashSet};

use tcl_cmd_core::regex::RegexFlags;
use tcl_dialect::{StringCharacterModel, TclVersion};
use tcl_lexer::{LexerConfig, Span, TokenType};
use tcl_regex::{CompileError, SyntaxFacts, cmd_core::AreEngine};
use tcl_registry::CommandRegistry;
use tcl_registry::patterns::PatternType;
use tcl_syntax::text::TclText;

use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use crate::ir::Statement;
use crate::segmenter::segment_commands_with_offset_and_config;
use crate::ssa::Version;
use crate::value_transfer::recorded_word_value;

/// The work an individual static inspection can spend on pattern syntax.
/// The runtime has its own budget and accepts longer patterns.
pub const MAX_INSPECT_BYTES: usize = 512;

/// Analyse a cooked literal in the same character units as its runtime.
pub(crate) fn inspect_literal_pattern(
    pattern: &str,
    version: TclVersion,
    flags: RegexFlags,
) -> Option<Result<SyntaxFacts, CompileError>> {
    (pattern.len() <= MAX_INSPECT_BYTES).then(|| {
        let units = TclText::from(pattern).index_units(version.string_character_model());
        AreEngine::inspect(&units, flags)
    })
}

/// The original source bytes that supply each cooked byte. Identity spans
/// need only a base offset. A Tcl escape may supply several cooked bytes,
/// all of which still point at the entire escape that produced them.
pub struct PatternSource {
    base: u32,
    origins: Option<Vec<Span>>,
}

impl PatternSource {
    /// Decode a literal Tcl word and retain the source of each cooked byte.
    #[must_use]
    pub fn from_literal_word(
        base: u32,
        raw: &str,
        braced: bool,
        config: LexerConfig,
    ) -> Option<(std::borrow::Cow<'_, str>, Self)> {
        let value = recorded_word_value(raw, braced, &config)?;
        let source = Self::at(base).project(raw, &value, braced, config)?;
        Some((value, source))
    }

    /// Project parser units in the cooked pattern to their original source.
    #[must_use]
    pub fn regex_span(
        &self,
        value: &str,
        model: StringCharacterModel,
        span: tcl_regex::Span,
    ) -> Option<Span> {
        self.span(regex_unit_bytes(value, model, span)?)
    }

    pub(crate) fn at(base: u32) -> Self {
        Self {
            base,
            origins: None,
        }
    }

    pub(crate) fn span(&self, bytes: std::ops::Range<usize>) -> Option<Span> {
        if bytes.is_empty() {
            return None;
        }
        if let Some(origins) = &self.origins {
            return Some(Span::new(
                origins.get(bytes.start)?.start(),
                origins.get(bytes.end - 1)?.end(),
            ));
        }
        Some(Span::new(
            self.base.checked_add(u32::try_from(bytes.start).ok()?)?,
            self.base.checked_add(u32::try_from(bytes.end).ok()?)?,
        ))
    }

    pub(crate) fn slice(&self, bytes: std::ops::Range<usize>) -> Option<Self> {
        let span = self.span(bytes.clone())?;
        Some(Self {
            base: span.start(),
            origins: self.origins.as_ref().map(|origins| origins[bytes].to_vec()),
        })
    }

    /// Compose two source transformations, for example Tcl word substitution
    /// followed by Tcl list element substitution in a switch clause.
    pub(crate) fn project(
        self,
        raw: &str,
        cooked: &str,
        braced: bool,
        config: LexerConfig,
    ) -> Option<Self> {
        if raw == cooked {
            return Some(self);
        }
        let mut origins = Vec::with_capacity(cooked.len());
        let mut start = 0;
        while let Some(ch) = raw.get(start..)?.chars().next() {
            let mut end = start + ch.len_utf8();
            let mut replacement = None;
            if ch == '\\' {
                if !braced {
                    end = tcl_lexer::backslash_escape_end_in(raw, start, config.escapes);
                    replacement = Some(tcl_lexer::backslash_subst_in(
                        &raw[start..end],
                        config.escapes,
                    ));
                } else if config.brace_backslash_newline.folds() {
                    if let Some(next) = tcl_lexer::backslash_continuation_end(raw.as_bytes(), start)
                    {
                        end = next;
                        replacement = Some(std::borrow::Cow::Borrowed(" "));
                    } else if let Some(next) = raw[end..].chars().next() {
                        end += next.len_utf8();
                    }
                }
            }
            let expected = replacement.as_deref().unwrap_or(&raw[start..end]);
            if !cooked.get(origins.len()..)?.starts_with(expected) {
                return None;
            }
            if replacement.is_some() {
                origins.extend(std::iter::repeat_n(self.span(start..end)?, expected.len()));
            } else {
                for byte in start..end {
                    origins.push(self.span(byte..byte + 1)?);
                }
            }
            start = end;
        }
        (origins.len() == cooked.len()).then_some(Self {
            base: self.base,
            origins: Some(origins),
        })
    }
}

/// Project a nonempty range in parser units to bytes in the cooked pattern.
#[must_use]
pub fn regex_unit_bytes(
    value: &str,
    model: StringCharacterModel,
    span: tcl_regex::Span,
) -> Option<std::ops::Range<usize>> {
    if span.start >= span.end {
        return None;
    }
    let mut units = 0;
    let mut start = None;
    for (byte, ch) in value.char_indices() {
        units += model.address_codepoint(u32::from(ch), &mut [0; 4]);
        if units > span.start {
            start.get_or_insert(byte);
        }
        if units >= span.end {
            return Some(start?..byte + ch.len_utf8());
        }
    }
    None
}

/// Source spans of the def-site value literals that feed a `regexp` / `regsub`
/// pattern through a variable whose reaching definitions are all lexical
/// string literals. Sorted by start, de-duplicated. Empty when the unit has no
/// such flow (the common case), so callers pay nothing extra.
#[must_use]
pub fn regex_source_literal_spans(
    source: &str,
    cu: &CompilationUnit,
    registry: &CommandRegistry,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut units: Vec<&FunctionUnit> =
        Vec::with_capacity(cu.procedures.len() + cu.methods.len() + cu.body_units.len() + 1);
    units.push(&cu.top_level);
    units.extend(cu.procedures.values());
    // `TclOO` method / constructor / destructor bodies are lowered to their own
    // `FunctionUnit`s (keyed `{class}::{method}`); walk them too so a
    // `set re "…"; regexp $re` inside a method tracks like one in a proc.
    units.extend(cu.methods.values());
    // Synthetic body units — `apply` lambda bodies and `namespace eval` blocks —
    // are lowered to their own fresh-frame `FunctionUnit`s (§ Scope). Walking
    // them lets a `set re "…"; regexp $re` *inside* a lambda or namespace-eval
    // body track its def-site literal the same way a proc body does.
    units.extend(cu.body_units.values());
    for fu in units {
        collect_in_function(source, fu, registry, dialect, &mut spans);
    }
    spans.sort_by_key(|s| (s.start(), s.end()));
    spans.dedup();
    spans
}

/// Per-function scan state.
#[derive(Default)]
struct Scan {
    /// `(name, version)` → absolute source span of the assigned value word,
    /// for a literal-assignment def.
    const_def_span: HashMap<(String, Version), Span>,
    /// Definitions whose assigned value is a source literal, used for the
    /// point-in-time fallback when a later callback barrier widens SCCP.
    literal_source_defs: HashSet<(String, Version)>,
    /// `(name, version)` → φ incoming versions (control-flow merge defs).
    phi_incoming: HashMap<(String, Version), Vec<Version>>,
    /// `(pattern-variable name, SSA version at the use)` for each `regexp` /
    /// `regsub` call whose pattern operand is a bare `$var`.
    regex_uses: Vec<(String, Version)>,
}

fn collect_in_function(
    source: &str,
    fu: &FunctionUnit,
    registry: &CommandRegistry,
    dialect: &'static tcl_dialect::DialectProfile,
    out: &mut Vec<Span>,
) {
    let mut scan = Scan::default();

    for (block_id, block) in &fu.cfg.blocks {
        let Some(ssa_block) = fu.ssa.blocks.get(block_id) else {
            continue;
        };
        if !fu.sccp.executable_blocks.contains(block_id) {
            continue;
        }
        // φ definitions at the block head.
        for phi in &ssa_block.phis {
            let key = (fu.ssa.var_name(phi.name).to_owned(), phi.version);
            let incoming: Vec<Version> = phi.incoming.values().copied().collect();
            scan.phi_incoming.entry(key).or_insert(incoming);
        }

        // Running name → version map, seeded from the block entry.
        let mut vars: HashMap<String, Version> = ssa_block
            .entry_versions
            .iter()
            .map(|(sym, ver)| (fu.ssa.var_name(*sym).to_owned(), *ver))
            .collect();

        for (stmt_idx, stmt) in block.statements.iter().enumerate() {
            let Some(ssa_stmt) = ssa_block.statements.get(stmt_idx) else {
                continue;
            };
            // Versions visible *at* this statement (uses resolve to their
            // reaching version, defs to the new version afterwards).
            let mut uses = vars.clone();
            for (sym, ver) in &ssa_stmt.uses {
                uses.insert(fu.ssa.var_name(*sym).to_owned(), *ver);
            }

            // A literal assignment records its value-word span, keyed by the
            // SSA version it defines.
            if is_literal_assignment(stmt)
                && let Some(vspan) = value_word_span(source, dialect, fu.abs_span(stmt.span()))
            {
                for (sym, ver) in &ssa_stmt.defs {
                    let key = (fu.ssa.var_name(*sym).to_owned(), *ver);
                    scan.const_def_span.entry(key.clone()).or_insert(vspan);
                    // `AssignValue` also covers a quoted or bare literal
                    // (`set re "x+"`, `set re x+`) when the word has no
                    // substitution.  Admit only that statically literal
                    // subset; `$x`, `[cmd]`, and compound words remain
                    // dynamic and must never become regex sources merely
                    // because SCCP happens to infer a string value.
                    if matches!(stmt, Statement::AssignConst { .. })
                        || value_word_is_static_literal(source, dialect, fu.abs_span(stmt.span()))
                    {
                        scan.literal_source_defs.insert(key);
                    }
                }
            }

            // A `regexp`/`regsub` call with a bare-`$var` pattern records the
            // variable and the version reaching this use.
            if let Some(var) =
                regex_pattern_var(stmt, registry, LexerConfig::for_profile(Some(dialect)))
                && let Some(&ver) = uses.get(&var)
            {
                scan.regex_uses.push((var, ver));
            }

            for (sym, ver) in &ssa_stmt.defs {
                vars.insert(fu.ssa.var_name(*sym).to_owned(), *ver);
            }
        }
    }

    // Resolve each pattern-variable use to its def-site literal span(s), gated
    // on every reaching definition being a source literal.
    for (name, use_ver) in &scan.regex_uses {
        let mut literal_proof = HashSet::new();
        // Source provenance is the final gate: a substituted/dynamic
        // `AssignValue` must not count as a literal even if SCCP has inferred
        // a string for it.
        if !all_reaching_defs_are_literals(&scan, name, *use_ver, &mut literal_proof) {
            continue;
        }
        let mut visited: HashSet<(String, Version)> = HashSet::new();
        resolve_def_spans(&scan, name, *use_ver, &mut visited, out);
    }
}

/// Whether every reaching definition of `(name, version)` is a source literal.
///
/// A same-invocation callback barrier conservatively widens SCCP after the
/// call, but Tcl substitutes the pattern word before entering the command and
/// before that callback can run. The SSA use version is therefore the exact
/// point-in-time proof needed here. Requiring every reaching definition to
/// have a literal source span preserves abstention at dynamic or mixed phis.
fn all_reaching_defs_are_literals(
    scan: &Scan,
    name: &str,
    version: Version,
    visited: &mut HashSet<(String, Version)>,
) -> bool {
    let key = (name.to_owned(), version);
    if !visited.insert(key.clone()) {
        // A cyclic phi needs a fixed-point proof, which this source-span query
        // deliberately does not attempt. Abstain rather than let the cycle
        // prove itself literal.
        return false;
    }
    // `visited` is a recursion *stack*, not a memo table.  A definition can
    // legitimately be shared by two arms of a diamond; leaving it marked
    // after the first arm would mistake that ordinary DAG sharing for a phi
    // cycle and reject an otherwise literal proof.  Keep the mark only while
    // this definition is on the active recursion path, so a genuine back-edge
    // still abstains above.
    let proven = if scan.literal_source_defs.contains(&key) {
        true
    } else {
        scan.phi_incoming.get(&key).is_some_and(|incoming| {
            !incoming.is_empty()
                && incoming
                    .iter()
                    .all(|&version| all_reaching_defs_are_literals(scan, name, version, visited))
        })
    };
    visited.remove(&key);
    proven
}

/// Push the def-site value spans reaching `(name, version)`, recursing through
/// φ merges.  `visited` guards against φ cycles (loops).
fn resolve_def_spans(
    scan: &Scan,
    name: &str,
    version: Version,
    visited: &mut HashSet<(String, Version)>,
    out: &mut Vec<Span>,
) {
    let key = (name.to_owned(), version);
    if !visited.insert(key.clone()) {
        return;
    }
    if let Some(span) = scan.const_def_span.get(&key) {
        out.push(*span);
        return;
    }
    if let Some(incoming) = scan.phi_incoming.get(&key) {
        for &inc in incoming {
            resolve_def_spans(scan, name, inc, visited, out);
        }
    }
}

/// True for a literal-assignment statement whose value word is a source
/// literal (`set VAR "…"` / `set VAR {…}` — `AssignConst`/`AssignValue`).
fn is_literal_assignment(stmt: &Statement) -> bool {
    matches!(
        stmt,
        Statement::AssignConst { .. } | Statement::AssignValue { .. }
    )
}

/// The absolute span of the *value word* of a typed assignment command that
/// begins at `stmt_span.start()`.
///
/// The value word's **start** is recovered by re-segmenting the statement span
/// (arg 2 of the assignment), but the segmenter's representative-token span clamps
/// off a quoted/braced word's closing delimiter (and the IR statement span can
/// itself stop before it), so the word's **end** is recomputed by matching the
/// opening delimiter in the source. The caller has already proved that the
/// registry selected assignment IR, so this helper reads that IR shape and
/// never creates a second table of command spellings. `None` when the source
/// command has no value word.
fn value_word_span(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    stmt_span: Span,
) -> Option<Span> {
    let start = stmt_span.start() as usize;
    let end = (stmt_span.end() as usize).min(source.len());
    let text = source.get(start..end.max(start))?;
    let seg = segment_commands_with_offset_and_config(
        text,
        u32::try_from(start).unwrap_or(0),
        tcl_lexer::LexerConfig::from_grammar(dialect.grammar),
    )
    .into_iter()
    .next()?;
    if seg.argv.len() < 3 {
        return None;
    }
    let word_start = seg.argv.get(2)?.span.start() as usize;
    Some(delimited_word_span(source, word_start))
}

/// Whether the `set` value word is lexically a single literal with no Tcl
/// substitution.  `AssignValue` is also used for quoted/bare literals, but
/// its flattened `value` cannot distinguish those from `$var`, `[cmd]`, or a
/// compound word.  Reuse the segmenter's lossless fragments for that gate.
fn value_word_is_static_literal(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    stmt_span: Span,
) -> bool {
    let start = stmt_span.start() as usize;
    let end = (stmt_span.end() as usize).min(source.len());
    let Some(text) = source.get(start..end.max(start)) else {
        return false;
    };
    let Some(seg) = segment_commands_with_offset_and_config(
        text,
        u32::try_from(start).unwrap_or(0),
        tcl_lexer::LexerConfig::from_grammar(dialect.grammar),
    )
    .into_iter()
    .next() else {
        return false;
    };
    let Some(fragments) = seg.word_fragments.get(2) else {
        return false;
    };
    let [fragment] = fragments.as_slice() else {
        return false;
    };
    // Braced words are AssignConst in the normal lowering path.  Esc is both
    // bare and quoted text; reject backslash-bearing words because their value
    // depends on Tcl backslash substitution rather than source spelling.  Use
    // the raw token slice here: the compatibility fragment text may already
    // have normalised an escape away.
    let raw = source
        .get(fragment.token.span.start() as usize..fragment.token.span.end() as usize)
        .unwrap_or_default();
    fragment.token.kind == TokenType::Esc && !raw.contains('\\')
}

/// The full span of the word beginning at byte `start`: for a `"…"` / `{…}`
/// word, extend to the matching close delimiter (honouring `\`-escapes and
/// brace nesting); a bareword ends at the next unescaped whitespace or command
/// separator. Recovers the closing delimiter the segmenter's token span clamps
/// off.
fn delimited_word_span(source: &str, start: usize) -> Span {
    let bytes = source.as_bytes();
    let s32 = u32::try_from(start).unwrap_or(0);
    let end = match bytes.get(start) {
        Some(b'"') => scan_to_close(bytes, start + 1, b'"', b'"'),
        Some(b'{') => scan_to_close(bytes, start + 1, b'{', b'}'),
        _ => {
            let mut i = start;
            // A bare Tcl word ends at whitespace *or* an unquoted command
            // separator.  The enclosing IR span stops before `;`, so failing
            // to stop here would make `set re x+; regsub ...` highlight the
            // semicolon and possibly the next command as part of `x+`.
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                } else if bytes[i].is_ascii_whitespace() || bytes[i] == b';' {
                    break;
                } else {
                    i += 1;
                }
            }
            i
        }
    };
    Span::new(s32, u32::try_from(end).unwrap_or(s32).max(s32))
}

/// Scan from `i` for the `close` delimiter, honouring `\`-escapes and (when
/// `open != close`) nesting.  Returns the index *past* the close, or the input
/// length when unterminated.
fn scan_to_close(bytes: &[u8], mut i: usize, open: u8, close: u8) -> usize {
    let mut depth = 1usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b if b == open && open != close => {
                depth += 1;
                i += 1;
            }
            b if b == close => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => i += 1,
        }
    }
    bytes.len()
}

/// Index of the first positional (**pattern**) argument of a `regexp` /
/// `regsub` call, after skipping leading option switches — `-start` consumes
/// a value word, every other flag is boolean, and `--` terminates the option
/// scan. `args` **excludes** the command word. Returns `None` when no
/// positional argument remains (only options were supplied).
///
/// The one canonical option-skip for `regexp` / `regsub`, shared by the taint
/// (T103), security (W306), regex-source-tracking, and const-string
/// harvesting paths so they can never drift out of agreement.
#[must_use]
pub(crate) fn regexp_pattern_index(args: &[String]) -> Option<usize> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            i += 1;
            break;
        }
        if a.starts_with('-') {
            i += 1;
            if a == "-start" && i < args.len() {
                i += 1;
            }
            continue;
        }
        break;
    }
    (i < args.len()).then_some(i)
}

/// When `stmt` is a `regexp` / `regsub` call whose (option-skipped) pattern
/// argument is a bare `$var`, return that variable's name.  Mirrors the
/// semantic-token layer's option-skip.
fn regex_pattern_var(
    stmt: &Statement,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> Option<String> {
    let (Statement::Call {
        command,
        canonical_command,
        args,
        tokens: Some(toks),
        ..
    }
    | Statement::Barrier {
        command,
        canonical_command,
        args,
        tokens: Some(toks),
        ..
    }) = stmt
    else {
        return None;
    };
    let name = canonical_command.as_deref().unwrap_or(command.as_str());
    let is_regex = registry
        .get(name)
        .and_then(|s| s.pattern_type)
        .is_some_and(|p| p == PatternType::Regex);
    if !is_regex {
        return None;
    }
    // `argv[0]` is the command.  The registry owns option availability and
    // positional shifting (including version-mismatched options that still
    // consume their value before version diagnostics run), so source
    // harvesting must not maintain a second option skipper.
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let idx = registry
        .arg_indices_for_role(name, &arg_refs, tcl_registry::ArgRole::Pattern)
        .into_iter()
        .next()?;
    let argv_idx = idx + 1; // shift back past the command word
    if toks.argv_kinds.get(argv_idx) != Some(&TokenType::Var) {
        return None;
    }
    bare_var_name(toks.argv_texts.get(argv_idx)?, config)
}

/// Extract a plain scalar variable name from a `$name` / `${name}` reference
/// ([`tcl_lexer::whole_var_ref`] under `config`), or `None` for an array
/// element / computed / qualified / complex reference.
fn bare_var_name(text: &str, config: LexerConfig) -> Option<String> {
    let extent = tcl_lexer::whole_var_ref(text, config)?;
    let inner = extent.name_in(text);
    if extent.index.is_some() || inner.is_empty() || inner.contains(['(', '$', '[', ' ', ':']) {
        return None;
    }
    Some(inner.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only one whole scalar reference names the pattern variable:
    /// `${re}x${y}` is two references and text (Tcl 8.4.20 through 9.1.0).
    #[test]
    fn bare_var_name_takes_one_whole_reference() {
        let config = LexerConfig::default();
        assert_eq!(bare_var_name("$re", config).as_deref(), Some("re"));
        assert_eq!(bare_var_name("${re}", config).as_deref(), Some("re"));
        assert_eq!(bare_var_name("${re}x${y}", config), None);
        assert_eq!(bare_var_name("$re(k)", config), None);
        assert_eq!(bare_var_name("$ns::re", config), None);
    }

    fn spans_text(source: &str) -> Vec<String> {
        let registry = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(source, &registry, false);
        regex_source_literal_spans(
            source,
            &cu,
            &registry,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        )
        .into_iter()
        .map(|s| source[s.start() as usize..s.end() as usize].to_owned())
        .collect()
    }

    #[test]
    fn single_literal_flows_to_regexp() {
        // The `.*abc` literal at the `set` is the regex source.
        let got = spans_text("set my_re \".*abc\"\nregexp $my_re $s\n");
        assert_eq!(got, vec!["\".*abc\"".to_owned()]);
    }

    #[test]
    fn regexp_pattern_index_skips_options() {
        let idx = |a: &[&str]| {
            let owned: Vec<String> = a.iter().map(|s| (*s).to_owned()).collect();
            regexp_pattern_index(&owned)
        };
        // No options — pattern is arg 0.
        assert_eq!(idx(&["pat", "s"]), Some(0));
        // Boolean flags are skipped one word each.
        assert_eq!(idx(&["-nocase", "-all", "pat", "s"]), Some(2));
        // `-start` consumes its value word.
        assert_eq!(idx(&["-start", "5", "pat", "s"]), Some(2));
        // `--` terminates the option scan; the very next word is the pattern
        // even if it starts with `-`.
        assert_eq!(idx(&["-nocase", "--", "-pat", "s"]), Some(2));
        // Only options, no pattern → None.
        assert_eq!(idx(&["-nocase"]), None);
        assert_eq!(idx(&["-start"]), None);
        // `-start` consumes the following word as its index value, so a lone
        // `-start pat` leaves no pattern behind → None.
        assert_eq!(idx(&["-start", "pat"]), None);
    }

    #[test]
    fn proc_wrapped_literal_flows_to_regexp() {
        // Same shape as `single_literal_flows_to_regexp`, but the `set`/
        // `regexp` pair lives inside a proc body rather than at top level —
        // the per-function CFG/SSA path must resolve it the same way.
        let got = spans_text(
            "proc ::bench::regex_check {} {\n    set my_re \".*abc\"\n    regexp $my_re $s\n}\n",
        );
        assert_eq!(got, vec!["\".*abc\"".to_owned()]);
    }

    /// The retag must still fire
    /// when the enclosing proc sits alongside hundreds of unrelated ones in
    /// the same file, matching the `large_file_semantic_tokens_refresh_delivers_enriched_result`
    /// e2e fixture — proves the per-function CFG/SSA facts this depends on
    /// don't get lost or truncated at scale.
    #[test]
    fn literal_flows_to_regexp_in_a_large_multi_proc_file() {
        use std::fmt::Write as _;
        let mut s = String::new();
        s.push_str("namespace eval ::bench {\n    variable counter 0\n}\n\n");
        for i in 0..600 {
            let _ = write!(
                s,
                "# proc number {i}\n\
                 proc ::bench::step{i} {{a b}} {{\n\
                 \x20   set v{i} [expr {{$a + $b}}]\n\
                 \x20   set msg \"step {i} = $v{i}\"\n\
                 \x20   if {{$v{i} > 10}} {{\n\
                 \x20       set v{i} [expr {{$v{i} + 1}}]\n\
                 \x20   }}\n\
                 \x20   return $v{i}\n\
                 }}\n\n"
            );
        }
        s.push_str(
            "proc ::bench::regex_check {} {\n    set my_re \".*abc\"\n    regexp $my_re $s\n}\n",
        );
        let got = spans_text(&s);
        assert_eq!(got, vec!["\".*abc\"".to_owned()]);
    }

    #[test]
    fn braced_literal_flows_to_regexp() {
        let got = spans_text("set re {a+b}\nregexp $re $s\n");
        assert_eq!(got, vec!["{a+b}".to_owned()]);
    }

    #[test]
    fn regsub_pattern_variable_tracked() {
        let got = spans_text("set re {x+}\nregsub -all $re $s Y out\n");
        assert_eq!(got, vec!["{x+}".to_owned()]);
    }

    #[test]
    fn reassignment_resolves_to_reaching_def() {
        // The use reaches the SECOND assignment only.
        let got = spans_text("set re \"a\"\nset re \"b\"\nregexp $re $s\n");
        assert_eq!(got, vec!["\"b\"".to_owned()]);
    }

    #[test]
    fn conditional_resolves_to_all_reaching_literals() {
        // Both branches assign a constant → both literals are regex sources.
        let src = "if {$c} {\n  set re \"aa\"\n} else {\n  set re \"bb\"\n}\nregexp $re $s\n";
        let mut got = spans_text(src);
        got.sort();
        assert_eq!(got, vec!["\"aa\"".to_owned(), "\"bb\"".to_owned()]);
    }

    #[test]
    fn non_constant_source_is_not_tracked() {
        // `$x` is not a compile-time constant → nothing highlighted.
        let got = spans_text("set re $x\nregexp $re $s\n");
        assert!(got.is_empty(), "{got:?}");
    }

    #[test]
    fn literal_pattern_is_not_a_variable_source() {
        // An inline literal pattern is handled by the token layer, not here.
        let got = spans_text("regexp {abc} $s\n");
        assert!(got.is_empty(), "{got:?}");
    }

    #[test]
    fn subject_variable_is_not_treated_as_pattern() {
        // `$s` is the subject string, not the pattern — must not be tracked.
        let got = spans_text("set s \"literal\"\nregexp {abc} $s\n");
        assert!(got.is_empty(), "{got:?}");
    }

    #[test]
    fn pattern_inside_proc_body_tracked() {
        let src = "proc p {s} {\n  set re \".*x\"\n  regexp $re $s\n}\n";
        let got = spans_text(src);
        assert_eq!(got, vec!["\".*x\"".to_owned()]);
    }

    #[test]
    fn pattern_inside_oo_method_body_tracked() {
        // TclOO method bodies are lowered to their own `FunctionUnit`
        // (`CompilationUnit::methods`), so the flow tracks inside a method too.
        let src = "oo::class create C {\n  method m {s} {\n    ::set re \".*x\"\n    ::regexp $re $s\n  }\n}\n";
        let got = spans_text(src);
        assert_eq!(got, vec!["\".*x\"".to_owned()]);
    }

    #[test]
    fn pattern_inside_constructor_body_tracked() {
        let src = "oo::class create C {\n  constructor {s} {\n    ::set re {a+}\n    ::regexp $re $s\n  }\n}\n";
        let got = spans_text(src);
        assert_eq!(got, vec!["{a+}".to_owned()]);
    }

    #[test]
    fn pattern_inside_namespace_eval_body_tracked() {
        // A `namespace eval` body runs in its own frame, lowered to a synthetic
        // body unit (`CompilationUnit::body_units`), so the `set`/`regexp` flow
        // tracks inside it the same as in a proc.
        let src = "namespace eval ::ns {\n  set re \".*x\"\n  regexp $re $s\n}\n";
        let got = spans_text(src);
        assert_eq!(got, vec!["\".*x\"".to_owned()]);
    }

    #[test]
    fn pattern_inside_apply_lambda_body_tracked() {
        // An `apply` lambda body is a fresh-frame body unit; a `set re`/`regexp`
        // wholly inside the lambda tracks its def-site literal.
        let src = "apply {{s} {\n  set re {a+b}\n  regexp $re $s\n}} foo\n";
        let got = spans_text(src);
        assert_eq!(got, vec!["{a+b}".to_owned()]);
    }

    #[test]
    fn apply_lambda_param_is_not_a_def_site() {
        // The pattern variable is the lambda's *parameter* `re` (bound to the
        // caller's arg), not a body literal — so there is no def-site literal to
        // highlight. Proves the body unit binds params correctly (a bare `$re`
        // read resolves to the param, not to some caller scalar).
        let src = "apply {{re s} {\n  regexp $re $s\n}} {a+} foo\n";
        let got = spans_text(src);
        assert!(got.is_empty(), "{got:?}");
    }

    #[test]
    fn pattern_inside_array_for_body_tracked() {
        // `array for {k v} arr body` (Tcl 9.0) runs its body in the caller's
        // frame, so it is inlined into the caller unit with the loop vars bound;
        // a `set re`/`regexp` inside the body tracks its def-site literal.
        let src = "array for {k v} a {\n  set re \".*x\"\n  regexp $re $v\n}\n";
        let got = spans_text(src);
        assert_eq!(got, vec!["\".*x\"".to_owned()]);
    }

    #[test]
    fn array_for_body_reads_caller_literal() {
        // The body runs in the caller frame (`vm.eval_source` in place), so a
        // `regexp $re` reading a *caller* literal resolves to it — the inline
        // lowering shares the caller unit's reaching defs (regression for the
        // fresh-frame-body-unit false-negative).
        let src = "proc p {} {\n  set re {a+}\n  array for {k v} a {regexp $re $v}\n}\n";
        let got = spans_text(src);
        assert_eq!(got, vec!["{a+}".to_owned()]);
    }

    #[test]
    fn array_for_loop_var_is_not_a_def_site() {
        // The pattern variable is the loop var `v` (bound per entry), not a body
        // literal — so there is no def-site literal to highlight. Proves the
        // inline lowering binds the loop vars so they shadow any caller scalar.
        let src = "array for {k v} a {\n  regexp $v $s\n}\n";
        let got = spans_text(src);
        assert!(got.is_empty(), "{got:?}");
    }

    #[test]
    fn namespace_eval_body_unit_does_not_change_bytecode() {
        // Recording a body unit is analysis-only: the module still emits the
        // `namespace` runtime barrier, and codegen never reads `body_units`, so
        // the presence of a body unit must not perturb compiled output. Assert
        // the body unit is recorded (coverage) but lives outside procedures.
        let registry = CommandRegistry::build_default();
        let src = "namespace eval ::ns { set re \".*x\"\n regexp $re $s }\n";
        let cu = CompilationUnit::build_for(src, &registry, false);
        assert_eq!(cu.body_units.len(), 1, "one namespace-eval body unit");
        assert!(
            cu.body_units
                .keys()
                .all(|k| k.starts_with("::ns::namespace-eval#")),
            "the qname's enclosing namespace must be `::ns` (the block's own \
             target namespace), not global: {:?}",
            cu.body_units.keys().collect::<Vec<_>>()
        );
        // The body unit is not a real procedure (codegen would emit it).
        assert!(cu.procedures.is_empty(), "no procedures materialised");
    }

    fn spans_text_dialect(
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> Vec<String> {
        let registry = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(source, &registry, false);
        regex_source_literal_spans(source, &cu, &registry, dialect)
            .into_iter()
            .map(|s| source[s.start() as usize..s.end() as usize].to_owned())
            .collect()
    }

    #[test]
    fn result_is_dialect_invariant() {
        // ARE pattern syntax, `set`, and variable resolution are identical
        // across Tcl 8.4–9.0, so the tracked source literal is the same under
        // every dialect.
        let src = "set re {a+b[0-9]*}\nregexp $re $s\n";
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0"] {
            assert_eq!(
                spans_text_dialect(
                    src,
                    tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile()
                ),
                vec!["{a+b[0-9]*}".to_owned()],
                "dialect {dialect}"
            );
        }
    }

    #[test]
    fn wrong_dialect_option_does_not_misplace_pattern() {
        // `regsub -command` is a 9.0-only option; under an 8.6 target the
        // generic leading-option skip still steps over it, so the pattern
        // variable is located and its source literal tracked (option-dialect
        // validity is a diagnostics concern, not a highlighting one).
        let src = "set re {x+}\nregsub -command $re $s Y out\n";
        assert_eq!(
            spans_text_dialect(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
            ),
            vec!["{x+}".to_owned()]
        );
        assert_eq!(
            spans_text_dialect(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile()
            ),
            vec!["{x+}".to_owned()]
        );
    }

    #[test]
    fn callback_barrier_does_not_promote_a_mixed_pattern_phi() {
        let src =
            "if {$flag} { set re {x+} } else { set re $dynamic }\nregsub -command $re $s Y out\n";
        assert!(
            spans_text(src).is_empty(),
            "a same-invocation callback barrier must not make one literal arm stand for a dynamic phi"
        );
    }

    #[test]
    fn substituted_assign_value_is_not_a_regex_source() {
        for value in ["$dynamic", "x+$dynamic", "[make_pattern]"] {
            let src = format!("set re {value}\nregsub -command $re $s callback out\n");
            assert!(spans_text(&src).is_empty(), "source {src:?}");
        }
    }

    #[test]
    fn regsub_command_tracks_all_literal_word_forms() {
        for (value, expected) in [("{x+}", "{x+}"), ("\"x+\"", "\"x+\""), ("x+", "x+")] {
            let src = format!("set re {value}\nregsub -command $re $s callback out\n");
            assert_eq!(
                spans_text(&src),
                vec![expected.to_owned()],
                "source {src:?}"
            );
        }
    }

    #[test]
    fn bare_literal_span_stops_at_command_separator() {
        let got = spans_text("set re x+; regsub -command $re $s callback out\n");
        assert_eq!(got, vec!["x+".to_owned()]);
        assert_eq!(delimited_word_span(r"x\;y; puts", 0), Span::new(0, 4));
    }

    #[test]
    fn regsub_command_tracks_global_qualified_spelling() {
        let got = spans_text("set re {x+}\n::regsub -command $re $s callback out\n");
        assert_eq!(got, vec!["{x+}".to_owned()]);
    }

    #[test]
    fn regsub_command_tracks_static_command_alias() {
        let src = "interp alias {} myregsub {} regsub\n\
                   set re {x+}\n\
                   myregsub -command $re $s callback out\n";
        assert_eq!(spans_text(src), vec!["{x+}".to_owned()]);
    }

    #[test]
    fn shared_diamond_literal_phi_is_not_rejected_as_cycle() {
        // The seed definition is shared by two nested-diamond arms.  The
        // proof must revisit that same incoming version after the first arm;
        // a global visited set would falsely treat the second visit as a
        // cycle and abstain.
        let src = "set re {seed}\n\
                   if {$outer} {\
                     if {$inner} { set re {left} }\
                   }\n\
                   regsub -command $re $s callback out\n";
        let mut got = spans_text(src);
        got.sort();
        assert_eq!(got, vec!["{left}".to_owned(), "{seed}".to_owned()]);
    }

    #[test]
    fn literal_proof_uses_stack_for_cycles_but_revisits_shared_defs() {
        let mut scan = Scan::default();
        scan.literal_source_defs.insert(("re".to_owned(), 1));
        scan.phi_incoming.insert(("re".to_owned(), 2), vec![1, 1]);
        scan.phi_incoming.insert(("re".to_owned(), 3), vec![3, 1]);

        let mut stack = HashSet::new();
        assert!(all_reaching_defs_are_literals(&scan, "re", 2, &mut stack));
        stack.clear();
        assert!(!all_reaching_defs_are_literals(&scan, "re", 3, &mut stack));
    }
}
