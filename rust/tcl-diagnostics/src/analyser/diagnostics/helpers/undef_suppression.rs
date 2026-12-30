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

//! `UndefSuppression`: the name-level facts that excuse a possibly undefined read, and their construction.

use super::super::dataflow::spelled_names;
use super::existence_guards::{block_dominated_by, collect_existence_guards};
use super::hidden_writes::{
    collect_expr_cmd_sub_writes, collect_script_concat_writes, collect_unseen_call_sites,
};
use super::phi_undef::{
    CallStepMap, PhiUndefCtx, PhiUndefMemo, SinglePass, UndefIndexMaps, build_phi_undef_index,
    call_steps, phi_can_undef,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::HashSet;
use tcl_binding::command_binding::SourceRuntimeReachability;
use tcl_binding::command_binding::cfg::BlockId;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::variable_bindings::FunctionSourceTokens;
use tcl_dialect::model::SurfaceQuery;

/// Name-level suppression context for the `return`-value phi-from-undef W210
/// pass, harvested from `dict with` / `dict update` and qualified `variable`
/// declarations.
#[derive(Default)]
pub(in super::super) struct UndefSuppression {
    /// A `dict with` / `dict update` is present (enables the key-aware gate).
    has_dict_with: bool,
    /// At least one dict-with target's value shape is statically unknown.
    dict_with_any_unknown: bool,
    /// Whether a `dict with` whose lookup is not settled opens a dictionary
    /// of unknown shape. Only a read with no proof of its own rests on it.
    unsettled_dict_with: bool,
    /// Keys provably unpacked by some known-literal dict-with target.
    pub(super) dict_with_known_keys: HashSet<String>,
    /// The dict-with target variable names themselves.
    dict_vars: HashSet<String>,
    /// Names with a concrete (version > 0) statement/phi definition.
    explicitly_defined: HashSet<String>,
    /// Local-alias tails declared by a qualified `variable ns::tail`.
    alias_tails: FxHashSet<String>,
    /// Where a command substitution buried inside an `expr` argument writes
    /// a name (`set e [expr {[catch {…} tmp] || $tmp}]` writes `tmp` during
    /// expr evaluation): per name, each `(block, statement)` that writes it.
    /// The `[…]` is opaque to SSA def tracking, so a `$tmp` read in the same
    /// expression or after it looks read-before-set; a read before it is
    /// still one. Suppress-only.
    cmd_sub_writes: FxHashMap<String, Vec<(BlockId, usize)>>,
    /// Where code the module cannot see runs: each `(block, statement)` of a
    /// marker for it ([`tcl_lowering::ssa::is_unseen_call_marker`]). A name nothing in
    /// the function assigns may be one that code set, so a read of it that
    /// follows a marker is no read before it is set. Suppress-only.
    unseen_call_sites: Vec<(BlockId, usize, bool)>,
    /// Merges of the entry binding with values written since: what such a
    /// merge lacks, code the module cannot see may have supplied.
    entry_merges: FxHashSet<(
        tcl_names::variable::VariableCellKey,
        tcl_lowering::ssa::Version,
    )>,
    /// Names written by a `Traits::SCRIPT_CONCATENATES_ARGS` call whose
    /// script the lowering left as an opaque barrier — `eval set l2 hello`
    /// really does set `l2` in the caller's own frame, but its words reach
    /// the IR as barrier arguments with no def attached, so a later
    /// `puts $l2` would look read-before-set.  Name-level, suppress-only.
    script_concat_writes: FxHashSet<String>,
    /// `(name, version)` pairs killed by an `unset` — undef at their reads,
    /// so a direct read of one is read-before-set just like a version-0
    /// origin.
    pub(in super::super) killed: FxHashSet<(
        tcl_names::variable::VariableCellKey,
        tcl_lowering::ssa::Version,
    )>,
    pub(in super::super) call_steps: CallStepMap,
    /// Phi versions that can be undefined on some executable path
    /// (a one-branch `set y 1` merge, or a try-handler merge). A statement
    /// read of one is read-before-set; the def-use pass can't express this
    /// because the read targets the *phi* version, not a version-0 origin.
    pub(in super::super) can_undef: FxHashSet<(
        tcl_names::variable::VariableCellKey,
        tcl_lowering::ssa::Version,
    )>,
    pub(in super::super) preserved_undef: FxHashSet<(
        tcl_names::variable::VariableCellKey,
        tcl_lowering::ssa::Version,
    )>,
    /// Versions undefined only where captured scripts repeat, or where ones a
    /// constraint governs ran ([`SinglePass`]).
    pub(in super::super) repeat_only_undef: FxHashSet<(
        tcl_names::variable::VariableCellKey,
        tcl_lowering::ssa::Version,
    )>,
    /// The extents of captured scripts an implementation may repeat.
    pub(in super::super) repeated_scripts: Vec<tcl_lexer::Span>,
    /// Loop-header phi versions whose *only* undef source is the loop's entry
    /// (zero-trip) edge — the loop body assigns the variable on every back
    /// edge, so the value is defined whenever the loop ran ≥1 time. Maps each
    /// such `(name, version)` to the loop's body-block name set.
    ///
    /// A read of the version reached *after* the loop (a block outside the
    /// set) is not read-before-set: matching C Tcl — which errors only when
    /// the iterator list / condition is actually empty at runtime, not merely
    /// when it *could* be — we assume a loop that may run does run. A read
    /// *inside* the loop body (a block in the set) still fires, because a
    /// first-iteration read before the body's assignment is a genuine error.
    /// A *provably* empty loop (`foreach x {}`, or a constant-false
    /// `while`/`for` SCCP already prunes) is excluded, so it keeps firing.
    pub(in super::super) loop_entry_only_undef: FxHashMap<
        (
            tcl_names::variable::VariableCellKey,
            tcl_lowering::ssa::Version,
        ),
        FxHashSet<String>,
    >,
}

impl UndefSuppression {
    /// True when a read of `name` is suppressed by an alias declaration or a
    /// `dict with` / `dict update` unpack.  Blanket variant: an unknown-shape
    /// dict suppresses every non-concrete name (the conservative
    /// "might-have-the-key" stance, used where no truth source can confirm
    /// the dict is empty — e.g. a `return` after a `dict with` on a param).
    pub(in super::super) fn suppresses(&self, name: &str) -> bool {
        self.suppresses_strict(name) || self.dict_with_blanket(name)
    }

    /// [`Self::suppresses`] for a read the SSA form gives no version, which
    /// has no proof of its own.
    pub(in super::super) fn suppresses_unplaced(&self, name: &str) -> bool {
        self.suppresses(name) || self.unsettled_dict_with && !self.explicitly_defined.contains(name)
    }

    /// [`Self::suppresses`] for a read of the version `key`. A version in
    /// [`Self::preserved_undef`] was written by no substitution, so the
    /// condition-write suppression does not speak for it; every other one
    /// still does.
    pub(in super::super) fn suppresses_read(
        &self,
        name: &str,
        key: &(
            tcl_names::variable::VariableCellKey,
            tcl_lowering::ssa::Version,
        ),
    ) -> bool {
        if self.unsettled_dict_with && !self.explicitly_defined.contains(name) {
            return true;
        }
        if self.preserved_undef.contains(key) {
            return self.suppresses_unsubstituted(name) || self.dict_with_blanket(name);
        }
        self.suppresses(name)
    }

    /// The unknown-shape `dict with` blanket of [`Self::suppresses`].
    fn dict_with_blanket(&self, name: &str) -> bool {
        self.has_dict_with && self.dict_with_any_unknown && !self.explicitly_defined.contains(name)
    }

    /// True when reading `key` at `block` is a safe *after-loop* read of a
    /// variable the loop body defines on every iteration (see
    /// [`Self::loop_entry_only_undef`]): the version is loop-entry-only-undef
    /// and `block` is outside the loop body. A read inside the loop body still
    /// fires (first-iteration undef is real).
    pub(in super::super) fn after_loop_defined(
        &self,
        key: &(
            tcl_names::variable::VariableCellKey,
            tcl_lowering::ssa::Version,
        ),
        block: &str,
    ) -> bool {
        self.loop_entry_only_undef
            .get(key)
            .is_some_and(|body| !body.contains(block))
    }

    /// Like [`Self::suppresses`] but **without** the unknown-shape blanket —
    /// only alias tails, dict vars, and *provably-unpacked* keys suppress.
    /// Used on statement reads inside a `dict with` body, where an
    /// unknown-shape dict (e.g. an interprocedurally-empty literal
    /// SCCP cannot yet resolve) must still fire so a genuine missing-key read
    /// is not hidden.
    pub(in super::super) fn suppresses_strict(&self, name: &str) -> bool {
        self.suppresses_unsubstituted(name)
    }

    /// Whether an `expr` argument's command substitution writes `name` at
    /// or before the read at `index` of `block` — earlier in the block, or
    /// in a block that dominates it; `index` -1 is the block's terminator.
    pub(in super::super) fn written_by_substitution_before(
        &self,
        name: &str,
        ssa: &tcl_lowering::ssa::SsaFunction,
        block: BlockId,
        index: i32,
    ) -> bool {
        self.cmd_sub_writes.get(name).is_some_and(|sites| {
            sites.iter().any(|&(site, at)| {
                if site == block {
                    usize::try_from(index).map_or(true, |index| at <= index)
                } else {
                    tcl_lowering::loops::dominates(ssa, site, block)
                }
            })
        })
    }

    /// Whether the binding `key` is the one the function was entered with, or
    /// a merge of it with nothing but values.
    pub(in super::super) fn rests_on_entry(
        &self,
        key: &(
            tcl_names::variable::VariableCellKey,
            tcl_lowering::ssa::Version,
        ),
        ssa: &tcl_lowering::ssa::SsaFunction,
    ) -> bool {
        if self.killed.contains(key) {
            return false;
        }
        let version = ssa
            .cell_symbol(&key.0)
            .map_or(key.1, |symbol| ssa.binding_version(symbol, key.1));
        version == 0 || self.entry_merges.contains(&(key.0.clone(), version))
    }

    /// Whether code the module cannot see runs before the read at `index` of
    /// `block` — earlier in the block, or in a block that dominates it; `index`
    /// -1 is the block's terminator. A read in the statement a marker stands
    /// ahead of is after it, as the marker for a substitution's command stands
    /// ahead of its host. Out of sight, a procedure's callee makes an `element`
    /// of an array it is told of in more ways than it makes a variable.
    pub(in super::super) fn unseen_call_before(
        &self,
        ssa: &tcl_lowering::ssa::SsaFunction,
        block: BlockId,
        index: i32,
        element: bool,
    ) -> bool {
        self.unseen_call_sites
            .iter()
            .any(|&(site, at, every_name)| {
                if !every_name && !element {
                    false
                } else if site == block {
                    usize::try_from(index).map_or(true, |index| at < index)
                } else {
                    tcl_lowering::loops::dominates(ssa, site, block)
                }
            })
    }

    /// The name-level suppressions, none of them a substitution's write.
    fn suppresses_unsubstituted(&self, name: &str) -> bool {
        if self.alias_tails.contains(name)
            || self.dict_vars.contains(name)
            || self.script_concat_writes.contains(name)
        {
            return true;
        }
        self.has_dict_with
            && !self.explicitly_defined.contains(name)
            && self.dict_with_known_keys.contains(name)
    }
}

/// `dict with` / `dict update` key-aware suppression: record the dict-var
/// names and, when the dict value is a same-block literal (or an
/// interprocedurally-propagated SCCP const), the variables the registry's
/// plan binds from it on entry — each key `dict with` finds, each `dict
/// update` variable whose key the dictionary holds.  A value that resolves
/// to neither marks the dict shape unknown.
pub(super) fn harvest_dict_with_suppression(
    fu: &tcl_unit::api::FunctionUnit,
    considered: &HashSet<BlockId>,
    s: &mut UndefSuppression,
    rules: tcl_syntax::word_rules::WordValueRules,
    registry: tcl_registry::facts::FactView<'_>,
) {
    let dialect = fu
        .source_metadata_input()
        .map(tcl_binding::command_binding::source_input_dialect);
    for &bn in considered {
        let Some(block) = fu.cfg.blocks.get(&bn) else {
            continue;
        };
        for (idx, stmt) in block.statements.iter().enumerate() {
            let Some(tokens) = stmt.tokens() else {
                continue;
            };
            let settled = tcl_binding::registry_invocation::declaration_dictionary_scope_advice(
                registry, tokens,
            );
            let is_settled = settled.is_some();
            let Some(advice) = settled.or_else(|| {
                tcl_binding::registry_invocation::spelled_dictionary_scope_advice(
                    registry, tokens, dialect?,
                )
            }) else {
                continue;
            };
            let at = i32::try_from(idx).unwrap_or(-1);
            if dictionary_is_missing(tokens, registry)
                && !s.unseen_call_before(&fu.ssa, bn, at, true)
            {
                // Its body never runs, so nothing there is read.
                let body = advice.arguments.get(advice.plan.body_argument).cloned();
                s.dict_vars.extend(spelled_names(
                    &body.flatten().unwrap_or_default(),
                    fu.source_lexer_config(),
                ));
                continue;
            }
            s.has_dict_with = true;
            if !harvest_dictionary_keys(fu, (bn, idx), tokens, &advice, s, rules, registry) {
                if is_settled {
                    s.dict_with_any_unknown = true;
                } else {
                    s.unsettled_dict_with = true;
                }
            }
        }
    }
}

/// Whether the call reads a dictionary that is not set, and so fails before it
/// binds a name.
fn dictionary_is_missing(
    tokens: &tcl_binding::command_binding::ir::CommandTokens,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    tokens
        .source_binding()
        .and_then(|binding| binding.invocation_variable_reads.as_ref())
        .is_some_and(|reads| {
            reads.native_reads.iter().any(|read| {
                read.variable_context
                    .read_is_definitely_missing(&read.place, registry)
            })
        })
}

/// Record the names the dictionary command at `at` binds; whether its
/// dictionary's shape is known.
fn harvest_dictionary_keys(
    fu: &tcl_unit::api::FunctionUnit,
    (bn, idx): (BlockId, usize),
    tokens: &tcl_binding::command_binding::ir::CommandTokens,
    advice: &tcl_binding::registry_invocation::DeclarationDictionaryScopeAdvice,
    s: &mut UndefSuppression,
    rules: tcl_syntax::word_rules::WordValueRules,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    use tcl_registry::dictionary_scope::DictionaryScopeBindings;
    let args = &advice.arguments;
    let word = |index: usize| args.get(index).and_then(Option::as_deref);
    let base = |name: &str| {
        tcl_syntax::naming::split_array_name_braced(name, true)
            .0
            .to_string()
    };
    let Some(dvar) = word(advice.plan.dictionary_argument)
        .map(base)
        .filter(|name| !name.is_empty())
    else {
        return false;
    };
    s.dict_vars.insert(dvar.clone());
    let Some(literal) = dictionary_suppression_literal(fu, bn, idx, &dvar, tokens, registry) else {
        return false;
    };
    let elems = tcl_values::expr::split_tcl_list(&literal, rules);
    match &advice.plan.bindings {
        DictionaryScopeBindings::Pairs(pairs) => {
            let present: HashSet<&str> = elems.iter().step_by(2).map(String::as_str).collect();
            for &(key, variable) in pairs {
                if word(key).is_some_and(|key| present.contains(key))
                    && let Some(variable) = word(variable).map(base)
                    && !variable.is_empty()
                {
                    s.dict_with_known_keys.insert(variable);
                }
            }
        }
        DictionaryScopeBindings::AllKeys(path) if path.is_empty() => {
            s.dict_with_known_keys.extend(elems.into_iter().step_by(2));
        }
        DictionaryScopeBindings::AllKeys(_) => return false,
    }
    true
}

/// Resolve only the dictionary value read by this original invocation.
fn dictionary_suppression_literal(
    fu: &tcl_unit::api::FunctionUnit,
    bn: BlockId,
    idx: usize,
    dvar: &str,
    tokens: &tcl_binding::command_binding::ir::CommandTokens,
    registry: tcl_registry::facts::FactView<'_>,
) -> Option<String> {
    use tcl_binding::command_binding::ir::Statement;

    // Resolve the dict's value to harvest its keys.  Prefer the SCCP
    // CONST of the SPECIFIC version read by this dict-with (so
    // interprocedurally-propagated literals — a caller passing `{}` —
    // are honoured), falling back to a same-block literal `set`.  A
    // known value (even empty) harvests its keys; only a value that
    // resolves to neither marks the dict shape unknown.
    let read = fu.ssa.var_symbol_at(bn, idx, dvar).and_then(|symbol| {
        fu.ssa
            .blocks
            .get(&bn)?
            .statements
            .get(idx)?
            .uses
            .get(&symbol)
            .copied()
            .map(|version| (symbol, version))
    });
    if read.is_some_and(|(symbol, _)| fu.ssa.cell_key(symbol).is_none()) {
        return None;
    }
    let mut literal = read.and_then(|(symbol, version)| {
        match fu.diagnostic_value_facts().values().get(&(symbol, version)) {
            Some(tcl_values::lattice::LatticeValue::Const(
                tcl_values::lattice::ConstValue::String(value),
            )) => Some(value.as_str().to_owned()),
            _ => None,
        }
    });
    if literal.is_none()
        && let Some((symbol, version)) = read
    {
        // A literal fallback must define this exact reaching SSA value.
        // Equal source spellings cannot donate another alias or lifetime.
        literal = fu.ssa.blocks.get(&bn).and_then(|data| {
            data.statements[..idx].iter().rev().find_map(|statement| {
                if statement.defs.get(&symbol) != Some(&version) {
                    return None;
                }
                match &statement.statement {
                    Statement::AssignConst { value, .. } => Some(value.clone()),
                    _ => None,
                }
            })
        });
    }
    if literal.is_none()
        && let Some(binding) = tokens.source_binding()
        && let Some(site) = binding.invocation_site()
        && let Some(report) = binding.declaration_flow_report(registry)
    {
        literal = report
            .conditional_handler_literal(site, dvar)
            .map(str::to_owned);
    }
    // A represented constant cannot survive a missing original
    // dictionary read, even if its SSA slot still has the old value.
    if let Some((symbol, _)) = read
        && tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, bn, idx)
            .source_tokens()
            .and_then(|tokens| tokens.source_binding())
            .and_then(|binding| binding.invocation_variable_reads.as_ref())
            .is_some_and(|reads| {
                reads.native_reads.iter().any(|access| {
                    fu.ssa.cell_key(symbol).is_some_and(|cell| {
                        tcl_binding::var_resolve::canonical_binding_value_key(&access.place)
                            .as_ref()
                            == Some(cell)
                    }) && access
                        .variable_context
                        .closed_contents_presence(&access.place)
                        != Some(tcl_binding::var_resolve::ContentsPresence::Defined)
                })
            })
    {
        literal = None;
    }
    literal
}

