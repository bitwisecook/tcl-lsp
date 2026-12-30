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

//! Diagnostic-emission orchestrator.
//!
//! Three top-level methods:
//!
//! - [`Analyser::emit_variable_usage_diagnostics`] — a
//!   no-op hook for scope-tree consumers (W211 is emitted by the
//!   SSA-based pass instead).
//! - [`Analyser::emit_cfg_ssa_diagnostics`] — main entry; builds
//!   a [`tcl_unit::api::CompilationUnit`] on demand, walks the top-level
//!   function and every procedure, dispatches per-function
//!   diagnostics, and runs the cross-function post-passes
//!   (var-as-command, interpolated-command resolution).
//! - [`Analyser::emit_cfg_ssa_diagnostics_for_function`] —
//!   per-function dispatcher; calls each emitter in
//!   declaration order.
//!
//! Two utility passes round things out:
//!
//! - [`Analyser::dedupe_diagnostics`] — drop exact duplicates
//!   plus the line-based pairs (E002 swallowed by E101 on the
//!   same line; W122 swallowed by W124 on the same line).
//! - [`Analyser::apply_disabled_diagnostics`] — filter out
//!   codes the caller asked to silence.
//!
//! The per-function dispatcher wires up the following emitters:
//!
//! - Variable lifecycle: W220 (dead store), W211 (unused
//!   variable), W214 (unused parameter), W210 (read-before-set),
//!   W213 (unset on possibly-undef), and H300 (paste error).
//!   W210 / W213 are gated on procs only.
//! - Var-as-command: **W307** (non-literal command name) and
//!   **W308** (unknown method on object) both emit via the
//!   cross-function post-pass. W308 uses
//!   ``ClassHierarchy::method_target`` for MRO-aware method
//!   resolution, with all the suppression paths wired (inherited
//!   ``unknown`` handler, external superclass, ``oo::objdefine``
//!   per-instance methods).
//! - Unknown commands: **W123** is wired via the cross-function
//!   post-pass; ``command_invocations`` are recorded for every
//!   command head during the walk dispatch.
//! - Branches and channels: I230 / I231 (constant branch /
//!   switch-arm) and W126 (channel argument validation) all wired
//!   through the per-function dispatcher. Info-severity diagnostics
//!   map to ``Severity::Hint`` (there is no Info variant here).
//! - IP literals: W124 (invalid IP address literal) — IPv4 octet
//!   validation (over-255 → Error, leading-zero → Warning) and
//!   IPv6 parsing via ``std::net::Ipv6Addr``. Anchors at the SSA
//!   def site; seen-offsets dedup avoids duplicates across SSA
//!   versions.

use self::helpers::collect_existence_guards;
use std::collections::HashSet;
use tcl_core_types::DiagCode;

use rustc_hash::FxHashSet;

use helpers::{
    UndefSuppressionSemantics, build_undef_suppression, collect_defined_vars,
    globals_read_by_procs, globals_written_by_procs,
};

use super::state::Analyser;
use super::types::Severity;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;

/// Normal-reachable blocks used by diagnostic consumers. An unavailable
/// projection preserves the existing all-blocks analysis fallback.
fn semantic_diagnostic_blocks(
    function_unit: &tcl_unit::api::FunctionUnit,
) -> HashSet<tcl_binding::command_binding::cfg::BlockId> {
    let facts = function_unit.diagnostic_value_facts();
    if facts.executable_blocks().is_empty() {
        function_unit.ssa.blocks.keys().copied().collect()
    } else {
        facts.executable_blocks().clone()
    }
}

/// The advice W100 appends for a hexadecimal prefix joined to one
/// substitution (`expr 0x$hex`), which bracing would make a syntax error.
pub const W100_HEXADECIMAL_ADVICE: &str = " This conversion cannot be braced directly. To convert a hexadecimal string to an integer, consider `scan $hex %x var`.";

// Re-export the sibling analyser modules the family submodules reference by
// relative path (`super::types::Diagnostic`, `super::utils::…`, …) so those
// references resolve from `analyser::diagnostics::<family>`.
pub(super) use super::{class_hierarchy, confusables_table, state, types, utils};

// Re-export the family helpers exercised by this module's unit tests so the
// `tests` submodule reaches them through its `use super::*`.
#[cfg(test)]
pub(in crate::analyser::diagnostics) use dataflow::find_ipv6_candidates;
#[cfg(test)]
pub(in crate::analyser::diagnostics) use helpers::find_dotted_quads;
#[cfg(test)]
pub(in crate::analyser::diagnostics) use usage::{
    first_nested_expr, is_benign_unicode, is_valid_subnet_mask, looks_like_subnet_mask,
    nearest_valid_mask,
};
#[cfg(test)]
pub(in crate::analyser::diagnostics) use validity::contains_gated_word;
pub(in crate::analyser) use validity::{
    ExcessArgs, PendingPrivateTclSourceAdvice, arity_verdict,
    emit_invalid_formal_parameter_list_diagnostics, emit_invalid_lambda_parameter_list_diagnostics,
    emit_invalid_static_variable_list_diagnostics,
};

// The W110 operator-anchor selector is consumed by the EXPR-argument
// dispatch in `crate::analyser::commands`.
pub(in crate::analyser) use proven::{CallWords, ProvenSite};
pub use regex::host_pattern_diagnostics;
pub(in crate::analyser) use usage::W110Anchor;

mod const_dispatch;
mod dataflow;
pub(in crate::analyser) mod helpers;
mod missing_interpreters;
mod original_roles;
mod proven;
mod recovered_tail;
mod refused_class_operations;
mod regex;
mod retired_objects;
mod security;
mod unresolved;
mod usage;
mod validity;
mod var_command;
pub(super) use var_command::UnreadMembers;
pub(in crate::analyser) mod version_gate;
pub(in crate::analyser) mod widget_command;

/// Local body availability at the original invocation, separate from effects.
/// Execution rows use the retained implementation allocation/Registry identity.
/// Logical rows require a closed original call and its complete retained input;
/// reporting procedure names corroborate that target without selecting one.
struct UnitCommandResolver<'a> {
    registry: tcl_registry::facts::FactView<'a>,
    generation: std::sync::Arc<tcl_registry::model::ContextRegistry>,
    procedures: HashSet<tcl_names::command::CommandAllocationSite>,
    logical_definitions: Option<HashSet<String>>,
    logical_input: Option<tcl_model::input::ResolvedAnalysisInput>,
    logical_realm: Option<std::sync::Arc<tcl_binding::realm::CommandBindingRealm>>,
    /// The walk's realm, for the lookup state at a site with no execution
    /// proof, where the Logical declaration path is not in use.
    realm: Option<std::sync::Arc<tcl_binding::realm::CommandBindingRealm>>,
    /// What a call resolves to by its spelling, where the walk lost it.
    shipped: Option<helpers::ShippedCommands<'a>>,
}

