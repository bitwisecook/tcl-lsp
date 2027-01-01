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

//! Per-proc summary of global/namespace variable writes.
//!
//! Mirrors [`super::upvar_info`]'s shape and role in the pipeline, for the
//! complementary correctness gap: `upvar_info` tells a caller which of
//! *its own* frame variables a callee will alias and write; this module
//! tells a caller which *global/namespace* variables a callee will alias
//! (via `global` / `variable` / `upvar #0`) and write, so that
//! [`super::CfgBuilder::apply_upvar_invalidation`] can widen a call's
//! `defs` for those too. Without this, SCCP treats a bare global/namespace
//! name as an ordinary private local across an opaque call — unsound
//! (`proc mutate {} { global x; set x 99 }; set x 5; mutate; expr {$x+1}`
//! must not fold to `6`; tclsh yields `100`).
//!
//! ## Flow-insensitive, sound over-approximation
//!
//! Real Tcl style declares `global`/`variable` before using the name, but
//! this scan does not depend on that ordering: it first unions every
//! `global` / `variable` / `upvar #0` declaration in the whole proc body
//! (via the shared [`crate::var_observability::stmt_gen`] recognition
//! logic — reused, not re-derived) into one flag state, then checks every
//! write-target name found anywhere in the body against that *complete*
//! state. A write on a conditional branch that never executes together
//! with the declaring branch is still counted — the goal is soundness
//! (never *miss* a global write), not maximal precision.
//!
//! Dynamic command-binding transitions consume the registry's typed widening
//! facts and make the summary opaque; literal transitions retain a per-name
//! may-binding lattice. Dynamic `global`/`variable`/`upvar` variable targets
//! remain governed by the shared variable-observability and caller-frame
//! barriers rather than a second command-specific parser here.

use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use tcl_registry::frame_effect::FrameLevel;

use crate::cfg::ScriptWrites;

use super::upvar_info::{
    UpvarInfo, compose_frame, ir_frame_level, lower_frame_body, selected_frame_context,
};

use super::called_bodies::{
    LoweredScripts, ProcedureBody, procedure_bodies, spellings, with_called_bodies,
};
use super::stated_commands::StatedFrame;
use crate::command_binding::ModuleCommandBindings;
use crate::ir::{Module, Script, Statement};
use crate::ir_helpers::{
    EvaluatedCommandSubstitutions, ExecutionNamespace, evaluated_command_substitutions,
    evaluated_command_substitutions_reading, nested_execution_bodies,
};
use crate::naming::normalise_var_name;
use crate::read_scripts::ReadScripts;
use crate::signature_scan::arity::is_variadic_formal_name;
use crate::var_observability::{EscapeFlag, State, stmt_gen};

// One cache per immutable body. Statement addresses distinguish statements
// that share a span. Namespace and alias resolution remain in each pass.
pub(super) struct BodySubstitutions<'a> {
    pub(super) registry: &'a tcl_registry::CommandRegistry,
    entries: FxHashMap<*const Statement, EvaluatedCommandSubstitutions>,
    links: Option<CallerLinks<'a>>,
    read: Option<ReadScripts>,
    /// How many applied lambdas enclose the body.
    depth: u32,
}

/// The composed caller-frame summaries of every procedure, which name the
/// caller's variables a call writes through the callee's `upvar` link
/// (`bump ::g` writes `::g` when `bump` does `upvar 1 $name v; incr v`).
#[derive(Clone, Copy)]
pub(crate) struct CallerLinks<'a> {
    pub(super) upvar_procs: &'a HashMap<String, UpvarInfo>,
    pub(super) proc_params: &'a HashMap<String, Vec<String>>,
}

/// The variables a statement's calls write through their callees' links.
#[derive(Default)]
pub(crate) struct LinkedWrites {
    pub(crate) names: Vec<String>,
    /// Some name is computed, so it may be a `::` spelling of any global, as
    /// that of a computed `set $n v` may.
    pub(crate) computed: bool,
    /// Some call may write any variable of the frame that makes it.
    pub(crate) any_in_frame: bool,
}

impl<'a> CallerLinks<'a> {
    pub(crate) fn of(context: &'a super::CfgContext) -> Self {
        Self {
            upvar_procs: &context.0,
            proc_params: &context.1,
        }
    }

    pub(crate) fn extend(
        self,
        writes: &mut LinkedWrites,
        target: &crate::command_binding::ResolvedCommandTarget,
        words: tcl_registry::InvocationWords<'_>,
        escapes: tcl_dialect::EscapeSyntax,
    ) {
        if target.registry_backed {
            return;
        }
        let Some(info) = self.upvar_procs.get(&target.command) else {
            return;
        };
        let params = self
            .proc_params
            .get(&target.command)
            .map_or(&[][..], Vec::as_slice);
        writes.add(info, words.arguments(), params, escapes);
    }
}

impl LinkedWrites {
    /// What a call with `arguments` writes through the caller-frame links
    /// `info` of the body that `params` names the formals of.
    fn add(
        &mut self,
        info: &super::upvar_info::UpvarInfo,
        arguments: tcl_registry::InvocationArguments<'_>,
        params: &[String],
        escapes: tcl_dialect::EscapeSyntax,
    ) {
        let effects = info.caller_side_effects(arguments, params, escapes);
        self.names.extend(effects.defs);
        self.any_in_frame |= info.caller_frame_opaque_writes;
        self.computed |=
            effects.opaque || info.has_unresolvable_caller_target || !info.beyond_caller.is_empty();
    }

    /// What the lambda with the formal list `formals` and `body` writes in
    /// the frame it is applied in, with `arguments` after it.
    pub(crate) fn of_lambda(
        formals: &str,
        body: &Script,
        arguments: tcl_registry::InvocationArguments<'_>,
        registry: &tcl_registry::CommandRegistry,
        escapes: tcl_dialect::EscapeSyntax,
    ) -> Self {
        let params = lambda_parameters(formals);
        let info = super::upvar_info::collect_upvar_targets_with_registry(body, &params, registry);
        let mut writes = Self::default();
        writes.add(&info, arguments, &params, escapes);
        writes
    }
}

impl<'a> BodySubstitutions<'a> {
    pub(super) fn new(registry: &'a tcl_registry::CommandRegistry) -> Self {
        Self {
            registry,
            entries: FxHashMap::default(),
            links: None,
            read: None,
            depth: 0,
        }
    }

    /// Split only the text `read` has not.
    pub(super) fn reading(mut self, read: &ReadScripts) -> Self {
        self.read = Some(read.clone());
        self
    }

    fn with_links(
        registry: &'a tcl_registry::CommandRegistry,
        links: Option<CallerLinks<'a>>,
    ) -> Self {
        Self {
            links,
            ..Self::new(registry)
        }
    }

    /// The caller-frame variables `stmt`'s calls write through a callee's
    /// link: its own invocation's and those of the commands it substitutes.
    fn linked_writes(
        &mut self,
        stmt: &Statement,
        aliases: &ModuleCommandBindings,
        namespace: &str,
    ) -> LinkedWrites {
        let mut writes = LinkedWrites::default();
        let Some(links) = self.links else {
            return writes;
        };
        let escapes = self
            .registry
            .profile()
            .map_or_else(tcl_dialect::EscapeSyntax::default, |p| p.grammar.escapes);
        aliases.for_each_resolved_invocation(stmt, namespace, |target, words| {
            links.extend(&mut writes, target, words, escapes);
        });
        for words in self.get(stmt).all_commands() {
            aliases.for_each_resolved_command_words(words, namespace, |target, invocation| {
                links.extend(&mut writes, target, invocation, escapes);
            });
        }
        writes
    }

    pub(super) fn get(&mut self, stmt: &Statement) -> &EvaluatedCommandSubstitutions {
        self.entries
            .entry(std::ptr::from_ref(stmt))
            .or_insert_with(|| {
                evaluated_command_substitutions_reading(stmt, self.registry, self.read.as_ref())
            })
    }
}

/// Code that evaluates an expression or a template it takes from a value.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum TextEvaluator {
    /// A procedure, by its qualified name.
    Procedure(std::sync::Arc<str>),
    /// Some lambda that a procedure applies.
    Lambda,
}

/// Per-proc summary: the outer-scope (global/namespace) variable names a
/// proc's body writes while aliased via `global` / `variable` / `upvar #0`,
/// or through a script it runs **at the global frame** (`uplevel #0 …`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct GlobalWriteInfo {
    /// Literal outer-scope names this proc's body writes.
    pub names: BTreeSet<String>,
    /// Outer-scope names the procedure may observe without writing.
    pub observed: BTreeSet<String>,
    /// The procedure may read an outer name only a value spells: `if $c`,
    /// `eval $c` or `set $v`, where the value holds `$::n` or `::n`. Or it
    /// may trace such a name, whose handler then runs at an access of it.
    pub observes_computed: bool,
    /// The code behind this summary that evaluates an expression whose
    /// text it takes from a value. [`settle_evaluated_text`] decides which of
    /// it may read an outer name that way, and empties the set.
    pub(super) evaluated_in: BTreeSet<TextEvaluator>,
    /// The proc runs a script at the **global frame** that this analysis
    /// cannot read — `uplevel #0 $body`, `uplevel #0 [list set $v 1]` with
    /// an unresolvable target, or a global-frame script whose write target
    /// is not a plain literal.  Any global/namespace name may be written
    /// *or read* there, so a call site must widen to an opaque barrier
    /// instead of trusting [`Self::names`] — otherwise O102 forwards a stale
    /// global constant straight across the call.
    pub opaque_global_frame: bool,
    /// How far the body's own text shows that it writes only its own frame,
    /// though it computes a command.
    pub(crate) stated: StatedFrame,
    /// The names among [`Self::names`] only a call writes, through the
    /// callee's `upvar 1` link to a name argument (`bump ::g`, #2410). The
    /// interprocedural transfer states those from the callee's summary.
    pub linked: BTreeSet<String>,
    /// The procedure runs waiting event handlers (`update`), which
    /// [`super::event_handlers`] may find to be code nobody can see.
    pub(super) runs_event_handlers: bool,
}

impl GlobalWriteInfo {
    /// True when the proc's body writes no outer-scope name.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty() && !self.opaque_global_frame
    }

    /// Whether the summary states nothing at all, neither a write nor a read.
    fn is_silent(&self) -> bool {
        self.is_empty()
            && self.observed.is_empty()
            && !self.observes_computed
            && self.evaluated_in.is_empty()
            && !self.runs_event_handlers
    }

    pub(super) fn union_from(&mut self, other: &Self) -> bool {
        let old_len = self.names.len();
        let old_observed_len = self.observed.len();
        let old_evaluated = self.evaluated_in.len();
        let old_flags = (
            self.opaque_global_frame,
            self.observes_computed,
            self.runs_event_handlers,
        );
        // A name stays linked only while no side writes it of its own.
        let own =
            |info: &Self, name: &String| info.names.contains(name) && !info.linked.contains(name);
        let linked: BTreeSet<String> = self
            .linked
            .iter()
            .chain(&other.linked)
            .filter(|name| !own(self, name) && !own(other, name))
            .cloned()
            .collect();
        self.linked = linked;
        self.names.extend(other.names.iter().cloned());
        self.observed.extend(other.observed.iter().cloned());
        self.opaque_global_frame |= other.opaque_global_frame;
        self.observes_computed |= other.observes_computed;
        self.runs_event_handlers |= other.runs_event_handlers;
        self.evaluated_in.extend(other.evaluated_in.iter().cloned());
        self.names.len() != old_len
            || self.observed.len() != old_observed_len
            || self.evaluated_in.len() != old_evaluated
            || (
                self.opaque_global_frame,
                self.observes_computed,
                self.runs_event_handlers,
            ) != old_flags
    }
}

/// Detect, for every proc in `module`, which outer-scope (global/
/// namespace) variable names its body writes — see the module doc for the
/// two-pass, flow-insensitive algorithm. Both the qualified and short
/// forms are registered for every proc, matching
/// [`super::detect_upvar_procs`]'s convention (the caller-side lookup at
/// [`super::CfgBuilder::apply_upvar_invalidation`] resolves a `Statement::
/// Call::command` by whichever spelling appears in source).
///
/// Then closes the per-proc summaries transitively over the direct-call
/// graph (a proc that calls a global-writing proc also "writes" those
/// names, recursively) via monotonic set-union, so
/// recursive/mutually-recursive cycles terminate safely.
#[must_use]
pub fn detect_global_write_procs(module: &Module) -> HashMap<String, GlobalWriteInfo> {
    let registry = tcl_registry::model::ingress::static_context_for(
        module.dialect.as_deref().unwrap_or("tcl"),
    )
    .commands();
    detect_global_write_procs_with_registry(module, registry)
}

/// Detect global/namespace writes against the exact registry that lowered the
/// module.
///
/// Besides release-specific core descriptors, this preserves custom and pack
/// command argument roles used by constructed or embedded scripts.  The
/// default wrapper above is retained for standalone structural callers; the
/// whole-module CFG path always enters here.
#[must_use]
pub fn detect_global_write_procs_with_registry(
    module: &Module,
    registry: &tcl_registry::CommandRegistry,
) -> HashMap<String, GlobalWriteInfo> {
    let bindings = ModuleCommandBindings::analyse(module, registry);
    detect_global_write_procs_with_bindings(module, registry, &bindings)
}

/// Detect global/namespace writes using the module binding summary already
/// prepared by the whole-module CFG pipeline.
pub(crate) fn detect_global_write_procs_with_bindings(
    module: &Module,
    registry: &tcl_registry::CommandRegistry,
    aliases: &ModuleCommandBindings,
) -> HashMap<String, GlobalWriteInfo> {
    let read = ReadScripts::default();
    let bodies = procedure_bodies(module, registry, aliases, &read);
    let mut summaries = detect_global_write_procs_observing_bodies(
        module,
        &bodies,
        registry,
        aliases,
        None,
        &read,
        |_, _| {},
    );
    settle_evaluated_text(&mut summaries, |_| true);
    summaries
}

