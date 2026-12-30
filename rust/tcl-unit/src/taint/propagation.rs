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

//! Intra-procedural taint propagation over one SSA function: entry seeds, phi joins and the per-statement transfer.

use super::definition_taint::{colour_from_rendered, evaluate_taint_def_at};
use super::embedded_writes::{embedded_write_taint, held_script_write_taint};
use super::registry_colours::reg_colour;
use super::source_context::{TaintPropagationInputs, TaintSourceContext};
use super::{TaintCtx, TaintLattice};
use crate::compilation_unit::FunctionUnit;
use crate::interprocedural::InterproceduralAnalysis;
use crate::rendered_properties::RenderedValueProps;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use tcl_analysis::sccp::{DiagnosticValueFacts, SccpResult, cfg_order};
use tcl_binding::command_binding::cfg::{BlockId, Function as CfgFunction, Terminator};
use tcl_binding::command_binding::ir::{Module, Statement, SyntheticMarker};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::command_binding::is_event_activation;
use tcl_binding::ir_helpers::{
    CommandWord, evaluated_command_substitution_surfaces, expression_command_substitution_surfaces,
    tokenise_command_words,
};
use tcl_binding::registry_invocation::{
    InvocationMetadataContext, possible_variable_name_operands_with_metadata_context,
};
use tcl_binding::var_refs::command_subst_texts_with_config;
use tcl_binding::var_resolve::ContentsOrigin;
use tcl_lexer::{LexerConfig, Span};
use tcl_lowering::ssa::{
    SsaFunction, SsaReadReference, SsaSourceView, SsaStatement, Symbol, ValueKey, Version,
};
use tcl_lowering::word_values::recorded_word_value;
use tcl_names::origin::{ExecutedScriptMapping, ExecutedScriptSource};
use tcl_names::variable::VariableCellKey;
use tcl_registry::facts::FactView;
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::{ArgRole, CommandRegistry};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_source::words::SourceSite;
use tcl_syntax::list::split_list_in;

/// True when any procedure reachable from the current function (the
/// caller named `ssa.name`) has `writes_global = true`.
///
/// For a known proc, uses its summary's transitive `calls` list. For
/// `::top` or an unknown caller, enumerates direct callees from the
/// function's IR via `Statement::Call` commands that resolve to an
/// internal proc, then unions their transitive closures.
fn reachable_writes_global(
    _ssa: &SsaFunction,
    cfg: &CfgFunction,
    ia: &InterproceduralAnalysis,
    source: TaintSourceContext<'_>,
    registry: FactView<'_>,
) -> bool {
    if cfg.has_opaque_native_accesses() {
        return true;
    }
    if let Some(summary) = source.body_id().and_then(|id| ia.procedures.get(&id)) {
        return summary.writes_global
            || summary
                .calls
                .iter()
                .any(|id| ia.procedures.get(id).is_some_and(|row| row.writes_global));
    }
    for statement in cfg.blocks.values().flat_map(|block| &block.statements) {
        let Statement::Call {
            command, tokens, ..
        } = statement
        else {
            continue;
        };
        let Some(ids) = tokens
            .as_ref()
            .and_then(|tokens| source.procedure_ids(tokens, command, registry))
        else {
            if ia.procedures.values().any(|row| row.writes_global) {
                return true;
            }
            continue;
        };
        if ids.iter().any(|id| {
            ia.procedures.get(id).is_some_and(|row| {
                row.writes_global
                    || row.calls.iter().any(|callee| {
                        ia.procedures
                            .get(callee)
                            .is_some_and(|row| row.writes_global)
                    })
            })
        }) {
            return true;
        }
    }
    false
}

/// Collect version-zero reads whose SSA cells have an actual namespace owner.
/// The display name is not a storage-domain discriminator.
pub(super) fn collect_global_reads(ssa: &SsaFunction) -> FxHashSet<Symbol> {
    let mut out: FxHashSet<Symbol> = FxHashSet::default();
    let mut consider = |symbol: Symbol| {
        if ssa.cell_key(symbol).is_some_and(|key| {
            matches!(
                key.root(),
                tcl_names::variable::VariableCellKey::Namespace { .. }
            )
        }) {
            out.insert(symbol);
        }
    };
    for block in ssa.blocks.values() {
        for &symbol in block.entry_versions.keys() {
            consider(symbol);
        }
        for phi in &block.phis {
            if phi.incoming.values().any(|&version| version == 0) {
                consider(phi.name);
            }
        }
        for statement in &block.statements {
            for (&symbol, &version) in &statement.uses {
                if version == 0 {
                    consider(symbol);
                }
            }
        }
    }
    out
}

/// One function's CFG/SSA analyses plus the CFG-derived indices
/// [`propagate_taints`] walks, built once and reused across every
/// propagation over that function.
///
/// Both indices are pure functions of the CFG, so rebuilding them per
/// propagation is wasted work — and it was not a small amount of it:
/// [`crate::taint_interproc::infer_proc_summary`] runs one propagation for the
/// baseline plus one per (parameter, basis) scenario, and the summary
/// worklist re-infers a procedure whenever a callee's summary moves, so an
/// O(V+E) predecessor map and an O(V+E) reverse-postorder were being rebuilt
/// dozens of times per function without this cache.
pub(crate) struct TaintGraph<'a> {
    /// The function's CFG.
    pub cfg: &'a CfgFunction,
    /// Its SSA form.
    pub ssa: &'a SsaFunction,
    /// The SCCP result gating block/edge executability.
    pub sccp: &'a SccpResult,
    /// What the function's source decides about its branches, for advice.
    decided: Option<DiagnosticValueFacts<'a>>,
    /// Predecessor map for the phi joins, `rustc-hash`-keyed.
    preds: FxHashMap<BlockId, FxHashSet<BlockId>>,
    /// Reverse-postorder block visit order for the fixpoint sweep.
    order: Vec<BlockId>,
}