impl UnitCommandResolver<'_> {
    fn resolves(&self, statement: &tcl_binding::command_binding::ir::Statement) -> bool {
        use tcl_binding::command_binding::ir::Statement;
        self.resolves_at_site(statement)
            || matches!(
                statement,
                Statement::Call { command, .. } | Statement::Barrier { command, .. }
                    if self.shipped.as_ref().is_some_and(|shipped| shipped.contains(command))
            )
    }

    fn resolves_at_site(&self, statement: &tcl_binding::command_binding::ir::Statement) -> bool {
        let binding = statement
            .tokens()
            .and_then(|tokens| tokens.source_binding());
        if let Some(target) = binding.and_then(
            tcl_binding::command_binding::SourceInvocationBinding::proved_execution_target,
        ) {
            return self.target_resolves(target);
        }
        // A site with no execution proof (one the walk reached only
        // conditionally, or never because an earlier read raised) reads, for
        // diagnostics only, the lookup in the state the walk had there. Only a
        // registry command qualifies: its name effects are the registry's,
        // while a procedure's come from summaries applied at proved sites.
        if let Some(target) = self
            .projected_site_target(statement, binding)
            .filter(|target| target.registry_backed)
        {
            return self.target_resolves(&target);
        }
        let Some(input) = &self.logical_input else {
            return false;
        };
        let Some(realm) = &self.logical_realm else {
            return false;
        };
        if !realm.matches_resolved_analysis_input(input) {
            return false;
        }
        let Some(tokens) = statement.tokens() else {
            return false;
        };
        let Some(binding) = &tokens.facts.source_binding else {
            return false;
        };
        let Some(site) = binding.invocation_site() else {
            return false;
        };
        if !realm.matches_original_source_image(site.source.source_image(), input.lexer_config()) {
            return false;
        }
        let Some(metadata) =
            binding.original_invocation_metadata_for_input(tokens, input, self.registry)
        else {
            return false;
        };
        if binding.original_invocation_source_purpose(tokens, metadata, self.registry)
            != Some(tcl_binding::native::OriginalInvocationSourcePurpose::Logical)
            || metadata.context() != self.generation.context()
        {
            return false;
        }
        let Some(targets) =
            binding.original_logical_declaration_call_targets(tokens, input, self.registry)
        else {
            return false;
        };
        let [target] = targets.as_slice() else {
            return false;
        };
        // The original table selects the callee. The retained unit inventory
        // only establishes that its body is available for diagnostic analysis;
        // missing source ownership never retries a reporting-name lookup.
        if target.registry_backed {
            return target.registry_identity().is_some_and(|identity| {
                metadata
                    .context()
                    .resolve_spec(self.registry, identity)
                    .is_some()
            });
        }
        target.kind == tcl_names::command::BindingKind::Proc
            && self
                .procedures
                .contains(&tcl_names::command::CommandAllocationSite {
                    source: std::sync::Arc::clone(&site.source),
                    offset: target.implementation_generation,
                })
            && self
                .logical_definitions
                .as_ref()
                .is_some_and(|definitions| definitions.contains(&target.command))
    }

    fn target_resolves(&self, target: &tcl_binding::command_binding::SourceCommandTarget) -> bool {
        if target.registry_backed {
            return target.registry_identity().is_some_and(|identity| {
                self.generation
                    .context()
                    .resolve_spec(self.registry, identity)
                    .is_some()
            });
        }
        target.kind == tcl_names::command::BindingKind::Proc
            && target
                .implementation_allocation
                .as_ref()
                .is_some_and(|allocation| self.procedures.contains(&allocation.site))
    }

    fn projected_site_target(
        &self,
        statement: &tcl_binding::command_binding::ir::Statement,
        binding: Option<&tcl_binding::command_binding::SourceInvocationBinding>,
    ) -> Option<tcl_binding::command_binding::SourceCommandTarget> {
        let tcl_binding::command_binding::ir::Statement::Call { command, .. } = statement else {
            return None;
        };
        let site = binding?.invocation_site()?;
        self.realm
            .as_deref()?
            .source_bindings_ref()
            .projection_at_source(command, site.offset)
            .proved_target()
            .cloned()
    }
}

impl Analyser {
    fn unit_command_resolver<'a>(
        &self,
        registry: tcl_registry::facts::FactView<'a>,
        module: &tcl_unit::interprocedural::ModuleProcedures<'a>,
    ) -> UnitCommandResolver<'a> {
        UnitCommandResolver {
            registry,
            generation: self.analysis_context(),
            procedures: self
                .result
                .original_procedure_declarations()
                .map(|procedure| procedure.declaration_site().clone())
                .collect(),
            logical_definitions: self
                .result
                .allows_retained_logical_declaration_advice()
                .then(|| self.result.all_procs.keys().cloned().collect()),
            logical_input: self
                .result
                .allows_retained_logical_declaration_advice()
                .then(|| self.result.resolved_input.clone())
                .flatten(),
            logical_realm: self
                .result
                .allows_retained_logical_declaration_advice()
                .then(|| self.result.retained_command_realm_arc().cloned())
                .flatten(),
            realm: (!self.result.allows_retained_logical_declaration_advice())
                .then(|| self.result.retained_command_realm_arc().cloned())
                .flatten(),
            shipped: helpers::ShippedCommands::of(
                registry,
                module.command_mutations(),
                &self.result,
            ),
        }
    }
}

/// Which IR object owns the body the per-function dispatcher is running over.
///
/// Supplied by the caller: every diagnostic loop iterates exactly one of the
/// compilation unit's body maps (`procedures`, `methods`, `body_units`) and
/// therefore already knows the kind.  It must **not** be re-derived by
/// probing those maps for the unit's qualified name, because a `TclOO` method
/// and a namespace procedure may legitimately carry the same key.  Verified
/// on tclsh 9.0.4 and 8.6.14 — `oo::class create C` does not create a
/// namespace, so the procedure needs one made first, after which both exist
/// as wholly separate entities:
///
/// ```tcl
/// oo::class create C { variable x; constructor {} { set x 42 }
///                      method m {p} { list method [info exists p] $p $x } }
/// namespace eval ::C {}
/// proc ::C::m {q} { list proc [info exists q] $q [info exists x] }
/// [C new] m hello    ;# → method 1 hello 42
/// ::C::m world       ;# → proc 1 world 0
/// ```
///
/// A name probe would hand the method the procedure's parameters (so its own
/// `[info exists p]` folds "always false") and hand the procedure the class's
/// instance variables (so it abstains on names it fully owns).
#[derive(Clone, Copy, Default)]
pub enum BodyFrame<'a> {
    /// The compilation unit's top level — no parameters, no object state.
    #[default]
    TopLevel,
    /// A named procedure, an `apply` lambda body, or a `namespace eval` body:
    /// a fresh frame whose bound-at-entry names are its formal parameters.
    Procedure(&'a tcl_binding::command_binding::ir::Procedure),
    /// A `TclOO` method body: its own parameters *plus* the class's instance
    /// variables, which the runtime links into the frame at entry.
    Method(&'a tcl_binding::command_binding::ir::MethodDef),
}

struct FunctionDiagnosticSetup<'a> {
    defined: HashSet<String>,
    scope_aliases: HashSet<String>,
    global_aliases: HashSet<String>,
    textually_referenced: HashSet<String>,
    ir_proc: Option<&'a tcl_binding::command_binding::ir::Procedure>,
    initial_global: bool,
}