/// Release-, dialect-, and registry-shaped inputs used while reconstructing
/// read-before-set suppression from detached expression and list text.
#[derive(Clone, Copy)]
pub(in super::super) struct UndefSuppressionSemantics<'a> {
    pub dialect: Option<SurfaceQuery<'a>>,
    pub rules: tcl_syntax::word_rules::WordValueRules,
    pub lexer_config: tcl_lexer::LexerConfig,
    pub source: &'a str,
    pub analysis: &'a crate::analyser::AnalysisResult,
    pub context: &'a tcl_registry::model::ContextRegistry,
    /// The module's procedures, whose transfer summaries say what a call to
    /// one does to the places it names.
    pub module: Option<&'a tcl_unit::interprocedural::ModuleProcedures<'a>>,
}

fn collect_explicit_definitions(
    fu: &tcl_unit::api::FunctionUnit,
    considered: &HashSet<BlockId>,
    s: &mut UndefSuppression,
) {
    if s.has_dict_with {
        for &bn in considered {
            let Some(sb) = fu.ssa.blocks.get(&bn) else {
                continue;
            };
            for st in &sb.statements {
                for (&n, v) in &st.defs {
                    if *v > 0 {
                        s.explicitly_defined.insert(fu.ssa.written_name(n));
                    }
                }
            }
            for phi in &sb.phis {
                if phi.version > 0 {
                    s.explicitly_defined.insert(fu.ssa.written_name(phi.name));
                }
            }
        }
    }
}