/// Turn [`GlobalWriteInfo::evaluated_in`] into
/// [`GlobalWriteInfo::observes_computed`] where `may_read` says that a value
/// one of the procedures evaluates may name an outer variable.
pub(super) fn settle_evaluated_text(
    summaries: &mut HashMap<String, GlobalWriteInfo>,
    may_read: impl Fn(&TextEvaluator) -> bool,
) {
    for info in summaries.values_mut() {
        let evaluated = std::mem::take(&mut info.evaluated_in);
        info.observes_computed |= evaluated.iter().any(&may_read);
    }
}

/// Share each original procedure's recovered substitutions with the
/// sibling caller-frame walk before dropping the per-body cache.
pub(super) fn detect_global_write_procs_observing_bodies<'m>(
    module: &Module,
    bodies: &'m [ProcedureBody<'m>],
    registry: &tcl_registry::CommandRegistry,
    aliases: &ModuleCommandBindings,
    links: Option<CallerLinks<'_>>,
    read: &ReadScripts,
    mut observe_body: impl FnMut(&'m ProcedureBody<'m>, &mut BodySubstitutions<'_>),
) -> HashMap<String, GlobalWriteInfo> {
    let mut own: HashMap<String, GlobalWriteInfo> = HashMap::new();
    let mut direct_calls: HashMap<String, BTreeSet<String>> = HashMap::new();
    // `bodies` is in qualified-name order: this map is part of the
    // `CfgContext` folded into every procedure's `function_lattice` memo key,
    // so a winner picked by hash order would make the whole file's
    // per-procedure cache hit or miss by luck.
    for procedure_body in bodies {
        let ProcedureBody {
            name: qname,
            procedure: proc,
            body,
            ..
        } = procedure_body;
        let mut substitutions = BodySubstitutions::with_links(registry, links).reading(read);
        let BodyEffects {
            mut info,
            calls,
            calls_opaque,
            evaluates_text,
        } = body_global_writes_and_calls(
            body,
            &mut substitutions,
            aliases,
            &proc.execution_namespace,
        );
        observe_body(procedure_body, &mut substitutions);
        info.opaque_global_frame |= calls_opaque;
        if evaluates_text {
            info.evaluated_in
                .insert(TextEvaluator::Procedure(qname.as_str().into()));
        }
        if info.opaque_global_frame {
            info.stated = StatedFrame::of(proc, registry, aliases);
        }
        for key in registered_keys(qname) {
            // Two procedures may share a short name, and so this summary.
            let shared = own.contains_key(&key);
            let summary = own.entry(key.clone()).or_default();
            summary.union_from(&info);
            summary.stated = if shared { StatedFrame::No } else { info.stated };
            direct_calls.entry(key).or_default().extend(calls.clone());
        }
    }

    // Multiple live generations currently share one qualified-name summary
    // key while only one body is retained in Module::procedures. Preserve
    // soundness until generation identities are carried end to end.
    for qname in &module.redefined_procedures {
        let opaque = GlobalWriteInfo {
            opaque_global_frame: true,
            ..Default::default()
        };
        for key in registered_keys(qname) {
            let summary = own.entry(key).or_default();
            summary.union_from(&opaque);
            summary.stated = StatedFrame::No;
        }
    }

    propagate_global_effects(&mut own, &direct_calls);

    // Publish every statically enumerable source spelling into the same
    // summary map the CFG builder consumes.  A procedure body can have been
    // lowered before a later `interp alias`/`rename` establishes the spelling,
    // so its `Statement::Call` may not carry a lower-time canonical target.
    // Keeping this projection here makes direct and embedded call sites share
    // the module-wide may-binding result instead of re-deriving alias facts.
    let closed = own.clone();
    for binding_key in aliases.source_spellings() {
        let mut projected = own.get(&binding_key).cloned().unwrap_or_default();
        for target in aliases.targets(&binding_key, "::") {
            if let Some(summary) = closed.get(&target.command) {
                projected.union_from(summary);
            } else if !target.registry_backed {
                projected.opaque_global_frame = true;
            }
        }
        projected.opaque_global_frame |=
            aliases.target_resolution_may_be_unknown(&binding_key, "::");
        if projected.is_silent() {
            continue;
        }
        for key in registered_keys(&binding_key) {
            own.entry(key).or_default().union_from(&projected);
        }
    }

    own
}

fn propagate_global_effects(
    summaries: &mut HashMap<String, GlobalWriteInfo>,
    direct_calls: &HashMap<String, BTreeSet<String>>,
) {
    let mut callers_by_callee: FxHashMap<&str, Vec<&str>> = FxHashMap::default();
    for (caller, callees) in direct_calls {
        for callee in callees {
            if callee == caller {
                continue;
            }
            if summaries.contains_key(callee) {
                callers_by_callee.entry(callee).or_default().push(caller);
            } else {
                // Recovered procedures without a retained body have unknown effects.
                summaries
                    .get_mut(caller)
                    .expect("caller has a summary")
                    .opaque_global_frame = true;
            }
        }
    }

    let mut work: VecDeque<&str> = callers_by_callee
        .keys()
        .copied()
        .filter(|name| !summaries[*name].is_silent())
        .collect();
    let mut queued: FxHashSet<&str> = work.iter().copied().collect();
    while let Some(callee) = work.pop_front() {
        queued.remove(callee);
        for &caller in &callers_by_callee[callee] {
            let [Some(source), Some(target)] = summaries.get_disjoint_mut([callee, caller]) else {
                unreachable!("worklist edges connect existing summaries");
            };
            // Each requeue adds a fact from a finite set, including for cycles.
            if target.union_from(source)
                && callers_by_callee.contains_key(caller)
                && queued.insert(caller)
            {
                work.push_back(caller);
            }
        }
    }
}

/// What `body`, run in a frame of its own whose commands resolve in
/// `namespace` — a lambda's body, as `apply` runs it — writes in the global
/// frame: what a procedure body's summary states of its own statements
/// ([`own_body_global_writes`]), unioned with the summary of each procedure it
/// calls (`procedures`, the map [`detect_global_write_procs_with_bindings`]
/// builds), a called procedure the map does not hold making it opaque, as a
/// procedure's transitive closure does.
pub(crate) fn own_frame_global_writes(
    body: &Script,
    registry: &tcl_registry::CommandRegistry,
    links: Option<CallerLinks<'_>>,
    aliases: &ModuleCommandBindings,
    namespace: &str,
    procedures: &HashMap<String, GlobalWriteInfo>,
) -> GlobalWriteInfo {
    let mut substitutions = BodySubstitutions::with_links(registry, links);
    let body = with_called_bodies(
        body,
        registry,
        aliases,
        namespace,
        &LoweredScripts::default(),
    );
    let BodyEffects {
        mut info,
        calls,
        calls_opaque,
        evaluates_text,
    } = body_global_writes_and_calls(&body, &mut substitutions, aliases, namespace);
    info.opaque_global_frame |= calls_opaque;
    info.observes_computed |= evaluates_text;
    for callee in calls {
        match procedures.get(&callee) {
            Some(summary) => {
                info.union_from(summary);
            }
            None => info.opaque_global_frame = true,
        }
    }
    info
}

/// Every call-site spelling of `qname`, from the one helper
/// [`super::detect_upvar_procs`] and [`super::prepare_cfg_context`] also
/// use — the three maps are looked up by the same key at the same call
/// site, so they must agree on what keys exist.
fn registered_keys(qname: &str) -> Vec<String> {
    super::qualified_lookup_keys(qname)
}

/// The locals of the procedure `body` that a scope alias anywhere in it may
/// link to another cell, or `None` when a runtime-selected local name may be
/// any of them.
///
/// A callee's summary names an outer cell by the spelling its own body used
/// (`variable n` gives `n`), so a caller's local of that spelling is the
/// same cell only through a link of the caller's own. This is the same
/// flow-insensitive scan the summary makes of the callee, over a `body` that
/// holds the scripts its commands run ([`with_called_bodies`]), without those
/// that link in another frame ([`runs_in_another_frame`]).
pub(super) fn linked_locals(
    body: &Script,
    registry: &tcl_registry::CommandRegistry,
    aliases: &ModuleCommandBindings,
    namespace: &ExecutionNamespace,
) -> Option<BTreeSet<String>> {
    let mut state = State::default();
    let mut renamed_aliases = OuterAliasProjection::default();
    accumulate_state(
        body,
        &mut state,
        &mut renamed_aliases,
        &mut BodySubstitutions::new(registry),
        aliases,
        namespace,
        true,
    );
    renamed_aliases.follow_local_links(&state);
    if renamed_aliases.dynamic_local_opaque || !renamed_aliases.dynamic_local_targets.is_empty() {
        return None;
    }
    Some(
        state
            .into_iter()
            .filter(|(_, flag)| !flag.is_empty())
            .map(|(name, _)| name)
            .chain(renamed_aliases.targets.into_keys())
            .chain(renamed_aliases.opaque_locals)
            .collect(),
    )
}

/// The variables of the global frame and the namespaces that the locals of a
/// procedure may be links to.
#[derive(Default)]
pub(super) struct OuterLinks {
    /// Each local with the full names it may have out there, or `None` where
    /// the source does not state one.
    cells: BTreeMap<String, Option<BTreeSet<String>>>,
    /// The variables out there that the procedure unsets by their full names.
    unset: BTreeSet<String>,
    /// A local whose name is computed is a link too.
    any_local: bool,
}