/// Source protection sets selected by this exact retained event body.
fn when_proc_cross_event_names(
    cu: &tcl_unit::api::CompilationUnit,
    body_id: &tcl_binding::command_binding::ir::ProcedureId,
) -> (HashSet<String>, HashSet<String>) {
    let Some(scope) = cu.connection_scope.as_ref() else {
        return (HashSet::new(), HashSet::new());
    };
    (
        scope.handler_source_names(body_id, false),
        scope.handler_source_names(body_id, true),
    )
}

impl<'a> BodyFrame<'a> {
    /// Whether this is the document's initial global frame. Startup bindings
    /// apply only here; procedure and method locals with the same name remain
    /// ordinary fresh Tcl variables.
    #[must_use]
    fn is_initial_global(self) -> bool {
        matches!(self, Self::TopLevel)
    }

    /// The [`tcl_binding::command_binding::ir::Procedure`] backing this frame, or `None` when the
    /// body is not a procedure-shaped one.  The parameter-specific emitters
    /// (W214 unused-parameter, and the W210 read-before-set parameter
    /// suppression) key off this.
    #[must_use]
    fn procedure(self) -> Option<&'a tcl_binding::command_binding::ir::Procedure> {
        match self {
            Self::Procedure(p) => Some(p),
            Self::TopLevel | Self::Method(_) => None,
        }
    }
}

impl Analyser {
    /// Scope-tree-driven variable diagnostic emitter.
    ///
    /// An empty hook: W211 (unused-variable) is emitted by the
    /// SSA-based pass in `emit_cfg_ssa_diagnostics_for_function`.
    /// The hook is preserved so future scope-tree-driven emitters
    /// (none currently planned) have a target.
    pub fn emit_variable_usage_diagnostics(&mut self) {
        // Intentionally empty — see module docstring.
    }