type VersionSet = FxHashSet<(
    tcl_names::variable::VariableCellKey,
    tcl_lowering::ssa::Version,
)>;

/// Merges fed only by the entry binding, by definitions this index does not
/// record, or by each other: no `unset` or possible write is among them.
fn entry_merges(
    fu: &tcl_unit::api::FunctionUnit,
    phi_def: &super::phi_undef::PhiDefMap,
    killed: &VersionSet,
    may_defs: &super::phi_undef::MayDefMap,
) -> VersionSet {
    let mut entry_merges: VersionSet = phi_def.keys().cloned().collect();
    loop {
        let kept = entry_merges
            .iter()
            .filter(|key| {
                phi_def.get(key).is_some_and(|phi| {
                    phi.incoming.values().all(|version| {
                        let origin = (key.0.clone(), fu.ssa.binding_version(phi.name, *version));
                        !killed.contains(&origin)
                            && !may_defs.contains_key(&origin)
                            && (!phi_def.contains_key(&origin) || entry_merges.contains(&origin))
                    })
                })
            })
            .cloned()
            .collect::<VersionSet>();
        if kept.len() == entry_merges.len() {
            break;
        }
        entry_merges = kept;
    }
    entry_merges
}

/// Takes out of `can_undef` the versions one pass over each captured script
/// leaves defined.
fn take_repeat_only(
    can_undef: &mut VersionSet,
    passes: &SinglePass,
    ctx: &PhiUndefCtx<'_>,
) -> VersionSet {
    if passes.is_empty() {
        return VersionSet::default();
    }
    let ctx = PhiUndefCtx {
        single_pass: Some(passes),
        ..*ctx
    };
    let mut memo = PhiUndefMemo::default();
    let taken: VersionSet = can_undef
        .iter()
        .filter(|(name, version)| !phi_can_undef(name, *version, &ctx, &mut memo))
        .cloned()
        .collect();
    can_undef.retain(|key| !taken.contains(key));
    taken
}

