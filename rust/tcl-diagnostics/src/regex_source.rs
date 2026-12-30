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
//! 1. Walk every function's CFG statements alongside its SSA statements.
//! 2. Record, per physical SSA value `(symbol, version)`:
//!    * the source span of the assigned **value word** for a literal
//!      assignment (`AssignConst` / `AssignValue`), and
//!    * the incoming versions of a φ (control-flow merge), so a conditionally
//!      / re-assigned pattern resolves to *all* its reaching literals.
//! 3. Select the original pattern operand through the actual handler's registry
//!    layout, then ask `SsaSourceView::read_word` for that exact substitution's
//!    physical symbol and version. Quoted and qualified reads use this same API;
//!    an unknown receiver or missing read inventory yields no source proof.
//! 4. For each such use, require every reaching definition to be a lexical
//!    source literal, then resolve its def-site spans (recursing through φs).
//!    This point-in-time proof remains valid when a callback-bearing command
//!    conservatively widens SCCP after its arguments have already substituted.
//!
//! The selected handler's registry descriptor owns pattern argument layout.
//! Original source words and the retained native dialect select that layout;
//! aliases retain their written operand origins. Variable reads require exact
//! physical SSA evidence at that operand.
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
use tcl_registry::facts::FactView;

use tcl_lexer::{SourceImage, Span};

use tcl_binding::command_binding::ir::Statement;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_lowering::ssa::{Symbol, ValueKey, Version};
use tcl_unit::api::{CompilationUnit, FunctionUnit};

/// Source spans of the def-site value literals that feed a `regexp` / `regsub`
/// pattern through a variable whose reaching definitions are all lexical
/// string literals. Sorted by start, de-duplicated. Empty when the unit has no
/// such flow (the common case), so callers pay nothing extra. The compatibility
/// dialect argument does not replace the CU's retained input or source grammar;
/// missing or stale supplied owners withhold this readonly result.
#[must_use]
pub fn regex_source_literal_spans(
    source: &str,
    cu: &CompilationUnit,
    registry: FactView<'_>,
    _dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<Span> {
    let mut spans: Vec<Span> = regex_variable_uses(source, cu, registry, Copies::Stop)
        .into_iter()
        .flat_map(|(_, definitions)| definitions)
        .collect();
    spans.sort_by_key(|s| (s.start(), s.end()));
    spans.dedup();
    spans
}

/// The one literal each variable pattern operand reads, keyed by the
/// operand's own span. Plain `set a $b` copies are followed; an operand with
/// more than one reaching literal has no entry.
pub(crate) fn unique_regex_definitions(
    source: &str,
    cu: &CompilationUnit,
    registry: FactView<'_>,
) -> HashMap<Span, Span> {
    regex_variable_uses(source, cu, registry, Copies::Follow)
        .into_iter()
        .filter_map(|(operand, mut definitions)| {
            definitions.sort_by_key(|span| (span.start(), span.end()));
            definitions.dedup();
            match definitions[..] {
                [definition] => Some((operand, definition)),
                _ => None,
            }
        })
        .collect()
}

/// Whether a `set a $b` assignment passes on the literal `b` holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Copies {
    Follow,
    Stop,
}

/// Each variable pattern operand whose reaching definitions are all source
/// literals, with the spans of those literals.
fn regex_variable_uses(
    source: &str,
    cu: &CompilationUnit,
    registry: FactView<'_>,
    copies: Copies,
) -> Vec<(Span, Vec<Span>)> {
    let module = &cu.ir_module;
    if module.source != SourceImage::document(source)
        || !module
            .facts
            .retained_source_bindings
            .as_deref()
            .is_some_and(|owner| owner.matches_module(module, registry))
    {
        return Vec::new();
    }
    let mut uses = Vec::new();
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
    units.extend(cu.body_lowering_functions().map(|(_, function)| function));
    for fu in units {
        collect_in_function(fu, fu.body_module(module), registry, copies, &mut uses);
    }
    uses
}

/// Per-function scan state.
#[derive(Default)]
struct Scan {
    /// `(physical symbol, version)` → absolute source span of the assigned value word,
    /// for a literal-assignment def.
    const_def_span: HashMap<ValueKey, Span>,
    /// Definitions whose assigned value is a source literal, used for the
    /// point-in-time fallback when a later callback barrier widens SCCP.
    literal_source_defs: HashSet<ValueKey>,
    /// `(physical symbol, version)` → φ incoming versions (control-flow merge defs).
    phi_incoming: HashMap<ValueKey, Vec<Version>>,
    /// A `set a $b` definition and the value it reads.
    copy_of: HashMap<ValueKey, ValueKey>,
    /// Exact physical read key for each selected sole pattern substitution,
    /// with the operand's span.
    regex_uses: Vec<(Span, ValueKey)>,
}