    /// CFG/SSA-backed diagnostic orchestrator.
    ///
    /// Builds a
    /// [`tcl_unit::api::CompilationUnit`] for `source`,
    /// then walks the top-level + every procedure, dispatching
    /// per-function emitters.
    pub fn emit_cfg_ssa_diagnostics(&mut self, source: &str) {
        let Some(input) = self.result.resolved_input.clone() else {
            return;
        };
        let Ok(generation) = self.try_analysis_context() else {
            return;
        };
        let registry = generation.commands().as_ref();
        if self.source.as_bytes() != source.as_bytes()
            || input.borrowed_context_registry().context() != generation.context()
            || self
                .resolved_input
                .as_ref()
                .is_some_and(|current| current != &input)
            || tcl_binding::registry_invocation::InvocationMetadataContext::for_source_input(
                registry.facts(),
                &input,
                self.file_lexer_config(),
                self.unit_profile,
            )
            .is_none()
            || !self.result.matches_original_source_image(
                &tcl_lexer::SourceImage::document(source),
                input.lexer_config(),
            )
        {
            return;
        }
        // Seed each proc's SCCP with caller-side parameter constants so a
        // branch on a param every caller passes the same literal folds (the
        // `if {$x}` body is provably taken under uniform `q 1` callers, so a
        // var set only there is not read-before-set).
        // Incremental seam: when the per-item path has supplied a unit whose
        // per-function lattices were memoised, consume it instead of
        // rebuilding the whole-file unit.  Equal by construction to the
        // freshly-built unit.
        if let Some(cu) = self.cu_override.take() {
            self.emit_cfg_ssa_diagnostics_with_cu(cu.as_unit(), registry.facts());
            self.emit_reads_in_detached_scripts(cu.as_unit());
            return;
        }
        // The actual input clone retains the same immutable generation across
        // construction and emission. It does not supply the independent entry.
        // Firewall the lowering→CFG→SSA→interprocedural build (and the
        // emission that consumes it). A panic on adversarial input is contained
        // to "no CFG/SSA diagnostics for this document" instead of crashing the
        // whole document's diagnostics — the same conservative containment the
        // `unknown`-proc lowering path uses (`oo.rs`). (Deep-nesting stack
        // overflow is separately bounded by the lowering depth guards;
        // `catch_unwind` cannot contain a SIGABRT.)
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let dialect_opt = Some(input.unit_profile());
            // Build under the analyser's own dialect, not a blind default: the
            // lowering needs it to parse a dialect-only operator (an iRules
            // `contains` condition) as an operator, and the lattice pipeline
            // needs it to fold one.
            //
            // The *lexer* config is the document's own environment grammar,
            // and every host that supplies this unit through the
            // `cu_override` seam (`tcl diag`'s `collect_rows`,
            // `tcl_db::analyse_per_item_with`, `xtask fp_sweep`) builds it
            // the same way, so the supplied unit is the one this branch would
            // have built. A blanket `LexerConfig::default()` on all four would
            // agree but be wrong: an 8.x document would be lexed with the 9.0
            // `${a{b}c}` close rule and 9.0 escape decoding, and an iRules
            // document with `{*}` expansion and no F5 word break
            // (redesign §11.4 row E1, §9.1 defect 1).
            let options = tcl_unit::api::UnitBuildOptions {
                registry: registry.facts(),
                defer_top_level: false,
                config: self.file_lexer_config(),
                dialect: dialect_opt,
                external_call_sites: None,
                // The document's own stub declarations, so the CFG/SSA
                // tail lowers a stubbed command's `body` / `var` words
                // exactly as a registry spec's would — the `defs` a
                // `var`-role stub contributes are what keep W210 off a
                // variable the command writes.
                declared_commands: self.declared_commands.as_ref(),
            };
            let settings = self.source_compilation_settings();
            let cu = tcl_unit::api::CompilationUnit::build_with_analysis_input_and_source_settings(
                source,
                options,
                self.source_analysis_entry.as_deref(),
                &input,
                &settings,
            )
            .with_interprocedural(registry.facts(), dialect_opt);
            self.emit_cfg_ssa_diagnostics_with_cu(&cu, registry.facts());
            self.emit_reads_in_detached_scripts(&cu);
        }));
    }

    /// Refine path advice, settle explicitly Logical constructor reporting
    /// labels, then produce typed object-handle facts from this compilation
    /// unit before diagnostics consume them. W307/W308 read `object_handle_facts`, whose implementation
    /// and construction obligations remain separate from reporting labels.
    /// `instance_classes` supplies no Native diagnostic admission.
    fn settle_cu_derived_facts(
        &mut self,
        cu: &tcl_unit::api::CompilationUnit,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        self.refine_w103_paths(cu, registry);
        self.settle_pending_instance_class_sites(cu);
        self.produce_object_handle_facts(cu, registry);
    }

    /// The **one** producer of
    /// [`crate::analyser::types::AnalysisResult::object_handle_facts`], from
    /// the same `cu` the CFG/SSA diagnostics ride on.
    ///
    /// Both analysis paths reach it — the whole-file
    /// [`Self::emit_cfg_ssa_diagnostics`] build and the per-item incremental
    /// path's memoised shell unit — so the fact is produced exactly once per
    /// analysis and never merged per grafted body (`analyser/per_item.rs`
    /// pins that with the same reasoning).
    fn produce_object_handle_facts(
        &mut self,
        cu: &tcl_unit::api::CompilationUnit,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        self.result.optimiser_source_origin = cu.original_optimiser_source_origin().cloned();

        self.result
            .retain_logical_class_body_sources(&cu.ir_module, registry);
        let mut facts =
            tcl_unit::object_types::object_handle_facts_for_analysis(cu, registry, &self.result);
        facts.retain_logical_source_candidates(&self.result, cu, registry);
        facts.retain_report_source(&self.result, cu, registry);
        self.result.object_handle_facts = facts;
        if let Some(request) = self
            .authenticated_report_request
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
        {
            request.capture(&self.result, cu, registry);
        }
    }

    fn file_is_package_index(&self) -> bool {
        self.file_path.as_deref().is_some_and(|p| {
            std::path::Path::new(p)
                .file_name()
                .is_some_and(|n| n == "pkgIndex.tcl")
        })
    }

    fn emit_unit_rules(
        &mut self,
        cu: &tcl_unit::api::CompilationUnit,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        if let Some(rules) = self.rules.clone() {
            let environment = self
                .result
                .resolved_input
                .clone()
                .unwrap_or_else(|| self.resolved_analysis_input());
            let generation = self.analysis_context();
            let source = crate::rules::UnitSource {
                generation: &generation,
                disabled: &self.disabled_diagnostics,
                library_versions: &self.library_versions,
                irule_module: self.irule_module,
                assigned_name_span: &|span| self.narrow_to_assigned_name(span),
            };
            let found = rules.check_unit_with_source(&environment, cu, registry, &source);
            let revisions = rules.revisions(&environment, cu, registry, &source, &|code| {
                self.result.diagnostics.iter().any(|item| item.code == code)
            });
            for revision in revisions {
                let revises = |item: &crate::analyser::types::Diagnostic| {
                    item.code == revision.code && item.span == revision.span
                };
                match revision.message {
                    None => self.result.diagnostics.retain(|item| !revises(item)),
                    Some(message) => {
                        for item in &mut self.result.diagnostics {
                            if revises(item) {
                                item.message.clone_from(&message);
                            }
                        }
                    }
                }
            }
            self.result.diagnostics.extend(
                found
                    .into_iter()
                    .map(crate::analyser::types::Diagnostic::from_rule),
            );
        }
    }

    /// Emit the CFG/SSA-derived diagnostics from an already-built
    /// [`tcl_unit::api::CompilationUnit`].
    ///
    /// Split out of [`Self::emit_cfg_ssa_diagnostics`] so the incremental
    /// per-item path can supply a `CompilationUnit` whose per-function
    /// lattices were memoised, instead of rebuilding the whole-file unit on
    /// every edit.  The whole-file entry point builds the unit and delegates
    /// here; every cross-function pass below reads the supplied unit as given.
    pub fn emit_cfg_ssa_diagnostics_with_cu(
        &mut self,
        cu: &tcl_unit::api::CompilationUnit,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        self.emit_unit_rules(cu, registry);
        let phase_start = ((cfg!(any(test, debug_assertions))
            && tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_SOURCE_PHASES").is_some())
            || tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_WORKSPACE_SCAN").is_some())
        .then(std::time::Instant::now);
        let trace_phase = |stage: &'static str| {
            if let Some(start) = phase_start {
                eprintln!(
                    "DIAGNOSTIC_CFG_EMISSION_PHASE bytes={} procedures={} methods={} body_units={} stage={stage} us={}",
                    cu.source.len(),
                    cu.procedures.len(),
                    cu.methods.len(),
                    cu.body_units.len(),
                    start.elapsed().as_micros()
                );
            }
        };
        trace_phase("initial");
        self.settle_cu_derived_facts(cu, registry);
        self.settle_w123_widening(cu);
        self.emit_retired_object_calls(cu);
        self.emit_missing_interpreters(&cu.ir_module, registry);
        self.loop_unseen_writes = super::bounds_checks::ModuleUnseenWrites::of(&cu.ir_module);

        // **W128.** Flag calls to commands renamed or
        // deleted earlier in the file via the flow-sensitive
        // command-binding lattice.  Independent of the CFG/SSA dead-store
        // machinery below, so run it up front against the same `cu`.
        trace_phase("object-facts");
        self.emit_w128_renamed_command(cu, registry);

        // Compute the set of globals any
        // proc in this module writes to.  Top-level RBS (W210)
        // is suppressed for these variables — a helper proc may
        // populate them before the top-level read fires.
        trace_phase("command-binding");
        let cell_facts = helpers::DiagnosticCellFacts {
            known_defined: globals_written_by_procs(cu, registry),
            externally_read: globals_read_by_procs(cu, registry),
        };

        // **FP-DS-04 cross-scope traces.** A `::`-qualified global with a write
        // trace anywhere in the module is observable across scopes, so a
        // `set ::w 1` in one proc is neither a dead store (W220) nor unused
        // (W211) even when the `trace add variable ::w …` lives elsewhere. The
        // per-function `scan_scope_aliases` only sees a function's own traces;
        // fold the module-wide traced globals into every function's
        // suppression context (which already covers both W211 and W220).
        let trace_context = tcl_binding::registry_invocation::retained_module_metadata_context(
            registry,
            &cu.ir_module,
        );
        let mut traced_globals =
            tcl_unit::source_reads::scan_module_traced_globals_with_metadata_context(
                cu,
                registry,
                trace_context.as_deref().map(Into::into),
            );
        // The registry-driven whole-module fact stores the canonical
        // (`::`-stripped) spelling, so an *unqualified* top-level store
        // (`set g 1`, chain key `g`) is also suppressed when the trace
        // names `::g` — the same fact SCCP and the O102 /
        // O109 gates consult.
        traced_globals.extend(cu.ir_module.traced_variables.iter().cloned());

        // Caller-local warning suppression uses the exact original callee,
        // its native formal bindings and registry-owned caller-frame links.
        // These diagnostic names grant no store-removal or execution proof.
        // pkgIndex.tcl files have ``$dir`` set by the package
        // loader before the script body runs — suppress dead-
        // store / unused-variable diagnostics for it at the
        // top-level.  Match the *basename* exactly (not a suffix):
        // ``ends_with("pkgIndex.tcl")`` would also swallow a file
        // literally named ``notpkgIndex.tcl``.
        let pkgindex_implicit_vars: HashSet<String> = if self.file_is_package_index() {
            HashSet::from(["dir".to_string()])
        } else {
            HashSet::new()
        };
        let mut top_level_cross_event_vars: HashSet<String> = pkgindex_implicit_vars.clone();
        top_level_cross_event_vars.extend(
            tcl_unit::interprocedural::collect_positioned_call_by_name_reads(
                &cu.top_level.cfg,
                registry,
                &self.head_identities,
            ),
        );
        top_level_cross_event_vars.extend(traced_globals.iter().cloned());
        // Exact cross-procedure facts stay separate from authored name advice.
        let mut top_level_known_defined = pkgindex_implicit_vars.clone();

        // **W210 opaque-callee abstention.** A call to a command whose body
        // this unit does not hold — a cross-file helper, say — may create any
        // caller-frame
        // name it is handed, so the names it *spells* stop being provably
        // unset here.  Per frame, and per name: everything else in the frame
        // still reports.
        let module = tcl_unit::interprocedural::ModuleProcedures::of_unit(cu, registry);
        let unit_commands = self.unit_command_resolver(registry, &module);
        let opaque_callee_defs = |fu: &tcl_unit::api::FunctionUnit| {
            executable_opaque_callee_name_args(fu, &|statement| unit_commands.resolves(statement))
        };
        top_level_known_defined.extend(opaque_callee_defs(&cu.top_level));

        // Top-level first, then procedures in insertion order —
        // matches the iteration order of
        // ``CompilationUnit::functions``.
        // Iterate top-level explicitly so we can pass the IR
        // module through.
        trace_phase("module-suppression");
        self.emit_cfg_ssa_diagnostics_for_function_with_cells(
            &cu.top_level,
            BodyFrame::TopLevel,
            &top_level_known_defined,
            &top_level_cross_event_vars,
            &cell_facts,
            Some(&module),
        );
        self.emit_channel_diagnostics(&cu.top_level);
        trace_phase("top-level");
        self.emit_procedure_body_diagnostics(
            cu,
            registry,
            &traced_globals,
            (&unit_commands, &module),
        );

        trace_phase("procedures");
        self.emit_fresh_frame_body_diagnostics(
            cu,
            registry,
            &traced_globals,
            (&unit_commands, &module),
        );

        // Cross-function post-pass: resolve $var-as-command sites
        // collected during the walk.
        trace_phase("fresh-bodies");
        self.emit_var_command_diagnostics(cu, registry);

        // W250 — instantiating an `oo::abstract` class.
        trace_phase("variable-command");
        self.emit_abstract_instantiation_diagnostics(cu);

        // Resolve the constant-`$cmd` dispatch sites against the
        // flow-sensitive value model,
        // emitting the indirect head references and their writable
        // literal-anchored twins.
        trace_phase("abstract-factory");
        self.settle_const_dispatches(cu);
        self.emit_w102_template_plans(cu);
        trace_phase("constant-dispatch-and-template");
        self.emit_proven_word_diagnostics(cu);
        trace_phase("complete");
    }

    /// Emit per-procedure diagnostics using the same prepared cross-function
    /// evidence as top-level, fresh-frame, and method-body diagnostics.
    fn emit_procedure_body_diagnostics(
        &mut self,
        cu: &tcl_unit::api::CompilationUnit,
        registry: tcl_registry::facts::FactView<'_>,
        traced_globals: &HashSet<String>,
        (unit_commands, module): (
            &UnitCommandResolver<'_>,
            &tcl_unit::interprocedural::ModuleProcedures<'_>,
        ),
    ) {
        for (id, fu) in &cu.procedures {
            // Other event bodies may read these same retained connection cells.
            let (mut cross_event_vars, mut extra_known_defined) =
                when_proc_cross_event_names(cu, id);
            cross_event_vars.extend(self.read_indirectly_later(cu, id));
            extra_known_defined.extend(executable_opaque_callee_name_args(fu, &|statement| {
                unit_commands.resolves(statement)
            }));
            // Suppress dead-store on caller-locals this
            // proc passes by name to an upvar callee.
            cross_event_vars.extend(
                tcl_unit::interprocedural::collect_positioned_call_by_name_reads(
                    &fu.cfg,
                    registry,
                    &self.head_identities,
                ),
            );
            cross_event_vars.extend(traced_globals.iter().cloned());
            self.emit_cfg_ssa_diagnostics_for_function_full(
                fu,
                cu.ir_module
                    .procedures
                    .get(id)
                    .map_or(BodyFrame::TopLevel, BodyFrame::Procedure),
                (&extra_known_defined, &cross_event_vars),
                Some(module),
            );
            self.emit_channel_diagnostics(fu);
        }
    }

    /// Emit CFG diagnostics for each separately retained method body.
    fn emit_method_body_diagnostics(
        &mut self,
        cu: &tcl_unit::api::CompilationUnit,
        registry: tcl_registry::facts::FactView<'_>,
        traced_globals: &HashSet<String>,
        (unit_commands, module): (
            &UnitCommandResolver<'_>,
            &tcl_unit::interprocedural::ModuleProcedures<'_>,
        ),
    ) {
        for (qname, fu) in &cu.methods {
            let method_ir = cu.ir_module.methods.get(qname);
            // Known-bound-at-entry names for this method: its own params
            // *plus* `MethodDef::instance_vars` (class-level `variable`
            // declarations + the method's own — TclOO auto-binds these in
            // every method's scope with no visible `variable` statement in
            // the body itself). Without instance vars, naively running W210
            // here would flood false positives on every ordinary
            // instance-variable read; without params,
            // `emit_read_before_set_diagnostics` / `emit_return_phi_undef_w210`
            // would *also* flood false positives on the method's own
            // parameters — both special-case a real parameter via a
            // *separate* `ir_proc.params` lookup keyed by
            // `ir_module.procedures`, which a method's qualified name is
            // never in (verified empirically: a throwaway probe against
            // `method DotProduct {other} { ... $other ... }` flagged
            // `other` — the method's own, used parameter — before params
            // were folded in here too). Both emitters already consult
            // `extra_known_defined` redundantly alongside `ir_proc.params`
            // for exactly this case, so this is the minimal fix — no need
            // to plumb a second `ir_proc`-style lookup through every
            // consumer. `cross_event_vars` (W211/W220 suppression) needs
            // the same set for a parallel reason: a "setter" method that
            // writes an instance var with no local read is not a dead
            // store, since another method reads it later — mirrors the
            // existing cross-function-global mechanism above
            // (`globals_written` / `cross_event_imports`), just
            // object-instance-scoped instead of interpreter-global-scoped.
            //
            // The set is read off the unit's own `method_facts` — the one
            // carrier `build_for_method` fills — rather than rebuilt from
            // the IR here, so this family and the existence fold (I230 /
            // O100 / O101) cannot source the same fact from different maps.
            let mut known_bound: HashSet<String> = fu.method_facts.as_deref().map_or_else(
                HashSet::new,
                tcl_unit::compilation_unit::MethodBodyFacts::known_bound_at_entry,
            );
            let mut cross_event_vars = known_bound.clone();
            known_bound.extend(executable_opaque_callee_name_args(fu, &|statement| {
                unit_commands.resolves(statement)
            }));
            cross_event_vars.extend(
                tcl_unit::interprocedural::collect_positioned_call_by_name_reads(
                    &fu.cfg,
                    registry,
                    &self.head_identities,
                ),
            );
            cross_event_vars.extend(traced_globals.iter().cloned());
            self.emit_cfg_ssa_diagnostics_for_function_full(
                fu,
                method_ir.map_or(BodyFrame::TopLevel, BodyFrame::Method),
                (&known_bound, &cross_event_vars),
                Some(module),
            );
            self.emit_channel_diagnostics(fu);
        }
    }

    /// The CFG/SSA dataflow family over every body that runs in a **fresh
    /// frame** but is not a named procedure — a `TclOO`/snit method body and
    /// an `apply` lambda body.  Both have a closed set of names bound at
    /// entry, which is what the read-before-set family needs to be sound.
    fn emit_fresh_frame_body_diagnostics(
        &mut self,
        cu: &tcl_unit::api::CompilationUnit,
        registry: tcl_registry::facts::FactView<'_>,
        traced_globals: &HashSet<String>,
        (unit_commands, module): (
            &UnitCommandResolver<'_>,
            &tcl_unit::interprocedural::ModuleProcedures<'_>,
        ),
    ) {
        self.emit_method_body_diagnostics(cu, registry, traced_globals, (unit_commands, module));
        self.emit_unset_method_reads(cu.ir_module.oo_evidence, module.command_mutations());
        self.emit_lambda_body_diagnostics(cu, registry, traced_globals, (unit_commands, module));
        self.emit_original_native_declaration_diagnostics(
            cu,
            registry,
            traced_globals,
            (unit_commands, module),
        );
    }

    /// The read and store checks over the procedures of a module that may
    /// replace them, as one with a computed procedure name may (#3568).
    fn emit_original_native_declaration_diagnostics(
        &mut self,
        cu: &tcl_unit::api::CompilationUnit,
        registry: tcl_registry::facts::FactView<'_>,
        traced_globals: &HashSet<String>,
        (unit_commands, module): (
            &UnitCommandResolver<'_>,
            &tcl_unit::interprocedural::ModuleProcedures<'_>,
        ),
    ) {
        for function in cu.body_units.values() {
            let Some(procedure) = cu.original_native_declaration_for_function(function, registry)
            else {
                continue;
            };
            let mut known_bound: HashSet<String> = procedure.params.iter().cloned().collect();
            let mut read_elsewhere = known_bound.clone();
            known_bound.extend(executable_opaque_callee_name_args(function, &|statement| {
                unit_commands.resolves(statement)
            }));
            read_elsewhere.extend(
                tcl_unit::interprocedural::collect_positioned_call_by_name_reads(
                    &function.cfg,
                    registry,
                    &self.head_identities,
                ),
            );
            read_elsewhere.extend(traced_globals.iter().cloned());
            self.emit_original_native_declaration_reads(
                function,
                procedure,
                (&known_bound, &read_elsewhere),
                module,
                cu,
            );
        }
    }

    fn emit_original_native_declaration_reads(
        &mut self,
        function: &tcl_unit::api::FunctionUnit,
        procedure: &tcl_binding::command_binding::ir::Procedure,
        (known_bound, read_elsewhere): (&HashSet<String>, &HashSet<String>),
        module: &tcl_unit::interprocedural::ModuleProcedures<'_>,
        cu: &tcl_unit::api::CompilationUnit,
    ) {
        let cell_facts = helpers::DiagnosticCellFacts::default();
        let Some(setup) = self.prepare_function_diagnostic_setup(
            function,
            BodyFrame::Procedure(procedure),
            read_elsewhere,
            &cell_facts,
            Some(module),
        ) else {
            return;
        };
        let context = self.analysis_context();
        let considered = semantic_diagnostic_blocks(function);
        let supp = build_undef_suppression(
            function,
            &considered,
            false,
            &setup.global_aliases,
            self.undef_suppression_semantics(&context, Some(module)),
        );
        let constrained = dataflow::ConstrainedScripts::of(
            function,
            self,
            helpers::ShippedCommands::of(
                context.commands().facts(),
                module.command_mutations(),
                &self.result,
            ),
        );
        self.emit_read_before_set_diagnostics(
            function,
            Some(procedure),
            &dataflow::ReadBeforeSetCtx {
                initial_global: false,
                original_unit: Some(cu),
                global_aliases: &setup.global_aliases,
                defined_vars: &setup.defined,
                scope_aliases: &setup.scope_aliases,
                extra_known_defined: known_bound,
                cell_facts: &cell_facts,
                supp: &supp,
                constrained: &constrained,
            },
        );
    }

    /// The same CFG/SSA dataflow family over an `apply` **lambda body**.
    ///
    /// A lambda is an anonymous procedure: C Tcl gives it a fresh frame whose
    /// only bound names are its parameter list, so a read of anything else is
    /// the same error a `proc` body's unbound read is (tclsh 9.0.4 / 8.6.14,
    /// identical: `set x 7; apply {{} {puts $x}}` →
    /// `can't read "x": no such variable`).  The enclosing frame's scan skips
    /// the lambda literal entirely
    /// ([`tcl_binding::ir_helpers::structural_body_indices`]), so this loop is what keeps
    /// the *body's* own genuine unbound reads visible — without it, moving the
    /// literal out of the caller's frame would trade a false positive on the
    /// lambda's parameters for a false negative on its body.
    ///
    /// Restricted to [`tcl_binding::command_binding::ir::Module::lambda_body_units`]: a
    /// `namespace eval` body unit shares its namespace's variables with every
    /// other body that opens it, so it has no closed-frame guarantee to read
    /// this family against.
    fn emit_lambda_body_diagnostics(
        &mut self,
        cu: &tcl_unit::api::CompilationUnit,
        registry: tcl_registry::facts::FactView<'_>,
        traced_globals: &HashSet<String>,
        (unit_commands, module): (
            &UnitCommandResolver<'_>,
            &tcl_unit::interprocedural::ModuleProcedures<'_>,
        ),
    ) {
        for qname in &cu.ir_module.lambda_body_units {
            let (Some(fu), Some(ir_proc)) =
                (cu.body_units.get(qname), cu.ir_module.body_units.get(qname))
            else {
                continue;
            };
            let mut known_bound: HashSet<String> = ir_proc.params.iter().cloned().collect();
            let mut cross_event_vars = known_bound.clone();
            known_bound.extend(executable_opaque_callee_name_args(fu, &|statement| {
                unit_commands.resolves(statement)
            }));
            cross_event_vars.extend(
                tcl_unit::interprocedural::collect_positioned_call_by_name_reads(
                    &fu.cfg,
                    registry,
                    &self.head_identities,
                ),
            );
            cross_event_vars.extend(traced_globals.iter().cloned());
            self.emit_cfg_ssa_diagnostics_for_function_full(
                fu,
                BodyFrame::Procedure(ir_proc),
                (&known_bound, &cross_event_vars),
                Some(module),
            );
            self.emit_channel_diagnostics(fu);
        }
    }

    /// Per-function diagnostic dispatcher.
    ///
    /// Called once for the top-level
    /// script and once per procedure.  Each per-emitter call is
    /// gated on its own predicate inside the helper.
    pub fn emit_cfg_ssa_diagnostics_for_function(
        &mut self,
        function_unit: &tcl_unit::api::FunctionUnit,
        frame: BodyFrame<'_>,
    ) {
        self.emit_cfg_ssa_diagnostics_for_function_full(
            function_unit,
            frame,
            (&HashSet::new(), &HashSet::new()),
            None,
        );
    }

    /// Per-function diagnostic dispatcher with an extra
    /// "known-defined" set passed through to RBS suppression.
    ///
    /// Same as [`Self::emit_cfg_ssa_diagnostics_for_function`]
    /// but accepts an additional set of variable names that
    /// should be treated as already-defined for the W210
    /// (read-before-set) emitter. This is authored host-name advice;
    /// module procedure effects use retained physical cell facts separately.
    pub fn emit_cfg_ssa_diagnostics_for_function_with_extra(
        &mut self,
        function_unit: &tcl_unit::api::FunctionUnit,
        frame: BodyFrame<'_>,
        extra_known_defined: &HashSet<String>,
    ) {
        self.emit_cfg_ssa_diagnostics_for_function_full(
            function_unit,
            frame,
            (extra_known_defined, &HashSet::new()),
            None,
        );
    }

    /// Per-function diagnostic dispatcher with the full
    /// suppression context.
    ///
    /// Adds `cross_event_vars` on top of
    /// [`Self::emit_cfg_ssa_diagnostics_for_function_with_extra`].
    /// Used by the W220 IR-paths port to suppress dead-store
    /// diagnostics for variables a `::when::*` proc may carry
    /// across iRule events (`cu.connection_scope.cross_event_defs
    /// | cross_event_imports`) and for `pkgIndex.tcl` `$dir`,
    /// which the package loader assigns before the script body
    /// runs.
    ///
    /// `module` holds the module's procedures where the caller has them, so
    /// the read-before-set check reads what a call to one does to the places
    /// it names from its transfer summary.
    pub(crate) fn emit_cfg_ssa_diagnostics_for_function_full(
        &mut self,
        function_unit: &tcl_unit::api::FunctionUnit,
        frame: BodyFrame<'_>,
        (extra_known_defined, cross_event_vars): (&HashSet<String>, &HashSet<String>),
        module: Option<&tcl_unit::interprocedural::ModuleProcedures<'_>>,
    ) {
        self.emit_cfg_ssa_diagnostics_for_function_with_cells(
            function_unit,
            frame,
            extra_known_defined,
            cross_event_vars,
            &helpers::DiagnosticCellFacts::default(),
            module,
        );
    }

    fn undef_suppression_semantics<'a>(
        &'a self,
        context: &'a tcl_registry::model::ContextRegistry,
        module: Option<&'a tcl_unit::interprocedural::ModuleProcedures<'a>>,
    ) -> UndefSuppressionSemantics<'a> {
        UndefSuppressionSemantics {
            dialect: Some(context.context().authoring_query()),
            rules: self.word_rules(),
            lexer_config: self.file_lexer_config(),
            source: &self.source,
            analysis: &self.result,
            module,
            context,
        }
    }

    fn emit_cfg_ssa_diagnostics_for_function_with_cells(
        &mut self,
        function_unit: &tcl_unit::api::FunctionUnit,
        frame: BodyFrame<'_>,
        extra_known_defined: &HashSet<String>,
        cross_event_vars: &HashSet<String>,
        cell_facts: &helpers::DiagnosticCellFacts,
        module: Option<&tcl_unit::interprocedural::ModuleProcedures<'_>>,
    ) {
        let Some(setup) = self.prepare_function_diagnostic_setup(
            function_unit,
            frame,
            cross_event_vars,
            cell_facts,
            module,
        ) else {
            return;
        };
        let FunctionDiagnosticSetup {
            defined,
            scope_aliases,
            global_aliases,
            textually_referenced: _textually_referenced,
            ir_proc,
            initial_global,
        } = setup;
        // Shared read-before-set context: semantic normal reachability and
        // the name-level suppression (`dict with` keys, qualified-`variable`
        // alias tails, dict vars), threaded through both the version-0
        // statement/branch emitter and the `Terminator::Return` pass.
        let considered = semantic_diagnostic_blocks(function_unit);
        let suppression_context = self.analysis_context();
        let supp = build_undef_suppression(
            function_unit,
            &considered,
            initial_global,
            &global_aliases,
            self.undef_suppression_semantics(&suppression_context, module),
        );
        let exists_guards = collect_existence_guards(
            function_unit,
            suppression_context.commands().facts(),
            function_unit.source_lexer_config(),
        );
        let rbs_params: HashSet<&str> =
            ir_proc.map_or_default(|p| p.params.iter().map(String::as_str).collect());
        let constrained = dataflow::ConstrainedScripts::of(
            function_unit,
            self,
            module.and_then(|module| {
                helpers::ShippedCommands::of(
                    suppression_context.commands().facts(),
                    module.command_mutations(),
                    &self.result,
                )
            }),
        );
        let read_before_set_ctx = dataflow::ReadBeforeSetCtx {
            initial_global,
            original_unit: None,
            global_aliases: &global_aliases,
            defined_vars: &defined,
            scope_aliases: &scope_aliases,
            extra_known_defined,
            cell_facts,
            supp: &supp,
            constrained: &constrained,
        };
        let already_reported =
            self.emit_read_before_set_diagnostics(function_unit, ir_proc, &read_before_set_ctx);
        // Phi-from-undef on `return $v` reads (the def-use builder records
        // statement + branch-condition uses but NOT `Terminator::Return`
        // values).
        self.emit_return_phi_undef_w210(
            function_unit,
            &dataflow::ReturnUndefCtx {
                procedure: ir_proc,
                registry: self.profile_registry(),
                exists_guards: &exists_guards,
                already_reported: &already_reported,
                initial_global,
                global_aliases: &global_aliases,
                dialect: Some(suppression_context.context().authoring_query()),
                params: &rbs_params,
                scope_aliases: &scope_aliases,
                extra_known_defined,
                cell_facts,
                defined_vars: &defined,
                considered: &considered,
                supp: &supp,
                constrained: &constrained,
            },
        );
        // W210 on reads of a provably-no-match regexp / scan output var.
        self.emit_provably_unset_w210(
            function_unit,
            &considered,
            &read_before_set_ctx,
            &rbs_params,
        );
        self.emit_constant_branch_diagnostics(function_unit);
        self.emit_selected_arm_diagnostics(function_unit);
        self.resolve_loop_terminations(function_unit);
        self.emit_invalid_ip_diagnostics(function_unit);
        self.emit_w233_divide_by_zero(function_unit);
        self.emit_signed_scan_comparisons(function_unit);
        self.emit_interval_bounds_diagnostics(function_unit);
        if let Some(ir_proc) = ir_proc {
            self.emit_unused_param_diagnostics(
                function_unit,
                ir_proc,
                module.map(tcl_unit::interprocedural::ModuleProcedures::original_source_module),
            );
        }
    }

    fn prepare_function_diagnostic_setup<'a>(
        &mut self,
        function_unit: &tcl_unit::api::FunctionUnit,
        frame: BodyFrame<'a>,
        cross_event_vars: &HashSet<String>,
        cell_facts: &helpers::DiagnosticCellFacts,
        module: Option<&tcl_unit::interprocedural::ModuleProcedures<'_>>,
    ) -> Option<FunctionDiagnosticSetup<'a>> {
        let defined = collect_defined_vars(&function_unit.cfg);
        // Alias recognition is registry-driven; use the cached default
        // registry when the analyser has none loaded.
        let generation = self.analysis_context();
        let scan_registry = self.registry.as_deref().unwrap_or(generation.commands());
        let metadata = match module {
            Some(module) => module
                .invocation_metadata_context_for_function(function_unit, scan_registry.facts()),
            None => function_unit.invocation_metadata_context(scan_registry.facts()),
        }?;
        let scope_aliases = tcl_analysis::scope_aliases::scan_scope_aliases_with_metadata_context(
            &function_unit.cfg,
            scan_registry.facts(),
            Some(metadata),
        );
        let global_aliases =
            tcl_unit::source_reads::scan_global_scope_aliases_with_metadata_context(
                &function_unit.cfg,
                scan_registry.facts(),
                Some(metadata),
            );
        // Both physical-store warnings only emit for statement definitions.
        // Without one, there is no candidate for source-read suppression to
        // protect, so avoid the potentially expensive nested source survey.
        let has_statement_def = function_unit
            .def_use
            .chains
            .values()
            .any(|chain| chain.definition.kind == tcl_lowering::def_use::DefKind::Statement);
        let mut textually_referenced = HashSet::new();
        if has_statement_def {
            // This collection already includes the original hidden reads.
            textually_referenced = tcl_unit::source_reads::collect_unreportable_references(
                &self.source,
                function_unit,
                scan_registry.facts(),
            );
            textually_referenced.extend(cross_event_vars.iter().cloned());
        }

        // The caller owns frame identity; a method and a namespace procedure
        // with one qualified name can have different initial bindings.
        let ir_proc = frame.procedure();
        let initial_global = frame.is_initial_global();
        if has_statement_def {
            self.emit_dead_store_diagnostics(
                function_unit,
                &defined,
                &dataflow::DeadStoreVisibility {
                    scope_aliases: &scope_aliases,
                    cross_event_vars,
                    procedure: ir_proc,
                },
                cell_facts,
                module,
            );
        }
        if let Some(procedure) = ir_proc {
            self.emit_conditional_declared_store_diagnostics(
                function_unit,
                procedure,
                &scope_aliases,
                cross_event_vars,
            );
        }
        if has_statement_def {
            let mut may_be_read = textually_referenced.clone();
            if initial_global {
                may_be_read.extend(self.names_in_global_scripts());
            }
            self.emit_unused_variable_diagnostics(
                function_unit,
                &defined,
                &scope_aliases.union(cross_event_vars).cloned().collect(),
                &may_be_read,
                cell_facts,
            );
        }
        if ir_proc.is_some() || initial_global {
            self.emit_unused_in_handed_scripts(function_unit, ir_proc, &scope_aliases, &defined);
        }
        self.emit_possible_paste_error_diagnostics(function_unit);
        Some(FunctionDiagnosticSetup {
            defined,
            scope_aliases,
            global_aliases,
            textually_referenced,
            ir_proc,
            initial_global,
        })
    }

    /// Drop exact-duplicate diagnostics + line-based suppression
    /// pairs.
    ///
    /// Two passes:
    ///
    /// 1. Compute the set of source lines on which `E101`
    ///    (missing-open-brace) fired — a sentinel for the related
    ///    redundant-message code.
    /// 2. Walk diagnostics in source order, deduplicating by
    ///    `(code, span, message, severity)` and dropping `E002` on a
    ///    line where `E101` fired (the recovered switch makes the
    ///    arity message a false positive).
    ///
    /// Lines come from the [`SourceMap`] over `self.source`.
    pub fn dedupe_diagnostics(&mut self) {
        let sm = Analyser::source_map(
            &self.source,
            &self.cached_line_index,
            self.cached_line_index_source_len,
        );
        let mut e101_lines: FxHashSet<u32> = FxHashSet::default();
        for d in &self.result.diagnostics {
            if d.code.as_str() == "E101" {
                let line = sm.range_positions(d.span).0.line;
                e101_lines.insert(line);
            }
        }

        let mut seen: FxHashSet<(DiagCode, u32, u32, String, Severity)> = FxHashSet::default();
        // A finding on a captured alias slot is reported once per producer
        // word, with no fix, naming the call that reaches it
        // (diagnostic-registry-source-ownership.md, amended 18 November).
        let mut captured_producers: FxHashSet<(DiagCode, u32, u32)> = FxHashSet::default();
        let drained = std::mem::take(&mut self.result.diagnostics);
        let mut deduped = Vec::with_capacity(drained.len());
        for mut d in drained {
            let call_head = match d.subject() {
                Some(crate::analyser::DiagnosticSubject::RegistrySource(subject)) => {
                    subject.captured_call_head()
                }
                _ => None,
            };
            if let Some(head) = call_head {
                if !captured_producers.insert((d.code, d.span.start(), d.span.end())) {
                    continue;
                }
                let line = sm.range_positions(head).0.line + 1;
                d.message = format!("{} (reached through the call at line {line})", d.message);
                d.fixes.clear();
            }
            let key = (
                d.code,
                d.span.start(),
                d.span.end(),
                d.message.clone(),
                d.severity,
            );
            if seen.contains(&key) {
                continue;
            }
            let line = sm.range_positions(d.span).0.line;
            if d.code == DiagCode::E002 && e101_lines.contains(&line) {
                continue;
            }
            seen.insert(key);
            deduped.push(d);
        }
        self.result.diagnostics = deduped;

        // Canonical, deterministic order. The post-walk emitters
        // (`emit_variable_usage_diagnostics` etc.) iterate the scope tree's
        // `HashMap`s, whose per-instance iteration order is non-deterministic,
        // so emission order otherwise varies run-to-run and, critically,
        // between `analyse` and `analyse_commands` (the per-item incremental
        // path) — the multiset matches either way, only the `Vec` order
        // differs. Sorting by source position here makes the output
        // deterministic and path-independent — required
        // for `incremental == fresh`, and a saner source-ordered contract for
        // the LSP. Dedupe above guarantees `(code, start, end, message,
        // severity)` is unique, so this key is a total order (no ties).
        self.result.diagnostics.sort_by(|a, b| {
            a.span
                .start()
                .cmp(&b.span.start())
                .then(a.span.end().cmp(&b.span.end()))
                .then_with(|| a.code.cmp(&b.code))
                .then_with(|| a.severity.as_str().cmp(b.severity.as_str()))
                .then_with(|| a.message.cmp(&b.message))
        });
    }

    /// Filter out diagnostics whose codes are in
    /// [`Self::disabled_diagnostics`].
    ///
    /// Centralising the filter on the orchestrator
    /// side keeps the per-emitter code
    /// from having to thread the check at every emit site —
    /// emitters can push freely and the orchestrator drops the
    /// silenced codes at the end.
    ///
    /// Idempotent on an empty filter set (no allocations).
    pub fn apply_disabled_diagnostics(&mut self) {
        if self.disabled_diagnostics.is_empty() {
            return;
        }
        // Borrow-checker dance: `retain` closure can't capture
        // `&self.disabled_diagnostics` while ``self.result`` is
        // mut-borrowed; clone the set into a local first.  The
        // disabled set is small (LSP-config-scale) so the clone
        // cost is negligible vs. the rest of the diagnostics
        // pipeline.
        let disabled = self.disabled_diagnostics.clone();
        self.result
            .diagnostics
            .retain(|d| !disabled.contains(d.code.as_str()));
    }
}

#[cfg(test)]
mod tests;

/// The source arguments of opaque callees in the blocks the function's value
/// facts reach: a call in a block that never runs binds nothing.
fn executable_opaque_callee_name_args(
    function: &tcl_unit::api::FunctionUnit,
    resolvable: &dyn Fn(&tcl_binding::command_binding::ir::Statement) -> bool,
) -> HashSet<String> {
    let executable = function.diagnostic_value_facts().executable_blocks();
    tcl_unit::interprocedural::collect_executable_opaque_callee_name_args(
        &function.cfg,
        resolvable,
        &|block| executable.contains(block),
    )
}