impl<'a> TaintGraph<'a> {
    /// Build the per-function indices once.
    pub fn new(cfg: &'a CfgFunction, ssa: &'a SsaFunction, sccp: &'a SccpResult) -> Self {
        Self {
            cfg,
            ssa,
            sccp,
            decided: None,
            preds: cfg.predecessors_fx(),
            order: cfg_order(cfg),
        }
    }

    /// The graph of a finished unit, which also drops the values of branches
    /// that the diagnostics call unreachable.
    pub fn of(fu: &'a FunctionUnit) -> Self {
        Self {
            decided: Some(fu.diagnostic_value_facts()),
            ..Self::new(&fu.cfg, &fu.ssa, &fu.sccp)
        }
    }

    /// Whether control can pass along the edge. Code inside a dead branch is
    /// still read as if it ran.
    fn passes(&self, from: BlockId, to: BlockId) -> bool {
        self.sccp.executable_edges.contains(&(from, to))
            && self.decided.is_none_or(|facts| {
                facts.executable_edges().contains(&(from, to))
                    || !facts.executable_blocks().contains(&to)
            })
    }
}

/// The script text that a body's spans index.
fn executed_source<'a>(fu: &FunctionUnit, module: &'a Module) -> Option<&'a ExecutedScriptSource> {
    let id = fu.body_id?;
    let procedure = module
        .procedures
        .get(&id)
        .or_else(|| module.body_units.get(&id))?;
    procedure.body.executed_source.as_deref()
}

/// The name without its namespace or array index.
fn simple_name(name: &str) -> &[u8] {
    let root = name.split_once('(').map_or(name, |(root, _)| root);
    tcl_syntax::naming::written_command_tail(root.as_bytes())
}

/// Whether the command stores through a name that its text does not give, such
/// as `set $name 1`. An array element with a computed index still names its
/// array. Only an expanded word or a computed subcommand hides which words are
/// names: a computed option can only move them to the right.
fn writes_a_computed_name(words: &[CommandWord], registry: FactView<'_>) -> bool {
    let Some((head, arguments)) = words.split_first() else {
        return false;
    };
    let Some((command, spec)) = head
        .literal()
        .and_then(|command| Some((command, registry.get(command)?)))
    else {
        return false;
    };
    let computed_subcommand =
        !spec.subcommands.is_empty() && arguments.first().is_some_and(|word| word.substituted);
    if computed_subcommand || arguments.iter().any(|word| word.expanded) {
        return CommandRegistry::spec_may_have_arg_role(spec, ArgRole::VarWrite);
    }
    let supplied: Vec<_> = arguments
        .iter()
        .map(|word| word.literal().unwrap_or_default())
        .collect();
    registry
        .arg_indices_for_role(command, &supplied, ArgRole::VarWrite)
        .into_iter()
        .filter_map(|index| arguments.get(index))
        .any(|word| {
            let name = written_name(word);
            let array = name.split_once('(').map_or(name, |(array, _)| array);
            word.substituted && array.contains(['$', '['])
        })
}

/// Whether the call stores a value that the program spells out, as `set x 1`.
fn stores_a_literal(words: &[CommandWord], registry: FactView<'_>) -> bool {
    let [head, name, _] = words else {
        return false;
    };
    !words.iter().any(|word| word.substituted || word.expanded)
        && tcl_syntax::naming::split_element_ref(&name.text).is_none()
        && replaces_value(&head.text, registry)
}

/// The word that is the whole script the call runs, when it is braced.
fn only_literal_script(words: &[CommandWord], registry: FactView<'_>) -> Option<usize> {
    let (head, args) = words.split_first()?;
    let args: Vec<&str> = args.iter().map(|word| word.text.as_str()).collect();
    let head = tcl_syntax::naming::without_leading_colons(&head.text);
    let [at] = registry.arg_indices_for_role(head, &args, ArgRole::Body)[..] else {
        return None;
    };
    (at + 2 == words.len() && words[at + 1].braced_literal).then_some(at + 1)
}

fn written_name(word: &CommandWord) -> &str {
    word.raw.strip_prefix('"').unwrap_or(&word.raw)
}

/// The text inside a braced or quoted word.
fn quoted_content(raw: &str) -> Option<&str> {
    let braced = raw.strip_prefix('{').and_then(|raw| raw.strip_suffix('}'));
    braced.or_else(|| raw.strip_prefix('"')?.strip_suffix('"'))
}

/// The variable that several bodies reach by one name: a namespace variable, or
/// one that the event handlers of a connection share. An array's members share
/// its entry.
fn shared_variable(cell: &VariableCellKey) -> Option<VariableCellKey> {
    match cell.root() {
        root @ VariableCellKey::Namespace { .. } => Some(root.clone()),
        VariableCellKey::Activation { identity, simple } if is_event_activation(identity) => {
            Some(VariableCellKey::Activation {
                identity: String::new(),
                simple: simple.clone(),
            })
        }
        _ => None,
    }
}

/// The join of every value the unit's functions store in each shared variable.
#[derive(Debug, Default)]
pub(crate) struct SharedStores {
    variables: HashMap<VariableCellKey, TaintLattice>,
    /// Simple names that a store of a changeable value writes, where SSA could
    /// not tell which variable the name reaches.
    unplaced: HashSet<Vec<u8>>,
    /// Whether some code may store to a variable it does not name.
    opaque: bool,
    /// Where the document holds a body that is analysed on its own.
    bodies: Vec<Range<usize>>,
}