impl OuterLinks {
    /// The links that the procedure `body` of `namespace` makes, as
    /// [`linked_locals`] reads them.
    pub(super) fn of(
        body: &Script,
        registry: &tcl_registry::CommandRegistry,
        aliases: &ModuleCommandBindings,
        namespace: &ExecutionNamespace,
    ) -> Self {
        let mut state = State::default();
        let mut found = OuterAliasProjection::default();
        accumulate_state(
            body,
            &mut state,
            &mut found,
            &mut BodySubstitutions::new(registry),
            aliases,
            namespace,
            true,
        );
        found.follow_local_links(&state);
        let declared = (state.into_iter())
            .filter(|(_, flag)| !flag.is_empty())
            .map(|(name, _)| name);
        let unstated = declared
            .chain(found.targets.into_keys())
            .filter(|local| !found.cells.contains_key(local))
            .chain(found.opaque_locals);
        let mut cells: BTreeMap<_, _> = unstated.map(|local| (local, None)).collect();
        for (local, written) in found.cells {
            let qualified = |cell: String| {
                if cell.starts_with("::") {
                    return Some(cell);
                }
                let within = namespace.for_head("")?;
                Some(tcl_syntax::naming::qualify(within, &cell))
            };
            let known = written.into_iter().map(qualified).collect();
            cells.entry(local).or_insert(known);
        }
        let mut unset = BTreeSet::new();
        crate::ir::for_each_statement(body, &mut |stmt| {
            let names = super::destroyed_names(stmt, registry).into_iter().flatten();
            unset.extend(names.filter(|name| name.starts_with("::")));
        });
        Self {
            cells,
            unset,
            any_local: found.dynamic_local_opaque || !found.dynamic_local_targets.is_empty(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.cells.is_empty() && self.unset.is_empty() && !self.any_local
    }

    /// The locals that `writes`, those of a script in the global frame, may
    /// set: full names, and those a callee spells by the tail alone.
    pub(super) fn reached_by(&self, writes: &ScriptWrites) -> ScriptWrites {
        if writes.is_none() {
            return ScriptWrites::default();
        }
        if self.any_local {
            return ScriptWrites::Any;
        }
        let reached = (self.cells.iter()).filter(|(_, cells)| {
            cells
                .as_ref()
                .is_none_or(|cells| cells.iter().any(|cell| reaches(writes, cell)))
        });
        ScriptWrites::Names(reached.map(|(local, _)| local.clone()).collect())
    }

    /// Those of the variables the procedure unset by their full names that
    /// `writes` may set again.
    pub(super) fn set_again(&self, writes: &ScriptWrites) -> BTreeSet<String> {
        let names = self.unset.iter().filter(|name| reaches(writes, name));
        names.cloned().collect()
    }
}

/// Whether `writes`, those of a script in the global frame, may set the
/// variable with the full name `cell`.
fn reaches(writes: &ScriptWrites, cell: &str) -> bool {
    match writes {
        ScriptWrites::Any | ScriptWrites::Unseen => true,
        ScriptWrites::Names(names) => names.iter().any(|name| {
            let name = crate::naming::split_array_name(name).0;
            name == cell
                || !name.starts_with("::")
                    && tcl_syntax::naming::key_tail(name) == tcl_syntax::naming::key_tail(cell)
        }),
    }
}

/// Whether `body` applies a lambda that is computed or that reaches the frame
/// it is applied in, and so may read any local of `body`.
pub(super) fn applies_lambda_reaching_this_frame(
    body: &Script,
    registry: &tcl_registry::CommandRegistry,
    aliases: &ModuleCommandBindings,
    namespace: &ExecutionNamespace,
    links: CallerLinks<'_>,
) -> bool {
    let mut lambdas = AppliedLambdas::default();
    lambdas.collect(
        body,
        &mut BodySubstitutions::with_links(registry, Some(links)),
        aliases,
        namespace,
    );
    lambdas.opaque
}

fn body_global_writes_and_calls(
    body: &Script,
    substitutions: &mut BodySubstitutions<'_>,
    aliases: &ModuleCommandBindings,
    namespace: &str,
) -> BodyEffects {
    let (mut info, evaluates_text) =
        own_body_global_writes(body, substitutions, aliases, namespace);
    let (mut calls, mut calls_opaque) =
        direct_call_targets(body, substitutions, aliases, namespace);
    let mut lambdas = AppliedLambdas::default();
    lambdas.collect(
        body,
        substitutions,
        aliases,
        &ExecutionNamespace::exact(namespace),
    );
    calls_opaque |= lambdas.opaque;
    if !lambdas.bodies.is_empty()
        && crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.exceeded(substitutions.depth)
    {
        return BodyEffects {
            info,
            calls,
            calls_opaque: true,
            evaluates_text,
        };
    }
    for (source, lambda_namespace) in lambdas.bodies {
        let module = lower_frame_body(&source, substitutions.registry);
        let body = with_called_bodies(
            &module.top_level,
            substitutions.registry,
            aliases,
            &lambda_namespace,
            &LoweredScripts::default(),
        );
        let mut inner = BodySubstitutions {
            depth: substitutions.depth + 1,
            read: substitutions.read.clone(),
            ..BodySubstitutions::with_links(substitutions.registry, substitutions.links)
        };
        let lambda = body_global_writes_and_calls(&body, &mut inner, aliases, &lambda_namespace);
        info.union_from(&lambda.info);
        info.observes_computed |= lambda.evaluates_text;
        if lambda.evaluates_text {
            info.evaluated_in.insert(TextEvaluator::Lambda);
        }
        calls.extend(lambda.calls);
        calls_opaque |= lambda.calls_opaque;
    }
    BodyEffects {
        info,
        calls,
        calls_opaque,
        evaluates_text,
    }
}

/// What a body does in the global frame, before the summaries of the
/// procedures it calls are joined in.
struct BodyEffects {
    info: GlobalWriteInfo,
    calls: BTreeSet<String>,
    /// Some call may run code no summary covers.
    calls_opaque: bool,
    /// The body evaluates an expression or a template whose text it takes from
    /// a value.
    evaluates_text: bool,
}

/// The lambdas a body's commands apply before they return, each run in a
/// frame of its own.
#[derive(Default)]
struct AppliedLambdas {
    /// Each lambda body with the namespace its commands resolve in.
    bodies: BTreeSet<(String, String)>,
    /// Some lambda is computed, or reaches the frame that applies it.
    opaque: bool,
}

impl AppliedLambdas {
    fn collect(
        &mut self,
        script: &Script,
        substitutions: &mut BodySubstitutions<'_>,
        aliases: &ModuleCommandBindings,
        namespace: &ExecutionNamespace,
    ) {
        let registry = substitutions.registry;
        for stmt in &script.statements {
            if let Some(command_namespace) = statement_command_namespace(stmt, namespace) {
                let links = substitutions.links;
                aliases.for_each_resolved_invocation(stmt, command_namespace, |target, words| {
                    self.invocation(target, words, registry, links);
                });
                for words in substitutions.get(stmt).all_commands() {
                    aliases.for_each_resolved_command_words(
                        words,
                        command_namespace,
                        |target, words| self.invocation(target, words, registry, links),
                    );
                }
            }
            for (body, body_namespace) in nested_execution_bodies(stmt, namespace) {
                self.collect(body, substitutions, aliases, &body_namespace);
            }
        }
    }

    fn invocation(
        &mut self,
        target: &crate::command_binding::ResolvedCommandTarget,
        words: tcl_registry::InvocationWords<'_>,
        registry: &tcl_registry::CommandRegistry,
        links: Option<CallerLinks<'_>>,
    ) {
        let arguments = words.arguments();
        if !target.registry_backed {
            if let Some(links) = links {
                self.scripts_run_by(&target.command, arguments, registry, links);
            }
            return;
        }
        let spellings = spellings(arguments);
        let rules = tcl_syntax::word_rules::WordValueRules::of_profile(registry.profile());
        for index in registry.arg_indices_for_role(
            &target.command,
            &spellings,
            tcl_registry::ArgRole::LambdaLiteral,
        ) {
            let Some(lambda) = arguments.literal_at(index) else {
                self.opaque = true;
                continue;
            };
            // Any other list raises before a body runs.
            if let Ok(elements) = rules.split_list(lambda)
                && (2..=3).contains(&elements.len())
            {
                let namespace = elements.get(2).map_or_else(
                    || "::".to_owned(),
                    |name| tcl_syntax::naming::qualify("::", name),
                );
                let parameters = lambda_parameters(&elements[0]);
                self.body(&elements[1], &parameters, namespace, registry);
            }
        }
    }

    fn body(
        &mut self,
        source: &str,
        parameters: &[String],
        namespace: String,
        registry: &tcl_registry::CommandRegistry,
    ) {
        let body = lower_frame_body(source, registry).top_level;
        self.opaque |=
            !super::upvar_info::collect_upvar_targets_with_registry(&body, parameters, registry)
                .is_empty();
        self.bodies.insert((source.to_owned(), namespace));
    }

    /// The scripts a call hands to a procedure that runs them in its own
    /// frame: `run {upvar 1 x v; puts $v}` with `proc run {s} {eval $s}`. A
    /// computed one counts as reaching nothing here.
    fn scripts_run_by(
        &mut self,
        command: &str,
        arguments: tcl_registry::InvocationArguments<'_>,
        registry: &tcl_registry::CommandRegistry,
        links: CallerLinks<'_>,
    ) {
        let (Some(info), Some(params)) = (
            links.upvar_procs.get(command),
            links.proc_params.get(command),
        ) else {
            return;
        };
        for (index, param) in params.iter().enumerate() {
            if !info.script_params.contains(param) {
                continue;
            }
            let script = if is_variadic_formal_name(param) && index + 1 == params.len() {
                (index..arguments.len())
                    .map(|index| {
                        arguments
                            .literal_at(index)
                            .map(tcl_syntax::list::list_element)
                    })
                    .collect::<Option<Vec<_>>>()
                    .map(|words| words.join(" "))
            } else {
                arguments.literal_at(index).map(str::to_owned)
            };
            if let Some(script) = script {
                let namespace = command
                    .rsplit_once("::")
                    .map_or("", |(namespace, _)| namespace);
                let namespace = tcl_syntax::naming::qualify("::", namespace);
                self.body(&script, params, namespace, registry);
            }
        }
    }
}

pub(super) fn lambda_parameters(formals: &str) -> Vec<String> {
    tcl_syntax::formal_params::parse_formal_parameters(formals)
        .into_iter()
        .flatten()
        .map(|formal| formal.name)
        .collect()
}

/// Pass 1: union every `global` / `variable` declaration in `body` into one
/// flag state (order-independent), *and* separately collect the
/// (local-alias-name → real-outer-name) map for `upvar #0` / `upvar 0` /
/// `namespace upvar` declarations — those alias a *different* local name to
/// the outer one, so a write to the local name must be attributed to the
/// outer name, not recorded under the local spelling.  `global`/`variable`
/// are identity aliases (the declared name *is* the outer name), so they
/// stay in the flag-state path.  Pass 2: walk `body` again collecting every
/// write-target name, resolving each through the alias map first and
/// falling back to the flag-state identity check.
fn own_body_global_writes(
    body: &Script,
    substitutions: &mut BodySubstitutions<'_>,
    aliases: &ModuleCommandBindings,
    namespace: &str,
) -> (GlobalWriteInfo, bool) {
    let registry = substitutions.registry;
    let mut state = State::default();
    let mut renamed_aliases = OuterAliasProjection::default();
    let execution_namespace = ExecutionNamespace::exact(namespace);
    accumulate_state(
        body,
        &mut state,
        &mut renamed_aliases,
        substitutions,
        aliases,
        &execution_namespace,
        false,
    );
    renamed_aliases.follow_local_links(&state);

    let mut info = GlobalWriteInfo::default();
    // A literal binding with an unknown implementation, or an unbounded
    // transition executed by this body itself, can reach an arbitrary
    // procedure that writes the global frame. Unrelated module-wide opacity
    // is runtime-provenance state, not a per-call variable effect.
    let read = substitutions.read.clone().unwrap_or_default();
    if aliases.script_has_opaque_binding_effect(body, registry, namespace, &read)
        || script_invokes_unknown_binding(body, aliases, namespace)
    {
        info.opaque_global_frame = true;
    }
    collect_write_targets(
        body,
        &state,
        &renamed_aliases,
        substitutions,
        aliases,
        &execution_namespace,
        &mut info,
    );
    // A declaration can expose an outer cell without changing its value.
    for outer in renamed_aliases
        .targets
        .values()
        .flatten()
        .chain(&renamed_aliases.dynamic_local_targets)
    {
        insert_outer_name(&mut info.observed, outer);
    }
    // A trace runs its handler at an access of the cell, which may write it.
    for (name, flag) in &state {
        if flag.contains(EscapeFlag::TRACED) && (name.contains("::") || flag.writes_outer_scope()) {
            insert_outer_name(&mut info.observed, name);
        }
    }
    // Nor does a link to a computed outer cell name what it reads (#3496).
    info.opaque_global_frame |=
        renamed_aliases.dynamic_local_opaque || !renamed_aliases.opaque_locals.is_empty();
    collect_qualified_reads(body, substitutions, &mut info.observed);
    let computed = computed_reads(body, substitutions, aliases, namespace);
    info.observes_computed |= computed.names;
    crate::ir::for_each_statement(body, &mut |stmt| {
        info.runs_event_handlers |=
            super::event_handlers::runs_event_handlers(stmt, substitutions.get(stmt), registry);
    });
    GlobalFrameWalk {
        registry,
        links: substitutions.links,
        aliases,
        read: &read,
        depth: 0,
    }
    .script(body, namespace, FrameLevel::Relative(0), &mut info);
    (info, computed.text)
}

fn collect_qualified_reads(
    body: &Script,
    substitutions: &mut BodySubstitutions<'_>,
    observed: &mut BTreeSet<String>,
) {
    for_each_read(body, substitutions, |name| {
        if name.starts_with("::") {
            insert_outer_name(observed, name);
        }
    });
}

/// Visit every name the statements of `body` read.
fn for_each_read(
    body: &Script,
    substitutions: &mut BodySubstitutions<'_>,
    mut visit: impl FnMut(&str),
) {
    let registry = substitutions.registry;
    let mut scanner = crate::var_refs::VarReferenceScanner::for_registry(
        crate::var_refs::VarScanOptions {
            include_var_read_roles: true,
            ..Default::default()
        },
        registry,
    );
    crate::ir::for_each_statement(body, &mut |stmt| {
        let embedded = substitutions.get(stmt);
        let reads =
            crate::ir_helpers::statement_substituted_reads(stmt, embedded, &mut scanner, registry);
        let by_name = crate::ir_helpers::variable_read_effects_from_commands(
            embedded.all_commands(),
            registry,
        );
        for name in reads.into_iter().chain(by_name.names) {
            visit(&name);
        }
        for condition in super::inert_text::conditions_of(stmt) {
            let embedded = crate::ir_helpers::expression_command_substitutions_with_replay(
                condition,
                registry,
                substitutions.read.as_ref(),
                None,
                None,
            );
            let reads = crate::ir_helpers::condition_substituted_reads(
                condition,
                &embedded,
                &mut scanner,
                registry,
            );
            for name in reads {
                visit(&name);
            }
        }
    });
}

/// What `body` takes from a value and may read a variable through.
struct ComputedReads {
    /// It reads or traces a variable a value names.
    names: bool,
    /// It evaluates an expression or a template whose text a value gives.
    text: bool,
}

fn computed_reads(
    body: &Script,
    substitutions: &mut BodySubstitutions<'_>,
    aliases: &ModuleCommandBindings,
    namespace: &str,
) -> ComputedReads {
    let registry = substitutions.registry;
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let declared = aliases.declared_frame_effects();
    let (mut names, mut text) = (false, false);
    let mut scripts = vec![body];
    while let Some(script) = scripts.pop() {
        for stmt in &script.statements {
            // What a known script reads at the global frame is recorded there.
            if runs_a_known_global_script(stmt, registry, aliases, namespace) {
                continue;
            }
            names |= crate::dynamic_names::own_statement_barrier(stmt, registry, &declared, config)
                .reads;
            scripts.extend(crate::ir_helpers::nested_bodies(stmt));
        }
    }
    crate::ir::for_each_statement(body, &mut |stmt| {
        if names && text {
            return;
        }
        let mut visit = |target: &crate::command_binding::ResolvedCommandTarget,
                         words: tcl_registry::InvocationWords<'_>| {
            if target.registry_backed {
                let arguments = words.arguments();
                text |= evaluates_a_computed_expression(&target.command, arguments, registry);
                names |= traces_a_computed_name(&target.command, arguments, registry);
            }
        };
        aliases.for_each_resolved_invocation(stmt, namespace, &mut visit);
        for words in substitutions.get(stmt).all_commands() {
            aliases.for_each_resolved_command_words(words, namespace, &mut visit);
        }
        text |= super::inert_text::conditions_of(stmt)
            .any(|condition| condition.substituted_word_source().is_some());
    });
    ComputedReads { names, text }
}

/// Whether `stmt` only runs a script at the global frame that this analysis
/// reads (`uplevel #0 [list puts hi]`).
fn runs_a_known_global_script(
    stmt: &Statement,
    registry: &tcl_registry::CommandRegistry,
    aliases: &ModuleCommandBindings,
    namespace: &str,
) -> bool {
    use crate::command_binding::ResolvedFrameBody;
    if !matches!(stmt, Statement::Call { .. } | Statement::Barrier { .. }) {
        return false;
    }
    let execution_namespace = ExecutionNamespace::exact(namespace);
    let mut invocations = aliases
        .resolve_statement(stmt, registry, namespace)
        .into_iter()
        .peekable();
    invocations.peek().is_some()
        && invocations.all(|invocation| {
            matches!(
                invocation.resolved_frame_body(registry, aliases, &execution_namespace),
                ResolvedFrameBody::Readable { selection, .. }
                    if selected_frame_context(FrameLevel::Relative(0), selection)
                        .is_some_and(FrameLevel::is_global_frame)
            )
        })
}

/// Record what `body`, run at the global frame, reads there.
fn record_global_frame_reads(
    body: &Script,
    registry: &tcl_registry::CommandRegistry,
    links: Option<CallerLinks<'_>>,
    aliases: &ModuleCommandBindings,
    info: &mut GlobalWriteInfo,
) {
    let mut substitutions = BodySubstitutions::with_links(registry, links);
    let computed = computed_reads(body, &mut substitutions, aliases, "::");
    info.observes_computed |= computed.names || computed.text;
    let mut read = |name: &str| {
        let name = normalise_var_name(name).trim_start_matches("::");
        insert_outer_name(&mut info.observed, &format!("::{name}"));
    };
    for_each_read(body, &mut substitutions, &mut read);
    let mut unread = false;
    let mut visit = |target: &crate::command_binding::ResolvedCommandTarget,
                     words: tcl_registry::InvocationWords<'_>| {
        // What a procedure called here reads is in no summary of the caller.
        unread |= !target.registry_backed;
        trace_targets(&target.command, words.arguments(), registry)
            .iter()
            .flatten()
            .for_each(|name| read(name));
    };
    crate::ir::for_each_statement(body, &mut |stmt| {
        aliases.for_each_resolved_invocation(stmt, "::", &mut visit);
        for words in substitutions.get(stmt).all_commands() {
            aliases.for_each_resolved_command_words(words, "::", &mut visit);
        }
    });
    crate::ir::for_each_statement(body, &mut |stmt| {
        for alias in crate::interprocedural::alias_facts(stmt, registry) {
            if let tcl_registry::VariableAliasTarget::CallerSelectedFrame { variable, .. } =
                &alias.target
            {
                match variable.literal() {
                    Some(name) => read(name),
                    None => unread = true,
                }
            }
        }
    });
    info.observes_computed |= unread;
}