pub(in super::super) fn build_undef_suppression(
    fu: &tcl_unit::api::FunctionUnit,
    considered: &HashSet<BlockId>,
    initial_global: bool,
    global_aliases: &HashSet<String>,
    semantics: UndefSuppressionSemantics<'_>,
) -> UndefSuppression {
    let UndefSuppressionSemantics {
        dialect,
        rules,
        lexer_config,
        module,
        ..
    } = semantics;
    let registry = semantics.context.commands();
    let commands = registry;
    let call_steps = call_steps(fu, considered, module, commands.facts());
    let UndefIndexMaps {
        phi_def,
        phi_block,
        killed,
        may_defs,
    } = build_phi_undef_index(fu, considered, registry.facts(), &call_steps);
    let exists_guards = collect_existence_guards(fu, registry.facts(), lexer_config);
    // Phi versions that can reach an undef origin on some executable path —
    // a statement read of one is read-before-set. The per-use existence
    // guard + suppression set still apply in the emitter loop.
    let lifecycles = super::phi_undef::unconstrained_lifecycles(&fu.cfg);
    let undef_ctx = PhiUndefCtx {
        registry: commands.facts(),
        phi_def: &phi_def,
        phi_block: &phi_block,
        killed: &killed,
        may_defs: &may_defs,
        considered,
        executable_edges: fu.diagnostic_value_facts().executable_edges(),
        exists_guards: &exists_guards,
        initial_global,
        global_aliases,
        dialect,
        ssa: &fu.ssa,
        preserved: &fu.sccp.preserved,
        lifecycles: &lifecycles,
        single_pass: None,
    };
    let mut can_undef: FxHashSet<(
        tcl_names::variable::VariableCellKey,
        tcl_lowering::ssa::Version,
    )> = FxHashSet::default();
    // One memo for the whole sweep and the loop-entry fixpoint below: both run
    // against `undef_ctx` unchanged, so an answer found for one key stands for
    // every other query (issue #2021 — without it the sweep re-walks every
    // path through the phi graph).
    let mut memo = PhiUndefMemo::default();
    for key in phi_def.keys().chain(may_defs.keys()) {
        if phi_can_undef(&key.0, key.1, &undef_ctx, &mut memo) {
            can_undef.insert(key.clone());
        }
    }
    // A definition its statement left untouched — a `regexp` that did not
    // match, a `scan` whose input ran out, any declared `Preserve` — holds
    // its prior version, so it is undefined exactly when that version can
    // be: a read of it is then a read before set.
    let mut preserved_undef: FxHashSet<(
        tcl_names::variable::VariableCellKey,
        tcl_lowering::ssa::Version,
    )> = FxHashSet::default();
    for &(symbol, version) in fu.sccp.preserved.keys() {
        let Some(name) = fu.ssa.cell_key(symbol) else {
            continue;
        };
        if phi_can_undef(name, version, &undef_ctx, &mut memo) {
            can_undef.insert((name.to_owned(), version));
            preserved_undef.insert((name.to_owned(), version));
        }
    }
    for (block, markers) in &fu.ssa.value_clobbers {
        if !considered.contains(block) {
            continue;
        }
        for versions in markers.values() {
            for (&symbol, &(_, fresh)) in versions {
                let Some(name) = fu.ssa.cell_key(symbol) else {
                    continue;
                };
                if phi_can_undef(name, fresh, &undef_ctx, &mut memo) {
                    can_undef.insert((name.clone(), fresh));
                }
            }
        }
    }
    let passes = SinglePass::of(&fu.cfg);
    let repeat_only_undef = take_repeat_only(&mut can_undef, &passes, &undef_ctx);
    let entry_merges = entry_merges(fu, &phi_def, &killed, &may_defs);
    let loop_entry_only_undef =
        build_loop_entry_only_undef(fu, &can_undef, &undef_ctx, rules, &mut memo);
    let mut s = UndefSuppression {
        cmd_sub_writes: collect_expr_cmd_sub_writes(fu, considered, semantics),
        script_concat_writes: collect_script_concat_writes(fu, considered, semantics),
        unseen_call_sites: collect_unseen_call_sites(fu, considered, initial_global, semantics),
        entry_merges,
        killed,
        call_steps,
        can_undef,
        preserved_undef,
        repeat_only_undef,
        repeated_scripts: passes.repeated,
        loop_entry_only_undef,
        ..Default::default()
    };
    harvest_dict_with_suppression(fu, considered, &mut s, rules, registry.facts());

    // Names with a concrete (version > 0) statement or phi definition — a
    // dict-with scope never suppresses these (they are genuinely set).
    collect_explicit_definitions(fu, considered, &mut s);

    s.alias_tails = collect_qualified_variable_alias_tails(fu, considered, semantics.context);
    s
}