impl SharedStores {
    /// No stores yet, for a module with these separately analysed `bodies`.
    pub(crate) fn new<'f>(module: &Module, bodies: impl Iterator<Item = &'f FunctionUnit>) -> Self {
        let bodies = bodies
            .filter_map(|fu| executed_source(fu, module))
            .filter_map(|executed| {
                let ExecutedScriptMapping::Contiguous { base } = executed.mapping else {
                    return None;
                };
                let start = base as usize;
                (*executed.origin.source_image() == module.source)
                    .then(|| start..start + executed.text.bytes().len())
            })
            .collect();
        Self {
            bodies,
            ..Self::default()
        }
    }

    /// The shared variables `ssa` names, by symbol.
    pub(crate) fn variables(ssa: &SsaFunction) -> impl Iterator<Item = (Symbol, VariableCellKey)> {
        ssa.cell_symbols()
            .filter_map(|(symbol, cell)| Some((symbol, shared_variable(cell)?)))
    }

    /// Give each shared variable its value on entry: what some function
    /// stores there, or clean when none stores anything tainted.
    fn seed_incoming(&self, taints: &mut HashMap<ValueKey, TaintLattice>, ssa: &SsaFunction) {
        for (symbol, root) in Self::variables(ssa) {
            let unknown = self.opaque
                || matches!(
                    &root,
                    VariableCellKey::Namespace { simple, .. }
                    | VariableCellKey::Activation { simple, .. }
                        if self.unplaced.contains(simple.as_bytes())
                );
            let stored = if unknown {
                TaintLattice::tainted()
            } else {
                self.variables
                    .get(&root)
                    .copied()
                    .unwrap_or_else(TaintLattice::clean)
            };
            taints
                .entry((symbol, 0))
                .and_modify(|value| *value = value.join(stored))
                .or_insert(stored);
        }
    }

    /// Note the stores in `fu` whose variable or value its SSA does not give. A
    /// procedure that only another uncalled procedure calls, for one, has no
    /// resolved names at all.
    pub(crate) fn record_unplaced(
        &mut self,
        fu: &FunctionUnit,
        module: &Module,
        registry: FactView<'_>,
    ) {
        let metadata = InvocationMetadataContext::for_module(registry, module);
        let executed = executed_source(fu, module);
        let source = executed.map_or(&module.source, |executed| match executed.mapping {
            ExecutedScriptMapping::Contiguous { .. } => executed.origin.source_image(),
            ExecutedScriptMapping::Materialised => &executed.text,
        });
        for statement in fu.ssa.blocks.values().flat_map(|block| &block.statements) {
            let (names, known_value) = match &statement.statement {
                Statement::AssignExpr { name, .. } | Statement::AssignValue { name, .. } => {
                    (std::slice::from_ref(name), true)
                }
                Statement::Call {
                    defs,
                    tokens: Some(tokens),
                    span,
                    ..
                } => {
                    self.opaque |= tokens.synthetic == Some(SyntheticMarker::DictionaryScopeEntry);
                    if tokens.has_unproved_source_binding() {
                        self.record_mentions(source.bytes(), *span, registry);
                    } else {
                        self.opaque |= possible_variable_name_operands_with_metadata_context(
                            registry, metadata, tokens,
                        )
                        .is_some_and(|names| names.unknown_residual());
                    }
                    // The commands inside a condition or a word are not kept,
                    // so neither are the values they write.
                    let known_value = !matches!(
                        tokens.synthetic,
                        Some(SyntheticMarker::Condition | SyntheticMarker::WordEffects(_))
                    );
                    (defs.as_slice(), known_value)
                }
                Statement::UpFrame { span, .. } | Statement::Barrier { span, .. } => {
                    self.record_mentions(source.bytes(), *span, registry);
                    continue;
                }
                _ => continue,
            };
            for name in names {
                let simple = simple_name(name);
                let placed = statement
                    .defs
                    .keys()
                    .any(|&symbol| simple_name(fu.ssa.var_name(symbol)) == simple);
                if !placed || !known_value {
                    self.unplaced.insert(simple.to_vec());
                }
            }
        }
    }

    /// Any word in code that no analysis follows may name a variable it writes.
    /// A body analysed on its own reports itself.
    fn record_mentions(&mut self, source: &[u8], span: Span, registry: FactView<'_>) {
        let statement = span.start() as usize..span.end() as usize;
        let Some(text) = source.get(statement.clone()) else {
            self.opaque = true;
            return;
        };
        let mut text = text.to_vec();
        for body in &self.bodies {
            if statement.start < body.start && body.end <= statement.end {
                text[body.start - statement.start..body.end - statement.start].fill(b' ');
            }
        }
        match String::from_utf8(text) {
            Ok(text) => self.record_script(&text, registry, 0),
            Err(_) => self.opaque = true,
        }
    }

    fn record_script(&mut self, script: &str, registry: FactView<'_>, depth: u32) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            self.opaque = true;
            return;
        }
        let config = LexerConfig::for_profile(registry.profile());
        for words in tokenise_command_words(script, config) {
            if stores_a_literal(&words, registry) {
                continue;
            }
            self.opaque |= writes_a_computed_name(&words, registry);
            let script = only_literal_script(&words, registry);
            for (at, word) in words.iter().enumerate() {
                // The commands of a script name what it writes.
                if script != Some(at) {
                    self.record_word(word, &config);
                }
                if let Some(inner) = quoted_content(&word.raw) {
                    self.record_script(inner, registry, depth + 1);
                }
                for inner in command_subst_texts_with_config(&word.raw, config) {
                    self.record_script(&inner, registry, depth + 1);
                }
            }
        }
    }

    /// The names `word` can give: its value, the elements of that value as a
    /// list, and the array of an element with a computed index.
    fn record_word(&mut self, word: &CommandWord, config: &LexerConfig) {
        if word.substituted {
            if let Some((array, _)) = written_name(word).split_once('(')
                && let Some(array) = recorded_word_value(array, false, config)
            {
                self.record_name(&array);
            }
            return;
        }
        let Some(value) = recorded_word_value(&word.text, word.braced_literal, config) else {
            self.opaque = true;
            return;
        };
        self.record_name(&value);
        for element in split_list_in(&value, config.escapes).into_iter().flatten() {
            self.record_name(&element);
        }
    }

    fn record_name(&mut self, name: &str) {
        self.unplaced.insert(simple_name(name).to_vec());
    }

    /// Add what one function stores, and name the variables that changed.
    pub(crate) fn record(
        &mut self,
        taints: &HashMap<ValueKey, TaintLattice>,
        ssa: &SsaFunction,
    ) -> Vec<VariableCellKey> {
        let variables: HashMap<_, _> = Self::variables(ssa).collect();
        let mut changed = Vec::new();
        for (&(symbol, version), &taint) in taints {
            let Some(root) = variables.get(&symbol) else {
                continue;
            };
            if version == 0 || !taint.is_tainted() || taint.is_conservative_global_seed_only() {
                continue;
            }
            let known = self.variables.get(root);
            let joined = known.map_or(taint, |old| old.join(taint));
            if known != Some(&joined) {
                self.variables.insert(root.clone(), joined);
                changed.push(root.clone());
            }
        }
        changed
    }
}