fn evaluates_a_computed_expression(
    head: &str,
    arguments: tcl_registry::InvocationArguments<'_>,
    registry: &tcl_registry::CommandRegistry,
) -> bool {
    let computed = |index| arguments.literal_at(index).is_none();
    let words = spellings(arguments);
    if template_running_commands(registry, head, &words).is_some_and(computed) {
        return true;
    }
    if registry.get(head).is_some_and(|spec| {
        spec.traits
            .contains(tcl_registry::Traits::EXPR_CONCATENATES_ARGS)
    }) {
        return (0..arguments.len()).any(computed);
    }
    registry
        .arg_indices_for_role(head, &words, tcl_registry::ArgRole::Expr)
        .into_iter()
        .any(|index| index < arguments.len() && computed(index))
}

/// The argument the command `head` substitutes as a template whose `[…]` it
/// runs (`subst $t`).
pub(super) fn template_running_commands(
    registry: &tcl_registry::CommandRegistry,
    head: &str,
    words: &[&str],
) -> Option<usize> {
    registry
        .substitutions_performed(head, words)
        .filter(|kinds| kinds.commands)
        .and_then(|_| words.len().checked_sub(1))
}

fn traces_a_computed_name(
    head: &str,
    arguments: tcl_registry::InvocationArguments<'_>,
    registry: &tcl_registry::CommandRegistry,
) -> bool {
    trace_targets(head, arguments, registry).contains(&None)
}

/// The names the command `head` puts a trace on, `None` for a computed one.
fn trace_targets(
    head: &str,
    arguments: tcl_registry::InvocationArguments<'_>,
    registry: &tcl_registry::CommandRegistry,
) -> Vec<Option<String>> {
    let words: Vec<String> = spellings(arguments)
        .into_iter()
        .map(str::to_owned)
        .collect();
    crate::lowering::variable_trace_write_indices(registry, head, &words)
        .into_iter()
        .filter(|index| *index < arguments.len())
        .map(|index| arguments.literal_at(index).map(str::to_owned))
        .collect()
}

fn script_invokes_unknown_binding(
    script: &Script,
    aliases: &ModuleCommandBindings,
    namespace: &str,
) -> bool {
    fn walk(
        script: &Script,
        aliases: &ModuleCommandBindings,
        namespace: &ExecutionNamespace,
        depth: u32,
    ) -> bool {
        if crate::optimiser::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
            return true;
        }
        script.statements.iter().any(|stmt| {
            let own = match stmt {
                Statement::Call { command, .. } | Statement::Barrier { command, .. } => {
                    let Some(command_namespace) = namespace.for_head(command) else {
                        return true;
                    };
                    aliases.target_resolution_may_be_unknown(command, command_namespace)
                }
                _ => false,
            };
            own || nested_execution_bodies(stmt, namespace)
                .into_iter()
                .any(|(body, body_namespace)| walk(body, aliases, &body_namespace, depth + 1))
        })
    }

    walk(script, aliases, &ExecutionNamespace::exact(namespace), 0)
}

/// Pass 3: the writes a proc performs by running a script **at
/// the global frame** — `uplevel #0 {…}` (lowered to [`Statement::UpFrame`]
/// with `absolute` set and shift `0`) and `uplevel #0 [list CMD …]` /
/// `uplevel #0 $body` (still a plain call/barrier statement).  These need no
/// `global`/`variable` declaration at all, so the flag-state passes above
/// cannot see them — before this pass, `proc setter {} {uplevel #0 {set x
/// 99}}` summarised as writing nothing and O102 forwarded the caller's stale
/// `x` straight across `setter` (tclsh 9.0.3/9.0.4: prints `99`, the
/// optimised program printed `5`).
///
/// A literal write target goes into [`GlobalWriteInfo::names`]; anything
/// unreadable (a dynamic script, an unresolvable constructed target, a
/// non-literal name) widens [`GlobalWriteInfo::opaque_global_frame`], which
/// the call site turns into an opaque barrier.  Frame targeting mirrors
/// [`super::upvar_info`]'s table exactly: only the **global** frame lands
/// here — caller-relative levels are the caller-frame summary's business,
/// and `uplevel 0` stays in the callee's own frame.
#[derive(Clone, Copy)]
struct GlobalFrameWalk<'a> {
    registry: &'a tcl_registry::CommandRegistry,
    links: Option<CallerLinks<'a>>,
    aliases: &'a ModuleCommandBindings,
    read: &'a ReadScripts,
    /// How many scripts were read from text on the way here.
    depth: u32,
}

impl GlobalFrameWalk<'_> {
    /// Uses the same frame composition as the caller-frame summary. A relative
    /// step from an absolute frame can land in the global frame even when
    /// neither level word is `#0`.
    fn script(
        self,
        script: &Script,
        namespace: &str,
        current: FrameLevel,
        info: &mut GlobalWriteInfo,
    ) {
        for stmt in &script.statements {
            self.substituted_commands(stmt, namespace, current, info);
            if !stmt.is_executable_invocation() {
                continue;
            }
            match stmt {
                Statement::UpFrame {
                    absolute,
                    frame_shift,
                    body,
                    ..
                } => {
                    let Some(selected) =
                        compose_frame(current, ir_frame_level(*absolute, *frame_shift))
                    else {
                        continue;
                    };
                    let body_namespace = if selected.is_global_frame() {
                        self.global_body(body, body, info);
                        "::"
                    } else {
                        namespace
                    };
                    self.script(body, body_namespace, selected, info);
                    continue;
                }
                Statement::Call { .. } | Statement::Barrier { .. } => {
                    for invocation in self
                        .aliases
                        .resolve_statement(stmt, self.registry, namespace)
                    {
                        self.invocation(&invocation, namespace, current, info);
                    }
                }
                _ => {}
            }
            let execution_namespace = ExecutionNamespace::exact(namespace);
            for (body, body_namespace) in nested_execution_bodies(stmt, &execution_namespace) {
                let ExecutionNamespace::Exact(body_namespace) = body_namespace else {
                    info.opaque_global_frame = true;
                    continue;
                };
                self.script(body, &body_namespace, current, info);
            }
        }
    }

    /// The commands the words and conditions of `stmt` substitute
    /// (`set z [uplevel #0 {expr {$x + 1}}]`).
    fn substituted_commands(
        self,
        stmt: &Statement,
        namespace: &str,
        current: FrameLevel,
        info: &mut GlobalWriteInfo,
    ) {
        let conditions = super::inert_text::conditions_of(stmt).map(|condition| {
            crate::ir_helpers::expression_command_substitutions_with_replay(
                condition,
                self.registry,
                Some(self.read),
                None,
                None,
            )
        });
        let own = evaluated_command_substitutions_reading(stmt, self.registry, Some(self.read));
        for embedded in std::iter::once(own).chain(conditions) {
            for words in embedded.all_commands() {
                for invocation in self.aliases.resolve_embedded_command(
                    words,
                    stmt.span(),
                    self.registry,
                    namespace,
                ) {
                    self.invocation(&invocation, namespace, current, info);
                }
            }
        }
    }

    fn invocation(
        self,
        invocation: &crate::command_binding::ResolvedBindingInvocation,
        namespace: &str,
        current: FrameLevel,
        info: &mut GlobalWriteInfo,
    ) {
        use crate::command_binding::ResolvedFrameBody;
        use tcl_registry::{SemanticOperationId, hooks::LoweringHookId};

        // Namespace bodies execute outside the procedure's variable frame.
        if invocation.facts.operation
            == SemanticOperationId::StructuredLowering(LoweringHookId::NamespaceEval)
        {
            info.opaque_global_frame = true;
            info.observes_computed = true;
        }
        let body = invocation.resolved_frame_body(
            self.registry,
            self.aliases,
            &ExecutionNamespace::exact(namespace),
        );
        let (ResolvedFrameBody::Readable { selection, .. }
        | ResolvedFrameBody::Opaque { selection }) = &body
        else {
            return;
        };
        let Some(selected) = selected_frame_context(current, *selection)
            .filter(|selected| selected.is_global_frame())
        else {
            return;
        };
        match body {
            ResolvedFrameBody::Readable { source, .. }
                if !crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.exceeded(self.depth) =>
            {
                let script = lower_frame_body(&source, self.registry).top_level;
                let with_called = with_called_bodies(
                    &script,
                    self.registry,
                    self.aliases,
                    "::",
                    &LoweredScripts::default(),
                );
                self.global_body(&script, &with_called, info);
                let inner = Self {
                    depth: self.depth + 1,
                    ..self
                };
                inner.script(&script, "::", selected, info);
            }
            _ => {
                info.opaque_global_frame = true;
                info.observes_computed = true;
            }
        }
    }

    /// Record what `body`, run at the global frame, reads there, and what it
    /// writes together with the bodies its commands call.
    fn global_body(self, body: &Script, with_called: &Script, info: &mut GlobalWriteInfo) {
        record_global_frame_reads(body, self.registry, self.links, self.aliases, info);
        record_global_upframe_body(with_called, self.registry, self.links, self.aliases, info);
    }
}

fn record_global_upframe_body(
    body: &Script,
    registry: &tcl_registry::CommandRegistry,
    links: Option<CallerLinks<'_>>,
    aliases: &ModuleCommandBindings,
    info: &mut GlobalWriteInfo,
) {
    // The literal body was lowered before all later module command-binding
    // transitions were known. Re-project its writes through the closed binding
    // lattice so an alias prefix such as `interp alias {} put {} set x`
    // contributes `x` even when the source call's lower-time `defs` is empty.
    // The body runs at #0, so bare command heads resolve in the global namespace.
    let projection = script_value_write_projection(body, registry, aliases, "::");
    for name in projection.literal_names {
        record_global_frame_write(&name, info);
    }
    info.opaque_global_frame |= projection.opaque_variable_frame;
    if links.is_some() {
        record_global_linked_writes(
            body,
            &mut BodySubstitutions::with_links(registry, links),
            aliases,
            &ExecutionNamespace::exact("::"),
            info,
        );
    }
}

/// Record what the calls of `script`, run at the global frame, write there
/// through their callees' links.
fn record_global_linked_writes(
    script: &Script,
    substitutions: &mut BodySubstitutions<'_>,
    aliases: &ModuleCommandBindings,
    namespace: &ExecutionNamespace,
    info: &mut GlobalWriteInfo,
) {
    for stmt in &script.statements {
        if let Some(command_namespace) = statement_command_namespace(stmt, namespace) {
            let writes = substitutions.linked_writes(stmt, aliases, command_namespace);
            info.opaque_global_frame |= writes.computed || writes.any_in_frame;
            info.observes_computed |= writes.computed || writes.any_in_frame;
            for name in &writes.names {
                record_global_frame_write(name, info);
            }
        }
        // Another frame's body is the enclosing walk's.
        if matches!(stmt, Statement::UpFrame { .. }) {
            continue;
        }
        for (body, body_namespace) in nested_execution_bodies(stmt, namespace) {
            record_global_linked_writes(body, substitutions, aliases, &body_namespace, info);
        }
    }
}

/// Whether any statement in `script` (recursively) assigns through a
/// **dynamic** write target (`set $n 1`, `set ${tok}(k) 1`) — a write
/// [`crate::ssa::defs_of`] cannot name and therefore silently drops, which
/// a frame-effect summary must widen on instead.  Shared with
/// [`super::upvar_info`]'s inlined-`uplevel`-body scan, which has the
/// identical blind spot one frame nearer.
pub(super) fn script_has_dynamic_write_target(script: &Script) -> bool {
    script.statements.iter().any(|stmt| {
        let own = match stmt {
            Statement::AssignConst {
                name, name_braced, ..
            }
            | Statement::AssignExpr {
                name, name_braced, ..
            }
            | Statement::AssignValue {
                name, name_braced, ..
            }
            | Statement::Incr {
                name, name_braced, ..
            } => crate::ssa::is_dynamic_write_target(name, *name_braced),
            _ => false,
        };
        own || crate::ir_helpers::nested_bodies(stmt)
            .into_iter()
            .any(script_has_dynamic_write_target)
    })
}