fn collect_in_function(
    fu: &FunctionUnit,
    module: &tcl_binding::command_binding::ir::Module,
    registry: FactView<'_>,
    copies: Copies,
    out: &mut Vec<(Span, Vec<Span>)>,
) {
    if !module.source_entry().metadata_context.is_standalone()
        && fu
            .invocation_metadata_context_for_module(registry, module)
            .is_none()
    {
        return;
    }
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
            let key = (phi.name, phi.version);
            let incoming: Vec<Version> = phi.incoming.values().copied().collect();
            scan.phi_incoming.entry(key).or_insert(incoming);
        }

        for (stmt_idx, stmt) in block.statements.iter().enumerate() {
            let Some(ssa_stmt) = ssa_block.statements.get(stmt_idx) else {
                continue;
            };
            // A literal assignment records its value-word span, keyed by the
            // SSA version it defines.
            if let Some(vspan) = literal_value_word_span(stmt, module, registry)
                .map(|span| fu.abs_span(span))
                .or_else(|| constant_value_word_span(stmt, fu, module))
            {
                for (sym, ver) in &ssa_stmt.defs {
                    let key = (*sym, *ver);
                    scan.const_def_span.entry(key).or_insert(vspan);
                    // `AssignValue` also covers a quoted or bare literal
                    // (`set re "x+"`, `set re x+`) when the word has no
                    // substitution.  Admit only that statically literal
                    // subset; `$x`, `[cmd]`, and compound words remain
                    // dynamic and must never become regex sources merely
                    // because SCCP happens to infer a string value.
                    scan.literal_source_defs.insert(key);
                }
            } else if copies == Copies::Follow
                && let [def] = ssa_stmt.defs.iter().collect::<Vec<_>>()[..]
                && let Some((_, word)) = assigned_word(stmt, module, registry)
                && word.sole_variable_substitution().is_some()
                && let Some(read) =
                    tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, *block_id, stmt_idx)
                        .read_word(&word)
                && let Some(version) = read.version
            {
                scan.copy_of
                    .insert((*def.0, *def.1), (read.symbol, version));
            }

            // Resolve the exact substitution rather than looking up a display
            // name in a statement-wide union of versions.
            if let Some((operand, word)) = regex_pattern_word(stmt, module, registry)
                && let Some(read) =
                    tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, *block_id, stmt_idx)
                        .read_word(word)
                && let Some(version) = read.version
            {
                scan.regex_uses
                    .push((fu.abs_span(operand), (read.symbol, version)));
            }
        }
    }

    // Resolve each pattern-variable use to its def-site literal span(s), gated
    // on every reaching definition being a source literal.
    for (operand, (name, use_ver)) in &scan.regex_uses {
        let mut literal_proof = HashMap::new();
        // Source provenance is the final gate: a substituted/dynamic
        // `AssignValue` must not count as a literal even if SCCP has inferred
        // a string for it.
        if !all_reaching_defs_are_literals(&scan, *name, *use_ver, &mut literal_proof) {
            continue;
        }
        let mut visited: HashSet<ValueKey> = HashSet::new();
        let mut definitions = Vec::new();
        resolve_def_spans(&scan, *name, *use_ver, &mut visited, &mut definitions);
        out.push((*operand, definitions));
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
    name: Symbol,
    version: Version,
    proofs: &mut HashMap<ValueKey, bool>,
) -> bool {
    let key = (name, version);
    // `false` marks a definition on the active path: a cyclic phi needs a
    // fixed-point proof, so meeting one abstains. `true` marks a proven one,
    // which later arms reuse. A failure ends the whole conjunction, so it needs
    // no entry of its own.
    if let Some(&proven) = proofs.get(&key) {
        return proven;
    }
    proofs.insert(key, false);
    let proven = if scan.literal_source_defs.contains(&key) {
        true
    } else if let Some(&(source, version)) = scan.copy_of.get(&key) {
        all_reaching_defs_are_literals(scan, source, version, proofs)
    } else {
        scan.phi_incoming.get(&key).is_some_and(|incoming| {
            !incoming.is_empty()
                && incoming
                    .iter()
                    .all(|&version| all_reaching_defs_are_literals(scan, name, version, proofs))
        })
    };
    proofs.insert(key, proven);
    proven
}