/// The taint of a read whose variable some path leaves unset, or that a word or
/// a condition wrote. Such a read has no proved version, but its value still
/// comes from the writes that SSA joins.
pub(super) fn positioned_read_taint<S: std::hash::BuildHasher>(
    read: SsaReadReference,
    point: SsaSourceView<'_>,
    position: (&SourceSite, &str),
    registry: FactView<'_>,
    taints: &HashMap<ValueKey, TaintLattice, S>,
) -> TaintLattice {
    let after = read_after_writes_taint(read, point, position, registry, taints);
    match version_before_word_writes(read.symbol, point, position, registry) {
        Some(version) => after.join(
            taints
                .get(&(read.symbol, version))
                .copied()
                .unwrap_or_else(TaintLattice::clean),
        ),
        None => after,
    }
}

/// The version `symbol` had before the statement's own substitutions replaced
/// it, when one of those writes comes after the read, as in `"$a[set a 1]"`.
fn version_before_word_writes(
    symbol: Symbol,
    point: SsaSourceView<'_>,
    (site, spelling): (&SourceSite, &str),
    registry: FactView<'_>,
) -> Option<Version> {
    let (block, index) = point.point()?;
    let statements = &point.function().blocks.get(&block)?.statements;
    let marker = index.checked_sub(1)?;
    tcl_lowering::ssa::word_effects_host(statements, marker)?;
    let marker = &statements[marker];
    marker.defs.get(&symbol)?;
    let before = marker.uses.get(&symbol).copied()?;
    let contents = point.read_contents_at(site, spelling, registry);
    let since_start = statements[index].statement.span().start()..site.span.start();
    let precedes = |write: &u32| since_start.contains(write);
    let is_replaced_first = contents.is_some_and(|contents| match &contents.origin {
        ContentsOrigin::WrittenAt(at) => precedes(at),
        ContentsOrigin::Alternatives { writes, .. } => {
            !writes.is_empty() && writes.iter().all(precedes)
        }
        _ => false,
    });
    (!is_replaced_first).then_some(before)
}

fn read_after_writes_taint<S: std::hash::BuildHasher>(
    read: SsaReadReference,
    point: SsaSourceView<'_>,
    (site, spelling): (&SourceSite, &str),
    registry: FactView<'_>,
    taints: &HashMap<ValueKey, TaintLattice, S>,
) -> TaintLattice {
    let ssa = point.function();
    let reaching = || {
        let (symbol, version) = point.read_occurrence_reference(site, spelling)?;
        let contents = point.read_contents_at(site, spelling, registry)?;
        let is_unset_on_entry = matches!(
            ssa.cell_key(symbol),
            Some(VariableCellKey::Activation { identity, .. }) if !is_event_activation(identity)
        );
        let is_clean_on_entry = is_unset_on_entry
            && taints
                .get(&(symbol, 0))
                .is_none_or(|entry| !entry.is_tainted());
        if !contents.observed
            && (is_clean_on_entry || !contents.includes_incoming)
            && writes_only_literals(&contents.origin, point, registry)
        {
            return Some(TaintLattice::clean());
        }
        let is_known = !contents.unknown_residual || is_marked_write(ssa, symbol, version);
        let taint = taints.get(&(symbol, version)).filter(|_| version != 0);
        let entry = match taints.get(&(symbol, 0)) {
            _ if !joins_entry(ssa, (symbol, version)) => TaintLattice::clean(),
            Some(taint) => *taint,
            None if is_unset_on_entry => TaintLattice::clean(),
            None => TaintLattice::tainted(),
        };
        is_known.then_some(taint?.join(entry))
    };
    if read.version.is_none()
        && let Some(taint) = reaching()
    {
        return taint;
    }
    read_reference_taint(ssa, read, taints)
}

/// Whether every write in `origin` is a command that stores a value the program
/// spells out. SSA has no version for a write in another frame's script or in an
/// arm of a nested `switch`.
fn writes_only_literals(
    origin: &ContentsOrigin,
    point: SsaSourceView<'_>,
    registry: FactView<'_>,
) -> bool {
    let writes = match origin {
        ContentsOrigin::WrittenAt(at) => std::slice::from_ref(at),
        ContentsOrigin::Alternatives { writes, .. } if !writes.is_empty() => writes,
        _ => return false,
    };
    let image = || {
        let tokens = point.source_tokens()?;
        tokens
            .source_binding()?
            .original_argument_source_image(tokens)
    };
    image().is_some_and(|image| {
        writes.iter().all(|&at| {
            let command = image.bytes().get(at as usize..);
            command
                .and_then(|command| std::str::from_utf8(command).ok())
                .is_some_and(|command| starts_with_literal_store(command, registry))
        })
    })
}