/// Record one global-frame write target: a plain literal name is
/// enumerable, anything else widens.
fn record_global_frame_write(name: &str, info: &mut GlobalWriteInfo) {
    let name = normalise_var_name(name);
    if !name.is_empty() && !name.contains(['$', '[', '{', '"', ' ']) {
        info.names.insert(name.to_owned());
    } else {
        info.opaque_global_frame = true;
    }
}

/// Whether `stmt` runs its script in a frame that cannot be the one of the
/// procedure it stands in: `uplevel #0 {…}` or `uplevel 1 {…}`. A level counts
/// from the frame the script runs in, so none in it selects the procedure's.
pub(super) fn runs_in_another_frame(stmt: &Statement) -> bool {
    let Statement::UpFrame {
        absolute,
        frame_shift,
        ..
    } = stmt
    else {
        return false;
    };
    let level = ir_frame_level(*absolute, *frame_shift);
    level.is_global_frame() || matches!(level, FrameLevel::Relative(1..))
}

/// The variables that `stmt` names to write in the script it runs in the
/// global frame.
pub(super) fn written_in_the_global_frame(stmt: &Statement) -> Vec<String> {
    match stmt {
        Statement::UpFrame {
            absolute,
            frame_shift,
            body,
            ..
        } if ir_frame_level(*absolute, *frame_shift).is_global_frame() => {
            crate::ir_helpers::defs_from_ir_script(body)
                .into_iter()
                .collect()
        }
        _ => Vec::new(),
    }
}

fn accumulate_state(
    script: &Script,
    state: &mut State,
    renamed_aliases: &mut OuterAliasProjection,
    substitutions: &mut BodySubstitutions<'_>,
    aliases: &ModuleCommandBindings,
    namespace: &ExecutionNamespace,
    own_frame: bool,
) {
    let registry = substitutions.registry;
    for stmt in &script.statements {
        if let Some(command_namespace) = statement_command_namespace(stmt, namespace) {
            stmt_gen(stmt, state, registry);
            collect_renamed_outer_alias(
                stmt,
                renamed_aliases,
                registry,
                aliases,
                command_namespace,
            );
        }
        let scripts = crate::ir_helpers::statement_command_words(stmt).map_or_default(|words| {
            let resolve = |head: &str| aliases.resolved_embedded_head(head, namespace);
            crate::ir_helpers::commands_of_scripts(&words, registry, Some(&resolve))
        });
        let embedded = substitutions.get(stmt);
        for words in embedded.all_commands().chain(scripts.all_commands()) {
            let Some(head) = words
                .first()
                .and_then(crate::ir_helpers::CommandWord::literal)
            else {
                continue;
            };
            let Some(command_namespace) = namespace.for_head(head) else {
                continue;
            };
            for facts in aliases.resolve_command_words(words, registry, command_namespace) {
                collect_renamed_outer_alias_facts(&facts, renamed_aliases, registry);
            }
        }
        if own_frame && runs_in_another_frame(stmt) {
            continue;
        }
        for (body, body_namespace) in nested_execution_bodies(stmt, namespace) {
            accumulate_state(
                body,
                state,
                renamed_aliases,
                substitutions,
                aliases,
                &body_namespace,
                own_frame,
            );
        }
    }
}

/// Resolve the command namespace relevant to one statement in a selected
/// execution frame. Structural statements use the selected frame directly;
/// absolute call heads remain resolvable even when a caller-selected frame is
/// otherwise unknown.
pub(super) fn statement_command_namespace<'a>(
    stmt: &Statement,
    namespace: &'a ExecutionNamespace,
) -> Option<&'a str> {
    match stmt {
        Statement::Call { command, .. } | Statement::Barrier { command, .. } => {
            namespace.for_head(command)
        }
        _ => namespace.for_head(""),
    }
}

/// Record the literal local-to-outer mapping declared by registry-owned
/// variable-cell alias transitions.  This includes renamed command spellings:
/// lowering retains their canonical target, and the descriptor — not the
/// source head — decides whether the invocation establishes an alias.
#[derive(Default)]
struct OuterAliasProjection {
    /// Every exact outer cell a literal local may denote on some path.
    targets: HashMap<String, BTreeSet<String>>,
    /// Literal locals whose outer cell cannot be enumerated.
    opaque_locals: BTreeSet<String>,
    /// Exact outer cells installed under a runtime-selected local name. Any
    /// concrete local write may therefore reach each of these cells.
    dynamic_local_targets: BTreeSet<String>,
    /// A runtime-selected local name aliases a non-enumerable outer cell.
    dynamic_local_opaque: bool,
    /// Links between two locals (`upvar 0 n m`), each as the new name and the
    /// one it is linked to.
    local_links: BTreeSet<(String, String)>,
    /// The cells of `targets` with the namespace the link selects: one without
    /// is in that of the procedure.
    cells: HashMap<String, BTreeSet<String>>,
}

impl OuterAliasProjection {
    /// Give each local linked to another one the outer cells of that one,
    /// whether `state` declares it (`variable n; upvar 0 n m`) or a link does.
    fn follow_local_links(&mut self, state: &State) {
        let links = std::mem::take(&mut self.local_links);
        let mut changed = true;
        while changed {
            changed = false;
            for (local, source) in &links {
                let mut outers = self.targets.get(source).cloned().unwrap_or_default();
                if state
                    .get(source.as_str())
                    .is_some_and(|flag| flag.writes_outer_scope())
                {
                    outers.insert(source.clone());
                }
                if let Some(cells) = self.cells.get(source).cloned() {
                    let known = self.cells.entry(local.clone()).or_default();
                    let before = known.len();
                    known.extend(cells);
                    changed |= known.len() != before;
                }
                if !outers.is_empty() {
                    let known = self.targets.entry(local.clone()).or_default();
                    let before = known.len();
                    known.extend(outers);
                    changed |= known.len() != before;
                }
                changed |=
                    self.opaque_locals.contains(source) && self.opaque_locals.insert(local.clone());
            }
        }
    }

    fn links_any(&self) -> bool {
        !self.targets.is_empty()
            || !self.opaque_locals.is_empty()
            || !self.dynamic_local_targets.is_empty()
            || self.dynamic_local_opaque
    }
}

enum OuterAliasTarget {
    Exact(String),
    Opaque,
}

fn collect_renamed_outer_alias(
    stmt: &Statement,
    renamed_aliases: &mut OuterAliasProjection,
    registry: &tcl_registry::CommandRegistry,
    aliases: &ModuleCommandBindings,
    namespace: &str,
) {
    for invocation in aliases.resolve_statement(stmt, registry, namespace) {
        collect_renamed_outer_alias_facts(&invocation.facts, renamed_aliases, registry);
    }
}

/// The cell a link names, in full unless it is one of the procedure's namespace.
fn stated_cell(target: &tcl_registry::VariableAliasTarget) -> Option<String> {
    use tcl_registry::VariableAliasTarget as Target;
    let (namespace, variable) = match target {
        Target::CurrentNamespace { variable } => {
            return variable
                .literal()
                .map(|name| normalise_var_name(name).to_owned());
        }
        Target::Global { variable } | Target::CallerSelectedFrame { variable, .. } => {
            ("::", variable)
        }
        Target::Namespace {
            namespace,
            variable,
        } => (namespace.literal()?, variable),
    };
    let name = normalise_var_name(variable.literal()?);
    Some(tcl_syntax::naming::qualify(namespace, name))
}

fn collect_renamed_outer_alias_facts(
    facts: &tcl_registry::InvocationFacts,
    renamed_aliases: &mut OuterAliasProjection,
    registry: &tcl_registry::CommandRegistry,
) {
    if let Some(transitions) = facts.state_transitions.declared() {
        for fact in transitions.facts() {
            let tcl_registry::StateTransition::VariableCellAlias(alias) = &fact.transition else {
                continue;
            };
            let outer = match &alias.target {
                tcl_registry::VariableAliasTarget::Global { variable }
                | tcl_registry::VariableAliasTarget::CurrentNamespace { variable } => variable
                    .literal()
                    .map_or(OuterAliasTarget::Opaque, |outer| {
                        OuterAliasTarget::Exact(normalise_var_name(outer).to_owned())
                    }),
                tcl_registry::VariableAliasTarget::Namespace {
                    namespace,
                    variable,
                } => {
                    if namespace.literal().is_none() {
                        OuterAliasTarget::Opaque
                    } else {
                        variable
                            .literal()
                            .map_or(OuterAliasTarget::Opaque, |outer| {
                                OuterAliasTarget::Exact(normalise_var_name(outer).to_owned())
                            })
                    }
                }
                tcl_registry::VariableAliasTarget::CallerSelectedFrame { frame, variable } => {
                    let tcl_registry::CallerFrameSelection::Explicit(level) = frame else {
                        continue;
                    };
                    let Some(level) = level.literal() else {
                        if let Some(local) = alias.local.literal() {
                            renamed_aliases
                                .opaque_locals
                                .insert(normalise_var_name(local).to_owned());
                        } else {
                            renamed_aliases.dynamic_local_opaque = true;
                        }
                        continue;
                    };
                    let Some(level) =
                        tcl_registry::frame_effect::FrameLevel::parse_in(level, registry)
                    else {
                        // A malformed literal level errors before installing
                        // an alias, so it contributes no reachable binding.
                        continue;
                    };
                    if level.is_current_frame() {
                        if let (Some(source), Some(local)) =
                            (variable.literal(), alias.local.literal())
                            && !source.contains("::")
                        {
                            renamed_aliases.local_links.insert((
                                normalise_var_name(local).to_owned(),
                                normalise_var_name(source).to_owned(),
                            ));
                            continue;
                        }
                    } else if !level.is_global_frame() {
                        continue;
                    }
                    variable
                        .literal()
                        .map_or(OuterAliasTarget::Opaque, |outer| {
                            OuterAliasTarget::Exact(normalise_var_name(outer).to_owned())
                        })
                }
            };
            if let (Some(local), Some(cell)) = (alias.local.literal(), stated_cell(&alias.target)) {
                let local = normalise_var_name(local).to_owned();
                renamed_aliases.cells.entry(local).or_default().insert(cell);
            }
            match (alias.local.literal(), outer) {
                (Some(local), OuterAliasTarget::Exact(outer)) => {
                    let local = normalise_var_name(local);
                    if !local.is_empty() && !outer.is_empty() {
                        renamed_aliases
                            .targets
                            .entry(local.to_owned())
                            .or_default()
                            .insert(outer);
                    }
                }
                (Some(local), OuterAliasTarget::Opaque) => {
                    let local = normalise_var_name(local);
                    if !local.is_empty() {
                        renamed_aliases.opaque_locals.insert(local.to_owned());
                    }
                }
                (None, OuterAliasTarget::Exact(outer)) => {
                    if !outer.is_empty() {
                        renamed_aliases.dynamic_local_targets.insert(outer);
                    }
                }
                (None, OuterAliasTarget::Opaque) => {
                    renamed_aliases.dynamic_local_opaque = true;
                }
            }
        }
    }
}

fn collect_write_targets(
    script: &Script,
    state: &State,
    renamed_aliases: &OuterAliasProjection,
    substitutions: &mut BodySubstitutions<'_>,
    aliases: &ModuleCommandBindings,
    namespace: &ExecutionNamespace,
    info: &mut GlobalWriteInfo,
) {
    let registry = substitutions.registry;
    for stmt in &script.statements {
        if let Some(command_namespace) = statement_command_namespace(stmt, namespace) {
            let (targets, opaque) = own_write_targets(
                stmt,
                registry,
                aliases,
                command_namespace,
                substitutions.get(stmt),
            );
            info.opaque_global_frame |= opaque;
            let mut own = BTreeSet::new();
            for target in &targets {
                info.opaque_global_frame |=
                    record_outer_target(target, state, renamed_aliases, &mut own);
            }
            let mut linked = BTreeSet::new();
            let through_links = substitutions.linked_writes(stmt, aliases, command_namespace);
            // The callee may as well read the global it is handed.
            info.observes_computed |= through_links.computed;
            info.opaque_global_frame |= through_links.computed
                || (through_links.any_in_frame
                    && (renamed_aliases.links_any() || !state.is_empty()));
            for target in through_links.names {
                info.opaque_global_frame |=
                    record_outer_target(&target, state, renamed_aliases, &mut linked);
            }
            for name in own {
                info.linked.remove(&name);
                info.names.insert(name);
            }
            for name in linked {
                if info.names.insert(name.clone()) {
                    info.linked.insert(name);
                }
            }
        } else if matches!(stmt, Statement::Call { .. } | Statement::Barrier { .. }) {
            // A relative command in a runtime-selected caller frame may reach
            // a procedure with arbitrary global effects.
            info.opaque_global_frame = true;
        }
        for (body, body_namespace) in nested_execution_bodies(stmt, namespace) {
            collect_write_targets(
                body,
                state,
                renamed_aliases,
                substitutions,
                aliases,
                &body_namespace,
                info,
            );
        }
    }
}