/// Push the def-site value spans reaching `(name, version)`, recursing through
/// φ merges.  `visited` guards against φ cycles (loops).
fn resolve_def_spans(
    scan: &Scan,
    name: Symbol,
    version: Version,
    visited: &mut HashSet<ValueKey>,
    out: &mut Vec<Span>,
) {
    let key = (name, version);
    if !visited.insert(key) {
        return;
    }
    if let Some(span) = scan.const_def_span.get(&key) {
        out.push(*span);
        return;
    }
    if let Some(&(source, version)) = scan.copy_of.get(&key) {
        resolve_def_spans(scan, source, version, visited, out);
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

/// The value word this original setter assigns, with its ordinal.
/// Source geometry and conditional Logical assignment metadata grant no
/// physical definition: the caller still uses the independently retained SSA.
fn assigned_word(
    stmt: &Statement,
    module: &tcl_binding::command_binding::ir::Module,
    registry: FactView<'_>,
) -> Option<(usize, tcl_source::words::WordExpr)> {
    if !is_literal_assignment(stmt) {
        return None;
    }
    let tokens = stmt.tokens()?;
    let metadata = source_metadata_at(tokens, module, registry)?.context();
    let value = if let Some(metadata) = metadata.filter(|metadata| {
        tokens.source_binding().and_then(|binding| {
            binding.original_invocation_source_purpose(tokens, *metadata, registry)
        }) == Some(tcl_binding::native::OriginalInvocationSourcePurpose::Logical)
    }) {
        let selected =
            tcl_binding::native::original_logical_operation_invocation_with_metadata_context(
                registry, metadata, tokens,
            )?;
        if selected.facts.operation
            != tcl_registry::SemanticOperationId::StructuredLowering(
                tcl_registry::hooks::LoweringHookId::Set,
            )
            || selected.effective.words.len() != 3
        {
            return None;
        }
        selected.effective.words.get(2)?.clone()
    } else {
        tcl_binding::registry_invocation::normal_representation_invocation_with_metadata_context(
            registry, metadata, tokens,
        )?
        .value_assignment()?
        .value
    };
    let mut matches = tokens
        .words()
        .iter()
        .enumerate()
        .filter(|(_, word)| **word == value);
    let (ordinal, _) = matches.next()?;
    if matches.next().is_some() || ordinal == 0 {
        return None;
    }
    Some((ordinal, value))
}

/// The whole unchanged literal word selected by this original setter.
fn literal_value_word_span(
    stmt: &Statement,
    module: &tcl_binding::command_binding::ir::Module,
    registry: FactView<'_>,
) -> Option<Span> {
    let (ordinal, _) = assigned_word(stmt, module, registry)?;
    let tokens = stmt.tokens()?;
    let binding = tokens.source_binding()?;
    let site = binding.invocation_site()?;
    let image = site.source.source_image();
    let config = binding.original_lexer_config_for_tokens(tokens)?;
    let words = tcl_binding::registry_invocation::original_native_compiler_words(
        image,
        tokens.words(),
        site.offset,
        config,
    )?;
    let original = words.get(ordinal)?;
    let content = image
        .bytes()
        .get(original.content_span().ok()?.as_range())?;
    (tcl_syntax::word_rules::original_static_word_unicode_value(original).as_deref()
        == Some(content))
    .then_some(original.span())
}

/// The whole written value word of a constant the `set` lowering took
/// verbatim from the source (`set re {a+b}`). Its retained content span is
/// widened over the word's own braces or quotes; a folded or synthesised
/// constant has no content span and is no source literal.
fn constant_value_word_span(
    stmt: &Statement,
    fu: &FunctionUnit,
    module: &tcl_binding::command_binding::ir::Module,
) -> Option<Span> {
    let Statement::AssignConst {
        value_span: Some(content),
        ..
    } = stmt
    else {
        return None;
    };
    let content = fu.abs_span(*content);
    let bytes = module.source.bytes();
    let start = content.start() as usize;
    let end = content.end() as usize;
    let opener = start.checked_sub(1).and_then(|index| bytes.get(index));
    Some(match (opener, bytes.get(end)) {
        (Some(b'{'), Some(b'}')) | (Some(b'"'), Some(b'"')) => {
            Span::new(content.start() - 1, content.end() + 1)
        }
        _ => content,
    })
}

/// Keep supplied missing ownership terminal. Only a positively tagged
/// standalone Module may use its explicitly selected compatibility context.
fn source_metadata_at<'a>(
    tokens: &'a tcl_binding::command_binding::ir::CommandTokens,
    module: &tcl_binding::command_binding::ir::Module,
    registry: FactView<'_>,
) -> Option<tcl_binding::native::InvocationMetadataSelection<'a>> {
    let owner = module.facts.retained_source_bindings.as_deref()?;
    if !owner.matches_module(module, registry)
        || tokens.synthetic.is_some()
        || !tokens.words_align_with_argv_text()
    {
        return None;
    }
    if module.source_entry().metadata_context.is_standalone()
        && module.source_metadata_input.is_none()
    {
        return owner
            .owns_original_tokens(tokens)
            .then_some(tcl_binding::native::InvocationMetadataSelection::Standalone);
    }
    Some(tcl_binding::native::InvocationMetadataSelection::Retained(
        tokens
            .source_binding()?
            .original_invocation_metadata_for_module(tokens, module, registry)?,
    ))
}