/// Whether `text` starts with a command such as `set x 1`. The rest of its line
/// may close the script that holds it.
fn starts_with_literal_store(text: &str, registry: FactView<'_>) -> bool {
    let config = LexerConfig::for_profile(registry.profile());
    let commands = tokenise_command_words(text.lines().next().unwrap_or_default(), config);
    commands
        .first()
        .and_then(|words| words.get(..3))
        .is_some_and(|words| stores_a_literal(words, registry))
}

/// Whether `head` replaces its first word's value, as `set` does and `append`
/// does not. `incr` always leaves an integer.
fn replaces_value(head: &str, registry: FactView<'_>) -> bool {
    registry
        .get(tcl_syntax::naming::without_leading_colons(head))
        .is_some_and(|spec| {
            matches!(
                spec.lowering_hook,
                Some(LoweringHookId::Set | LoweringHookId::Incr)
            )
        })
}

/// Whether some path brings a variable's value on entry to `key`.
fn joins_entry(ssa: &SsaFunction, key: ValueKey) -> bool {
    let mut seen = HashSet::from([key.1]);
    let mut pending = vec![key.1];
    while let Some(version) = pending.pop() {
        if version == 0 {
            return true;
        }
        let phis = ssa.blocks.values().flat_map(|block| &block.phis);
        for phi in phis.filter(|phi| (phi.name, phi.version) == (key.0, version)) {
            pending.extend(phi.incoming.values().filter(|from| seen.insert(**from)));
        }
    }
    false
}

/// Whether `version` is what the commands in a word or a condition left.
fn is_marked_write(ssa: &SsaFunction, symbol: Symbol, version: Version) -> bool {
    let mut version = version;
    // An unseen call gives each variable a new version of the same value.
    while let Some(prior) = ssa
        .value_clobbers
        .values()
        .flat_map(|markers| markers.values())
        .filter_map(|versions| versions.get(&symbol))
        .find_map(|&(prior, fresh)| (fresh == version && prior != version).then_some(prior))
    {
        version = prior;
    }
    let states_its_writes = |statements: &[SsaStatement], index: usize| {
        let statement = &statements[index].statement;
        match statement.synthetic_marker() {
            Some(SyntheticMarker::Condition | SyntheticMarker::WordEffects(_)) => true,
            // One beside a `catch` or a `try` stands ahead of its host.
            Some(SyntheticMarker::ArmWrites) => {
                tcl_lowering::ssa::arm_writes_host(statements, index).is_none()
            }
            _ => matches!(statement, Statement::Switch { .. }),
        }
    };
    ssa.blocks.values().any(|block| {
        let statements = &block.statements;
        (0..statements.len()).any(|index| {
            statements[index].defs.get(&symbol) == Some(&version)
                && states_its_writes(statements, index)
        })
    })
}

/// The taint of one source read. A read with no single version, such as a
/// global that a procedure cannot prove set, still sees a value that this
/// function or another one stored in the variable. Any other value is unknown.
pub(super) fn read_reference_taint<S: std::hash::BuildHasher>(
    ssa: &SsaFunction,
    read: SsaReadReference,
    taints: &HashMap<ValueKey, TaintLattice, S>,
) -> TaintLattice {
    let symbol = read.symbol;
    if let Some(version) = read.version {
        return taints
            .get(&(symbol, version))
            .copied()
            .unwrap_or_else(TaintLattice::tainted);
    }
    let is_shared = ssa.cell_key(symbol).and_then(shared_variable).is_some();
    if !is_shared || !taints.contains_key(&(symbol, 0)) {
        return TaintLattice::tainted();
    }
    taints
        .iter()
        .filter(|((stored, _), _)| *stored == symbol)
        .fold(TaintLattice::clean(), |joined, (_, &taint)| {
            joined.join(taint)
        })
}