/// Record the outer names a write to `target` reaches into `names`, and
/// answer whether it may reach any global.
fn record_outer_target(
    target: &str,
    state: &State,
    renamed_aliases: &OuterAliasProjection,
    names: &mut BTreeSet<String>,
) -> bool {
    let target = normalise_var_name(target);
    if let Some(outers) = renamed_aliases.targets.get(target) {
        for outer in outers {
            insert_outer_name(names, outer);
        }
    }
    for outer in &renamed_aliases.dynamic_local_targets {
        insert_outer_name(names, outer);
    }
    // A `::`-qualified target is outer-scope by its spelling alone, with no
    // `global`, `variable` or `upvar` in the body: `set y [incr ::hits]`
    // writes the global `hits` (#2214).
    if !renamed_aliases.targets.contains_key(target)
        && !renamed_aliases.opaque_locals.contains(target)
        && (target.starts_with("::") || state.get(target).is_some_and(|f| f.writes_outer_scope()))
    {
        insert_outer_name(names, target);
    }
    renamed_aliases.opaque_locals.contains(target) || renamed_aliases.dynamic_local_opaque
}

/// Record `name` as an outer-scope name. A `::`-qualified name also records
/// the spelling a caller at the global frame reads the same variable by —
/// `::hits` is `hits` there — since a call site applies the summary's names as
/// its own definitions, and a definition of `::hits` alone leaves the caller's
/// `hits` forwarding a stale constant across the call.
fn insert_outer_name(names: &mut BTreeSet<String>, name: &str) {
    if let Some(relative) = name.strip_prefix("::")
        && !relative.is_empty()
    {
        names.insert(relative.to_owned());
    }
    names.insert(name.to_owned());
}

/// The variable name(s) `stmt` itself directly writes — its own `name`
/// field for the direct-assignment statement kinds, `Call::defs` for a
/// direct call to a registry-known var-mutating builtin (`incr x`,
/// `lappend x …`, …; the registry-driven mechanism already used
/// throughout the compiler — see `AGENTS.md`'s "registry is the source of
/// truth"), plus any embedded builtin var-mutator command substitution in
/// the statement's evaluated value/argument/expression surfaces (`set y
/// [incr x]`), reusing the shared dialect-aware substitution inventory.
///
/// Excludes defs whose exact invocation facts describe a variable-cell alias
/// or variable-trace target: those calls change cell identity or trace state,
/// not necessarily the cell's value.  A custom command installed under a
/// builtin spelling is therefore not suppressed unless its own descriptor
/// says so, while a renamed declaration spelling remains declaration-only.
fn own_write_targets(
    stmt: &Statement,
    registry: &tcl_registry::CommandRegistry,
    aliases: &ModuleCommandBindings,
    namespace: &str,
    embedded: &EvaluatedCommandSubstitutions,
) -> (Vec<String>, bool) {
    let mut out = Vec::new();
    match stmt {
        Statement::AssignConst { name, .. }
        | Statement::AssignExpr { name, .. }
        | Statement::AssignValue { name, .. }
        | Statement::Incr { name, .. } => out.push(name.clone()),
        Statement::Call { defs, .. } => {
            let declaration_targets = declaration_only_targets(stmt, registry, aliases, namespace);
            out.extend(
                defs.iter()
                    .filter(|name| !declaration_targets.contains(normalise_var_name(name)))
                    .cloned(),
            );
        }
        // A command kept whole as a barrier writes what the SSA states it
        // defines: a loop header's iteration variables, the targets of its
        // variable-name words.
        Statement::Barrier { .. } => {
            out.extend(crate::ssa::defs_of_with_registry(stmt, Some(registry)));
        }
        // A structured statement's own bindings — a loop's iteration
        // variables, a `catch`'s result and options variables, a `try`
        // handler's — are writes as an assignment is; its bodies are walked
        // as statements of their own.
        Statement::Foreach { iterators, .. } => {
            for iterator in iterators {
                out.extend(
                    iterator
                        .vars
                        .iter()
                        .map(|name| crate::naming::element_var_name(name).to_owned()),
                );
            }
        }
        Statement::Catch {
            result_var,
            options_var,
            ..
        } => out.extend(result_var.iter().chain(options_var).cloned()),
        Statement::Try { handlers, .. } => {
            for handler in handlers {
                out.extend(handler.var_name.iter().chain(&handler.options_var).cloned());
            }
        }
        _ => {}
    }
    let direct = aliases.variable_write_projection(stmt, registry, namespace);
    // Variable writes count from an in-frame expression word too: `set y
    // [expr {[incr ::hits]}]` writes the global exactly as `[incr ::hits]` in
    // a bare word does.
    let nested =
        crate::ir_helpers::variable_write_effects_from_commands(embedded.all_commands(), registry);
    out.extend(direct.literal_names);
    out.extend(nested.names);
    let mut computed_capture = false;
    let mut captures = |target: &crate::command_binding::ResolvedCommandTarget,
                        words: tcl_registry::InvocationWords<'_>| {
        if !target.registry_backed {
            return;
        }
        let arguments = words.arguments();
        let texts = spellings(arguments);
        let surface = registry.own_surface_query();
        // `unset ::$nm` leaves no value, so it is not among the value writes.
        computed_capture |= registry
            .invocation_traits(&target.command, &texts, surface)
            .contains(tcl_registry::Traits::DESTROYS_VARIABLE)
            && registry
                .arg_indices_for_role(&target.command, &texts, tcl_registry::ArgRole::VarWrite)
                .into_iter()
                .any(|index| arguments.literal_at(index).is_none());
        let bindings = registry.case_action_bindings(&target.command, &texts);
        for index in bindings.into_iter().flatten() {
            match arguments.literal_at(index) {
                Some(name) => out.push(name.to_owned()),
                None => computed_capture = true,
            }
        }
    };
    aliases.for_each_resolved_invocation(stmt, namespace, &mut captures);
    for words in embedded.all_commands() {
        aliases.for_each_resolved_command_words(words, namespace, &mut captures);
    }
    (
        out,
        computed_capture
            || has_computed_binding(stmt)
            || direct.opaque_variable_frame
            || nested.opaque
            || embedded.opaque,
    )
}

/// Whether a structured statement binds a variable whose name is computed
/// (`foreach $n …`, `catch … $n`). Lowering drops the `$` from the names it
/// records, so the words themselves are asked.
fn has_computed_binding(stmt: &Statement) -> bool {
    let is_computed = |word: &String| crate::ssa::is_dynamic_write_target(word, false);
    match stmt {
        Statement::Catch { raw_args, .. } => raw_args.iter().skip(1).any(is_computed),
        // Variable lists alternate with the lists they walk, before the body.
        Statement::Foreach {
            raw_args,
            iterators,
            ..
        } => raw_args
            .iter()
            .rev()
            .skip(2)
            .step_by(2)
            .take(iterators.len())
            .any(is_computed),
        // `body`, then a keyword, a pattern, a variable list and a body for
        // each handler.
        Statement::Try {
            raw_args, handlers, ..
        } => raw_args
            .iter()
            .skip(3)
            .step_by(4)
            .take(handlers.len())
            .any(is_computed),
        _ => false,
    }
}

/// Project every variable value write performed by a statically lowered
/// script through the module's closed command-binding lattice.
///
/// [`crate::ir_helpers::defs_from_ir_script`] retains structural definitions
/// such as `foreach` variables and `catch` result variables.  The statement
/// walk supplements those lower-time facts with registry-owned, source-aware
/// write projections, which is necessary when a later `rename` or
/// `interp alias` changes the implementation reached by a literal source
/// head.  Both global-frame and caller-frame `uplevel` summaries enter here so
/// their view of alias prefixes, embedded commands, and dialect-specific
/// variable-write roles cannot drift.
pub(super) fn script_value_write_projection(
    script: &Script,
    registry: &tcl_registry::CommandRegistry,
    aliases: &ModuleCommandBindings,
    namespace: &str,
) -> tcl_registry::VariableWriteProjection {
    fn walk(
        script: &Script,
        registry: &tcl_registry::CommandRegistry,
        aliases: &ModuleCommandBindings,
        namespace: &str,
        names: &mut BTreeSet<String>,
        opaque: &mut bool,
        depth: u32,
    ) {
        if crate::optimiser::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
            *opaque = true;
            return;
        }
        for stmt in &script.statements {
            let embedded = evaluated_command_substitutions(stmt, registry);
            let (targets, stmt_opaque) =
                own_write_targets(stmt, registry, aliases, namespace, &embedded);
            names.extend(targets);
            *opaque |= stmt_opaque;
            // A nested UpFrame explicitly selects a different variable
            // frame, so its body is not a write of the script's own frame.
            // The enclosing global/caller-frame collectors classify that
            // shifted effect separately.
            if matches!(stmt, Statement::UpFrame { .. }) {
                continue;
            }
            let execution_namespace = crate::ir_helpers::ExecutionNamespace::exact(namespace);
            for (body, body_namespace) in
                crate::ir_helpers::nested_execution_bodies(stmt, &execution_namespace)
            {
                let crate::ir_helpers::ExecutionNamespace::Exact(body_namespace) = body_namespace
                else {
                    *opaque = true;
                    continue;
                };
                walk(
                    body,
                    registry,
                    aliases,
                    &body_namespace,
                    names,
                    opaque,
                    depth + 1,
                );
            }
        }
    }

    let mut names: BTreeSet<String> = crate::ir_helpers::defs_from_ir_script(script)
        .into_iter()
        .collect();
    let mut opaque = false;
    walk(
        script,
        registry,
        aliases,
        namespace,
        &mut names,
        &mut opaque,
        0,
    );
    tcl_registry::VariableWriteProjection {
        literal_names: names.into_iter().collect(),
        opaque_variable_frame: opaque,
        ..tcl_registry::VariableWriteProjection::default()
    }
}

/// Variable names mentioned by state transitions that are not value writes.
fn declaration_only_targets(
    stmt: &Statement,
    registry: &tcl_registry::CommandRegistry,
    aliases: &ModuleCommandBindings,
    namespace: &str,
) -> BTreeSet<String> {
    let mut targets = BTreeSet::new();
    for invocation in aliases.resolve_statement(stmt, registry, namespace) {
        let Some(transitions) = invocation.facts.state_transitions.declared() else {
            continue;
        };
        for fact in transitions.facts() {
            match &fact.transition {
                tcl_registry::StateTransition::VariableCellAlias(alias) => {
                    if alias.writes_value {
                        continue;
                    }
                    if let Some(local) = alias.local.literal() {
                        targets.insert(normalise_var_name(local).to_owned());
                    }
                    let variable = match &alias.target {
                        tcl_registry::VariableAliasTarget::Global { variable }
                        | tcl_registry::VariableAliasTarget::CurrentNamespace { variable }
                        | tcl_registry::VariableAliasTarget::CallerSelectedFrame {
                            variable, ..
                        }
                        | tcl_registry::VariableAliasTarget::Namespace { variable, .. } => variable,
                    };
                    if let Some(variable) = variable.literal() {
                        targets.insert(normalise_var_name(variable).to_owned());
                    }
                }
                tcl_registry::StateTransition::Trace(
                    tcl_registry::TraceTransition::Add { target, .. }
                    | tcl_registry::TraceTransition::Remove { target, .. },
                ) => {
                    if let tcl_registry::TraceTarget::Variable(variable) = target
                        && let Some(variable) = variable.literal()
                    {
                        targets.insert(normalise_var_name(variable).to_owned());
                    }
                }
                _ => {}
            }
        }
    }
    targets
}

/// Direct-call targets in `body` — the command name of every
/// direct statement and evaluated `[…]` substitution, recursed into every
/// nested body. Used to build the call graph for the transitive-closure step;
/// resolution against `module.procedures` (qualified vs. short name) happens
/// at the lookup site in [`detect_global_write_procs`].
fn direct_call_targets(
    body: &Script,
    substitutions: &mut BodySubstitutions<'_>,
    aliases: &ModuleCommandBindings,
    namespace: &str,
) -> (BTreeSet<String>, bool) {
    let mut calls = BTreeSet::new();
    let mut opaque = false;
    collect_direct_calls(
        body,
        substitutions,
        aliases,
        &crate::ir_helpers::ExecutionNamespace::exact(namespace),
        &mut calls,
        &mut opaque,
        0,
    );
    (calls, opaque)
}