/// Project a single pattern slot through the selected registry-owned layout.
/// Unknown options and expansion keep the source position indeterminate.
#[must_use]
pub(crate) fn regexp_pattern_index(
    registry: FactView<'_>,
    command: &str,
    args: tcl_registry::InvocationArguments<'_>,
) -> Option<usize> {
    let indices =
        registry.arg_indices_for_role_words(command, args, tcl_registry::ArgRole::Pattern)?;
    let [index] = indices.as_slice() else {
        return None;
    };
    Some(*index)
}

/// Recover the original segmented argument words for an authoring-only query.
/// This does not establish the handler identity or a runtime operation proof.
#[must_use]
pub(crate) fn source_pattern_index(
    source: &str,
    registry: FactView<'_>,
    command: &str,
    arg_tokens: &[tcl_lexer::Token],
    config: tcl_lexer::LexerConfig,
    dialect: tcl_native_model::InvocationDialect,
) -> Option<usize> {
    tcl_binding::registry_invocation::with_source_argument_words(
        source,
        arg_tokens,
        config,
        dialect,
        |arguments| regexp_pattern_index(registry, command, arguments),
    )?
}

/// Retain the original sole variable substitution selected as the pattern by
/// the actual handler. Physical read identity is resolved separately by SSA.
fn regex_pattern_word<'a>(
    stmt: &'a Statement,
    module: &tcl_binding::command_binding::ir::Module,
    registry: FactView<'_>,
) -> Option<(Span, &'a tcl_source::words::WordExpr)> {
    let tokens = stmt.tokens()?;
    let metadata = source_metadata_at(tokens, module, registry)?.context();
    let idx = if let Some(metadata) = metadata.filter(|metadata| {
        tokens.source_binding().and_then(|binding| {
            binding.original_invocation_source_purpose(tokens, *metadata, registry)
        }) == Some(tcl_binding::native::OriginalInvocationSourcePurpose::Logical)
    }) {
        let selected =
            tcl_binding::native::original_logical_operation_invocation_with_metadata_context(
                registry, metadata, tokens,
            )?;
        let realm = tokens.source_binding()?.invocation_realm()?;
        let patterns = selected.with_metadata_schema(registry, metadata, realm, |schema| {
            schema.authored_source_pattern_arguments()
        })?;
        let mut patterns = patterns
            .into_iter()
            .filter(|pattern| pattern.kind == tcl_registry::patterns::PatternType::Regex);
        let pattern = patterns.next()?;
        if patterns.next().is_some() {
            return None;
        }
        match selected
            .effective
            .origins
            .get(usize::from(pattern.index).checked_add(1)?)?
        {
            tcl_binding::registry_invocation::InvocationWordOrigin::Written(index) => {
                index.checked_sub(1)?
            }
            _ => return None,
        }
    } else {
        tcl_binding::registry_invocation::normal_representation_invocation_with_metadata_context(
            registry, metadata, tokens,
        )?
        .pattern_source_argument_index(registry)?
    };
    let word = tokens.words().get(idx.checked_add(1)?)?;
    word.sole_variable_substitution()?;
    Some((*tokens.argv.get(idx.checked_add(1)?)?, word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_proof_abstains_on_cycles_but_reuses_shared_defs() {
        let mut scan = Scan::default();
        scan.literal_source_defs.insert((Symbol(0), 1));
        scan.phi_incoming.insert((Symbol(0), 2), vec![1, 1]);
        scan.phi_incoming.insert((Symbol(0), 3), vec![3, 1]);

        let mut stack = HashMap::new();
        assert!(all_reaching_defs_are_literals(
            &scan,
            Symbol(0),
            2,
            &mut stack
        ));
        stack.clear();
        assert!(!all_reaching_defs_are_literals(
            &scan,
            Symbol(0),
            3,
            &mut stack
        ));
    }

    #[test]
    fn literal_proof_visits_a_chain_of_copied_phis_once() {
        const LINKS: u32 = 64;
        let mut scan = Scan::default();
        scan.literal_source_defs.insert((Symbol(0), 1));
        for link in 1..=LINKS {
            for arm in [1, 2] {
                scan.copy_of.insert(
                    (Symbol(link), arm),
                    (Symbol(link - 1), if link == 1 { 1 } else { 3 }),
                );
            }
            scan.phi_incoming.insert((Symbol(link), 3), vec![1, 2]);
        }
        assert!(all_reaching_defs_are_literals(
            &scan,
            Symbol(LINKS),
            3,
            &mut HashMap::new()
        ));
    }
}