/// Run intra-procedural taint propagation over one SSA function.
///
/// Returns a map from `(variable_name, ssa_version)` to its taint
/// lattice value. Propagation owns every value it decides: each definition
/// it reaches and each formal's starting value (seeded by
/// [`seed_entry_taints`]) has an explicit entry, so a reader that finds no
/// entry for a version it holds is looking at a value propagation never
/// described (an incoming non-local cell, an unreached definition) and
/// treats it as unknown. During the fixpoint an absent version is the
/// bottom of the lattice, clean, so a loop's back edge starts optimistic.
///
/// Sources are identified by [`is_taint_source`]. Propagation follows
/// SSA phi-join semantics with SCCP edge-level reachability: a phi
/// predecessor only contributes if its incoming CFG edge is executable,
/// preventing taint from propagating through SCCP-proven dead branches.
///
/// Optional inputs:
/// * `rendered_props` — when present, values are coloured using
///   rendered-string properties (`PATH_PREFIXED`, `NON_DASH_PREFIXED`,
///   `CRLF_FREE`).
/// * `interproc` — when present, calls to known user procs apply the
///   proc summary's passthrough-parameter rule, and procs marked
///   `writes_global` taint the version-0 entry of every global in the
///   map (conservative).
/// * `dialect` — when `"f5-irules"` / `"irules"`, iRules-specific
///   namespace-prefixed commands (`HTTP::`, `URI::`, …) are treated
///   as taint sources.
/// * `param_taints` — entry taints seeded by the interprocedural
///   solve: the join of what each seen call site passes the named
///   parameter. A parameter it does not name starts clean.
/// * `taint_summaries` — colour-aware return summaries from the
///   interprocedural solve; when present, internal calls apply the
///   full return-summary transfer (`apply_proc_return_summary`)
///   instead of the conservative single-passthrough rule.
/// * `instance_classes` — precomputed function-local receiver facts. The
///   summary solver reuses this across its clean run and every parameter ×
///   colour scenario instead of repeating the same receiver CFG fixpoint.
#[must_use]
pub(crate) fn propagate_taints(
    graph: &TaintGraph<'_>,
    inputs: TaintPropagationInputs<'_>,
) -> HashMap<ValueKey, TaintLattice> {
    let TaintPropagationInputs {
        registry,
        rendered_props,
        interproc,
        source,
        param_taints,
        taint_summaries,
        instance_classes,
        shared_stores,
    } = inputs;
    let dialect = source.dialect;
    let TaintGraph {
        cfg,
        ssa,
        sccp,
        preds,
        order,
        ..
    } = graph;

    // Precompute the set of known procedure names once so per-call
    // resolution in `interproc_call_taint` is O(1) rather than
    // O(procedures) per call site. The solve's summaries take
    // precedence (their key set).
    let known_procs: Option<HashSet<tcl_binding::command_binding::ir::ProcedureId>> =
        match (taint_summaries, interproc) {
            (Some(s), _) => Some(s.keys().copied().collect()),
            (None, Some(ia)) => Some(ia.procedures.keys().copied().collect()),
            (None, None) => None,
        };
    let ctx = TaintCtx {
        registry,
        ssa,
        interproc,
        known_procs: known_procs.as_ref(),
        dialect,
        source,
        taint_summaries,
        instance_classes: Some(instance_classes),
        source_position: None,
        source_tokens: None,
        word_offset: None,
        source_word: None,
    };

    let mut taints: HashMap<ValueKey, TaintLattice> = HashMap::new();
    seed_entry_taints(
        &mut taints,
        ssa,
        cfg,
        interproc,
        param_taints,
        registry,
        source,
    );
    if let Some(stores) = shared_stores {
        stores.seed_incoming(&mut taints, ssa);
    }
    seed_original_script_unknown_taints(&mut taints, ssa);

    let mut changed = true;
    while changed {
        changed = false;
        for bn in order {
            if !sccp.executable_blocks.contains(bn) {
                continue;
            }
            let Some(ssa_block) = ssa.blocks.get(bn) else {
                continue;
            };
            changed |= propagate_phi_taints(&mut taints, ssa_block, *bn, preds, graph);
            changed |= propagate_statement_taints(&mut taints, *bn, graph, ctx, rendered_props);
        }
    }

    if cfg.has_opaque_native_accesses() {
        widen_opaque_native_taints(&mut taints, ssa);
    }
    taints
}

/// Source names have no complete current-contents coverage. Keep every issued
/// SCRIPT version unknown for raw taint/interprocedural consumers; only the
/// separate owned literal-read advisory may use a positive source constant.
fn seed_original_script_unknown_taints(
    taints: &mut HashMap<ValueKey, TaintLattice>,
    ssa: &SsaFunction,
) {
    let symbols: HashSet<_> = ssa.original_script_source_symbols().collect();
    if symbols.is_empty() {
        return;
    }
    for &symbol in &symbols {
        taints.insert((symbol, 0), TaintLattice::tainted());
    }
    for block in ssa.blocks.values() {
        for (&symbol, &version) in block.entry_versions.iter().chain(&block.exit_versions) {
            if symbols.contains(&symbol) {
                taints.insert((symbol, version), TaintLattice::tainted());
            }
        }
        for phi in &block.phis {
            if symbols.contains(&phi.name) {
                taints.insert((phi.name, phi.version), TaintLattice::tainted());
                for &version in phi.incoming.values() {
                    taints.insert((phi.name, version), TaintLattice::tainted());
                }
            }
        }
        for statement in &block.statements {
            for (&symbol, &version) in statement.uses.iter().chain(&statement.defs) {
                if symbols.contains(&symbol) {
                    taints.insert((symbol, version), TaintLattice::tainted());
                }
            }
        }
    }
    for versions in ssa
        .value_clobbers
        .values()
        .flat_map(|markers| markers.values())
    {
        for (&symbol, &(prior, fresh)) in versions {
            if symbols.contains(&symbol) {
                taints.insert((symbol, prior), TaintLattice::tainted());
                taints.insert((symbol, fresh), TaintLattice::tainted());
            }
        }
    }
}

/// Compatibility taint maps cannot name the stores made by an opaque invocation.
/// Only already represented SSA keys are widened; no variable names are created.
fn widen_opaque_native_taints(taints: &mut HashMap<ValueKey, TaintLattice>, ssa: &SsaFunction) {
    // Named SSA versions cannot describe stores made by this invocation.
    // Retain the opaque residual even when no explicit definition exists.
    for block in ssa.blocks.values() {
        for (&symbol, &version) in block.entry_versions.iter().chain(&block.exit_versions) {
            taints.insert((symbol, version), TaintLattice::tainted());
        }
        for phi in &block.phis {
            taints.insert((phi.name, phi.version), TaintLattice::tainted());
            for &version in phi.incoming.values() {
                taints.insert((phi.name, version), TaintLattice::tainted());
            }
        }
        for statement in &block.statements {
            for (&symbol, &version) in statement.uses.iter().chain(&statement.defs) {
                taints.insert((symbol, version), TaintLattice::tainted());
            }
        }
    }
}