fn collect_direct_calls(
    script: &Script,
    substitutions: &mut BodySubstitutions<'_>,
    aliases: &ModuleCommandBindings,
    namespace: &crate::ir_helpers::ExecutionNamespace,
    calls: &mut BTreeSet<String>,
    opaque: &mut bool,
    depth: u32,
) {
    fn collect_resolved_head(
        head: &str,
        command_namespace: &str,
        aliases: &ModuleCommandBindings,
        calls: &mut BTreeSet<String>,
        opaque: &mut bool,
    ) {
        // Publish only terminal identities selected by the shared binding
        // lattice.  Retaining the raw short spelling as well can accidentally
        // attach a sibling namespace's same-tailed procedure summary after an
        // enclosing `uplevel` selected a different frame.
        calls.extend(
            aliases
                .targets(head, command_namespace)
                .into_iter()
                // Registry-backed effects are projected directly from their
                // descriptors. Only user procedures participate in the
                // procedure-summary call graph; treating every builtin as a
                // missing procedure body makes ordinary calls spuriously
                // opaque.
                .filter(|target| !target.registry_backed)
                .map(|target| target.command),
        );
        *opaque |= aliases.target_resolution_may_be_unknown(head, command_namespace);
    }

    if crate::optimiser::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        *opaque = true;
        return;
    }
    for stmt in &script.statements {
        if let Statement::Call {
            command, tokens, ..
        }
        | Statement::Barrier {
            command, tokens, ..
        } = stmt
        {
            let command_namespace = namespace.for_head(command);
            match tokens.as_ref() {
                Some(tokens) if tokens.synthetic.is_some() => {}
                Some(tokens) => match tokens
                    .words()
                    .first()
                    .map(|head| crate::registry_invocation::invocation_word(head))
                {
                    Some(tcl_registry::InvocationWord::Literal(_)) | None => {
                        let Some(command_namespace) = command_namespace else {
                            *opaque = true;
                            continue;
                        };
                        collect_resolved_head(command, command_namespace, aliases, calls, opaque);
                    }
                    Some(_) => *opaque = true,
                },
                None => {
                    let Some(command_namespace) = command_namespace else {
                        *opaque = true;
                        continue;
                    };
                    collect_resolved_head(command, command_namespace, aliases, calls, opaque);
                }
            }
        }
        let embedded = substitutions.get(stmt);
        *opaque |= embedded.opaque;
        for words in embedded.all_commands() {
            let Some(head) = words.first() else {
                continue;
            };
            let Some(head_name) = head.literal() else {
                *opaque = true;
                continue;
            };
            let Some(command_namespace) = namespace.for_head(head_name) else {
                *opaque = true;
                continue;
            };
            collect_resolved_head(head_name, command_namespace, aliases, calls, opaque);
        }
        for (body, body_namespace) in crate::ir_helpers::nested_execution_bodies(stmt, namespace) {
            collect_direct_calls(
                body,
                substitutions,
                aliases,
                &body_namespace,
                calls,
                opaque,
                depth + 1,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lowering::lower_to_ir;
    use tcl_registry::{ArgRole, CommandRegistry, CommandSpec, StateTransitionDescriptor};

    fn module(src: &str) -> Module {
        lower_to_ir(src, &CommandRegistry::build_default())
    }

    fn module_with_registry(src: &str, registry: &CommandRegistry) -> Module {
        lower_to_ir(src, registry)
    }

    #[test]
    fn missing_callee_opacity_reaches_transitive_callers() {
        let mut summaries: HashMap<_, _> = ["top", "middle", "leaf"]
            .map(|name| (name.to_owned(), GlobalWriteInfo::default()))
            .into();
        let calls = HashMap::from([
            ("top".to_owned(), BTreeSet::from(["middle".to_owned()])),
            ("middle".to_owned(), BTreeSet::from(["leaf".to_owned()])),
            ("leaf".to_owned(), BTreeSet::from(["recovered".to_owned()])),
        ]);

        propagate_global_effects(&mut summaries, &calls);

        assert!(summaries.values().all(|info| info.opaque_global_frame));
        assert_eq!(summaries.len(), 3);
    }

    fn summary_of_c(src: &str) -> GlobalWriteInfo {
        detect_global_write_procs(&module(src))["c"].clone()
    }

    #[test]
    fn a_body_of_a_command_kept_whole_is_named_not_opaque_3287() {
        for body in [
            "dict with d {incr ::g}",
            "dict with d {global g; incr g}",
            "set r [if 1 {incr ::g}]",
            "set r [switch a {a {incr ::g}}]",
            "lsort -command {apply {{a b} {incr ::g}}} {a b}",
            "uplevel #0 {dict with d {incr g}}",
        ] {
            let info = summary_of_c(&format!("proc c {{}} {{{body}}}"));
            assert!(info.names.contains("g"), "{body}: {info:?}");
            assert!(!info.opaque_global_frame, "{body}: {info:?}");
        }
    }

    #[test]
    fn a_computed_body_or_binding_is_opaque_3287() {
        for body in [
            "if 1 $n",
            "lsort -command $n {a b}",
            "lsort $n cmp {a b}",
            "foreach $n {1 2} {}",
            "catch {error e} $n",
            "switch -regexp -matchvar $n -- a {a {}}",
        ] {
            let info = summary_of_c(&format!("proc c {{n}} {{{body}}}"));
            assert!(info.opaque_global_frame, "{body}: {info:?}");
        }
        for body in [
            "lsort -index $n {a b}",
            "foreach a $n {}",
            "catch {error $n} m",
        ] {
            let info = summary_of_c(&format!("proc c {{n}} {{{body}}}"));
            assert!(!info.opaque_global_frame, "{body}: {info:?}");
        }
    }

    #[test]
    fn empty_module_has_no_writes() {
        let m = module("");
        assert!(detect_global_write_procs(&m).is_empty());
    }

    /// Procedures sharing a short spelling both contribute to that spelling's
    /// may-summary. A call through `run` may resolve to either definition as
    /// namespaces and aliases change, so last-writer selection is unsound.
    #[test]
    fn short_name_collision_unions_every_qualified_summary() {
        let m = module(
            "proc ::b::run {} { global bbb; set bbb 1 }\n\
             proc ::a::run {} { global aaa; set aaa 1 }\n",
        );
        let info = detect_global_write_procs(&m);
        assert_eq!(
            info.get("run").expect("short key registered").names,
            BTreeSet::from(["aaa".to_owned(), "bbb".to_owned()]),
        );
        assert!(info["run"].names.contains("bbb"));
        assert!(info["run"].names.contains("aaa"));
    }

    #[test]
    fn proc_with_no_global_write_is_empty() {
        let m = module("proc ::p {} { set x 1 }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::p").unwrap().is_empty());
    }

    #[test]
    fn direct_global_write_recorded() {
        // The `mutate` repro: global x; set x 99.
        let m = module("proc ::mutate {} { global x; set x 99 }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::mutate").unwrap().names.contains("x"));
        // Registered under both the qualified and short forms.
        assert!(info.get("mutate").unwrap().names.contains("x"));
    }

    #[test]
    fn variable_namespace_write_recorded() {
        let m = module("proc ::ns::p {} { variable v; set v 1 }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::ns::p").unwrap().names.contains("v"));
    }

    #[test]
    fn upvar_hash_zero_counts_as_global() {
        let m = module("proc ::p {} { upvar #0 g local; set local 1 }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::p").unwrap().names.contains("g"));
        // Not the local alias name — recording "local" would be a no-op at
        // the caller (no such caller-frame variable), missing the real "g".
        assert!(!info.get("::p").unwrap().names.contains("local"));
    }

    #[test]
    fn namespace_upvar_rename_resolves_to_outer_name() {
        let m = module("proc ::ns::p {} { namespace upvar ::ns nsvar localvar\nset localvar 1 }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::ns::p").unwrap().names.contains("nsvar"));
        assert!(!info.get("::ns::p").unwrap().names.contains("localvar"));
    }

    #[test]
    fn branch_alternative_outer_aliases_are_unioned() {
        let m = module("proc ::p {c} { if {$c} { upvar #0 a x } else { upvar #0 b x }; set x 1 }");
        let info = detect_global_write_procs(&m);
        assert_eq!(
            info["::p"].names,
            BTreeSet::from(["a".to_owned(), "b".to_owned()])
        );
    }

    #[test]
    fn dynamic_outer_alias_target_widens_the_global_frame() {
        let m = module("proc ::p {name} { upvar #0 $name x; set x 1 }");
        let info = detect_global_write_procs(&m);
        assert!(info["::p"].opaque_global_frame, "got {:?}", info["::p"]);
    }

    #[test]
    fn dynamic_namespace_alias_target_widens_the_global_frame() {
        let m = module("proc ::p {ns} { namespace upvar $ns x local; set local 1 }");
        let info = detect_global_write_procs(&m);
        assert!(info["::p"].opaque_global_frame, "got {:?}", info["::p"]);
    }

    #[test]
    fn caller_frame_upvar_is_not_a_global_write() {
        // `upvar 1` aliases the *caller* frame, not global/namespace —
        // must not be treated as an outer-scope write.
        let m = module("proc ::p {} { upvar 1 caller_x local; set local 1 }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::p").unwrap().is_empty());
    }

    #[test]
    fn read_only_global_is_not_a_write() {
        let m = module("proc ::p {} { global x; puts $x }");
        let info = detect_global_write_procs(&m);
        assert!(
            info.get("::p").unwrap().is_empty(),
            "read-only declaration produced effects: {:?}",
            info.get("::p").unwrap()
        );
    }

    #[test]
    fn renamed_global_descriptor_establishes_alias_without_counting_declaration_as_write() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "rename global declare_global\n\
             proc ::p {} { declare_global x; set x 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn renamed_trace_descriptor_is_not_mistaken_for_a_value_write() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "rename trace observe\n\
             proc ::p {} { variable x; observe add variable x write callback }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert!(info["::p"].is_empty());
    }

    #[test]
    fn custom_replacement_under_builtin_spelling_uses_its_own_descriptor() {
        let mut registry = CommandRegistry::build_default();
        registry.insert(CommandSpec {
            name: "global",
            arg_roles: &[(0, ArgRole::VarWrite)],
            state_transitions: Some(StateTransitionDescriptor::EMPTY),
            ..CommandSpec::DEFAULT
        });
        let m = module_with_registry("proc ::p {} { variable x; global x value }", &registry);
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn variable_declaration_without_value_is_not_a_write() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry("proc ::p {} { variable x }", &registry);
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert!(info["::p"].is_empty());
    }

    #[test]
    fn variable_value_form_records_the_namespace_value_write() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry("proc ::p {} { variable x 1 }", &registry);
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn variable_mixed_pairs_only_record_value_bearing_cells() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry("proc ::p {} { variable x 1 y }", &registry);
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn alias_baked_level_is_part_of_exact_transition_resolution() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "interp alias {} g {} upvar #0\n\
             proc ::p {} { g x local; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn alias_defined_after_the_procedure_is_live_when_the_body_runs() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::p {} { g x local; set local 1 }\n\
             interp alias {} g {} upvar #0",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn alias_established_inside_the_procedure_applies_to_later_calls() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::p {} { interp alias {} g {} upvar #0; g x local; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn alias_established_in_evaluated_substitution_applies_to_later_calls() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::p {} {\
                 set ignored [interp alias {} g {} upvar #0]; \
                 g x local; \
                 set local 1\
             }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn late_namespaced_alias_resolves_inside_namespace_eval_block() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::n::p {} { eval { g x local; set local 1 } }\n\
             interp alias {} ::n::g {} upvar #0",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::n::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn alias_established_by_another_callable_procedure_is_in_the_may_state() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::install {} { interp alias {} g {} upvar #0 }\n\
             proc ::p {} { install; g x local; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn alias_created_in_namespaced_proc_is_global_in_source_interpreter() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::n::install {} { interp alias {} g {} upvar #0 }\n\
             proc ::p {} { g x local; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn dynamic_command_binding_transition_widens_the_global_frame_summary() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::p {from to} { rename $from $to; unknown_target }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert!(info["::p"].opaque_global_frame);
    }

    #[test]
    fn canonical_alias_target_participates_in_transitive_write_closure() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::mutate {} { global x; set x 99 }\n\
             interp alias {} call_mutate {} mutate\n\
             proc ::outer {} { call_mutate }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::outer"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn late_alias_summary_is_published_under_its_source_spelling() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::mutate {} { global x; set x 99 }\n\
             proc ::outer {} { call_mutate }\n\
             interp alias {} call_mutate {} mutate",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["call_mutate"].names, BTreeSet::from(["x".to_owned()]));
        assert_eq!(info["::outer"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn alias_global_target_survives_same_tail_namespace_collision() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::mutate {} { global x; set x 99 }\n\
             proc ::z::mutate {} {}\n\
             interp alias {} call_mutate {} mutate\n\
             proc ::outer {} { call_mutate }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["call_mutate"].names, BTreeSet::from(["x".to_owned()]));
        assert_eq!(info["::outer"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn rename_preserves_every_module_live_alias_state_with_its_baked_arguments() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "interp alias {} g {} upvar #0\n\
             rename g h\n\
             proc ::p {} { h x local; set local 1 }\n\
             proc ::old_name {} { g y local; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
        // Summaries deliberately use the module-wide may-state: `g` was a live
        // binding at one executable point, so a stored body calling it remains
        // conservative even though this particular definition follows the
        // rename. Lifetime-sensitive procedure reachability is not encoded in
        // the summary key.
        assert_eq!(info["::old_name"].names, BTreeSet::from(["y".to_owned()]));
    }

    #[test]
    fn alias_chain_composes_every_baked_argument_in_order() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "interp alias {} bind_global {} upvar #0\n\
             interp alias {} bind_x {} bind_global x\n\
             interp alias {} bind_local {} bind_x\n\
             proc ::p {} { bind_local local; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn embedded_global_alias_transition_maps_later_local_write() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::p {} { set _ [upvar #0 g local]; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["g".to_owned()]));
        assert!(!info["::p"].opaque_global_frame);
    }

    #[test]
    fn embedded_alias_prefix_preserves_global_alias_arguments() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "interp alias {} bind {} upvar #0 g\n\
             proc ::p {} { set _ [bind local]; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["g".to_owned()]));
        assert!(!info["::p"].opaque_global_frame);
    }

    #[test]
    fn embedded_namespace_alias_transition_maps_later_local_write() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::p {} { set _ [namespace upvar ::target x local]; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
        assert!(!info["::p"].opaque_global_frame);
    }

    #[test]
    fn alias_target_prefix_resolves_in_the_target_interpreters_global_namespace() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "interp alias {} g {} upvar #0\n\
             proc ::n::upvar args {}\n\
             proc ::n::p {} { g x local; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::n::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn conditional_alias_override_joins_both_live_bindings() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "interp alias {} g {} upvar #0\n\
             if {$replace} { interp alias {} g {} puts }\n\
             proc ::p {} { g x local; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn conditional_namespace_alias_keeps_global_fallback_live() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "interp alias {} g {} upvar #0\n\
             proc ::n::install {replace} {\n\
                 if {$replace} { interp alias {} ::n::g {} puts }\n\
             }\n\
             proc ::n::p {} { g x local; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::n::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn non_mutating_alias_alternative_preserves_the_incoming_binding() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "interp alias {} g {} upvar #0\n\
             interp alias {} mutate {} list\n\
             if {$replace} { interp alias {} mutate {} rename }\n\
             mutate g {}\n\
             proc ::p {} { g x local; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn alias_baked_namespace_upvar_prefix_is_part_of_exact_transition_resolution() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "interp alias {} bind_ns {} namespace upvar ::target\n\
             proc ::p {} { bind_ns x local; set local 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn alias_baked_variable_name_still_records_value_write() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "interp alias {} initialise {} variable x\n\
             proc ::p {} { initialise 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn alias_baked_set_target_is_a_global_value_write() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "interp alias {} put {} set x\n\
             proc ::p {} { global x; put 1 }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn alias_baked_custom_varwrite_target_uses_its_registry_descriptor() {
        let mut registry = CommandRegistry::build_default();
        registry.insert(CommandSpec {
            name: "write-cell",
            arg_roles: &[(0, ArgRole::VarWrite)],
            ..CommandSpec::DEFAULT
        });
        let m = module_with_registry(
            "interp alias {} write_x {} write-cell x\n\
             proc ::p {} { global x; write_x value }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn write_on_conditional_branch_still_counted() {
        // Sound over-approximation: flow-insensitive, so a write inside
        // an `if` still counts even though it may not always execute.
        let m = module("proc ::p {} { global x\nif {$c} { set x 1 } }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::p").unwrap().names.contains("x"));
    }

    #[test]
    fn declaration_after_write_still_counted() {
        // Flow-insensitive union: order within the body doesn't matter.
        let m = module("proc ::p {} { set x 1\nglobal x }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::p").unwrap().names.contains("x"));
    }

    #[test]
    fn embedded_incr_in_command_substitution_recorded() {
        let m = module("proc ::p {} { global x\nset y [incr x] }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::p").unwrap().names.contains("x"));
    }

    #[test]
    fn expanded_global_write_target_widens_the_global_frame() {
        let m = module("proc ::p {names} { global {*}$names; set x 1 }");
        let info = detect_global_write_procs(&m);
        assert!(info["::p"].opaque_global_frame);
    }

    #[test]
    fn embedded_proc_call_in_assign_value_propagates_global_write() {
        let m = module(
            "proc ::mutate {} { global x; set x 99; return 0 }\n\
             proc ::outer {} { set result \"value=[mutate]\" }",
        );
        let info = detect_global_write_procs(&m);
        assert!(info["::outer"].names.contains("x"));
    }

    #[test]
    fn recovered_procedure_without_a_published_summary_is_opaque() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "namespace eval ::n [list proc writer {} {global g; set g 1}]\n\
             proc ::caller {} {::n::writer}",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert!(info["::caller"].opaque_global_frame);
    }

    #[test]
    fn redefined_procedure_generation_is_an_opaque_global_effect() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc p {} {}\n\
             rename p old\n\
             proc p {} {global g; set g 1}\n\
             proc caller {} {p}",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert!(info["::p"].opaque_global_frame);
        assert!(info["::caller"].opaque_global_frame);
    }

    #[test]
    fn embedded_proc_call_in_return_propagates_global_write() {
        let m = module(
            "proc ::mutate {} { global x; set x 99; return 0 }\n\
             proc ::outer {} { return [mutate] }",
        );
        let info = detect_global_write_procs(&m);
        assert!(info["::outer"].names.contains("x"));
    }

    #[test]
    fn embedded_proc_calls_in_assign_expr_and_expr_eval_propagate_global_write() {
        let m = module(
            "proc ::mutate {} { global x; set x 99; return 0 }\n\
             proc ::assign_expr {} { set result [expr {[mutate] + 1}] }\n\
             proc ::expr_eval {} { expr {[mutate] + 1} }",
        );
        let info = detect_global_write_procs(&m);
        assert!(info["::assign_expr"].names.contains("x"));
        assert!(info["::expr_eval"].names.contains("x"));
    }

    #[test]
    fn embedded_proc_calls_in_if_and_while_conditions_propagate_global_write() {
        let m = module(
            "proc ::mutate {} { global x; set x 99; return 0 }\n\
             proc ::conditional {} { if {[mutate]} { return } }\n\
             proc ::loop {} { while {[mutate]} { break } }",
        );
        let info = detect_global_write_procs(&m);
        assert!(info["::conditional"].names.contains("x"));
        assert!(info["::loop"].names.contains("x"));
    }

    #[test]
    fn dynamic_eval_body_widens_later_command_binding_resolution() {
        // The body can install `late` before the following call executes:
        // `outer {interp alias {} late {} mutate}`. Its text is dynamic in
        // the stored procedure, so the registry's dynamic-body fact and the
        // lowered Barrier must conservatively widen the command table.
        let m = module(
            "proc ::mutate {} { global x; set x 99 }\n\
             proc ::outer {body} { eval $body; late }\n\
             outer {interp alias {} late {} mutate}",
        );
        let info = detect_global_write_procs(&m);
        assert!(info["::outer"].opaque_global_frame);
    }

    #[test]
    fn transitive_closure_through_direct_call() {
        // `outer` calls `mutate`, which writes global x — `outer`'s
        // summary must include `x` too (transitive).
        let m = module("proc ::mutate {} { global x; set x 99 }\nproc ::outer {} { mutate }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::outer").unwrap().names.contains("x"));
    }

    #[test]
    fn recursive_proc_terminates_and_includes_write() {
        let m = module(
            "proc ::p {n} { if {$n == 0} { return }\n global x\n incr x\n p [expr {$n-1}] }",
        );
        let info = detect_global_write_procs(&m);
        assert!(info.get("::p").unwrap().names.contains("x"));
    }

    #[test]
    fn mutually_recursive_procs_share_the_write() {
        let m = module("proc ::a {} { global x; set x 1; b }\nproc ::b {} { a }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::a").unwrap().names.contains("x"));
        assert!(info.get("::b").unwrap().names.contains("x"));
    }

    #[test]
    fn uplevel_hash_zero_literal_body_records_global_writes() {
        // `uplevel #0 {set x 99}` needs no `global`
        // declaration at all (tclsh 9.0.3/9.0.4: the caller-visible `x`
        // really is 99 afterwards).
        let m = module("proc ::setter {} { uplevel #0 { set x 99 } }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::setter").unwrap().names.contains("x"));
        assert!(!info.get("::setter").unwrap().opaque_global_frame);
    }

    #[test]
    fn uplevel_hash_zero_literal_body_resolves_late_alias_prefix_write() {
        // The proc body is lowered before the later alias exists, so `put`
        // carries no lower-time def.  Tcl 9.0.4 runs the alias prefix as
        // `set x 99` in frame #0; the closed module binding projection must
        // therefore attribute the global `x` write to `setter`.
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::setter {} { uplevel #0 { put 99 } }\n\
             interp alias {} put {} set x",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::setter"].names, BTreeSet::from(["x".to_owned()]));
        assert!(!info["::setter"].opaque_global_frame);
    }

    #[test]
    fn alias_baked_global_literal_body_resolves_late_inner_alias() {
        // `g` is itself installed after the procedure body was lowered, so
        // this takes the plain-call literal-body path rather than UpFrame.
        // Its inner `put` alias is later still and must remain visible.
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::setter {} { g { put 99 } }\n\
             interp alias {} g {} uplevel #0\n\
             interp alias {} put {} set x",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::setter"].names, BTreeSet::from(["x".to_owned()]));
        assert!(!info["::setter"].opaque_global_frame);
    }

    #[test]
    fn relative_step_from_an_absolute_frame_can_reach_global() {
        let module = module("proc deep {} {uplevel #3 {uplevel 3 {::set count 2}}}");
        let summaries = detect_global_write_procs(&module);
        let info = &summaries["::deep"];
        assert!(info.names.contains("count"), "{info:?}");
    }

    #[test]
    fn nested_relative_zero_inside_global_upframe_stays_global() {
        // The inner `uplevel 0` inherits the outer `#0` frame rather than
        // returning to the defining procedure's frame.
        let m = module("proc ::setter {} { uplevel #0 { uplevel 0 { ::set g 1 } } }");
        let info = detect_global_write_procs(&m);
        assert!(info["::setter"].names.contains("g"), "got {info:?}");
        assert!(!info["::setter"].opaque_global_frame, "got {info:?}");
    }

    #[test]
    fn late_alias_to_relative_zero_inside_global_frame_stays_global() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::setter {} {uplevel #0 {::inner {::set g 1}}}\n\
             interp alias {} ::inner {} uplevel 0",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::setter"].names, BTreeSet::from(["g".to_owned()]));
        assert!(!info["::setter"].opaque_global_frame);
    }

    #[test]
    fn late_alias_to_eval_inside_global_frame_stays_global() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::setter {} {uplevel #0 {::inner {::set g 1}}}\n\
             interp alias {} ::inner {} eval",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::setter"].names, BTreeSet::from(["g".to_owned()]));
        assert!(!info["::setter"].opaque_global_frame);
    }

    #[test]
    fn transparent_eval_inside_global_upframe_uses_global_command_resolution() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "proc ::helper {} { global global_hit; set global_hit 1 }\n\
             namespace eval ::n {\n\
                 proc helper {} { global namespaced_hit; set namespaced_hit 1 }\n\
                 proc setter {} { uplevel #0 { eval { helper } } }\n\
             }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert!(info["::n::setter"].names.contains("global_hit"));
        assert!(
            !info["::n::setter"].names.contains("namespaced_hit"),
            "a transparent block must not restore its lowering-time namespace: {info:?}"
        );
        assert!(!info["::n::setter"].opaque_global_frame);
    }

    #[test]
    fn transparent_eval_inside_global_upframe_resolves_a_late_global_alias() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "namespace eval ::n {\n\
                 proc put args {}\n\
                 proc setter {} { uplevel #0 { eval { put 2 } } }\n\
             }\n\
             interp alias {} put {} set x",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(
            info["::n::setter"].names,
            BTreeSet::from(["x".to_owned()]),
            "a transparent Block inherits the selected global command namespace"
        );
        assert!(!info["::n::setter"].opaque_global_frame);
    }

    #[test]
    fn uplevel_hash_zero_constructed_list_records_global_writes() {
        // `uplevel #0 [list set k 77]` — tclsh 9.0.4: the global `k` is 77.
        let m = module("proc ::s3 {} { uplevel #0 [list set k 77] }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::s3").unwrap().names.contains("k"));
        assert!(!info.get("::s3").unwrap().opaque_global_frame);
    }

    #[test]
    fn constructed_global_body_with_dynamic_operand_is_opaque() {
        let m = module("proc ::p {name} { uplevel #0 [list set $name 1] }");
        let info = detect_global_write_procs(&m);
        assert!(info["::p"].opaque_global_frame);
        assert!(info["::p"].names.is_empty());
    }

    #[test]
    fn rebound_list_constructor_widens_global_frame_effects() {
        let m = module(
            "proc list args { return {set hidden 1} }\n\
             proc ::p {} { uplevel #0 [list set claimed 1] }",
        );
        let info = detect_global_write_procs(&m);
        assert!(info["::p"].opaque_global_frame);
        assert!(info["::p"].names.is_empty());
    }

    #[test]
    fn alias_baked_global_uplevel_frame_is_resolved_from_invocation_facts() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "interp alias {} g {} uplevel #0\n\
             proc ::p {} { g {set x 1} }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::p"].names, BTreeSet::from(["x".to_owned()]));
        assert!(!info["::p"].opaque_global_frame);
    }

    #[test]
    fn constructed_global_uplevel_resolves_command_in_global_namespace() {
        let registry = CommandRegistry::build_default();
        let m = module_with_registry(
            "interp alias {} g {} set\n\
             interp alias {} ::n::g {} list\n\
             proc ::n::p {} { uplevel #0 [list g x 1] }",
            &registry,
        );
        let info = detect_global_write_procs_with_registry(&m, &registry);
        assert_eq!(info["::n::p"].names, BTreeSet::from(["x".to_owned()]));
    }

    #[test]
    fn uplevel_hash_zero_dynamic_script_is_opaque() {
        // `uplevel #0 $body` — any global may be written or read.
        let m = module("proc ::s2 {body} { uplevel #0 $body }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::s2").unwrap().opaque_global_frame);
        assert!(!info.get("::s2").unwrap().is_empty());
    }

    #[test]
    fn uplevel_hash_zero_opaqueness_is_transitive() {
        let m = module("proc ::s2 {body} { uplevel #0 $body }\nproc ::outer {body} { s2 $body }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::outer").unwrap().opaque_global_frame);
    }

    #[test]
    fn uplevel_hash_zero_non_writing_script_stays_empty() {
        // TN — a global-frame script that writes nothing (`uplevel #0
        // [list puts hi]`) contributes neither names nor opaqueness.
        let m = module("proc ::shout {} { uplevel #0 [list puts hi] }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::shout").unwrap().is_empty());
    }

    #[test]
    fn uplevel_caller_frame_is_not_a_global_write() {
        // An absolute value-write command proves the body only writes the
        // caller's frame, which is `upvar_info`'s business. A relative `set`
        // could be shadowed in the caller namespace by an arbitrary global-
        // writing procedure and must therefore widen this summary.
        let m = module("proc ::p {} { uplevel 1 { ::set n 1 } }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::p").unwrap().is_empty());
    }

    #[test]
    fn uplevel_hash_zero_dynamic_write_target_in_literal_body_is_opaque() {
        // `uplevel #0 {set $n 1}` — the body is readable but the written
        // name is not.
        let m = module("proc ::p {n} { uplevel #0 \"set $n 1\" }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::p").unwrap().opaque_global_frame);
    }

    #[test]
    fn unrelated_global_write_is_not_confused_with_other_procs() {
        let m =
            module("proc ::mutate_y {} { global y; set y 1 }\nproc ::p {} { global x; set x 1 }");
        let info = detect_global_write_procs(&m);
        assert!(info.get("::p").unwrap().names.contains("x"));
        assert!(!info.get("::p").unwrap().names.contains("y"));
    }
}