/// Build the [`UndefSuppression::loop_entry_only_undef`] map: loop-header phi
/// versions whose sole undef origin is the loop's zero-trip entry edge.
///
/// For each natural loop (built over the SCCP-executable subgraph, so a
/// provably-dead loop body never forms a loop) whose header carries a phi in
/// `can_undef`, the phi qualifies when *every* back-edge (in-loop
/// predecessor) operand is itself defined — i.e. the loop body assigns the
/// variable on each iteration and the only way the phi is undef is by skipping
/// the loop entirely. A provably-empty `foreach` (all iterator lists are
/// empty literals) is excluded: its body never runs, so tclsh always errors,
/// and the read must keep firing.
fn build_loop_entry_only_undef(
    fu: &tcl_unit::api::FunctionUnit,
    can_undef: &FxHashSet<(
        tcl_names::variable::VariableCellKey,
        tcl_lowering::ssa::Version,
    )>,
    ctx: &PhiUndefCtx<'_>,
    rules: tcl_syntax::word_rules::WordValueRules,
    memo: &mut PhiUndefMemo,
) -> FxHashMap<
    (
        tcl_names::variable::VariableCellKey,
        tcl_lowering::ssa::Version,
    ),
    FxHashSet<String>,
> {
    let mut out: FxHashMap<
        (
            tcl_names::variable::VariableCellKey,
            tcl_lowering::ssa::Version,
        ),
        FxHashSet<String>,
    > = FxHashMap::default();
    if can_undef.is_empty() {
        return out;
    }
    let forest = tcl_lowering::loops::build_loop_forest(&fu.cfg, &fu.ssa, ctx.considered);
    // Fixpoint over the loop forest so *nested* accumulators converge: an inner
    // loop whose body defines the variable is itself loop-entry-only-undef, so
    // for the enclosing loop its exit operand counts as defined (we assume both
    // loops run). Innermost loops are marked first; a pass that marks nothing
    // new terminates. Bounded by the forest size (each pass marks ≥1 phi or
    // stops), so at most `loops.len()` passes.
    loop {
        let mut changed = false;
        for natural in &forest.loops {
            let Some(header_id) = fu.cfg.block_id(&natural.header) else {
                continue;
            };
            // A provably-empty `foreach` runs zero times: its body-assigned
            // variables are never set, so tclsh always errors — keep firing.
            if foreach_header_provably_empty(fu, header_id, rules)
                || body_is_never_entered(fu, natural)
            {
                continue;
            }
            let body_blocks: FxHashSet<String> = natural.blocks.iter().cloned().collect();
            let Some(ssa_header) = fu.ssa.blocks.get(&header_id) else {
                continue;
            };
            for phi in &ssa_header.phis {
                let Some(name) = fu.ssa.cell_key(phi.name).cloned() else {
                    continue;
                };
                let key = (name.clone(), phi.version);
                if out.contains_key(&key) || !can_undef.contains(&key) {
                    continue;
                }
                // `while {[info exists z]} {set z 1}` is never entered where
                // `z` is missing.
                let latches = || {
                    let in_body = |pred: &&BlockId| body_blocks.contains(fu.cfg.block_name(**pred));
                    phi.incoming.keys().filter(in_body)
                };
                if ctx.exists_guards.iter().any(|(cell, guard)| {
                    *cell == name
                        && body_blocks.contains(fu.cfg.block_name(*guard))
                        && latches().all(|latch| block_dominated_by(&fu.ssa, *latch, *guard))
                }) {
                    continue;
                }
                // The phi is "entry-only undef" when no *back-edge* operand can
                // be undef: a body predecessor that still merges an unset value
                // is a conditional-def-in-body case (or a break/continue before
                // the set) that tclsh can still leave unset — those keep firing.
                // An operand already proven loop-entry-only-undef (a nested
                // loop's result) counts as defined here.
                let entry_only = phi.incoming.iter().all(|(&pred, &ver_in)| {
                    // Only in-loop (back-edge) predecessors gate the verdict;
                    // the pre-header entry edge carries the zero-trip undef we
                    // assume away. Non-executable predecessors never read.
                    if !ctx.considered.contains(&pred) {
                        return true;
                    }
                    if !body_blocks.contains(fu.cfg.block_name(pred)) {
                        return true;
                    }
                    let binding = fu.ssa.binding_version(phi.name, ver_in);
                    if out.contains_key(&(name.clone(), binding)) {
                        return true;
                    }
                    !phi_can_undef(&name, ver_in, ctx, memo)
                });
                if entry_only {
                    out.insert(key, body_blocks.clone());
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    // A call to code the module cannot see changes value facts without
    // introducing a new binding.
    // Carry the established after-loop binding proof through their fresh value
    // versions, just as `phi_can_undef` follows that same binding lineage.
    for (block, markers) in &fu.ssa.value_clobbers {
        if !ctx.considered.contains(block) {
            continue;
        }
        for versions in markers.values() {
            for (&symbol, &(_, fresh)) in versions {
                let binding = fu.ssa.binding_version(symbol, fresh);
                let Some(name) = fu.ssa.cell_key(symbol).cloned() else {
                    continue;
                };
                if let Some(body) = out.get(&(name.clone(), binding)).cloned() {
                    out.insert((name, fresh), body);
                }
            }
        }
    }
    out
}

/// Whether the source walk passes the body of `natural` by each time it gets to
/// the loop (`set go 0; while {$go} {…}`).
fn body_is_never_entered(
    fu: &tcl_unit::api::FunctionUnit,
    natural: &tcl_lowering::loops::NaturalLoop,
) -> bool {
    let mut reached = natural
        .blocks
        .iter()
        .filter(|name| **name != natural.header)
        .filter_map(|name| fu.cfg.block_id(name))
        .flat_map(|id| {
            let count = fu.cfg.blocks.get(&id).map_or(0, |b| b.statements.len());
            (0..count).map(move |index| (id, index))
        })
        .filter_map(|(id, index)| fu.cfg.source_tokens_at(id, index)?.source_binding())
        .map(|binding| binding.runtime_reachability() == SourceRuntimeReachability::NotEntered)
        .peekable();
    reached.peek().is_some() && reached.all(|passed_by| passed_by)
}

/// True when `header_id` is the header of a `foreach` / `lmap` / `dict for`
/// whose iterator lists are *all* statically-empty literals (so the loop body
/// provably never runs). The synthetic iterator-binding node placed at the
/// loop header records each iterator list's text in `args`; an argument splits
/// to zero elements only for an empty literal (a `$`/`[` substitution splits
/// to a single opaque element, a non-empty literal to ≥1 element).
pub(in super::super) fn foreach_header_provably_empty(
    fu: &tcl_unit::api::FunctionUnit,
    header_id: BlockId,
    rules: tcl_syntax::word_rules::WordValueRules,
) -> bool {
    use tcl_binding::command_binding::ir::Statement;
    let Some(block) = fu.cfg.blocks.get(&header_id) else {
        return false;
    };
    block.statements.iter().any(|stmt| {
        matches!(
            stmt,
            Statement::Call { foreach_groups: Some(_), args, .. }
                if !args.is_empty()
                    && args
                        .iter()
                        .all(|a| tcl_values::expr::split_tcl_list(a, rules).is_empty())
        )
    })
}

/// Local-alias tail names in the retained source declaration for a
/// qualified namespace-variable operand. The actual context admits the
/// command metadata; this name-level suppression establishes no executed
/// namespace link, cell identity, frame or stored contents.
pub(super) fn collect_qualified_variable_alias_tails(
    fu: &tcl_unit::api::FunctionUnit,
    considered: &HashSet<BlockId>,
    context: &tcl_registry::model::ContextRegistry,
) -> FxHashSet<String> {
    let mut tails = FxHashSet::default();
    for statement in considered
        .iter()
        .filter_map(|id| fu.cfg.blocks.get(id))
        .flat_map(|block| &block.statements)
    {
        let Some(invocation) =
            tcl_binding::registry_invocation::resolved_statement_invocation_in_context(
                context, statement,
            )
        else {
            continue;
        };
        let Some(transitions) = invocation.facts.state_transitions.declared() else {
            continue;
        };
        for fact in transitions.facts() {
            let tcl_registry::StateTransition::VariableCellAlias(alias) = &fact.transition else {
                continue;
            };
            let tcl_registry::VariableAliasTarget::CurrentNamespace { variable } = &alias.target
            else {
                continue;
            };
            if variable
                .literal()
                .is_some_and(|name| tcl_syntax::naming::is_qualified(name.as_bytes()))
                && let Some(local) = alias.local.literal()
            {
                tails.insert(local.to_owned());
            }
        }
    }
    tails
}