pub(super) fn is_actual_formal_entry(
    ssa: &SsaFunction,
    symbol: Symbol,
    name: &str,
    source: TaintSourceContext<'_>,
) -> bool {
    let Some(key) = ssa.cell_key(symbol) else {
        return false;
    };
    if !matches!(
        key.root(),
        tcl_names::variable::VariableCellKey::Activation { .. }
    ) {
        return false;
    }
    if source.authored_body_formal(ssa, name) {
        return true;
    }
    if source.allows_nominal_metadata() {
        return true;
    }
    let (Some(module), Some(body)) = (source.module(), source.body_id()) else {
        return false;
    };
    module
        .procedures
        .get(&body)
        .is_some_and(|procedure| procedure.params.iter().any(|formal| formal == name))
}

/// Seed the initial taint map: every formal's starting value, version-0
/// global reads when a reachable callee writes globals, and registry-declared
/// external inputs.
pub(super) fn seed_entry_taints(
    taints: &mut HashMap<ValueKey, TaintLattice>,
    ssa: &SsaFunction,
    cfg: &CfgFunction,
    interproc: Option<&InterproceduralAnalysis>,
    param_taints: Option<&HashMap<String, TaintLattice>>,
    registry: FactView<'_>,
    source: TaintSourceContext<'_>,
) {
    // Every formal's starting value has an explicit entry: the join of what
    // the call sites the solve has seen pass (`param_taints`), and clean when
    // no seen caller passes a tainted value. A default is a literal word, so
    // it is static. Readers then never meet a formal's entry slot unset.
    for (sym, cell) in ssa.cell_symbols() {
        if !matches!(
            cell.root(),
            tcl_names::variable::VariableCellKey::Activation { .. }
        ) {
            continue;
        }
        let name = ssa.var_name(sym);
        if !is_actual_formal_entry(ssa, sym, name, source) {
            continue;
        }
        let entry = param_taints
            .and_then(|pt| pt.get(name))
            .copied()
            .unwrap_or_else(TaintLattice::clean);
        taints.insert((sym, 0), entry);
    }

    // Seed: when a callee reachable from the current function writes
    // to global scope, taint version-0 reads of global/namespace
    // variables that this function actually touches. Scoping to
    // reachable callees prevents an unrelated helper proc's global
    // writes from polluting functions that never invoke it; scanning
    // *every* block's entry_versions (plus statement uses / phi
    // incomings) ensures we discover globals even when the entry
    // block has no seeded versions.
    if let Some(ia) = interproc
        && reachable_writes_global(ssa, cfg, ia, source, registry)
    {
        for symbol in collect_global_reads(ssa) {
            taints
                .entry((symbol, 0))
                .or_insert_with(TaintLattice::conservative_global_seed);
        }
    }

    // Registry-declared external inputs colour only their original physical
    // root-global cells. Display aliases and array labels cannot select them.
    let Some((entry, profile)) = source.incoming_native_global_context() else {
        // Missing physical origin contributes no seed. Authored formals and
        // unknown SCRIPT contents retain their independent transfers.
        return;
    };
    let surface = Some(profile.surface_query());
    for (symbol, cell) in ssa.cell_symbols() {
        let Some(global) = cell.incoming_root_global(entry) else {
            continue;
        };
        let Ok(name) = global.name().try_utf8() else {
            continue;
        };
        let Some(spec) = registry.special_var_in_dialect(name, surface) else {
            continue;
        };
        if global.is_element() && spec.kind != tcl_registry::special_vars::SpecialVarKind::Array {
            continue;
        }
        let Some(colour) = spec.read_taint else {
            continue;
        };
        let incoming = TaintLattice::from_colours(reg_colour(colour));
        taints
            .entry((symbol, 0))
            .and_modify(|value| *value = value.join(incoming))
            .or_insert(incoming);
    }
}

/// Join phi taints from edge-executable predecessors into `taints` for one
/// block. Returns `true` if any lattice value changed.
fn propagate_phi_taints(
    taints: &mut HashMap<ValueKey, TaintLattice>,
    ssa_block: &tcl_lowering::ssa::SsaBlock,
    bn: BlockId,
    preds: &FxHashMap<BlockId, FxHashSet<BlockId>>,
    graph: &TaintGraph<'_>,
) -> bool {
    let mut changed = false;
    // Phi nodes: join taint from edge-executable predecessors only.
    // Using executable_edges (not just executable_blocks) ensures
    // taint does not flow through SCCP-proven dead branches.
    for phi in &ssa_block.phis {
        let exec_preds = preds.get(&bn).map_or_default(|ps| {
            ps.iter()
                .filter(|p| graph.passes(**p, bn))
                .collect::<Vec<_>>()
        });

        if exec_preds.is_empty() {
            continue;
        }

        // Use `Option` to distinguish "no predecessor seen yet"
        // from "clean with no mitigations". The join's intersect
        // semantics for mitigations needs an identity of
        // "all mitigations set" that we don't have a sentinel
        // for; instead, the first incoming value becomes the
        // accumulator directly and subsequent ones join into it.
        let mut phi_taint: Option<TaintLattice> = None;
        for pred in exec_preds {
            let ver = phi.incoming.get(pred).copied().unwrap_or(0);
            // Include version-0 incomings: they represent
            // enclosing-scope reads (possibly pre-seeded with
            // taint when a reachable callee writes globals).
            let incoming = taints
                .get(&(phi.name, ver))
                .copied()
                .unwrap_or(TaintLattice::clean());
            phi_taint = Some(match phi_taint {
                Some(existing) => existing.join(incoming),
                None => incoming,
            });
        }

        let Some(phi_taint) = phi_taint else { continue };
        let key = (phi.name, phi.version);
        let merged = match taints.get(&key) {
            Some(&old) => old.join(phi_taint),
            None => phi_taint,
        };
        if taints.get(&key) != Some(&merged) {
            taints.insert(key, merged);
            changed = true;
        }
    }
    changed
}

/// What the statement at `point` leaves in `name`, for an opaque `switch` and
/// for a marker that stands for the commands in a word or a condition.
fn marked_write_taint(
    graph: &TaintGraph<'_>,
    (block, index): (BlockId, usize),
    name: &str,
    taints: &HashMap<ValueKey, TaintLattice>,
    ctx: TaintCtx<'_>,
) -> Option<TaintLattice> {
    let statements = &graph.ssa.blocks.get(&block)?.statements;
    let marker = statements.get(index)?;
    if matches!(marker.statement, Statement::Switch { .. }) {
        let taint = held_script_write_taint(
            &marker.statement,
            name,
            (graph.ssa, block, index),
            taints,
            ctx.at(marker.statement.span().start()),
        );
        return Some(taint.unwrap_or_else(TaintLattice::tainted));
    }
    let surfaces = match marker.statement.tokens()?.synthetic? {
        SyntheticMarker::Condition => match &graph.cfg.blocks.get(&block)?.terminator {
            Some(Terminator::Branch { condition, .. }) => {
                expression_command_substitution_surfaces(condition)
            }
            _ => return Some(TaintLattice::tainted()),
        },
        SyntheticMarker::WordEffects(_) => {
            let Some(host) = tcl_lowering::ssa::word_effects_host(statements, index) else {
                return Some(TaintLattice::tainted());
            };
            evaluated_command_substitution_surfaces(&statements[host].statement, ctx.registry)
        }
        _ => return None,
    };
    if surfaces.opaque {
        return Some(TaintLattice::tainted());
    }
    let taint = embedded_write_taint(
        &surfaces.texts,
        surfaces.conditional,
        name,
        (graph.ssa, block, index),
        taints,
        ctx.at(marker.statement.span().start()),
    );
    Some(taint.unwrap_or_else(TaintLattice::tainted))
}

/// Give each version that unseen code at `marker` starts the taint the variable
/// had before it. A later read in the block needs the entry on the first pass:
/// it takes a missing one for an unknown value, and a join never undoes that.
fn propagate_clobbers(
    taints: &mut HashMap<ValueKey, TaintLattice>,
    ssa: &SsaFunction,
    block: BlockId,
    marker: usize,
) -> bool {
    let versions = ssa
        .value_clobbers
        .get(&block)
        .and_then(|markers| markers.get(&marker));
    let mut changed = false;
    for (&symbol, &(prior, fresh)) in versions.into_iter().flatten() {
        let Some(&before) = taints.get(&(symbol, prior)) else {
            continue;
        };
        let key = (symbol, fresh);
        let joined = taints
            .get(&key)
            .map_or(before, |&current| current.join(before));
        if taints.get(&key) != Some(&joined) {
            taints.insert(key, joined);
            changed = true;
        }
    }
    changed
}

/// Apply the per-statement taint transfer for one block's statements,
/// merging results into `taints`. Returns `true` if any value changed.
pub(super) fn propagate_statement_taints(
    taints: &mut HashMap<ValueKey, TaintLattice>,
    block_id: BlockId,
    graph: &TaintGraph<'_>,
    ctx: TaintCtx<'_>,
    rendered_props: Option<&HashMap<ValueKey, RenderedValueProps>>,
) -> bool {
    let ssa = graph.ssa;
    let Some(ssa_block) = ssa.blocks.get(&block_id) else {
        return false;
    };
    let mut changed = false;
    for (statement_index, ssa_stmt) in ssa_block.statements.iter().enumerate() {
        let stmt = &ssa_stmt.statement;
        for (&var, &ver) in &ssa_stmt.defs {
            let destruction = ssa_stmt.destruction_defs.contains(&var);
            // Deletion supplies no value or sanitizer result. Retain the
            // predecessor's possible taint even for an unconditional tombstone;
            // completed reads and callback stores have their own receipts.
            let mut inferred = if destruction {
                ssa_stmt
                    .uses
                    .get(&var)
                    .and_then(|version| taints.get(&(var, *version)))
                    .copied()
                    .unwrap_or_else(TaintLattice::clean)
            } else if let Some(taint) = marked_write_taint(
                graph,
                (block_id, statement_index),
                ssa.var_name(var),
                taints,
                ctx,
            ) {
                taint
            } else {
                evaluate_taint_def_at(
                    stmt,
                    var,
                    &ssa_stmt.uses,
                    &*taints,
                    ctx,
                    ssa,
                    Some((block_id, statement_index)),
                )
            };
            // A name an opaque `switch`'s arms may write keeps the taint it had
            // when no arm runs.
            if tcl_lowering::ssa::has_arm_may_defs(stmt)
                && ssa_stmt.may_defs.contains(&var)
                && let Some(before) = ssa_stmt
                    .uses
                    .get(&var)
                    .and_then(|&prior| taints.get(&(var, prior)))
            {
                inferred = inferred.join(*before);
            }
            // Enrich the inferred taint with rendered-property
            // colours when available.
            if !destruction
                && let Some(rp) = rendered_props
                && let Some(p) = rp.get(&(var, ver))
            {
                inferred = colour_from_rendered(inferred, *p);
            }
            let key = (var, ver);
            let merged = match taints.get(&key) {
                Some(&old) => old.join(inferred),
                None => inferred,
            };
            if taints.get(&key) != Some(&merged) {
                taints.insert(key, merged);
                changed = true;
            }
        }
        changed |= propagate_clobbers(taints, ssa, block_id, statement_index);
    }
    changed | propagate_clobbers(taints, ssa, block_id, usize::MAX)
}
