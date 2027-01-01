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

//! Shared compilation artefacts for a single source document.
//!
//! Built once per diagnostics cycle, consumed by the analyser,
//! optimiser, shimmer analysis, taint engine, and compiler checks.
//!
//! Hosts the [`CompilationUnit`] / [`FunctionUnit`] facade types and
//! the `build_for` entry point that drives the pipeline (lower → CFG →
//! SSA → def-use → SCCP). Heavier analyses (interprocedural, memory-SSA,
//! rendered-properties) plug in through
//! accessor methods that return `Option<&T>` — `None` when the analysis
//! hasn't been run on this unit yet.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use tcl_registry::CommandRegistry;
use tcl_registry::model::semantic::SemanticContext;
use tcl_registry::value_transfer::{AnalysisTier, DeclineReason, DomainFact, FactView};

use crate::cfg::{CfgModule, Function as CfgFunction};
use crate::cfg_builder::{
    PreparedCfgContext, build_cfg_with_registry_and_context, prepare_cfg_context_bundle,
};
use crate::def_use::{DefUseResult, build_def_use_chains};
use crate::interprocedural::InterproceduralAnalysis;
use crate::ir::Module as IrModule;
use crate::memory_ssa::{MemorySsaFunction, build_memory_ssa};
use crate::rendered_properties::{RenderedValueProps, propagate_rendered_props};
use crate::sccp::SccpResult;
use crate::semantic_analysis::SemanticAnalysisBundle;
use crate::ssa::{SsaFunction, ValueKey};
use crate::taint::{TaintGraph, TaintLattice, instance_classes_for_function, propagate_taints};
use crate::types::TypeLattice;
use crate::unit_scope::{
    build_extra_call_site_scan_contexts, collect_call_site_constants,
    params_constants_from_call_sites,
};

/// Module-wide CFG-determining context (upvar summaries + proc params +
/// global-write summaries) shared by every procedure/method build so each
/// rebuilt CFG matches the whole-module build.  Produced by
/// [`crate::cfg_builder::prepare_cfg_context`]; re-exported here under the
/// same name for this file's existing call sites (the canonical definition
/// lives in [`crate::cfg_builder::CfgContext`]).
type CfgContext = crate::cfg_builder::CfgContext;

/// One procedure's **offset-0** baseline-lattice build request, handed to the
/// [`ProcLatticeCache`] callback by [`CompilationUnit::build_for_memoized`].
///
/// The body has already been normalised to offset 0 (every span shifted by
/// `-body_offset`), so a shifted-but-unchanged procedure produces an identical
/// request — the salsa-native memo (`tcl-lsp-db`'s `function_lattice`) keys on
/// it position-independently and the builder rebases the returned unit back to
/// the procedure's real offset.  Carries exactly what
/// [`crate::cfg_builder::build_cfg_procedure_with_upvars_and_config`] +
/// [`FunctionUnit::build`] consume: the offset-0 body, the qualified name, the
/// execution namespace, the parameter list, the module-wide upvar /
/// proc-param context (so the rebuilt CFG is identical to the whole-module
/// build's), and the analysis dialect.
pub struct LatticeRequest<'a> {
    /// Qualified procedure name (e.g. `::foo::bar`).
    pub qname: &'a str,
    /// The procedure's [`crate::ir::Procedure::execution_namespace`].
    pub execution_namespace: &'a str,
    /// The procedure body, normalised to offset 0.
    pub body: &'a crate::ir::Script,
    /// The procedure's declared parameters.
    pub params: &'a [String],
    /// Module-wide `proc -> upvar summary` context (from
    /// [`crate::cfg_builder::prepare_cfg_context`]), the resolved command surface,
    /// and whether command dispatch is trace-visible.
    pub upvar_procs: &'a HashMap<String, crate::cfg_builder::upvar_info::UpvarInfo>,
    /// Module-wide `proc -> params` context (from
    /// [`crate::cfg_builder::prepare_cfg_context`]).
    pub proc_params: &'a HashMap<String, Vec<String>>,
    /// Module-wide `proc -> outer-scope write summary` context (from
    /// [`crate::cfg_builder::prepare_cfg_context`]).
    pub global_write_procs:
        &'a HashMap<String, crate::cfg_builder::global_write_info::GlobalWriteInfo>,
    /// Closed module command state used to resolve effective direct-call
    /// targets and `interp alias` argument prefixes.
    pub command_bindings: &'a crate::command_binding::ModuleCommandBindings,
    /// Exact offset-zero lexer configuration used to lower and rebuild this
    /// body. This is carried independently of `dialect`: callers may layer
    /// grammar overrides without changing the registry profile.
    pub lexer_config: tcl_lexer::LexerConfig,
    /// Analysis dialect — selects the registry the lattice pipeline runs under.
    /// `None` when the build named no dialect (plain Tcl).
    pub dialect: Option<&'static tcl_dialect::DialectProfile>,
    /// Whether command spellings must retain ordinary runtime dispatch rather
    /// than acquiring registry-declared builtin control-flow edges.
    pub plain_command_dispatch: bool,
    /// Interprocedural caller-uniform-literal SCCP seeds for this procedure
    /// (from [`params_constants_from_call_sites`]), encoded in the
    /// deterministic, hashable `(param, version, string)` form the memo key
    /// interns (see [`encode_param_constants`]).  Empty means "no seeds".
    /// Position-independent — keyed by parameter name + SSA version, never by
    /// span — so it rebases trivially with the rest of the offset-0 unit.
    pub param_constants: &'a [(String, u32, String)],
    /// Fully-qualified names of every class defined in the compilation unit
    /// (sorted), so the type-propagation pass can recognise a `TclOO` / itcl
    /// constructor call (`Foo new`) and type it `OBJECT(::ns::Foo)`.  A
    /// whole-unit fact, identical for every procedure, so it is folded into the
    /// memo key: adding or removing a class anywhere invalidates each
    /// procedure's lattice (a new class can change any body's constructor
    /// typing).  Sourced from [`crate::signature_scan`] so the standalone and
    /// incremental builds derive an identical set from the same source.
    pub known_classes: &'a [String],
    /// Literal variable-trace target names from [`crate::ir::Module::
    /// traced_variables`] (sorted, mirroring `known_classes`) — a
    /// whole-module fact SCCP's trace-safety gate needs (see
    /// [`crate::sccp::sccp`]).  Folded into the memo key like
    /// `known_classes`: a trace installed anywhere in the module can change
    /// any procedure's SCCP result, so adding/removing one must invalidate
    /// every cached lattice, not just the procedure whose body carries the
    /// `trace` call.
    pub traced_variables: &'a [String],
    /// The analysis context's memo identity for the module — the
    /// command-binding evidence, the registry and overlay generations, the
    /// tier, and the evaluator revision — so the value-transfer driver's
    /// answers are keyed by every fact that can change them
    /// (`docs/design/compiler/value-transfers.md` § *One invocation, one
    /// context*). Folded into the memo key like `traced_variables`: a
    /// `rename` anywhere in the module re-keys every procedure's lattice.
    pub analysis_context: &'a crate::value_transfer::AnalysisContextKey,
    /// [`crate::ir::Module::has_dynamic_variable_trace`] — `true` when a
    /// variable-trace install/remove call targets a non-literal name
    /// anywhere in the module, which SCCP must treat as "every variable is
    /// potentially traced". Whole-module, folded into the memo key
    /// alongside `traced_variables`.
    pub has_dynamic_variable_trace: bool,
}

/// Salsa-native per-procedure lattice memo used by
/// [`CompilationUnit::build_for_memoized`].
///
/// `cache(request)` returns the **offset-0** [`FunctionUnit`] for `request`
/// (building it on a miss, reusing a memoised one on a hit).  The builder
/// rebases the returned unit to the procedure's real position, so the result is
/// byte-identical to [`CompilationUnit::build_for_with_config`]; only the
/// redundant lattice recompute for an unchanged procedure body is skipped.  The
/// caller owns the backing store and its eviction policy.
pub type ProcLatticeCache<'a> = dyn FnMut(&LatticeRequest<'_>) -> FunctionUnit + 'a;

/// Memoised per-procedure **body-lowering** callback:
/// `(qualified name, body source) -> lowered body`.  Named so the build entry
/// points that thread it stay readable (and clippy's `type_complexity` has
/// nothing to complain about).
pub type BodyLoweringCache<'a> = dyn Fn(&str, &str) -> crate::ir::Script + 'a;

/// The non-callback inputs to a [`CompilationUnit`] build.
///
/// Grouped into one struct rather than threaded as five positional
/// parameters: `build_with` already takes two callbacks, and every entry
/// point below funnels into it.  `Copy`, so passing it on costs nothing.
#[derive(Clone, Copy)]
pub struct UnitBuildOptions<'a> {
    /// Command registry the whole build resolves against.
    pub registry: &'a CommandRegistry,
    /// `false` gives analyses the fully-inlined top-level CFG; `true`
    /// matches codegen, where top-level `foreach` / `catch` / `try` compile
    /// as opaque calls.
    pub defer_top_level: bool,
    /// Lexer configuration (dialect `{*}` / `}{` tokenisation).
    pub config: tcl_lexer::LexerConfig,
    /// Analysis dialect; `None` for plain Tcl.
    pub dialect: Option<&'static tcl_dialect::DialectProfile>,
    /// Call sites in **other** files that reach this unit's procedures, from
    /// a host with a workspace view (see
    /// [`crate::unit_scope::scan_source_call_sites`]).
    ///
    /// `None` means "no cross-file view available", which is not the same as
    /// "no cross-file callers": the unit is then on its own, and no
    /// parameter is seeded from its callers, rather than trusting an
    /// unprovable "every caller is in this file" — any script that sources
    /// the file can call its procedures (#2134).  `Some` — even
    /// `Some(&empty)` — is the host asserting it enumerated the project, so
    /// the merged evidence is the whole picture.
    pub external_call_sites: Option<&'a crate::unit_scope::CallSiteEvidence>,
    /// Exact bytes of a closed workspace entry's sole source dependency.
    /// The host checks project membership and the dependency's absolute
    /// filename. Compilation proves the effects of both scripts before
    /// trusting their command bindings. Standalone optimisation and
    /// compilation leave this empty.
    pub source_binding_files: Option<&'a crate::command_binding::SourceBindingFiles>,
    /// The document's own command declarations — its inline `# tcl-lsp:
    /// stub` block and the nearest `<dialect>.tcl.stubs` sidecar, ingested
    /// by
    /// [`analyser::utils::document_declared_surface`](crate::analyser::utils::document_declared_surface).
    ///
    /// A stub is a per-document declaration, so it never enters the shared
    /// `registry`; it rides here instead and is unioned with the catalogue's
    /// answer through [`tcl_registry::model::DocumentCommandSurface`], the
    /// one door onto a document's command surface. `None` is a document that
    /// declares nothing.
    pub declared_commands: Option<&'a tcl_registry::model::DeclaredSurface>,
    /// The iRules that can run beside this one; `None` where the host does
    /// not know them ([`crate::other_irules::OtherIrules::Unknown`]).
    pub other_irules: Option<&'a crate::other_irules::OtherIrules>,
}

impl UnitBuildOptions<'_> {
    /// These options with [`Self::config`] reading every word as the
    /// dialect's target does, over every release a file that names none may
    /// run under ([`tcl_lexer::LexerConfig::reading_as`]).
    fn reading_as_dialect(self) -> Self {
        Self {
            config: self.config.reading_as(self.dialect),
            ..self
        }
    }
}

/// The qualified-name prefix of an iRules `when` handler's procedure.
pub(crate) const WHEN_HANDLER_PREFIX: &str = "::when::";

/// Where a consumer reads a place's existence fact
/// ([`FunctionUnit::existence`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExistencePoint {
    /// Just before the statement at this index of the block runs.
    Before(crate::cfg::BlockId, usize),
    /// At the block's exit, where its terminator reads.
    Exit(crate::cfg::BlockId),
    /// Where this version of the place is established.
    Version(crate::ssa::Version),
}

/// The names an iRules `when` handler of the module may find bound on
/// entry: every name any handler binds, with the array each element sits
/// in, and whether a handler writes a computed name
/// ([`crate::value_transfer::ConnectionScoped`]). A handler's variables
/// live as long as its connection, so another event — or an earlier firing
/// of the same one — may have bound them; empty for a module with no
/// handler.
fn connection_scoped_names(
    cfg_module: &CfgModule,
    registry: &CommandRegistry,
    options: UnitBuildOptions<'_>,
) -> crate::value_transfer::ConnectionScoped {
    let config = options.config;
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut any = false;
    for (qname, cfg) in &cfg_module.procedures {
        if !qname.starts_with(WHEN_HANDLER_PREFIX) {
            continue;
        }
        any |= crate::dynamic_names::dynamic_name_barrier(cfg, registry, config).writes;
        for block in cfg.blocks.values() {
            for statement in &block.statements {
                names.extend(crate::ssa::defs_of_with_registry(statement, Some(registry)));
                for script in crate::ir_helpers::nested_bodies(statement) {
                    crate::ir::for_each_statement(script, &mut |inner| {
                        names.extend(crate::ssa::defs_of_with_registry(inner, Some(registry)));
                    });
                }
            }
        }
    }
    let arrays: Vec<String> = names
        .iter()
        .filter_map(|name| {
            name.split_once('(')
                .filter(|_| name.ends_with(')'))
                .map(|(base, _)| base.to_owned())
        })
        .collect();
    names.extend(arrays);
    crate::value_transfer::ConnectionScoped {
        names: names.into_iter().collect(),
        any,
        others: options.other_irules.cloned().unwrap_or_default(),
    }
}

/// Callback type for [`CompilationUnit::with_interprocedural_memoized`].
///
/// Given a procedure's qualified name and the whole-module
/// [`InterproceduralAnalysis`], returns its (memoised) interprocedural taints,
/// or `None` to fall back to a fresh [`FunctionUnit::interproc_taints`] re-run.
pub type TaintCascadeCallback<'a> =
    dyn FnMut(&str, &InterproceduralAnalysis) -> Option<Arc<HashMap<ValueKey, TaintLattice>>> + 'a;

// Per-function analysis bundle

/// The single method-body view of `TclOO` instance state, built **once** per
/// method unit from its typed [`crate::ir::MethodDef`] and read by every
/// consumer that needs "which names are auto-bound in this method's frame"
/// bound in this method's frame".
///
/// Three analyses need that fact — [`FunctionUnit::build_for_method`]'s
/// `object_state` (the `[info exists]` fold, I230 / O100 / O101), the
/// analyser's `emit_method_body_diagnostics` `known_bound` set for
/// W210/W211/W220, and the optimiser's `oo_method_constants` escaping set —
/// and parallel channels for it diverge (two copies of the existence fold
/// sourcing parameters from different maps).  All three read this struct off
/// [`FunctionUnit::method_facts`], so they cannot diverge by construction.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MethodBodyFacts {
    /// The method's own formal parameter names, in declaration order.
    pub params: Vec<String>,
    /// Names auto-bound to out-of-frame *object* storage on entry — the
    /// class-wide cross-definition-block union lowering computes
    /// ([`crate::ir::MethodDef::instance_vars`]).
    pub instance_vars: HashSet<String>,
}

impl MethodBodyFacts {
    /// Build the facts from the method's typed IR — the one construction
    /// site (called by [`FunctionUnit::build_for_method`] and the guarded
    /// path in `build_method_units`).
    #[must_use]
    pub fn from_method(method: &crate::ir::MethodDef) -> Self {
        Self {
            params: method.params.clone(),
            instance_vars: method.instance_vars.clone(),
        }
    }

    /// Names bound at entry to the method's frame: its own parameters plus
    /// the auto-linked instance variables — the W210-family `known_bound`
    /// set (and, cloned, the seed of its `cross_event_vars` suppression
    /// set: a "setter" method writing an instance var with no local read is
    /// not a dead store, another method reads it later).
    #[must_use]
    pub fn known_bound_at_entry(&self) -> HashSet<String> {
        self.instance_vars
            .iter()
            .chain(self.params.iter())
            .cloned()
            .collect()
    }
}

/// Analysis artefacts for one function (top-level or procedure).
///
/// `PartialEq` enables salsa early-cutoff: when [`crate`]'s salsa-native
/// [`function_lattice`](../../tcl_lsp_db/fn.function_lattice.html) query rebuilds
/// a procedure whose interned body changed but whose lattice came out identical,
/// the equal comparison lets dependents skip re-execution.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionUnit {
    /// Qualified function name (e.g. `::top`, `::foo::bar`).
    pub name: String,
    /// Control-flow graph.
    pub cfg: CfgFunction,
    /// SSA form.
    pub ssa: SsaFunction,
    /// Def-use chains.
    ///
    /// Shared behind an `Arc` (like `types` / `taints` / `rendered_props`)
    /// because it is **span-free**: [`crate::lattice_rebase::rebase_function_unit`]
    /// never touches it, so a memoised unit taken from the salsa
    /// `function_lattice` cache and rebased to a new offset keeps the very same
    /// lattice, so it need not be deep-copied per procedure per read.
    pub def_use: Arc<DefUseResult>,
    /// SCCP result: lattice values, executable blocks, constant
    /// branches.
    pub sccp: SccpResult,
    /// Type lattice values per SSA definition.
    ///
    /// Computed by the type-propagation pass. Absent entries are
    /// implicitly `TypeLattice::unknown()`.
    ///
    /// Shared behind an `Arc` — see [`Self::def_use`].
    pub types: Arc<HashMap<ValueKey, TypeLattice>>,
    /// Inferred return type — the join of the types produced at every
    /// executable `Return` terminator.  `Unknown` when the function
    /// has no executable return value.  Computed by
    /// [`crate::type_infer::infer_function_return_type`].
    pub return_type: TypeLattice,
    /// Taint lattice values per SSA definition.
    ///
    /// Computed by the intra-procedural taint-propagation pass, then replaced
    /// by the interprocedural re-run ([`Self::interproc_taints`], memoised by
    /// `tcl-lsp-db`'s `taint_cascade`).
    ///
    /// Shared behind an `Arc` — see [`Self::def_use`]. That also makes the
    /// `taint_cascade` memo hit a refcount bump rather than a deep copy of the
    /// whole per-procedure taint map.
    pub taints: Arc<HashMap<ValueKey, TaintLattice>>,
    /// Rendered-string-property lattice values per SSA definition.
    ///
    /// Computed by `propagate_rendered_props`. Absent entries are
    /// implicitly `RenderedValueProps::bottom()`.
    ///
    /// Shared behind an `Arc` — see [`Self::def_use`].
    pub rendered_props: Arc<HashMap<ValueKey, RenderedValueProps>>,
    /// Optional memory-SSA annotations (populated on demand).
    pub memory_ssa: Option<MemorySsaFunction>,
    /// Whether this function accesses variables whose *name* is computed at
    /// run time (`set $var v` / `[set $name]` / `unset $n`).
    ///
    /// Three flags, no name set — a dynamic access clobbers the whole name
    /// space, so the consumers (the existence rung's clobbers, the W210 /
    /// W211 / W220 emitters, and the optimiser's O101 / O109 / O126) read it
    /// in `O(1)` and abstain.  See
    /// [`crate::dynamic_names`].
    pub dynamic_names: crate::dynamic_names::DynamicNameBarrier,
    /// Where code the module cannot see may run in this function, and the
    /// function's own computed-name accesses; each consumer reads it under a
    /// [`crate::unseen_effects::Policy`]. Unknown for a complexity-guarded
    /// unit: every query answers that unseen code may run.
    pub unseen_effects: crate::unseen_effects::UnseenEffects,
    /// Single source of truth for the deep-analysis complexity guard: when
    /// `true` (CFG block count **or** body bytes over the ceiling), `ssa` and
    /// the dataflow lattices are trivial and **every** per-proc diagnostic /
    /// optimiser pass must skip this function (consult the flag, not the cfg,
    /// so byte-large-but-block-light generated bodies are guarded
    /// consistently).
    pub complexity_guarded: bool,
    /// The precision tier the unit's lattices were computed at: the deep
    /// tier for every full build, the request's own tier for a request
    /// below it — the existence rung is a deep-tier fact, so such a request
    /// computes none — and [`AnalysisTier::ComplexityGuarded`] for a unit
    /// over the complexity ceiling, whose lattices are trivial.
    /// [`Self::existence`] answers `Unavailable` with it below the deep tier.
    pub tier: AnalysisTier,
    /// Byte offset to add to this unit's (otherwise relative) spans to recover
    /// **absolute** source positions (Approach B — offset-aware consumers).
    ///
    /// `0` for a unit built directly at its real source position (the top level
    /// and the uncached `build_for_with_config` path).  For a memoised procedure
    /// the unit is built at **offset 0** (a shifted-but-unchanged body interns to
    /// the same `function_lattice` key) and this carries the procedure's real body
    /// offset, so consumers recover absolute spans with [`Self::abs_span`] /
    /// [`Self::abs_pos`] instead of the build rebasing every span.  Span-free
    /// lattices (`types`/`taints`/`rendered_props`/`def_use`, keyed by
    /// `ValueKey`) are unaffected.
    pub base_offset: i64,
    /// The method-body instance-state view, for a unit built from a
    /// [`crate::ir::MethodDef`] — `None` for procs, lambdas,
    /// `namespace eval` bodies, and the top level, none of which have any.
    ///
    /// Span-free (names only), so offset rebasing never touches it.  Behind
    /// an `Arc` like the other shared lattices — the analyser and optimiser
    /// consumers read it many times per unit.
    pub method_facts: Option<Arc<MethodBodyFacts>>,
    /// Target-neutral executable/world semantic facts for this function.
    ///
    /// The sidecar records an explicit availability or decline when the
    /// current linear executable-IR compatibility layer cannot faithfully
    /// represent this source shape. Scalar SSA remains [`Self::ssa`] and the
    /// optional alias-aware cell SSA remains [`Self::memory_ssa`].
    pub semantic_facts: SemanticAnalysisBundle,
}

/// `escaping` with the instance variables of `state`. A parameter of the same
/// name is a local.
fn with_object_state(
    escaping: &HashSet<String>,
    state: Option<&HashSet<String>>,
    params: &[String],
) -> HashSet<String> {
    let state = state.into_iter().flatten();
    escaping
        .iter()
        .chain(state.filter(|name| !params.contains(name)))
        .cloned()
        .collect()
}

/// A function's computed-name barrier and its unseen-effects fact. The
/// barrier splits the `[…]` texts it re-reads under the very config the
/// lowering used, so it and the IR agree on word boundaries — the unit's own,
/// not one derived from the registry's profile, which is not the document's
/// grammar for a pack-layered registry or `tk`.
fn frame_facts(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> (
    crate::dynamic_names::DynamicNameBarrier,
    crate::unseen_effects::UnseenEffects,
) {
    let own = crate::dynamic_names::dynamic_name_barrier_from(
        cfg,
        crate::dynamic_names::DynamicNameBarrier::default(),
        registry,
        config,
    );
    let barrier = own.union(cfg.caller_frame_barrier);
    let written = if own.writes {
        crate::computed_links::LinkedWrites::of(cfg, ssa, registry, config)
    } else {
        crate::computed_links::LinkedWrites::default()
    };
    let unseen = crate::unseen_effects::UnseenEffects::build(
        cfg,
        registry,
        barrier,
        crate::unseen_effects::UnspelledWrites {
            anywhere: !written.directly.is_empty()
                || cfg.callee_names.unspelled_writes
                || !cfg.opaque_scripts.is_empty()
                || !cfg.opaque_scripts_inside.is_empty(),
            elsewhere: cfg.callee_names.unspelled_writes,
            computed: written.directly,
            through_links: written.sites,
        },
    );
    (barrier, unseen)
}

/// Whole-module variable-trace fact that [`crate::sccp::sccp`] needs —
/// [`crate::ir::Module::traced_variables`] /
/// [`crate::ir::Module::has_dynamic_variable_trace`], threaded through
/// unchanged from `Module`. Bundled into one parameter (mirroring
/// `known_classes`'s "whole-unit fact, identical for every procedure"
/// shape) so [`FunctionUnit::build_with_param_constants_and_classes`]
/// stays under the clippy `too_many_arguments` ceiling.
#[derive(Debug, Clone, Copy)]
pub struct ModuleTraceFacts<'a> {
    /// [`crate::ir::Module::traced_variables`].
    pub traced_variables: &'a BTreeSet<String>,
    /// [`crate::ir::Module::has_dynamic_variable_trace`].
    pub has_dynamic_variable_trace: bool,
    /// [`crate::ir::Module::deferred_writes`]: the names the module's
    /// callback scripts write. The value lattices read it beside the traced
    /// names; the taint lattice does not, since a callback's write is no
    /// trace's read of tainted data.
    pub deferred_writes: &'a crate::ir::DeferredWrites,
}

/// The whole-module facts a per-procedure build runs under: the variable
/// traces and the analysis context every value-transfer answer is keyed
/// on. One value per module, shared by every memoised request; the context
/// joins [`ModuleTraceFacts`] once every constructor of that struct carries
/// it.
#[derive(Debug, Clone, Copy)]
pub struct ModuleAnalysisFacts<'a> {
    /// The module's variable-trace facts.
    pub trace: ModuleTraceFacts<'a>,
    /// The module's analysis context.
    pub analysis_context: &'a crate::value_transfer::AnalysisContextKey,
    /// The command trust the context's
    /// [`crate::command_binding::CommandTrustSnapshot`] stands for, built
    /// once per module rather than per procedure: the memo's interned
    /// context holds it rebuilt from the snapshot, and a whole-module build
    /// passes the scan the snapshot was taken from, which the snapshot
    /// round-trips to. Every route the shared lattice runs folds under it
    /// with the [`crate::sccp::FoldTrust::ObservedBindings`] stance.
    pub command_trust: &'a crate::command_binding::ModuleCommandMutations,
}

/// The two document-level facts a unit build always reads together: the
/// command registry (which carries the document's profile and specs) and
/// the lexer config its text is re-read under. Carried as one value so the
/// pair cannot be split — a registry holding one document's profile beside
/// a config holding another's is exactly the two-grammar drift the ingress
/// settlement forbids (`docs/design/registry/dialect-profile-model.md` §2.5).
#[derive(Clone, Copy)]
pub struct UnitDialect<'a> {
    /// The document's command registry.
    pub registry: &'a CommandRegistry,
    /// The document's body-lexing config.
    pub config: tcl_lexer::LexerConfig,
}

/// A procedure's interprocedural parameter seeds, keyed by parameter and
/// version.
type ParamSeeds<'a> = Option<
    &'a std::collections::HashMap<(String, crate::ssa::Version), crate::analyses::LatticeValue>,
>;

/// The analysis inputs threaded into a [`FunctionUnit`] build beyond the
/// unit's own `name` / `cfg`, grouped into one parameter so the deep-build
/// entry point stays under clippy's `too_many_arguments` ceiling — mirroring
/// [`ModuleTraceFacts`]'s "one bundled whole-unit context" shape — and so the
/// SSA / SCCP / type / taint passes read a single context rather than eight
/// positional arguments.
#[derive(Clone, Copy)]
struct FunctionBuildInputs<'a> {
    /// The passes the unit is for.
    consumers: Consumers,
    /// The document's body-lexing config: what every re-read of a `[…]`
    /// text inside the build (the dynamic-name barrier) lexes under.
    pub config: tcl_lexer::LexerConfig,
    /// Formal parameter names (seed `[info exists]` folds and param constants).
    params: &'a [String],
    /// The analysis dialect's command registry.
    registry: &'a CommandRegistry,
    /// Known per-parameter constant folds, when the caller has them.
    param_constants: Option<
        &'a std::collections::HashMap<(String, crate::ssa::Version), crate::analyses::LatticeValue>,
    >,
    /// Classes in scope, for `OBJECT` typing of `new` / `create` calls.
    known_classes: &'a HashSet<String>,
    /// Extra names SCCP must treat as escaping (a top-level module fact).
    extra_global_escaping: &'a HashSet<String>,
    /// Whole-module variable-trace facts.
    trace_facts: ModuleTraceFacts<'a>,
    /// The analysis context's memo identity — the module's command-binding
    /// evidence and the registry, tier, and evaluator generations — when the
    /// caller carries one; the value-transfer driver runs detached otherwise.
    analysis_context: Option<&'a crate::value_transfer::AnalysisContextKey>,
    /// Whole-module command-mutation trust
    /// ([`crate::command_binding::ModuleCommandMutations`]) — which command
    /// names still denote the builtin they spell. The value-transfer driver
    /// answers for a resolved head only when this trusts it, so a module
    /// with a shadowing `proc llength …` gets no `[llength …]` fold anywhere
    /// in the lattice rather than one that contradicts the optimiser's own
    /// proc-call fold (#2164).
    command_trust: &'a crate::command_binding::ModuleCommandMutations,
    /// Names auto-bound to out-of-frame *object* storage on entry — a
    /// `TclOO` method body's [`crate::ir::MethodDef::instance_vars`].  `None`
    /// for procs, lambdas, and the top level, none of which have any.  The
    /// `[info exists]` fold must abstain on these, and SCCP on their values.
    object_state: Option<&'a HashSet<String>>,
    /// Whether this is the compilation unit's **top-level** body — the
    /// interpreter's initial global frame.  The `[info exists]` fold must
    /// abstain on the registry's special variables there.
    initial_global: bool,
    /// The module's procedures, where the build holds them: what a
    /// parameter default or a callee's transfer summary is read from.
    procedures: Option<&'a crate::interprocedural::ModuleProcedures<'a>>,
}

impl<'a> FunctionBuildInputs<'a> {
    /// The frame facts the existence rung enters the function `name` with.
    /// It reads the computed names per statement, so it takes the module's
    /// own trace fact rather than the widened one the values run under; an
    /// iRules `when` handler adds the names its connection may hold.
    fn existence_entry(&self, name: &str) -> crate::sccp::ExistenceEntry<'a> {
        crate::sccp::ExistenceEntry {
            params: self.params,
            object_state: self.object_state,
            initial_global: self.initial_global,
            connection_scoped: self
                .analysis_context
                .map(|key| &key.connection_scoped)
                .filter(|_| name.starts_with(WHEN_HANDLER_PREFIX)),
            dynamic_trace: self.trace_facts.has_dynamic_variable_trace
                || self.trace_facts.deferred_writes.any,
            config: self.config,
            caller_places: None,
            host_places: None,
        }
    }
}

impl<'a> ModuleTraceFacts<'a> {
    /// The trace facts lowering recorded on `module`.
    #[must_use]
    pub fn of(module: &'a IrModule) -> Self {
        Self {
            traced_variables: &module.traced_variables,
            has_dynamic_variable_trace: module.has_dynamic_variable_trace,
            deferred_writes: &module.deferred_writes,
        }
    }

    /// No `Module` in hand (a standalone per-function build) — behaviourally
    /// identical to "nothing is traced".
    #[must_use]
    pub fn none() -> Self {
        // A `'static` empty set is safe to hand out as `'a` for any `'a`: an
        // immutable, never-mutated `BTreeSet` needs no real backing storage
        // lifetime tie, only a place to point.
        static EMPTY: std::sync::OnceLock<BTreeSet<String>> = std::sync::OnceLock::new();
        Self {
            traced_variables: EMPTY.get_or_init(BTreeSet::new),
            has_dynamic_variable_trace: false,
            deferred_writes: &crate::ir::NO_DEFERRED_WRITES,
        }
    }
}

impl FunctionUnit {
    /// Build per-function analyses from a CFG + its source
    /// parameters. Does *not* populate `memory_ssa`; call
    /// [`FunctionUnit::with_memory_ssa`] when the caller needs
    /// it.
    ///
    /// Runs in order: SSA → def-use → SCCP → type-propagation →
    /// rendered-properties → taint-propagation.
    #[must_use]
    pub fn build(
        name: impl Into<String>,
        cfg: CfgFunction,
        params: &[String],
        registry: &CommandRegistry,
        config: tcl_lexer::LexerConfig,
    ) -> Self {
        Self::build_with_param_constants(name, cfg, params, registry, None, config)
    }

    /// Like [`Self::build`] but seeds SCCP with interprocedurally-collected
    /// caller-side parameter constants (`param_constants`), so a callee that
    /// reads a param every caller passes the same literal for folds it.
    #[must_use]
    pub fn build_with_param_constants(
        name: impl Into<String>,
        cfg: CfgFunction,
        params: &[String],
        registry: &CommandRegistry,
        param_constants: Option<
            &std::collections::HashMap<
                (String, crate::ssa::Version),
                crate::analyses::LatticeValue,
            >,
        >,
        config: tcl_lexer::LexerConfig,
    ) -> Self {
        Self::build_with_param_constants_and_classes(
            name,
            cfg,
            params,
            UnitDialect { registry, config },
            param_constants,
            &HashSet::new(),
            ModuleTraceFacts::none(),
        )
    }

    /// Like [`Self::build_with_param_constants`] but additionally threads the
    /// compilation unit's `known_classes` set into type propagation and return
    /// inference, so a `TclOO` / itcl constructor call (`Foo new` / `Foo create
    /// x`) whose head names a known class is typed `OBJECT(::ns::Foo)` (the
    /// signal the analyser's W307 / W308 method-dispatch checks consume).  The
    /// per-function [`Self::build`] / [`Self::build_with_param_constants`]
    /// entry points default to an empty set (no object typing); the
    /// compilation-unit builders ([`Self::build_for`] and friends) source the
    /// real set from [`crate::signature_scan`].
    ///
    /// `trace_facts` ([`ModuleTraceFacts`]) is the module-wide variable-trace
    /// fact, so a name traced by a *different* proc still forces SCCP to
    /// `Overdefined` here. [`ModuleTraceFacts::none()`] for the
    /// module-context-free entry points ([`Self::build`],
    /// [`Self::build_with_param_constants`]) and for isolated single-function
    /// rebuilds that have no module to scan.
    #[must_use]
    pub fn build_with_param_constants_and_classes(
        name: impl Into<String>,
        cfg: CfgFunction,
        params: &[String],
        dialect: UnitDialect<'_>,
        param_constants: Option<
            &std::collections::HashMap<
                (String, crate::ssa::Version),
                crate::analyses::LatticeValue,
            >,
        >,
        known_classes: &HashSet<String>,
        trace_facts: ModuleTraceFacts<'_>,
    ) -> Self {
        let no_extra_escaping = HashSet::new();
        let UnitDialect { registry, config } = dialect;
        Self::build_full(
            name.into(),
            cfg,
            FunctionBuildInputs {
                consumers: Consumers::All,
                config,
                params,
                registry,
                param_constants,
                known_classes,
                extra_global_escaping: &no_extra_escaping,
                trace_facts,
                analysis_context: None,
                // The "no mutations observed" baseline
                // ([`crate::command_binding::ModuleCommandMutations`]'s
                // `Default`): this entry point takes a single CFG with no
                // module to scan, so it has no rebinding to report. A build
                // under a module's scan goes through
                // [`Self::build_with_param_constants_and_classes_under`],
                // whose context key carries that module's trust.
                command_trust: &crate::command_binding::ModuleCommandMutations::default(),
                object_state: None,
                initial_global: false,
                procedures: None,
            },
        )
    }

    /// [`Self::build_with_param_constants_and_classes`] under the module's
    /// analysis context: the per-procedure path of a unit build and of the
    /// memoised lattice, whose key carries the same context. The command
    /// trust the driver folds under is the context's own
    /// [`crate::command_binding::CommandTrustSnapshot`], so a memoised unit
    /// and a fresh one answer alike by construction, and a module whose
    /// bindings differ is a different key rather than a stale hit (#2164).
    #[must_use]
    pub fn build_with_param_constants_and_classes_under(
        name: impl Into<String>,
        cfg: CfgFunction,
        params: &[String],
        dialect: UnitDialect<'_>,
        param_constants: Option<
            &std::collections::HashMap<
                (String, crate::ssa::Version),
                crate::analyses::LatticeValue,
            >,
        >,
        known_classes: &HashSet<String>,
        facts: ModuleAnalysisFacts<'_>,
    ) -> Self {
        let no_extra_escaping = HashSet::new();
        let UnitDialect { registry, config } = dialect;
        Self::build_full(
            name.into(),
            cfg,
            FunctionBuildInputs {
                consumers: Consumers::All,
                config,
                params,
                registry,
                param_constants,
                known_classes,
                extra_global_escaping: &no_extra_escaping,
                trace_facts: facts.trace,
                analysis_context: Some(facts.analysis_context),
                command_trust: facts.command_trust,
                object_state: None,
                initial_global: false,
                procedures: None,
            },
        )
    }

    /// [`Self::build_with_param_constants_and_classes_under`] with the
    /// module's procedures in hand, which a parameter default `info default`
    /// names is read from.
    #[must_use]
    fn build_procedure_in_module(
        name: &str,
        cfg: CfgFunction,
        (params, param_constants): (&[String], ParamSeeds<'_>),
        dialect: UnitDialect<'_>,
        known_classes: &HashSet<String>,
        facts: ModuleAnalysisFacts<'_>,
        procedures: Option<&crate::interprocedural::ModuleProcedures<'_>>,
    ) -> Self {
        let no_extra_escaping = HashSet::new();
        let UnitDialect { registry, config } = dialect;
        Self::build_full(
            name.to_owned(),
            cfg,
            FunctionBuildInputs {
                consumers: Consumers::All,
                config,
                params,
                registry,
                param_constants,
                known_classes,
                extra_global_escaping: &no_extra_escaping,
                trace_facts: facts.trace,
                analysis_context: Some(facts.analysis_context),
                command_trust: facts.command_trust,
                object_state: None,
                initial_global: false,
                procedures,
            },
        )
    }

    /// Build the compilation unit's **top-level** body unit — no parameters,
    /// no interprocedural seeds, no object state, but a non-empty
    /// `extra_global_escaping` (top-level names already live in the global
    /// frame, so another procedure's `global NAME` can reassign them; see
    /// [`crate::sccp::sccp_with_extra_escaping`]).
    #[must_use]
    fn build_top_level(
        cfg: CfgFunction,
        registry: &CommandRegistry,
        (known_classes, extra_global_escaping): (&HashSet<String>, &HashSet<String>),
        trace_facts: ModuleTraceFacts<'_>,
        (config, consumers): (tcl_lexer::LexerConfig, Consumers),
        command_trust: &crate::command_binding::ModuleCommandMutations,
        procedures: Option<&crate::interprocedural::ModuleProcedures<'_>>,
    ) -> Self {
        let mut cfg = cfg;
        cfg.top_level = true;
        Self::build_full(
            crate::cfg::TOP_LEVEL_NAME.to_owned(),
            cfg,
            FunctionBuildInputs {
                consumers,
                config,
                params: &[],
                registry,
                param_constants: None,
                known_classes,
                extra_global_escaping,
                trace_facts,
                analysis_context: None,
                command_trust,
                object_state: None,
                initial_global: true,
                procedures,
            },
        )
    }

    /// Build a **`TclOO` method body**'s unit from its typed
    /// [`crate::ir::MethodDef`], so the analyses see the method's own params
    /// *and* the class's instance variables (the cross-definition-block union
    /// lowering computes — see [`crate::ir::MethodDef::instance_vars`]).
    ///
    /// The instance-variable half feeds the existence fold (a class-level
    /// `variable x` binds `x` in every method frame with no binding command
    /// in the body, so without it `[info exists x]` folds to "always
    /// absent"), SCCP's escaping set (a `my …` / `next` / filter may change
    /// the variable between any two statements), and — via
    /// [`Self::method_facts`], the single carrier built here — the analyser's
    /// W210/W211/W220 `known_bound` set and the optimiser's method-constants
    /// escaping set.
    #[must_use]
    pub fn build_for_method(
        name: impl Into<String>,
        cfg: CfgFunction,
        method: &crate::ir::MethodDef,
        dialect: UnitDialect<'_>,
        known_classes: &HashSet<String>,
        trace_facts: ModuleTraceFacts<'_>,
        command_trust: &crate::command_binding::ModuleCommandMutations,
    ) -> Self {
        let facts = Arc::new(MethodBodyFacts::from_method(method));
        let no_extra_escaping = HashSet::new();
        let UnitDialect { registry, config } = dialect;
        let mut unit = Self::build_full(
            name.into(),
            cfg,
            FunctionBuildInputs {
                consumers: Consumers::All,
                config,
                params: &facts.params,
                registry,
                param_constants: None,
                known_classes,
                extra_global_escaping: &no_extra_escaping,
                trace_facts,
                analysis_context: None,
                command_trust,
                object_state: Some(&facts.instance_vars),
                initial_global: false,
                procedures: None,
            },
        );
        unit.method_facts = Some(facts);
        unit
    }

    /// Whether a statement or terminator of this unit holds one of the sorted
    /// absolute offsets `wanted`. A guarded unit holds none.
    fn holds_any(&self, wanted: &[u32]) -> bool {
        let holds = |span: tcl_lexer::Span| {
            let span = self.abs_span(span);
            let at = wanted.partition_point(|&start| start < span.start());
            wanted.get(at).is_some_and(|&start| start < span.end())
        };
        !self.complexity_guarded
            && self.cfg.blocks.values().any(|block| {
                block.statements.iter().any(|stmt| holds(stmt.span()))
                    || block
                        .terminator
                        .as_ref()
                        .and_then(crate::cfg::Terminator::span)
                        .is_some_and(holds)
            })
    }

    /// Shared body behind every `FunctionUnit` build. Takes its analysis inputs
    /// as one [`FunctionBuildInputs`] bundle beyond `name` / `cfg`.
    ///
    /// The top-level unit build passes a non-empty `extra_global_escaping` —
    /// see [`crate::sccp::sccp_with_extra_escaping`]. It widens SCCP's
    /// escaping-set because top-level names already live in the global frame,
    /// so a name never `global`-declared in the top-level body itself can still
    /// be reassigned by another procedure's own `global NAME` (see
    /// [`crate::var_observability::scan_module_global_names`]). Every
    /// per-procedure build passes an empty set via
    /// [`Self::build_with_param_constants_and_classes`].
    #[must_use]
    fn build_full(name: String, cfg: CfgFunction, inputs: FunctionBuildInputs<'_>) -> Self {
        let existence = inputs.existence_entry(&name);
        // The request's tier: a context key names it, a detached build is
        // deep. Below the deep tier the existence rung is not run, so its
        // every read answers `Unavailable` rather than a fact.
        let context = inputs.analysis_context;
        let tier = context.map_or(AnalysisTier::Deep, |key| key.tier);
        let FunctionBuildInputs {
            consumers,
            config,
            params,
            registry,
            param_constants,
            known_classes,
            extra_global_escaping,
            trace_facts,
            analysis_context,
            command_trust,
            object_state,
            procedures,
            ..
        } = inputs;
        // Complexity guard (block-count half): a pathologically large body
        // would cost seconds of SSA + dataflow for near-zero findings, so skip
        // the deep analysis and flag the unit. The body-byte half is applied by
        // the callers that have the body span (see `build_for_with_config`).
        // Backstop for every path through here — `build`, methods, and the
        // salsa `function_lattice` callbacks.
        if crate::ssa::is_complexity_guarded(&cfg) {
            return Self::trivial_guarded(name, cfg);
        }
        let mut ssa = crate::ssa::build_ssa_for_entry(&cfg, registry, config, Some(params));
        let def_use = build_def_use_chains(&ssa, Some((&cfg, registry)), config);
        // The registry carries its dialect profile's fold policy: the octal
        // rule, which fixes how a bare leading-zero literal (`08`, `010`) is
        // read when SCCP folds `==`/`!=` — octal in the 8.x runtimes (tcl8.x /
        // F5 / EDA), decimal in the 9.x runtimes (tcl9.0/9.1 and bpf), and
        // `None` (abstain) when there is no Tcl runtime to have an opinion
        // (f5-bigip, an unknown dialect) — plus whether the dialect's `expr`
        // grammar carries the iRules word operators, so `if {$x contains
        // "cd"}` folds under `f5-irules`. A hand-assembled registry without a
        // profile falls back to deriving the octal rule from the loaded packs.
        // Dynamic-name facts: a `set $var v`
        // means any name may be defined, an `unset $n` that any name may have
        // stopped existing — so the existence fold below must abstain in that
        // direction rather than hand the optimiser a wrong constant branch.
        //
        // Computed *before* SCCP because a dynamic write / destroy blinds the
        // value lattice too: after `set $name v` any variable in
        // the frame may hold any value, so no definition is a trustworthy
        // constant. Reuse the "every variable is externally mutable" switch a
        // dynamic trace target already throws — same lattice consequence, one
        // chokepoint — so O100 / O101 / branch folds never propagate a value
        // across the barrier. A dynamic *read* only observes, so it leaves
        // the value lattice alone.
        let (dynamic_names, unseen_effects) = frame_facts(&cfg, &ssa, registry, config);
        // A dispatch may give an instance variable any value, but hints about
        // its representation (S101, S102) read what this body stores.
        let value_escaping = with_object_state(extra_global_escaping, object_state, params);
        let solve = crate::sccp::SolveInputs {
            cfg: &cfg,
            ssa: &ssa,
            config,
            param_constants,
            policy: crate::tcl_expr_eval::FoldPolicy::from_registry(registry),
            extra_escaping: &value_escaping,
            trace: crate::sccp::TraceInputs {
                registry,
                traced_variables: trace_facts.traced_variables,
                has_dynamic_variable_trace: trace_facts.has_dynamic_variable_trace
                    || dynamic_names.writes
                    || dynamic_names.destroys,
                deferred_writes: trace_facts.deferred_writes,
                analysis_context,
                existence: (tier == AnalysisTier::Deep).then_some(existence),
            },
            // The trust fact, and only the trust fact: every declared route
            // the value-transfer driver runs is gated on it, while the
            // registry `const_fold` engine stays off here so this lattice's
            // fold surface is the routes'. The optimiser's own re-run turns
            // the engine on (`crate::optimiser::propagation`).
            folds: Some(crate::sccp::BuiltinFoldInputs {
                registry,
                mutations: command_trust,
                dialect: None,
                defining_class: None,
                registry_engine: false,
                trust: crate::sccp::FoldTrust::ObservedBindings,
                proven_pure_parameters: false,
            }),
            module: crate::sccp::ModuleRun::reading(procedures),
        };
        let mut sccp = crate::sccp::sccp_in_module(&solve);
        if !trace_facts.has_dynamic_variable_trace {
            sccp.never_taken = crate::sccp::edges_never_taken(&solve, &sccp);
        }
        let taken = sccp.taken_edges(cfg.entry).1.into_owned();
        crate::cell_reads::restrict_to_edges(&cfg, &mut ssa, registry, &taken, command_trust);
        let (types, types_read_module) = crate::type_infer::propagate_types_in_module(
            (&cfg, &ssa, &sccp),
            registry,
            known_classes,
            extra_global_escaping,
            trace_facts,
            procedures,
        );
        // A type run that asked for the module's procedures rests on more
        // than this procedure's body, exactly as an SCCP run that did.
        sccp.reads_module |= types_read_module;
        let return_type = crate::type_infer::infer_function_return_type(
            &cfg,
            &sccp,
            &types,
            registry,
            known_classes,
            &ssa,
        );
        let rendered_props = propagate_rendered_props(&cfg, &ssa, &sccp, registry);
        let taints = match consumers {
            Consumers::All => Self::local_taints(&cfg, &ssa, &sccp, &rendered_props, registry),
            Consumers::Taint => HashMap::new(),
        };
        Self {
            name,
            cfg,
            ssa,
            def_use: Arc::new(def_use),
            sccp,
            types: Arc::new(types),
            return_type,
            taints: Arc::new(taints),
            rendered_props: Arc::new(rendered_props),
            memory_ssa: None,
            dynamic_names,
            unseen_effects,
            complexity_guarded: false,
            tier,
            base_offset: 0,
            method_facts: None,
            semantic_facts: SemanticAnalysisBundle::unavailable(None),
        }
    }

    /// Intra-procedural taint propagation with no interprocedural inputs.
    fn local_taints(
        cfg: &CfgFunction,
        ssa: &SsaFunction,
        sccp: &SccpResult,
        rendered_props: &HashMap<ValueKey, RenderedValueProps>,
        registry: &CommandRegistry,
    ) -> HashMap<ValueKey, TaintLattice> {
        let instance_classes = instance_classes_for_function(cfg, registry, None, false);
        propagate_taints(
            &TaintGraph::new(cfg, ssa, sccp),
            registry,
            Some(rendered_props),
            None,
            None,
            None,
            None,
            &instance_classes,
            None,
        )
    }

    /// A trivial guarded unit for a body the complexity guard skips: trivial
    /// SSA, empty dataflow lattices, `complexity_guarded = true`. Per-proc
    /// diagnostic and optimiser passes consult the flag and skip it, so the
    /// empty lattices are never read as real facts.
    #[must_use]
    pub fn trivial_guarded(name: impl Into<String>, cfg: CfgFunction) -> Self {
        let ssa = SsaFunction::trivial(cfg.name.clone(), cfg.entry, cfg.block_names().to_vec());
        Self {
            name: name.into(),
            cfg,
            ssa,
            def_use: Arc::default(),
            sccp: SccpResult::default(),
            types: Arc::default(),
            return_type: TypeLattice::unknown(),
            taints: Arc::default(),
            rendered_props: Arc::default(),
            memory_ssa: None,
            // A guarded unit's lattices are all trivial and every per-proc
            // pass skips it, so the barrier stays clear (never consulted).
            dynamic_names: crate::dynamic_names::DynamicNameBarrier::default(),
            unseen_effects: crate::unseen_effects::UnseenEffects::unknown(),
            complexity_guarded: true,
            tier: AnalysisTier::ComplexityGuarded,
            base_offset: 0,
            method_facts: None,
            semantic_facts: SemanticAnalysisBundle::unavailable(None),
        }
    }

    /// The existence fact `symbol`'s place holds at `point`, as the
    /// registry's input view (`docs/design/compiler/value-transfers.md`
    /// § *Existence*, availability across tiers): `Domain(Existence(_))`
    /// where the run computed one, `Pending` where it never reached the
    /// point, and `Top(Unavailable(tier))` for a unit computed below the
    /// deep tier or over the complexity ceiling ([`Self::tier`]) — neither
    /// bound nor unbound, so no consumer reads it as either and every one
    /// stays silent on it.
    #[must_use]
    pub fn existence(&self, symbol: crate::ssa::Symbol, point: ExistencePoint) -> FactView {
        if self.tier != AnalysisTier::Deep {
            return FactView::Top(DeclineReason::Unavailable(self.tier));
        }
        let fact = match point {
            ExistencePoint::Before(block, index) => {
                self.sccp.existence_before(block, index, symbol)
            }
            ExistencePoint::Exit(block) => self.sccp.existence_at_exit(block, symbol),
            ExistencePoint::Version(version) => {
                self.sccp.existence.get(&(symbol, version)).copied()
            }
        };
        fact.map_or(FactView::Pending, |fact| {
            FactView::Domain(DomainFact::Existence(fact))
        })
    }

    /// Whether this function's [`Self::dynamic_names`] barrier forbids any
    /// pass that *moves, folds, or deletes* a variable's value across other
    /// statements.
    ///
    /// A computed variable name (`set $name v`, `unset $n`, `[set $v]`)
    /// can create, destroy, or observe **any** variable in the frame, so no
    /// "sole reaching definition", "write-only chain", or "not referenced
    /// later" fact derived from spelled names is trustworthy anywhere in the
    /// function.  Consulted by the value-motion passes — O102 load
    /// forwarding, O104 / O130 chain folding, O119 multi-`set` packing, and
    /// O125 code sinking — which abstain for the whole function when it
    /// answers `true`, matching the abstention O109 / O126 elimination and
    /// SCCP's existence fold already apply.
    #[must_use]
    pub const fn dynamic_barrier_blocks_value_motion(&self) -> bool {
        !self.dynamic_names.is_clear() || self.cfg.callee_names.reads_by_value
    }

    /// Recover the absolute span of `span` (a span carried by this unit's
    /// `cfg`/`ssa`/`sccp`) by adding [`Self::base_offset`].  A no-op when the
    /// unit was built at its real position (`base_offset == 0`); the
    /// offset-aware seam for the memoised (offset-0) path.
    #[must_use]
    pub fn abs_span(&self, span: tcl_lexer::Span) -> tcl_lexer::Span {
        if self.base_offset == 0 || crate::carried::is_carried(span) {
            return span;
        }
        let s = (i64::from(span.start()) + self.base_offset).max(0);
        let e = (i64::from(span.end()) + self.base_offset).max(0);
        // `s`/`e` are clamped to `>= 0`; a value past `u32::MAX` is a degenerate
        // out-of-range offset, so saturate rather than wrap.
        let s = u32::try_from(s).unwrap_or(u32::MAX);
        let e = u32::try_from(e).unwrap_or(u32::MAX);
        tcl_lexer::Span::new(s, e)
    }

    /// Recover the absolute byte position of `pos` by adding
    /// [`Self::base_offset`] (see [`Self::abs_span`]).
    #[must_use]
    pub fn abs_pos(&self, pos: u32) -> u32 {
        if self.base_offset == 0 || crate::carried::is_carried_position(pos) {
            return pos;
        }
        // Clamped to `>= 0`; saturate a degenerate out-of-range offset.
        u32::try_from((i64::from(pos) + self.base_offset).max(0)).unwrap_or(u32::MAX)
    }

    /// The statement and word of this unit whose source range is `span`
    /// (absolute, as [`Self::abs_span`] gives it), when a call in a block
    /// the solver reached wrote it: the address
    /// [`crate::value_transfer::proven_word_value`] reads. A word is matched
    /// by its whole range or by its representative token's, `0` being the
    /// command's own.
    #[must_use]
    pub fn word_at(
        &self,
        span: tcl_lexer::Span,
    ) -> Option<(crate::value_transfer::StatementId, usize)> {
        let mut blocks: Vec<crate::cfg::BlockId> =
            self.sccp.executable_blocks.iter().copied().collect();
        blocks.sort_unstable();
        blocks.into_iter().find_map(|block| {
            let statements = &self.cfg.blocks.get(&block)?.statements;
            statements
                .iter()
                .enumerate()
                .find_map(|(index, statement)| {
                    let crate::ir::Statement::Call {
                        tokens: Some(tokens),
                        ..
                    } = statement
                    else {
                        return None;
                    };
                    if tokens.synthetic.is_some() {
                        return None;
                    }
                    let word = (0..tokens.argv.len().max(tokens.word_exprs.len())).find(|&at| {
                        tokens
                            .word_exprs
                            .get(at)
                            .is_some_and(|word| self.abs_span(word.source().span) == span)
                            || tokens
                                .argv
                                .get(at)
                                .is_some_and(|&token| self.abs_span(token) == span)
                    })?;
                    Some((crate::value_transfer::StatementId { block, index }, word))
                })
        })
    }

    /// Populate memory-SSA on demand in `context`. Returns `self` for
    /// chaining.
    #[must_use]
    pub fn with_memory_ssa(
        mut self,
        registry: &tcl_registry::CommandRegistry,
        context: Option<SemanticContext>,
    ) -> Self {
        self.memory_ssa = Some(build_memory_ssa(&self.ssa, registry, context));
        self
    }

    /// Attach semantic facts for a compilation unit's top-level script.
    ///
    /// The top-level script is modelled as evaluated in a fresh interpreter
    /// whose dispatch state is the registry baseline; every other unit kind
    /// runs after arbitrary interposed history and must use
    /// [`Self::with_semantic_analysis`] with an unknown-world entry contract.
    #[must_use]
    pub fn with_top_level_semantic_analysis(
        self,
        registry: &CommandRegistry,
        context: Option<SemanticContext>,
        script: &crate::ir::Script,
    ) -> Self {
        self.with_semantic_analysis(
            registry,
            context,
            Some(script),
            crate::dispatch_proof::DispatchEntryAssumption::PristineRegistryWorld,
        )
    }

    /// Attach source-faithful, target-neutral semantic facts under an
    /// explicitly resolved semantic context and dispatch entry contract.
    ///
    /// A missing source script remains an explicit unavailable state. A
    /// structured source shape outside the executable compatibility subset is
    /// retained as a typed decline, never converted into guessed facts.
    #[must_use]
    pub fn with_semantic_analysis(
        mut self,
        registry: &CommandRegistry,
        context: Option<SemanticContext>,
        script: Option<&crate::ir::Script>,
        entry_assumption: crate::dispatch_proof::DispatchEntryAssumption,
    ) -> Self {
        self.semantic_facts = script.map_or_else(
            || SemanticAnalysisBundle::unavailable(context),
            |script| {
                SemanticAnalysisBundle::build_for_interactive_analysis(
                    registry,
                    context,
                    script,
                    entry_assumption,
                )
            },
        );
        self
    }

    /// Re-run interprocedural taint propagation for this unit against `ia`,
    /// returning the taint lattice (it does **not** mutate `self.taints`).
    ///
    /// The taint lattice is keyed by SSA [`ValueKey`] (variable + version) and is
    /// **span-free**, so the result is offset-independent: an offset-0 baseline
    /// unit yields byte-identical taints to its rebased counterpart.  This is the
    /// property the salsa-native `taint_cascade` memo relies on — it propagates
    /// over the offset-0 baseline and installs the result into the rebased unit.
    #[must_use]
    pub fn interproc_taints(
        &self,
        registry: &CommandRegistry,
        ia: &InterproceduralAnalysis,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> HashMap<ValueKey, TaintLattice> {
        let instance_classes = instance_classes_for_function(&self.cfg, registry, Some(ia), true);
        propagate_taints(
            &TaintGraph::new(&self.cfg, &self.ssa, &self.sccp),
            registry,
            Some(&self.rendered_props),
            Some(ia),
            dialect,
            None,
            None,
            &instance_classes,
            None,
        )
    }
}

// Module-level compilation unit

/// A function unit's role in its containing compilation unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionUnitIdentity<'a> {
    /// The document's top-level script, independently of any procedure name.
    TopLevel,
    /// A named procedure in the interprocedural solve.
    Procedure(&'a str),
    /// A method or synthetic body, by the name of its unit.
    Other(&'a str),
}

/// Complete compilation artefacts for a source document.
///
/// Built once, consumed many times across the diagnostics cycle.
///
/// `PartialEq` enables the salsa-native [`compilation_unit`] query (in
/// `tcl-lsp-db`) to return `Arc<CompilationUnit>` — both diagnostics consumers
/// share one build per edit — using salsa's equality-backed memoisation, exactly
/// as `FunctionUnit` does for [`function_lattice`].
#[derive(Debug, Clone, PartialEq)]
pub struct CompilationUnit {
    /// Source text (kept so downstream passes that need raw
    /// lexing can re-scan ranges without reparsing).
    pub source: String,
    /// IR module produced by lowering.
    pub ir_module: IrModule,
    /// Module-level CFG.
    pub cfg_module: CfgModule,
    /// Whole-module command trust projected from the binding summary already
    /// prepared for CFG construction.
    pub command_mutations: crate::command_binding::ModuleCommandMutations,
    /// Top-level script analysis.
    pub top_level: FunctionUnit,
    /// Per-procedure analyses keyed by qualified name.
    pub procedures: HashMap<String, FunctionUnit>,
    /// `TclOO` method bodies lowered to per-method [`FunctionUnit`]s.
    /// Keyed by `{class_qname}::{method_name}`; empty for
    /// non-OO sources. Kept separate from [`Self::procedures`] so the
    /// per-proc diagnostic passes are unaffected — only the optimiser's
    /// O126 gate iterates these.
    pub methods: HashMap<String, FunctionUnit>,
    /// Synthetic *body units* — the bodies of `apply` lambdas and
    /// `namespace eval` blocks, lowered to [`FunctionUnit`]s so the
    /// static-analysis pipeline reaches inside them (see
    /// [`crate::ir::Module::body_units`]). The synthetic qualified name
    /// identifies the body within this map. The IR carries its execution
    /// namespace for command resolution. Analyses can visit these units
    /// through [`Self::body_function_units`].
    pub body_units: HashMap<String, FunctionUnit>,
    /// Interprocedural summary (optional — populated when the
    /// interprocedural pass has been run).
    pub interproc: Option<InterproceduralAnalysis>,
    /// Cross-event variable scope analysis (consumed by the IRULE4005
    /// emitter).  ``Some`` when at least one ``::when::*`` procedure is
    /// in [`Self::procedures`]; ``None`` for non-iRules sources or any
    /// source with no ``when`` blocks.
    pub connection_scope: Option<crate::connection_scope::ConnectionScope>,
    /// Who else can call this unit's procedures — the inputs the
    /// interprocedural constant seed was (or was not) allowed to trust.
    /// Surfaced by the compiler explorer's **Unit Scope** view; see
    /// [`crate::unit_scope`].
    pub caller_scope: UnitCallerScope,
    /// The document's own command declarations
    /// ([`UnitBuildOptions::declared_commands`]), owned so every pass that
    /// runs *after* the build — [`Self::with_interprocedural`] above all —
    /// asks the same surface the lowering did. Empty for a document that
    /// declares nothing.
    pub declared_commands: tcl_registry::model::DeclaredSurface,
    /// Each procedure's transfer summary: what a call to it does to its
    /// caller's places.
    pub transfers: crate::interprocedural::TransferSummaries,
    /// The iRules beside this one ([`UnitBuildOptions::other_irules`]).
    pub other_irules: crate::other_irules::OtherIrules,
    /// The encoding the user declared for the document
    /// ([`tcl_lexer::LexerConfig::declaring`]).
    pub source_encoding: Option<tcl_dialect::DeclaredEncoding>,
    /// This document as a rewrite has to read it ([`Self::for_rewrites`]),
    /// when it has a definition whose name is computed, a call that evaluates
    /// text or may name a variable in a computed word, or another command under
    /// the name of control flow.
    pub rewrite_unit: Option<RewriteUnit>,
}

/// A document with a definition whose name is computed, built again for the
/// rewrites. The definition may take over any command, so a rewrite has to
/// allow for every later call running code no analysis sees, which leaves
/// nothing for a report to say about the locals (#3568). So does each call of
/// a procedure that evaluates the text of an argument (#3667). A computed word
/// that a package's command may take for a variable's name (#3675) is that name
/// here only. A document that gives the name of control flow such as `if` to
/// another command is lowered again, so that no body reads it as the builtin's
/// (#3592).
///
/// The build waits until a rewrite asks for it.
#[derive(Debug, Clone)]
pub struct RewriteUnit {
    defer_top_level: bool,
    config: tcl_lexer::LexerConfig,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    external_call_sites: Option<crate::unit_scope::CallSiteEvidence>,
    /// What the document's own unit was put through the interprocedural pass
    /// with.
    interprocedural_dialect: Option<&'static tcl_dialect::DialectProfile>,
    unit: OnceLock<Box<CompilationUnit>>,
}

/// Whether the unit has been built yet is no part of the value.
impl PartialEq for RewriteUnit {
    fn eq(&self, other: &Self) -> bool {
        self.defer_top_level == other.defer_top_level
            && self.config == other.config
            && self.dialect == other.dialect
            && self.external_call_sites == other.external_call_sites
            && self.interprocedural_dialect == other.interprocedural_dialect
    }
}

impl RewriteUnit {
    fn new(options: UnitBuildOptions<'_>) -> Self {
        Self {
            defer_top_level: options.defer_top_level,
            config: options.config,
            dialect: options.dialect,
            external_call_sites: options.external_call_sites.cloned(),
            interprocedural_dialect: None,
            unit: OnceLock::new(),
        }
    }

    /// This, for a unit that has now been through the interprocedural pass.
    fn with_interprocedural(self, dialect: Option<&'static tcl_dialect::DialectProfile>) -> Self {
        Self {
            interprocedural_dialect: dialect,
            unit: OnceLock::new(),
            ..self
        }
    }

    fn build(&self, of: &CompilationUnit, registry: &CommandRegistry) -> CompilationUnit {
        let options = UnitBuildOptions {
            registry,
            defer_top_level: self.defer_top_level,
            config: self.config,
            dialect: self.dialect,
            external_call_sites: self.external_call_sites.as_ref(),
            // Lowering has already read them.
            source_binding_files: None,
            declared_commands: Some(&of.declared_commands),
            other_irules: Some(&of.other_irules),
        };
        let mut ir_module = match of.ir_module.structure_names {
            crate::ir::StructureNames::Builtin => of.ir_module.clone(),
            crate::ir::StructureNames::Rebound | crate::ir::StructureNames::Computed => {
                let mut module =
                    lower_module_with(&of.source, options, lowerer_for(options).for_rewrites());
                module.source_binding_files = of.ir_module.source_binding_files.clone();
                module
            }
        };
        ir_module.computed_definitions = crate::ir::ComputedDefinitions::MayReplaceAny;
        let module_cfg = build_module_cfg(&ir_module, options);
        let unit = CompilationUnit::build_lowered(
            (&of.source, Consumers::All),
            ir_module,
            module_cfg,
            options,
            None,
        );
        if of.interproc.is_some() {
            unit.with_interprocedural(registry, self.interprocedural_dialect)
        } else {
            unit
        }
    }
}

/// The unit-scope facts a build resolved, kept on the finished
/// [`CompilationUnit`] so the explorer — and anyone debugging a missing or
/// unexpected fold — can see exactly why the interprocedural seed fired or
/// declined.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnitCallerScope {
    /// Registry-declared unit boundaries this file crosses
    /// ([`crate::unit_scope::scan_unit_linkage`]).
    pub linkage: tcl_registry::Traits,
    /// Whether the host supplied a cross-file view
    /// ([`UnitBuildOptions::external_call_sites`]).
    pub has_cross_file_evidence: bool,
    /// The merged (in-unit + cross-file) call-site evidence the seed read.
    pub call_sites: crate::unit_scope::CallSiteEvidence,
    /// The seed each procedure was actually built under, keyed by qualified
    /// name and encoded as the same sorted `(param, version, literal)`
    /// triples the lattice memo key interns.  Only procedures that received
    /// a seed appear.  Sorted so the explorer's rendering is deterministic.
    pub param_constants_by_proc: BTreeMap<String, Vec<(String, u32, String)>>,
    /// Narrow declared-procedure identity trust projected from the prepared
    /// command-binding summary. Unlike the unit's `command_mutations`, this
    /// excludes transitive opacity introduced by an unresolved/autoloaded
    /// command in a retained body. Consumers must combine it with an exact
    /// flow-sensitive call-site binding.
    pub(crate) proc_binding_trust: crate::command_binding::ProcBindingTrustProjection,
}

/// Whole-module facts every per-function build in a [`CompilationUnit`] build
/// consumes, gathered once.
struct ModuleWideFacts {
    /// Fully-qualified names of every class defined in the unit.
    known_class_set: HashSet<String>,
    /// [`Self::known_class_set`], sorted — the form each `LatticeRequest`
    /// carries into its memo key, so a class-set change invalidates the
    /// per-procedure lattices.
    known_classes: Vec<String>,
    /// Every name any procedure/method declares via `global NAME`.
    top_level_extra_escaping: HashSet<String>,
    /// [`crate::ir::Module::traced_variables`] as a sorted `Vec` (a `BTreeSet`
    /// iterates in order), mirroring `known_classes`.
    traced_variable_names: Vec<String>,
}

impl ModuleWideFacts {
    fn collect(source: &str, ir_module: &IrModule, registry: &CommandRegistry) -> Self {
        // Classes come from the signature scanner so this build and the
        // incremental/db build derive an identical set (⇒ identical
        // OBJECT-constructor typing on both paths).
        let known_class_set = collect_known_classes(source, registry);
        let mut known_classes: Vec<String> = known_class_set.iter().cloned().collect();
        known_classes.sort_unstable();
        Self {
            known_class_set,
            known_classes,
            // A top-level bare name already lives in the global frame, so a
            // call to a procedure that declares it `global` can reassign it
            // mid-run even though the top-level body never says `global`
            // itself. See `crate::var_observability::scan_module_global_names`.
            top_level_extra_escaping: crate::var_observability::scan_module_global_names(
                ir_module, registry,
            ),
            traced_variable_names: ir_module.traced_variables.iter().cloned().collect(),
        }
    }
}

/// Lower `source` to IR and run the module-level pre-CFG passes, the first
/// step of a [`CompilationUnit`] build, shared by every entry point.
fn lower_module(
    source: &str,
    options: UnitBuildOptions<'_>,
    body_cache: Option<&BodyLoweringCache<'_>>,
) -> IrModule {
    let lowerer = lowerer_for(options);
    let lowerer = match body_cache {
        Some(cache) => lowerer.with_body_cache(cache),
        None => lowerer,
    };
    lower_module_with(source, options, lowerer)
}

/// One lowerer shape for every path, so the document's own declarations
/// (`UnitBuildOptions::declared_commands`) reach the memoised body-cache build
/// and the plain one identically.
fn lowerer_for(options: UnitBuildOptions<'_>) -> crate::lowering::Lowerer<'_> {
    crate::lowering::Lowerer::with_config(options.registry, options.config)
        .with_dialect(options.dialect)
        .with_declared_commands(options.declared_commands)
}

fn lower_module_with(
    source: &str,
    options: UnitBuildOptions<'_>,
    lowerer: crate::lowering::Lowerer<'_>,
) -> IrModule {
    let registry = options.registry;
    let mut ir_module = crate::lowering::lower_to_ir_with(lowerer, source);
    if let Some(files) = options.source_binding_files {
        ir_module.source_binding_files = std::sync::Arc::new(files.clone());
    }
    // Specialise Option-shape factories before any other
    // module-level passes so the synthesised child procs
    // appear in module.procedures for the inline_uplevel pass
    // and CFG construction.
    crate::specialise_factories::specialise_factories(&mut ir_module, registry);
    // Run the inline_uplevel pass before CFG construction so
    // every passthrough callsite is replaced with a Statement::Block
    // that splices the body inline.
    crate::inline_uplevel::inline_uplevel_passthrough(&mut ir_module, registry);
    ir_module
}

/// A module's CFG, the global writes [`enrich_instance_taint_cfg`] found, and
/// the context the CFG was built under.
///
/// [`enrich_instance_taint_cfg`]: crate::interprocedural::enrich_instance_taint_cfg
type ModuleCfg = (
    CfgModule,
    HashMap<String, HashSet<String>>,
    PreparedCfgContext,
);

fn build_module_cfg(ir_module: &IrModule, options: UnitBuildOptions<'_>) -> ModuleCfg {
    let registry = options.registry;
    let cfg_context = prepare_cfg_context_bundle(ir_module, registry);
    let mut cfg_module = build_cfg_with_registry_and_context(
        ir_module,
        options.defer_top_level,
        registry,
        &cfg_context,
        options.config,
    );
    let tainted_global_writes =
        crate::interprocedural::enrich_instance_taint_cfg(ir_module, &mut cfg_module, registry);
    (cfg_module, tainted_global_writes, cfg_context)
}

/// Resolve everything the interprocedural constant seed needs to know about
/// *who can call this unit's procedures* (see [`crate::unit_scope`]):
/// the merged call-site evidence, the registry-declared unit boundaries the
/// file crosses, and the extra caller CFGs reused by later method/body builds.
fn resolve_unit_scope(
    ir_module: &IrModule,
    cfg_module: &CfgModule,
    cfg_context: Option<&PreparedCfgContext>,
    options: UnitBuildOptions<'_>,
    (command_mutations, known_class_set): (
        &crate::command_binding::ModuleCommandMutations,
        &HashSet<String>,
    ),
) -> (
    crate::unit_scope::CallSiteEvidence,
    tcl_registry::Traits,
    Vec<crate::unit_scope::ExtraCallSiteScanContext>,
) {
    let registry = options.registry;
    // #2607: which receiver-selected method bodies provably resolve every
    // relative command head as `::` does, so they get the deep pipeline.
    let receiver_frames = crate::receiver_frame::ReceiverFrameProof::new(
        ir_module,
        registry,
        command_mutations,
        known_class_set,
    );
    // Bare CFGs for every TclOO method and synthetic body unit (`apply`
    // lambda, `namespace eval` body) — the call-site scan must walk these as
    // *callers* too, even though neither is itself seeded with
    // `param_constants` (`build_method_units`/`build_body_units` always pass
    // `None`): a call from inside one of these bodies to an ordinary user proc
    // is a real call site whose argument can vary between call sites, exactly
    // like a bare top-level/proc-body call.
    let extra_callers = build_extra_call_site_scan_contexts(
        ir_module,
        cfg_context,
        registry,
        options.config,
        Some(&receiver_frames),
    );
    // Collect call-site literal arg values per user proc so each callee's SCCP
    // can fold a param every caller passes the same literal for
    // (interprocedural constant propagation).
    let mut call_sites = collect_call_site_constants(
        cfg_module,
        &extra_callers,
        ir_module,
        registry,
        options.declared_commands,
        options
            .dialect
            .unwrap_or_else(tcl_dialect::DialectProfile::plain_tcl),
    );
    // Fold in the call sites a host with a cross-file view supplied — callers
    // in *other* files, which this single-source unit can never see for itself
    // Merging is monotone: extra evidence can retract a fold,
    // never manufacture one.
    if let Some(external) = options.external_call_sites {
        call_sites.merge_from(external);
    }
    // Which registry-declared unit boundaries this file crosses, derived from
    // the registry rather than a hardcoded `package provide` check.
    let linkage = crate::unit_scope::scan_unit_linkage(ir_module, registry, options.dialect);
    (call_sites, linkage, extra_callers)
}

/// Derive both whole-module command-trust views from the command lattice that
/// CFG preparation already closed, with the builtins the document declares for
/// itself held untrusted. This is the single compilation-unit seam; consumers
/// never rebuild or reinterpret the binding analysis independently.
fn prepared_command_trust(
    ir_module: &IrModule,
    options: UnitBuildOptions<'_>,
    prepared: &PreparedCfgContext,
) -> (
    crate::command_binding::ModuleCommandMutations,
    crate::command_binding::ProcBindingTrustProjection,
) {
    let (bindings, registry) = (&prepared.context.3, options.registry);
    (
        crate::command_binding::scan_module_command_mutations_with_bindings(
            ir_module,
            registry,
            bindings,
            prepared.alias_trace,
        )
        .with_document_declarations(tcl_registry::model::DocumentCommandSurface::new(
            registry,
            options.declared_commands,
        )),
        bindings.proc_binding_trust_projection(),
    )
}

/// The semantic context a unit's executable IR is resolved under: the
/// environment the build's already-resolved profile names. `None` — the build
/// named no dialect — carries no environment, and the semantic bundle records
/// its `ContextUnavailable` decline rather than inventing one.
///
/// Keyed on the environment, not on a name→`SpecSurface` projection: parsing
/// the profile's own name selects a single bit, which answers `None` (no
/// executable facts at all) for every environment such an ingress cannot
/// resolve — the lenient `tcl` sink and the six EDA shells — and a bare
/// vendor surface for the composite environments. The context's authoring
/// point is the environment's real one, the same one the deep-analysis and
/// Explorer paths pass, so the interactive path sees the same registry rather
/// than a narrower one. It is `pub` so `tcl-lsp-db`'s per-item unit build
/// reads the **same** projection instead of resolving the environment itself.
#[must_use]
pub fn semantic_context(
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Option<SemanticContext> {
    dialect.map(SemanticContext::for_profile)
}

/// Module-wide, read-only inputs the non-procedure body builds
/// ([`CompilationUnit::build_method_units`] and
/// [`CompilationUnit::build_body_units`]) share. Bundled so each builder
/// takes three parameters rather than eight.
#[derive(Clone, Copy)]
struct BodyUnitContext<'a> {
    consumers: Consumers,
    registry: &'a CommandRegistry,
    known_class_set: &'a HashSet<String>,
    trace_facts: ModuleTraceFacts<'a>,
    /// Whole-module command-mutation trust — see
    /// [`FunctionBuildInputs::command_trust`].
    command_trust: &'a crate::command_binding::ModuleCommandMutations,
    semantic_context: Option<SemanticContext>,
    config: tcl_lexer::LexerConfig,
}

/// Module-wide, read-only inputs [`build_procedure_units`] shares across
/// every procedure in the loop.  Grouped into one struct so the extracted
/// helper takes two parameters instead of a dozen.
struct ProcedureBuildContext<'a> {
    consumers: Consumers,
    ir_module: &'a IrModule,
    cfg_module: &'a CfgModule,
    cfg_context: Option<&'a CfgContext>,
    registry: &'a CommandRegistry,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    /// Merged in-unit + cross-file call-site evidence
    /// ([`crate::unit_scope::CallSiteEvidence`]).
    call_sites: &'a crate::unit_scope::CallSiteEvidence,
    /// Who else can call these procedures
    /// ([`crate::unit_scope::UnitCallerView`]).
    caller_view: &'a crate::unit_scope::UnitCallerView<'a>,
    known_class_set: &'a HashSet<String>,
    known_classes: &'a [String],
    traced_variable_names: &'a [String],
    trace_facts: ModuleTraceFacts<'a>,
    /// The module's analysis context key, shared by every procedure. Its
    /// [`crate::command_binding::CommandTrustSnapshot`] is the module's
    /// command trust, which every procedure's lattice — memoised or not —
    /// folds under (see
    /// [`FunctionUnit::build_with_param_constants_and_classes_under`]).
    analysis_context: &'a crate::value_transfer::AnalysisContextKey,
    /// The module's command-mutation scan the context's snapshot was taken
    /// from: the trust a fresh procedure build folds under.
    command_trust: &'a crate::command_binding::ModuleCommandMutations,
    /// Procedures whose CFG has module-derived instance-option writes. Their
    /// annotated CFG cannot be reconstructed from the body-only lattice memo.
    tainted_global_writes: &'a HashMap<String, HashSet<String>>,
    /// The module's procedures, which a lattice reading another procedure —
    /// a parameter default, a callee's transfer summary — reads. The memo
    /// keys on one procedure's body, so a lattice that read them is built
    /// here instead ([`crate::sccp::SccpResult::reads_module`]).
    procedures: Option<&'a crate::interprocedural::ModuleProcedures<'a>>,
}

impl<'a> ProcedureBuildContext<'a> {
    /// The inputs of the bodies that are no procedures.
    const fn of_body_units(
        &self,
        semantic_context: Option<SemanticContext>,
        config: tcl_lexer::LexerConfig,
    ) -> BodyUnitContext<'a> {
        BodyUnitContext {
            consumers: self.consumers,
            registry: self.registry,
            known_class_set: self.known_class_set,
            trace_facts: self.trace_facts,
            command_trust: self.command_trust,
            semantic_context,
            config,
        }
    }
}

impl<'a> ProcedureBuildContext<'a> {
    /// The whole-module facts every procedure of the module builds under.
    fn module_facts(&self) -> ModuleAnalysisFacts<'a> {
        ModuleAnalysisFacts {
            trace: self.trace_facts,
            analysis_context: self.analysis_context,
            command_trust: self.command_trust,
        }
    }
}

/// The module's procedures with their transfer summaries
/// ([`crate::interprocedural::ModuleProcedures`]), over the unit's lowering,
/// its prepared frame and global-write facts, and its command trust.
fn module_procedures<'a>(
    (ir_module, cfg_module, prepared): (&'a IrModule, &'a CfgModule, &'a PreparedCfgContext),
    (mutations, projection): (
        &'a crate::command_binding::ModuleCommandMutations,
        &'a crate::command_binding::ProcBindingTrustProjection,
    ),
    analysis_context: &'a crate::value_transfer::AnalysisContextKey,
    (registry, config): (&'a CommandRegistry, tcl_lexer::LexerConfig),
) -> crate::interprocedural::ModuleProcedures<'a> {
    crate::interprocedural::ModuleProcedures::new(crate::interprocedural::ModuleInputs {
        ir: ir_module,
        cfg: cfg_module,
        frames: &prepared.context.0,
        outer_writes: &prepared.context.2,
        registry,
        mutations,
        projection,
        trace: ModuleTraceFacts::of(ir_module),
        config,
        analysis_context,
    })
}

/// Complexity guard (block-count or body-byte half): whether to skip both the
/// memo and the deep analysis. A flat generated proc is block-light yet
/// byte-huge, so the byte test is what catches it.
fn is_oversized(proc: Option<&crate::ir::Procedure>, cfg: &CfgFunction) -> bool {
    let body_bytes = proc.map_or(0usize, |p| {
        p.span.end().saturating_sub(p.span.start()) as usize
    });
    body_bytes > crate::ssa::DEEP_ANALYSIS_BODY_BYTES || crate::ssa::is_complexity_guarded(cfg)
}

/// Build one [`FunctionUnit`] per procedure: seed its SCCP with the
/// caller-uniform literals [`crate::unit_scope`] proved, route the build
/// through the per-procedure lattice memo when one is available, and skip
/// both for an oversized body.
fn build_procedure_units(
    ctx: &ProcedureBuildContext<'_>,
    mut cache: Option<&mut ProcLatticeCache<'_>>,
    config: tcl_lexer::LexerConfig,
) -> BuiltProcedureUnits {
    // Procedure memo bodies are relocated to offset zero. Preserve the exact
    // lexical policy while stripping only source-coordinate bookkeeping so a
    // moved but unchanged body keeps the same cache identity.
    let memo_config = config.nested().normalized();
    let mut procedures: HashMap<String, FunctionUnit> = HashMap::new();
    let mut param_constants_by_proc: BTreeMap<String, Vec<(String, u32, String)>> = BTreeMap::new();
    for (qname, cfg) in &ctx.cfg_module.procedures {
        let params = ctx
            .ir_module
            .procedures
            .get(qname)
            .map_or(&[][..], |p| p.params.as_slice());
        let param_constants =
            params_constants_from_call_sites(params, ctx.call_sites, qname, ctx.caller_view);
        let proc = ctx.ir_module.procedures.get(qname);
        if is_oversized(proc, cfg) {
            procedures.insert(
                qname.clone(),
                FunctionUnit::trivial_guarded(qname, cfg.clone()),
            );
            continue;
        }
        let body_offset = proc.map_or(0, |p| p.span.start());
        // Encode the interprocedural seeds into the hashable form the memo
        // key carries.  The interproc `param_constants` are folded *into*
        // the key (not a fresh-build escape hatch as before), so a procedure
        // with caller-uniform literals still engages the memo — its key
        // simply also distinguishes the seeds, so it rebuilds iff a caller's
        // literal at that position changes.  `None` means a seed shape we
        // can't intern (defensive; the current producer only emits string
        // consts) → build fresh.
        let encoded_pc = encode_param_constants(param_constants.as_ref());
        // Keep the seed for the explorer's interprocedural view: it is the
        // one fact that explains why a condition on a parameter folded —
        // and, by its absence, that an indirect or cross-file call site
        // withdrew it.  The non-empty filter keeps the map to procedures
        // that were actually seeded.
        if let Some(encoded) = encoded_pc.as_ref().filter(|e| !e.is_empty()) {
            param_constants_by_proc.insert(qname.clone(), encoded.clone());
        }
        // Route through the memo only when (a) a cache is present, (b) the
        // procedure has a real body, (c) the module context is available,
        // and (d) the seeds encode into the hashable key form.
        let has_instance_global_writes = ctx
            .tainted_global_writes
            .get(qname)
            .is_some_and(|writes| !writes.is_empty());
        // The memo key (`LatticeRequest`) carries the module's analysis
        // context, whose command-trust snapshot is the whole-module
        // command-mutation scan — the only place a namespace-local
        // `proc llength …` shadow is visible — and the memoised build folds
        // under that snapshot. A module whose trust differs is a different
        // key, so the memo stays on for it (#2164).
        let memoised = match (
            cache.as_mut(),
            proc,
            ctx.cfg_context,
            encoded_pc,
            has_instance_global_writes,
        ) {
            (
                Some(memo),
                Some(proc),
                Some((upvar_procs, proc_params, global_write_procs, command_bindings)),
                Some(encoded_pc),
                false,
            ) => {
                // Normalise the body to offset 0 so a shifted-but-unchanged
                // procedure produces an identical request (memo hit).
                let mut body = proc.body.clone();
                crate::lattice_rebase::rebase_script(&mut body, -i64::from(body_offset));
                let mut fu = memo(&LatticeRequest {
                    qname,
                    execution_namespace: &proc.execution_namespace,
                    body: &body,
                    params,
                    upvar_procs,
                    proc_params,
                    global_write_procs,
                    command_bindings,
                    lexer_config: memo_config,
                    dialect: ctx.dialect,
                    plain_command_dispatch: ctx.ir_module.plain_command_dispatch,
                    param_constants: &encoded_pc,
                    known_classes: ctx.known_classes,
                    traced_variables: ctx.traced_variable_names,
                    analysis_context: ctx.analysis_context,
                    has_dynamic_variable_trace: ctx.ir_module.has_dynamic_variable_trace,
                });
                // Rebase the offset-0 memo result to the procedure's real
                // position so every consumer sees **absolute** spans without
                // needing offset-awareness — robust against new/upstream
                // diagnostic & optimiser passes that read `fu.cfg` spans
                // directly (`base_offset` stays 0; `abs_span` is identity).
                crate::lattice_rebase::rebase_function_unit(&mut fu, i64::from(body_offset));
                // The memo has no module procedure solver. Attach the proof
                // from the current source replay for downstream consumers.
                fu.cfg.procedure_calls = std::sync::Arc::clone(&cfg.procedure_calls);
                fu.cfg.observed_procedure_calls =
                    std::sync::Arc::clone(&cfg.observed_procedure_calls);
                // Source-order entry states can change this procedure's CFG
                // without changing the closed module state in the memo key.
                // Reuse only a unit built under the exact current CFG; the
                // ordinary fresh path carries any missing timeline effects.
                // A lattice that read another procedure of the module rests
                // on more than its key, so the fresh path rebuilds it with
                // the module's procedures in hand.
                (fu.cfg == *cfg && !fu.sccp.reads_module).then_some(fu)
            }
            _ => None,
        };
        let mut fu = memoised.unwrap_or_else(|| {
            FunctionUnit::build_procedure_in_module(
                qname,
                cfg.clone(),
                (params, param_constants.as_ref()),
                UnitDialect {
                    registry: ctx.registry,
                    config,
                },
                ctx.known_class_set,
                ctx.module_facts(),
                ctx.procedures,
            )
        });
        // A memoised unit carries an offset-0 executable sidecar. Rebuild the
        // source-bearing portion after the normal CFG/SSA rebase so retained
        // word and provenance spans match this procedure's real source
        // position. Structural node identities and registry facts remain
        // position-independent; only source coordinates are refreshed.
        // Procedure bodies run only after arbitrary interposed top-level and
        // cross-file history, so their dispatch proofs start from an unknown
        // world until a workspace-aware entry contract exists.
        fu = fu.with_semantic_analysis(
            ctx.registry,
            semantic_context(ctx.dialect),
            proc.and_then(|procedure| ctx.consumers.facts_of(&procedure.body)),
            crate::dispatch_proof::DispatchEntryAssumption::UnknownWorld,
        );
        procedures.insert(qname.clone(), fu);
    }
    BuiltProcedureUnits {
        procedures,
        param_constants_by_proc,
    }
}

/// [`build_procedure_units`]'s two outputs: the units themselves, and the
/// interprocedural seed each was built under (explorer provenance only —
/// the pipeline consumes the seed where it is produced).
struct BuiltProcedureUnits {
    procedures: HashMap<String, FunctionUnit>,
    param_constants_by_proc: BTreeMap<String, Vec<(String, u32, String)>>,
}

/// The passes a unit is built for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Consumers {
    All,
    /// The interprocedural taint solve and its checks, which read neither the
    /// semantic facts nor the taints of a function on its own.
    Taint,
}

impl Consumers {
    /// `script`, where one reads the semantic facts drawn from it.
    fn facts_of(self, script: &crate::ir::Script) -> Option<&crate::ir::Script> {
        (self == Self::All).then_some(script)
    }
}

impl CompilationUnit {
    /// Whether this unit, built without a host's cross-file view, would seed
    /// a procedure from its callers once a host says no other file calls in.
    ///
    /// A host that published diagnostics from such a unit asks this before it
    /// analyses the document again: `false` means an empty view changes
    /// nothing.
    #[must_use]
    pub fn host_view_would_seed(&self) -> bool {
        let scope = &self.caller_scope;
        let view = crate::unit_scope::UnitCallerView {
            linkage: scope.linkage,
            has_cross_file_evidence: true,
            proc_binding_trust: &scope.proc_binding_trust,
        };
        !scope.has_cross_file_evidence
            && self.ir_module.procedures.iter().any(|(qname, proc)| {
                params_constants_from_call_sites(&proc.params, &scope.call_sites, qname, &view)
                    .is_some()
            })
    }

    /// Build a [`CompilationUnit`] by running the pipeline
    /// end-to-end: `lower_to_ir` → `build_cfg` → per-function
    /// SSA / def-use / SCCP.
    ///
    /// `defer_top_level = false` gives analyses the fully-inlined
    /// CFG; passing `true` matches the codegen behaviour where
    /// top-level `foreach` / `catch` / `try` are compiled as
    /// opaque calls.
    ///
    /// **Dialect-blind**: lowers with the default (Tcl-8.5+) lexer config and
    /// an empty [`UnitBuildOptions::dialect`], so word tokenisation, the
    /// expression grammar, and the fold policy are all plain Tcl.  Use it only
    /// where the document genuinely has no dialect (tests, dialect-agnostic
    /// helpers); a caller that knows the dialect must use
    /// [`Self::build_for_dialect`], or an iRules word operator will neither
    /// fold nor draw a constant-condition diagnostic.
    #[must_use]
    pub fn build_for(source: &str, registry: &CommandRegistry, defer_top_level: bool) -> Self {
        Self::build_for_with_config(
            source,
            registry,
            defer_top_level,
            // dialect-drift-ok: `build_for` is a test-only entry point —
            // every production build goes through `build_for_with_config` /
            // `build_for_profile` / `build_for_dialect` with the document's
            // own config; the workspace's test fixtures spell the plain-Tcl
            // default this way.
            tcl_lexer::LexerConfig::default(),
        )
    }

    /// Like [`Self::build_for`] but lowers with an explicit dialect
    /// [`tcl_lexer::LexerConfig`] so `{*}` / `}{` tokenisation follows the
    /// document's dialect.
    ///
    /// The *analysis* dialect is still empty — this only fixes word
    /// tokenisation.  Prefer [`Self::build_for_dialect`], which derives the
    /// same config from the dialect name and additionally gives the lowering
    /// and the lattice pipeline that dialect's expression grammar and fold
    /// policy.
    #[must_use]
    pub fn build_for_with_config(
        source: &str,
        registry: &CommandRegistry,
        defer_top_level: bool,
        config: tcl_lexer::LexerConfig,
    ) -> Self {
        Self::build_with(
            source,
            UnitBuildOptions {
                registry,
                defer_top_level,
                config,
                dialect: None,
                external_call_sites: None,
                source_binding_files: None,
                declared_commands: None,
                other_irules: None,
            },
            None,
            None,
        )
    }

    /// Compatibility entry point for a host which has not yet resolved its
    /// dialect name. New compiler-facing callers should resolve at their
    /// boundary and use [`Self::build_for_profile`].
    ///
    /// Derives the lexer config from `dialect`
    /// ([`tcl_lexer::LexerConfig::for_dialect`]) *and* records the dialect in
    /// [`UnitBuildOptions::dialect`], so all three dialect-sensitive layers
    /// agree: word tokenisation, the expression grammar the lowering parses
    /// conditions with, and the fold policy the lattice pipeline runs under.
    /// Pass `""` for plain Tcl.
    ///
    /// `registry` must be the registry for the same dialect
    /// ([`tcl_registry::registry_for_dialect`]).
    #[must_use]
    pub fn build_for_dialect(
        source: &str,
        registry: &CommandRegistry,
        defer_top_level: bool,
        dialect: &str,
    ) -> Self {
        // One environment resolution (centralisation R-a); the unit
        // profile is derived from the resolved canonical id — the `tk`
        // environment keeps its typed additive ingress profile (the old
        // `resolve_known` promotion), everything else its same-named
        // catalogue profile, unknown names the permissive fallback.
        let effective_dialect =
            crate::environment_ingress::resolve_environment(dialect).unit_profile();
        Self::build_with(
            source,
            UnitBuildOptions {
                registry,
                defer_top_level,
                config: tcl_lexer::LexerConfig::from_grammar(effective_dialect.grammar),
                dialect: Some(effective_dialect),
                external_call_sites: None,
                source_binding_files: None,
                declared_commands: None,
                other_irules: None,
            },
            None,
            None,
        )
    }

    /// Build for an already-resolved dialect profile.
    ///
    /// Keeping the profile through this boundary prevents an alias spelling
    /// from selecting a lexer configuration different from the lowering and
    /// analysis facts. The string compatibility wrapper above resolves once
    /// and delegates here.
    #[must_use]
    pub fn build_for_profile(
        source: &str,
        registry: &CommandRegistry,
        defer_top_level: bool,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> Self {
        Self::build_with(
            source,
            UnitBuildOptions {
                registry,
                defer_top_level,
                config: tcl_lexer::LexerConfig::from_grammar(profile.grammar),
                // Carry the caller's profile through unchanged. Round-tripping
                // it through `by_name` is *not* identity: `tk` is an additive
                // command surface with no catalogue entry of its own, so
                // `by_name("tk")` sinks to plain Tcl and the unit would lose
                // both the `tk` spelling and the TK semantic bit. See
                // `build_for_profile_retains_the_tk_set_only_bit`.
                dialect: Some(profile),
                external_call_sites: None,
                source_binding_files: None,
                declared_commands: None,
                other_irules: None,
            },
            None,
            None,
        )
    }

    /// Build under an explicit [`UnitBuildOptions`] — the entry point a host
    /// with a cross-file view uses to supply
    /// [`UnitBuildOptions::external_call_sites`].
    #[must_use]
    pub fn build_with_options(source: &str, options: UnitBuildOptions<'_>) -> Self {
        Self::build_with(source, options, None, None)
    }

    /// Build `source` as the whole program: an empty cross-file view is a
    /// host's claim that it enumerated every file and none calls in, so the
    /// file's own calls seed its parameters, which a unit on its own never
    /// does (#2134).
    #[cfg(test)]
    pub(crate) fn build_closed_world(
        source: &str,
        registry: &CommandRegistry,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> Self {
        Self::build_with_options(
            source,
            UnitBuildOptions {
                registry,
                defer_top_level: false,
                config: tcl_lexer::LexerConfig::for_profile(dialect),
                dialect,
                external_call_sites: Some(&crate::unit_scope::CallSiteEvidence::default()),
                source_binding_files: None,
                declared_commands: None,
                other_irules: None,
            },
        )
    }

    /// Like [`Self::build_for_with_config`] but routes each procedure's
    /// per-function lattice build through `cache`, a salsa-native memo (see
    /// [`ProcLatticeCache`] / [`LatticeRequest`]).
    ///
    /// Each procedure's body is normalised to offset 0 and handed to `cache`,
    /// which returns the (possibly memoised) offset-0 [`FunctionUnit`]; the
    /// builder then rebases it to the procedure's real position.  A
    /// shifted-but-unchanged body produces an identical request, so it is a
    /// memo hit (and reused, rebased).  The result is byte-identical to
    /// [`Self::build_for_with_config`]; only the redundant SSA/SCCP/type/
    /// rendered recompute for an unchanged procedure body is skipped.
    /// Interprocedural `param_constants` (caller-uniform-literal SCCP seeds) are
    /// folded into the memo key, so a procedure with them still memoises (it
    /// rebuilds only when a caller's literal at that position changes).  The top
    /// level and methods are always built fresh (no stable offset-0 key); the
    /// cross-function interproc taint re-run still runs over the whole unit in
    /// [`Self::with_interprocedural`].
    pub fn build_for_memoized(
        source: &str,
        options: UnitBuildOptions<'_>,
        cache: &mut ProcLatticeCache<'_>,
    ) -> Self {
        Self::build_with(source, options, Some(cache), None)
    }

    /// Like [`Self::build_for_memoized`] but also threads a memoised per-procedure
    /// **body-lowering** callback into the lowering phase,
    /// so an unchanged top-level proc's body IR is reused across edits.  The caller
    /// installs it only for context-free files (see [`crate::lowering::Lowerer`]'s
    /// `body_cache`); byte-identity is guarded by the corpus differential gates.
    pub fn build_for_memoized_with_body_cache(
        source: &str,
        options: UnitBuildOptions<'_>,
        cache: &mut ProcLatticeCache<'_>,
        body_cache: &BodyLoweringCache<'_>,
    ) -> Self {
        Self::build_with(source, options, Some(cache), Some(body_cache))
    }

    /// Each function that holds one of the sorted offsets `wanted`, solved with
    /// a callback of unknown writes taken to run only where a command may run
    /// one ([`crate::deferred_writes::CallbackPoints`]). The module-wide
    /// lattices drop every variable for such a callback. Empty when the module
    /// stores none, or traces a variable or a command, whose callback any use
    /// of it runs.
    pub(crate) fn units_between_callbacks(
        &self,
        registry: &CommandRegistry,
        config: tcl_lexer::LexerConfig,
        wanted: &[u32],
    ) -> Vec<FunctionUnit> {
        let writes = &self.ir_module.deferred_writes;
        if !writes.any
            || self.ir_module.has_dynamic_variable_trace
            || !self.ir_module.traced_variables.is_empty()
            || self.ir_module.has_dynamic_trace
            || !self.ir_module.traced_commands.is_empty()
        {
            return Vec::new();
        }
        let known_writes = crate::ir::DeferredWrites {
            any: false,
            ..writes.clone()
        };
        let trace_facts = ModuleTraceFacts {
            deferred_writes: &known_writes,
            ..ModuleTraceFacts::of(&self.ir_module)
        };
        let marked = |unit: &FunctionUnit, from: u32| {
            unit.holds_any(wanted).then(|| {
                let mut cfg = unit.cfg.clone();
                crate::deferred_writes::CallbackPoints {
                    registry,
                    mutations: &self.command_mutations,
                    from,
                }
                .mark(&mut cfg);
                cfg
            })
        };
        let facts = ModuleWideFacts::collect(&self.source, &self.ir_module, registry);
        let dialect = UnitDialect { registry, config };
        let from = crate::deferred_writes::first_unread_callback(&self.ir_module, registry);
        let mut units: Vec<FunctionUnit> = Vec::new();
        units.extend(marked(&self.top_level, from.unwrap_or(0)).map(|cfg| {
            FunctionUnit::build_top_level(
                cfg,
                registry,
                (&facts.known_class_set, &facts.top_level_extra_escaping),
                trace_facts,
                (config, Consumers::All),
                &self.command_mutations,
                None,
            )
        }));
        let functions = (self.procedures.iter())
            .map(|unit| (unit, self.ir_module.procedures.get(unit.0)))
            .chain(
                (self.body_units.iter()).map(|unit| (unit, self.ir_module.body_units.get(unit.0))),
            );
        for ((name, unit), definition) in functions {
            let (Some(definition), Some(cfg)) = (definition, marked(unit, 0)) else {
                continue;
            };
            let mut built = FunctionUnit::build_full(
                name.clone(),
                cfg,
                FunctionBuildInputs {
                    consumers: Consumers::All,
                    config,
                    params: &definition.params,
                    registry,
                    param_constants: None,
                    known_classes: &facts.known_class_set,
                    extra_global_escaping: &HashSet::new(),
                    trace_facts,
                    analysis_context: None,
                    command_trust: &self.command_mutations,
                    object_state: None,
                    initial_global: false,
                    procedures: None,
                },
            );
            built.base_offset = unit.base_offset;
            units.push(built);
        }
        for (name, unit) in &self.methods {
            let (Some(method), Some(cfg)) = (self.ir_module.methods.get(name), marked(unit, 0))
            else {
                continue;
            };
            let mut built = FunctionUnit::build_for_method(
                name,
                cfg,
                method,
                dialect,
                &facts.known_class_set,
                trace_facts,
                &self.command_mutations,
            );
            built.base_offset = unit.base_offset;
            units.push(built);
        }
        units
    }

    fn build_with(
        source: &str,
        options: UnitBuildOptions<'_>,
        cache: Option<&mut ProcLatticeCache<'_>>,
        body_cache: Option<&BodyLoweringCache<'_>>,
    ) -> Self {
        let options = options.reading_as_dialect();
        let mut ir_module = lower_module(source, options, body_cache);
        ir_module.computed_definitions = crate::ir::ComputedDefinitions::HaveNewNames;
        let module_cfg = build_module_cfg(&ir_module, options);
        let rebinds_structure = ir_module.structure_names != crate::ir::StructureNames::Builtin;
        let has_computed_definition = module_cfg.2.command_bindings().has_unnameable_definition();
        let unit = Self::build_lowered(
            (source, Consumers::All),
            ir_module,
            module_cfg,
            options,
            cache,
        );
        let reads_otherwise = rebinds_structure
            || has_computed_definition
            || unit.has_calls_that_rewrites_read_otherwise();
        Self {
            rewrite_unit: reads_otherwise.then(|| RewriteUnit::new(options)),
            ..unit
        }
    }

    /// Whether some function has a call that only a build for rewrites reads in
    /// full ([`crate::cfg::Function::rewrites_read_otherwise`]).
    fn has_calls_that_rewrites_read_otherwise(&self) -> bool {
        std::iter::once(&self.top_level)
            .chain(self.procedures.values())
            .chain(self.methods.values())
            .chain(self.body_units.values())
            .any(|unit| unit.cfg.rewrites_read_otherwise)
    }

    /// The unit whose facts a rewrite may rely on. It is this one, unless the
    /// document has a definition whose name is computed, a call that evaluates
    /// text or a call with a computed word that may name a variable, or gives
    /// the name of control flow such as `if` to another command
    /// ([`RewriteUnit`]). `registry` is the one this unit was built with.
    #[must_use]
    pub fn for_rewrites(&self, registry: &CommandRegistry) -> &Self {
        self.rewrite_unit.as_ref().map_or(self, |rewrite| {
            rewrite
                .unit
                .get_or_init(|| Box::new(rewrite.build(self, registry)))
        })
    }

    /// The unit of `source` for [`Consumers::Taint`], its interprocedural
    /// summary attached.
    pub(crate) fn build_for_taint(
        source: &str,
        registry: &CommandRegistry,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> Self {
        let options = UnitBuildOptions {
            registry,
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_profile(dialect),
            dialect,
            external_call_sites: None,
            source_binding_files: None,
            declared_commands: None,
            other_irules: None,
        }
        .reading_as_dialect();
        let mut ir_module = lower_module(source, options, None);
        ir_module.computed_definitions = crate::ir::ComputedDefinitions::HaveNewNames;
        let module_cfg = build_module_cfg(&ir_module, options);
        let mut unit = Self::build_lowered(
            (source, Consumers::Taint),
            ir_module,
            module_cfg,
            options,
            None,
        );
        let identities = crate::realm::document_realm_bindings_with_config(
            source,
            tcl_lexer::LexerConfig::for_profile(dialect),
            registry,
        );
        unit.interproc = Some(unit.interprocedural_summary(registry, dialect, &identities));
        unit
    }

    fn build_lowered(
        (source, consumers): (&str, Consumers),
        ir_module: IrModule,
        (cfg_module, tainted_global_writes, prepared_cfg_context): ModuleCfg,
        options: UnitBuildOptions<'_>,
        cache: Option<&mut ProcLatticeCache<'_>>,
    ) -> Self {
        let (registry, dialect) = (options.registry, options.dialect);
        let (command_mutations, proc_binding_trust) =
            prepared_command_trust(&ir_module, options, &prepared_cfg_context);
        // The module's analysis context: one value every per-procedure
        // lattice in this build — memoised or not — is keyed and run under.
        // The names an iRules handler may find bound on entry ride on it,
        // so a handler's memoised lattice re-keys when another handler binds
        // a new name, and every lattice when a callback script of the module
        // writes one.
        let analysis_context =
            crate::value_transfer::AnalysisContextKey::for_module(&command_mutations, registry)
                .with_connection_scoped(connection_scoped_names(&cfg_module, registry, options))
                .with_deferred_writes(ir_module.deferred_writes.clone());
        // Module-wide upvar/param context — the CFG-determining context a
        // procedure body is rebuilt under.  Computed once and shared by every
        // memoised request, the methods/body-units below, and the call-site
        // scan's extra caller contexts, so the offset-0 CFG the memo rebuilds
        // is identical to this whole-module build's.  Only needed on the
        // memoised path or when the call-site scan has extra caller contexts
        // to build (methods, body units, `uplevel #0` bodies).
        let cfg_context = (cache.is_some()
            || crate::unit_scope::needs_extra_call_site_scan_contexts(&ir_module))
        .then_some(&prepared_cfg_context);
        let ModuleWideFacts {
            known_class_set,
            known_classes,
            top_level_extra_escaping,
            traced_variable_names,
        } = ModuleWideFacts::collect(source, &ir_module, registry);
        let trust = (&command_mutations, &known_class_set);
        let (call_site_constants, linkage, extra_callers) =
            resolve_unit_scope(&ir_module, &cfg_module, cfg_context, options, trust);
        // Whole-module variable-trace fact — computed once by lowering
        // and stored on `ir_module`, so every per-function build below is a
        // cheap reference pass-through, not a recomputation.
        let trace_facts = ModuleTraceFacts::of(&ir_module);
        let semantic_context = semantic_context(dialect);
        // The module's procedures, each with its transfer summary: what a
        // lattice reading another procedure reads.
        let module_procedures = module_procedures(
            (&ir_module, &cfg_module, &prepared_cfg_context),
            (&command_mutations, &proc_binding_trust),
            &analysis_context,
            (registry, options.config),
        );
        let top_level = FunctionUnit::build_top_level(
            cfg_module.top_level.clone(),
            registry,
            (&known_class_set, &top_level_extra_escaping),
            trace_facts,
            (options.config, consumers),
            &command_mutations,
            Some(&module_procedures),
        )
        .with_semantic_analysis(
            registry,
            semantic_context,
            consumers.facts_of(&ir_module.top_level),
            crate::dispatch_proof::DispatchEntryAssumption::PristineRegistryWorld,
        );
        let caller_view = crate::unit_scope::UnitCallerView {
            linkage,
            has_cross_file_evidence: options.external_call_sites.is_some(),
            proc_binding_trust: &proc_binding_trust,
        };
        let context = ProcedureBuildContext {
            consumers,
            ir_module: &ir_module,
            cfg_module: &cfg_module,
            cfg_context: cfg_context.map(|prepared| &prepared.context),
            registry,
            dialect,
            call_sites: &call_site_constants,
            caller_view: &caller_view,
            known_class_set: &known_class_set,
            known_classes: &known_classes,
            traced_variable_names: &traced_variable_names,
            trace_facts,
            analysis_context: &analysis_context,
            command_trust: &command_mutations,
            tainted_global_writes: &tainted_global_writes,
            procedures: Some(&module_procedures),
        };
        let built = build_procedure_units(&context, cache, options.config);
        let body_unit_context = context.of_body_units(semantic_context, options.config);
        let methods = Self::build_method_units(&ir_module, &extra_callers, body_unit_context);
        let body_units = Self::build_body_units(&ir_module, &extra_callers, body_unit_context);
        let scope = Self::build_connection_scope(&built.procedures, &ir_module, registry);
        Self {
            transfers: module_procedures.into_summaries(),
            source_encoding: options.config.source.declared(),
            rewrite_unit: None,
            source: source.to_owned(),
            ir_module,
            cfg_module,
            command_mutations,
            top_level,
            procedures: built.procedures,
            methods,
            body_units,
            interproc: None,
            connection_scope: scope,
            caller_scope: UnitCallerScope {
                linkage,
                has_cross_file_evidence: caller_view.has_cross_file_evidence,
                call_sites: call_site_constants,
                param_constants_by_proc: built.param_constants_by_proc,
                proc_binding_trust,
            },
            declared_commands: options.declared_commands.cloned().unwrap_or_default(),
            other_irules: options.other_irules.cloned().unwrap_or_default(),
        }
    }

    /// Lower `TclOO` method bodies (populated in `ir_module.methods` by
    /// lowering) to per-method [`FunctionUnit`]s, using the same CFG → SSA →
    /// analysis pipeline as procs.  Kept in a separate map so the per-proc
    /// diagnostic passes (which iterate `procedures`) are unaffected — only the
    /// interproc purity summary and the O126 optimiser gate consume methods.
    /// Returns an empty map for non-OO sources (skipping the upvar-context scan).
    fn build_method_units(
        ir_module: &IrModule,
        extra_callers: &[crate::unit_scope::ExtraCallSiteScanContext],
        ctx: BodyUnitContext<'_>,
    ) -> HashMap<String, FunctionUnit> {
        let BodyUnitContext {
            consumers,
            registry,
            known_class_set,
            trace_facts,
            command_trust,
            semantic_context,
            config,
        } = ctx;
        if ir_module.methods.is_empty() {
            return HashMap::new();
        }
        // A callee reached via `my` / `next` is a method, never in the
        // upvar-procs table (the dispatch does not name its target), so its
        // `upvar 1 $refvar …` caller-frame definition is invisible to a
        // defs-based check, which would treat the dispatch as a no-op and
        // raise a false always-false I230 on `info exists` of an
        // upvar-defined local (on tclsh 9.0.4 / 8.6.14, after
        // `my Reference? $lookup ref` returns true, `[info exists ref]` in
        // the caller is 1).  Widen the
        // dispatch sites of exactly the methods whose reachable dispatch
        // surface meets a caller-frame-reaching (or unanalysable) class —
        // the same per-method barrier the optimiser's propagation gate
        // consumes, so the two stay one evidence rule. The CFG builder takes
        // this as a typed capability; the user-procedure summary map remains
        // free of synthetic command-name entries.
        ir_module
            .methods
            .iter()
            .map(|(mqname, method)| {
                // The call-site scan decided, once, whether this body's
                // relative heads still depend on the receiver namespace
                // (#2607, [`crate::receiver_frame`]); its CFG was built to
                // match, so the guard reads the same answer.
                let (cfg, command_resolution_guarded) = extra_callers
                    .iter()
                    .find_map(|caller| caller.method_cfg(mqname))
                    .expect("call-site scan prepares every method CFG");
                let cfg = cfg.clone();
                // Body-byte half of the complexity guard (the block-count
                // half is applied inside `build`). A TclOO receiver-selected
                // method with relative command dependencies is guarded too:
                // its lexical fallback IR is useful for indexing, but cannot
                // soundly drive CFG topology, SCCP, diagnostics, or rewrites
                // when an object-local command may shadow that dependency —
                // unless the module proves no object-local command can exist
                // for any head the body names (#2607,
                // [`crate::receiver_frame`]).
                let body_bytes = method
                    .span
                    .map_or(0usize, |s| s.end().saturating_sub(s.start()) as usize);
                let fu = if command_resolution_guarded
                    || body_bytes > crate::ssa::DEEP_ANALYSIS_BODY_BYTES
                {
                    // The guarded unit still carries its method facts: the
                    // deep lattices are skipped, but every consumer of "which
                    // names are bound in this method's frame" must read the
                    // same carrier as the deep path.
                    let mut fu = FunctionUnit::trivial_guarded(mqname, cfg);
                    fu.method_facts = Some(Arc::new(MethodBodyFacts::from_method(method)));
                    fu
                } else {
                    FunctionUnit::build_for_method(
                        mqname,
                        cfg,
                        method,
                        UnitDialect { registry, config },
                        known_class_set,
                        trace_facts,
                        command_trust,
                    )
                }
                .with_semantic_analysis(
                    registry,
                    semantic_context,
                    consumers.facts_of(&method.body),
                    crate::dispatch_proof::DispatchEntryAssumption::UnknownWorld,
                );
                (mqname.clone(), fu)
            })
            .collect()
    }

    /// Build the cross-event scope from the `::when::*` procedures.
    ///
    /// `None` lets non-iRules consumers skip the empty sweep.
    fn build_connection_scope(
        procedures: &HashMap<String, FunctionUnit>,
        module: &IrModule,
        registry: &CommandRegistry,
    ) -> Option<crate::connection_scope::ConnectionScope> {
        let when_procs: HashMap<String, FunctionUnit> = procedures
            .iter()
            .filter(|(qname, _)| qname.starts_with("::when::"))
            .map(|(qname, unit)| (qname.clone(), unit.clone()))
            .collect();
        let priority = |qname: &str| {
            let handler = module.procedures.get(qname);
            handler.map_or(500, |handler| handler.base_priority)
        };
        (!when_procs.is_empty()).then(|| {
            crate::connection_scope::build_connection_scope(&when_procs, priority, registry)
        })
    }

    /// Lower the synthetic *body units* (`apply` lambdas and `namespace eval`
    /// bodies, populated in [`crate::ir::Module::body_units`] by lowering) to
    /// per-body [`FunctionUnit`]s, using the same CFG → SSA → analysis pipeline
    /// as procs and methods.
    ///
    /// Each body runs in a *fresh* frame (its own locals), exactly like a proc
    /// or method body — so the CFG is built with `is_proc = true` and the
    /// module upvar/param context, matching [`Self::build_method_units`]. Kept
    /// in a separate map so no existing consumer (codegen, optimiser, per-proc
    /// diagnostics) is affected; only [`Self::body_function_units`] surfaces
    /// them. Returns an empty map when the module has no body units (the common
    /// case), skipping all work.
    fn build_body_units(
        ir_module: &IrModule,
        extra_callers: &[crate::unit_scope::ExtraCallSiteScanContext],
        ctx: BodyUnitContext<'_>,
    ) -> HashMap<String, FunctionUnit> {
        let BodyUnitContext {
            consumers,
            registry,
            known_class_set,
            trace_facts,
            command_trust,
            semantic_context,
            config,
        } = ctx;
        if ir_module.body_units.is_empty() {
            return HashMap::new();
        }
        let no_extra_escaping = HashSet::new();
        ir_module
            .body_units
            .iter()
            .map(|(qname, proc)| {
                let mut cfg = extra_callers
                    .iter()
                    .find_map(|caller| caller.body_unit_cfg(qname))
                    .expect("call-site scan prepares every body-unit CFG")
                    .clone();
                if !ir_module.lambda_body_units.contains(qname) {
                    cfg.frame = crate::cfg::BodyFrame::Namespace;
                }
                // Same body-byte complexity guard as procs/methods: a huge
                // generated lambda body contributes trivial lattices instead of
                // a deep (and slow) analysis.
                let body_bytes = proc.span.end().saturating_sub(proc.span.start()) as usize;
                let fu = if body_bytes > crate::ssa::DEEP_ANALYSIS_BODY_BYTES {
                    FunctionUnit::trivial_guarded(qname, cfg)
                } else {
                    FunctionUnit::build_full(
                        qname.clone(),
                        cfg,
                        FunctionBuildInputs {
                            consumers: Consumers::All,
                            config,
                            params: &proc.params,
                            registry,
                            param_constants: None,
                            known_classes: known_class_set,
                            extra_global_escaping: &no_extra_escaping,
                            trace_facts,
                            analysis_context: None,
                            command_trust,
                            object_state: None,
                            initial_global: false,
                            procedures: None,
                        },
                    )
                }
                .with_semantic_analysis(
                    registry,
                    semantic_context,
                    consumers.facts_of(&proc.body),
                    crate::dispatch_proof::DispatchEntryAssumption::UnknownWorld,
                );
                (qname.clone(), fu)
            })
            .collect()
    }

    /// Populate [`InterproceduralAnalysis`] via
    /// [`crate::interprocedural::build_interprocedural_analysis`]. Call after
    /// [`Self::build_for`] when a consumer (optimiser, compiler-checks)
    /// needs proc summaries.
    ///
    /// Re-runs `propagate_taints` on every function unit using the
    /// freshly-built summary + the requested `dialect`, so
    /// inter-procedural taint transfer and dialect-specific source
    /// handling take effect.
    #[must_use]
    pub fn with_interprocedural(
        self,
        registry: &CommandRegistry,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> Self {
        // The unit's own proven command-identity facts, so the call-graph scan
        // classifies a rebound head as the command it is.
        let identities = crate::realm::document_realm_bindings_with_config(
            &self.source,
            tcl_lexer::LexerConfig::for_profile(dialect),
            registry,
        );
        self.with_interprocedural_bindings(registry, dialect, &identities)
    }

    fn interprocedural_summary(
        &self,
        registry: &CommandRegistry,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
        identities: &crate::realm::CommandBindingRealm,
    ) -> InterproceduralAnalysis {
        // Object-handle → class map (SSA/VTA-derived) so a `$g walk … -command
        // cb` instance-method callback becomes a call-graph / reachability edge.
        let object_types = crate::object_types::object_handle_classes(self, registry);
        crate::interprocedural::build_interprocedural_analysis_for_unit(
            self,
            registry,
            dialect,
            crate::interprocedural::ObjectTypeMap(&object_types),
            identities,
        )
    }

    pub(crate) fn with_interprocedural_bindings(
        mut self,
        registry: &CommandRegistry,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
        identities: &crate::realm::CommandBindingRealm,
    ) -> Self {
        let interproc = self.interprocedural_summary(registry, dialect, identities);

        // Re-run taint with the new summary + dialect. We borrow
        // `interproc` immutably while each function unit re-runs
        // `propagate_taints`.
        let top_instance_classes =
            instance_classes_for_function(&self.top_level.cfg, registry, Some(&interproc), false);
        self.top_level.taints = Arc::new(propagate_taints(
            &TaintGraph::new(
                &self.top_level.cfg,
                &self.top_level.ssa,
                &self.top_level.sccp,
            ),
            registry,
            Some(&self.top_level.rendered_props),
            Some(&interproc),
            dialect,
            None,
            None,
            &top_instance_classes,
            None,
        ));
        for fu in self.procedures.values_mut() {
            let instance_classes =
                instance_classes_for_function(&fu.cfg, registry, Some(&interproc), true);
            fu.taints = Arc::new(propagate_taints(
                &TaintGraph::new(&fu.cfg, &fu.ssa, &fu.sccp),
                registry,
                Some(&fu.rendered_props),
                Some(&interproc),
                dialect,
                None,
                None,
                &instance_classes,
                None,
            ));
        }

        self.interproc = Some(interproc);
        self.rewrite_unit = self
            .rewrite_unit
            .map(|unit| unit.with_interprocedural(dialect));
        self
    }

    /// Like [`Self::with_interprocedural`] but routes each **procedure's**
    /// interprocedural taint re-run through `taint_cb`, a salsa-native memo (the
    /// `tcl-lsp-db` `taint_cascade` query).  The interprocedural summary is still
    /// built whole-module here (it is the memo's *input*); only the per-procedure
    /// `propagate_taints` re-run is memoised, so a procedure whose baseline and
    /// reachable-callee summaries are unchanged across an edit reuses its cached
    /// taints instead of re-propagating.
    ///
    /// `taint_cb(qname, &interproc)` returns the procedure's taints, or `None` to
    /// fall back to a fresh [`FunctionUnit::interproc_taints`] (e.g. a procedure
    /// the lattice memo didn't intern).  The top level is always re-run fresh.
    /// Byte-identical to [`Self::with_interprocedural`] provided `taint_cb`
    /// reproduces `propagate_taints` against the full summary — guarded by the
    /// `compiler_check` corpus differential and the taint-cascade edit tests.
    #[must_use]
    pub fn with_interprocedural_memoized(
        mut self,
        registry: &CommandRegistry,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
        taint_cb: &mut TaintCascadeCallback<'_>,
    ) -> Self {
        let object_types = crate::object_types::object_handle_classes(&self, registry);
        // The unit's own proven command-identity facts, so the call-graph scan
        // classifies a rebound head as the command it is.
        let identities = crate::realm::document_realm_bindings_with_config(
            &self.source,
            tcl_lexer::LexerConfig::for_profile(dialect),
            registry,
        );
        let interproc = crate::interprocedural::build_interprocedural_analysis_for_unit(
            &self,
            registry,
            dialect,
            crate::interprocedural::ObjectTypeMap(&object_types),
            &identities,
        );

        // Top level is built fresh (no offset-0 lattice key), so its taint
        // re-run stays inline.
        let top_taints = self
            .top_level
            .interproc_taints(registry, &interproc, dialect);
        self.top_level.taints = Arc::new(top_taints);

        // Compute each procedure's taints (memoised via `taint_cb`, or fresh on a
        // miss) before mutating, so the immutable `&self.procedures` borrow the
        // fallback needs doesn't overlap the write-back.
        let mut new_taints: Vec<(String, Arc<HashMap<ValueKey, TaintLattice>>)> =
            Vec::with_capacity(self.procedures.len());
        for (qname, fu) in &self.procedures {
            let taints = taint_cb(qname, &interproc)
                .unwrap_or_else(|| Arc::new(fu.interproc_taints(registry, &interproc, dialect)));
            new_taints.push((qname.clone(), taints));
        }
        for (qname, taints) in new_taints {
            if let Some(fu) = self.procedures.get_mut(&qname) {
                fu.taints = taints;
            }
        }

        self.interproc = Some(interproc);
        self.rewrite_unit = self
            .rewrite_unit
            .map(|unit| unit.with_interprocedural(dialect));
        self
    }

    /// Populate memory-SSA on the top-level and every procedure under
    /// `dialect`.
    #[must_use]
    pub fn with_memory_ssa(
        mut self,
        registry: &tcl_registry::CommandRegistry,
        context: Option<SemanticContext>,
    ) -> Self {
        self.top_level = self.top_level.with_memory_ssa(registry, context);
        let mut out: HashMap<String, FunctionUnit> = HashMap::with_capacity(self.procedures.len());
        for (k, fu) in self.procedures.drain() {
            out.insert(k, fu.with_memory_ssa(registry, context));
        }
        self.procedures = out;
        self
    }

    /// Rebuild source-faithful executable facts, including world-state SSA,
    /// for Explorer and other explicit deep-inspection consumers.
    ///
    /// Ordinary interactive analysis intentionally avoids materialising a
    /// world graph when no reusable-value proof can consume it.  A caller
    /// requesting this method instead receives either the full graph or the
    /// existing typed availability/decline for every retained top-level and
    /// procedure script.
    #[must_use]
    pub fn with_deep_semantic_analysis(
        mut self,
        registry: &tcl_registry::CommandRegistry,
        context: Option<SemanticContext>,
    ) -> Self {
        use crate::dispatch_proof::DispatchEntryAssumption;
        self.top_level.semantic_facts = SemanticAnalysisBundle::build(
            registry,
            context,
            &self.ir_module.top_level,
            DispatchEntryAssumption::PristineRegistryWorld,
        );
        for (name, unit) in &mut self.procedures {
            let Some(procedure) = self.ir_module.procedures.get(name) else {
                unit.semantic_facts = SemanticAnalysisBundle::unavailable(context);
                continue;
            };
            unit.semantic_facts = SemanticAnalysisBundle::build(
                registry,
                context,
                &procedure.body,
                DispatchEntryAssumption::UnknownWorld,
            );
        }
        for (name, unit) in &mut self.methods {
            let Some(method) = self.ir_module.methods.get(name) else {
                unit.semantic_facts = SemanticAnalysisBundle::unavailable(context);
                continue;
            };
            unit.semantic_facts = SemanticAnalysisBundle::build(
                registry,
                context,
                &method.body,
                DispatchEntryAssumption::UnknownWorld,
            );
        }
        for (name, unit) in &mut self.body_units {
            let Some(body) = self.ir_module.body_units.get(name) else {
                unit.semantic_facts = SemanticAnalysisBundle::unavailable(context);
                continue;
            };
            unit.semantic_facts = SemanticAnalysisBundle::build(
                registry,
                context,
                &body.body,
                DispatchEntryAssumption::UnknownWorld,
            );
        }
        self
    }

    /// The procedure unit for a qualified procedure name. The top-level
    /// script has no procedure name ([`Self::top_level`]), so a procedure
    /// named `::top` is found here like any other.
    #[must_use]
    pub fn function(&self, name: &str) -> Option<&FunctionUnit> {
        self.procedures.get(name)
    }

    /// Test lookup by display label: `"::top"` is the top-level script.
    /// Only for fixtures that define no procedure named `top`.
    #[cfg(test)]
    pub(crate) fn unit_labelled(&self, label: &str) -> Option<&FunctionUnit> {
        if label == crate::cfg::TOP_LEVEL_NAME {
            return Some(&self.top_level);
        }
        self.function(label)
    }

    /// Iterate over every function unit in the module: the top-level unit
    /// first, then procedures **in qualified-name order**.
    ///
    /// The procedure store is a `HashMap`, whose iteration order is not
    /// stable across runs; sorting here gives every consumer
    /// (taint/gvn/shimmer/callouts/stats…) a deterministic function order,
    /// so the per-function diagnostics they emit are reproducible.
    pub fn functions(&self) -> impl Iterator<Item = &FunctionUnit> {
        std::iter::once(&self.top_level).chain(self.sorted_procedures())
    }

    fn sorted_procedures(&self) -> impl Iterator<Item = &FunctionUnit> {
        let mut procs: Vec<&FunctionUnit> = self.procedures.values().collect();
        procs.sort_by(|a, b| a.name.cmp(&b.name));
        procs.into_iter()
    }

    /// The **narrowest** function unit whose source range covers `offset`
    /// (absolute): procedures, `TclOO` methods, and synthetic body units
    /// (`apply` lambdas, `namespace eval` bodies) all participate; the
    /// top-level unit is the containing fallback.  This is the locator a
    /// program-point query (e.g. the constant-`$cmd` value-provenance
    /// settlement) uses to find the SSA form that actually contains a
    /// site — a site inside a `namespace eval` body lives in that body's
    /// own unit, not in `::top`'s statement list.
    #[must_use]
    pub fn function_unit_at(&self, offset: u32) -> &FunctionUnit {
        let procs = self
            .procedures
            .iter()
            .filter_map(|(qname, fu)| Some((self.ir_module.procedures.get(qname)?.span, fu)));
        let methods = self
            .methods
            .iter()
            .filter_map(|(qname, fu)| Some((self.ir_module.methods.get(qname)?.span?, fu)));
        let bodies = self
            .body_units
            .iter()
            .filter_map(|(qname, fu)| Some((self.ir_module.body_units.get(qname)?.span, fu)));
        let mut best: Option<(u32, &FunctionUnit)> = None;
        for (range, fu) in procs.chain(methods).chain(bodies) {
            if !(range.start() <= offset && offset <= range.end()) {
                continue;
            }
            let width = range.end() - range.start();
            if best.is_none_or(|(bw, _)| width < bw) {
                best = Some((width, fu));
            }
        }
        best.map_or(&self.top_level, |(_, fu)| fu)
    }

    /// Instance-variable names in scope for the named function when it is a
    /// `TclOO`/snit *method* body (class-level `variable` declarations plus
    /// the method's own) — the alias-shaped names the shimmer thunking pass
    /// abstains on (their writes escape to the object, so the local SSA
    /// version chain is not the whole story).  `None` for procs and the top
    /// level.
    #[must_use]
    pub fn method_instance_vars(
        &self,
        function_name: &str,
    ) -> Option<&std::collections::HashSet<String>> {
        self.ir_module
            .methods
            .get(function_name)
            .map(|m| &m.instance_vars)
    }

    /// Like [`Self::functions`] but skips the functions the complexity guard
    /// excluded from deep analysis (oversized bodies). Per-proc diagnostic and
    /// optimiser passes iterate this so a guarded body — whose `ssa` and
    /// dataflow lattices are trivial — contributes no findings and costs no
    /// CFG walk. The relative order of the remaining functions is unchanged.
    pub fn analysable_functions(&self) -> impl Iterator<Item = &FunctionUnit> {
        self.functions().filter(|fu| !fu.complexity_guarded)
    }

    /// Iterate every *body-bearing* function unit whose body is statically
    /// analysable: the top-level, every procedure, every `TclOO` method, **and**
    /// every synthetic body unit (`apply` lambda / `namespace eval` body).
    ///
    /// This is the coverage-complete iterator for analyses that must reach
    /// *inside* every statically-known frame (e.g. regex-source tracking),
    /// unlike [`Self::functions`] which — for backwards compatibility with the
    /// per-proc diagnostic passes — yields only top-level + procedures. Order:
    /// top-level, procedures (name-sorted), then methods and body units
    /// (name-sorted) for reproducibility.
    pub fn all_body_function_units(&self) -> impl Iterator<Item = &FunctionUnit> {
        self.functions().chain(self.sorted_methods_and_body_units())
    }

    fn sorted_methods_and_body_units(&self) -> impl Iterator<Item = &FunctionUnit> {
        let mut extra: Vec<&FunctionUnit> = self
            .methods
            .values()
            .chain(self.body_units.values())
            .collect();
        extra.sort_by(|a, b| a.name.cmp(&b.name));
        extra.into_iter()
    }

    /// Like [`Self::all_body_function_units`] but skips complexity-guarded
    /// bodies — the coverage-complete counterpart to
    /// [`Self::analysable_functions`].
    ///
    /// `compiler_checks::run_all_checks` (SCCP / GVN / shimmer / taint) used
    /// to iterate [`Self::analysable_functions`], which — per that method's
    /// "backwards compatibility" note — never reached `TclOO` method bodies
    /// or synthetic `apply`/`namespace eval` body units: a tainted value
    /// flowing into `puts` (or any other sink) *inside a method* produced no
    /// diagnostic at all, even though the optimiser's whole-module pass
    /// already iterates `cu.methods` directly (`optimiser::manager`) and
    /// `all_body_function_units` already exists for other coverage-complete
    /// analyses (regex-source tracking). This is the drop-in replacement
    /// that closes that gap without reintroducing a guarded body (whose
    /// trivial lattices would contribute noise, not findings) — see
    /// `compiler_checks::push_taint_checks`.
    pub fn analysable_body_function_units(&self) -> impl Iterator<Item = &FunctionUnit> {
        self.all_body_function_units()
            .filter(|fu| !fu.complexity_guarded)
    }

    /// Like [`Self::analysable_body_function_units`], with each unit's role
    /// supplied by its owning collection.
    pub(crate) fn analysable_body_units_with_identity(
        &self,
    ) -> impl Iterator<Item = (FunctionUnitIdentity<'_>, &FunctionUnit)> {
        let procedures = self
            .sorted_procedures()
            .map(|unit| (FunctionUnitIdentity::Procedure(unit.name.as_str()), unit));
        let extra = self
            .sorted_methods_and_body_units()
            .map(|unit| (FunctionUnitIdentity::Other(unit.name.as_str()), unit));
        std::iter::once((FunctionUnitIdentity::TopLevel, &self.top_level))
            .chain(procedures)
            .chain(extra)
            .filter(|(_, unit)| !unit.complexity_guarded)
    }

    /// The synthetic body units (`apply` / `namespace eval`) alone, name-sorted.
    pub fn body_function_units(&self) -> impl Iterator<Item = &FunctionUnit> {
        let mut v: Vec<&FunctionUnit> = self.body_units.values().collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v.into_iter()
    }

    /// Every `TclOO` method and synthetic body unit (`apply` lambda,
    /// `namespace eval` body) that isn't complexity-guarded — the extra half
    /// of [`Self::all_body_function_units`] beyond [`Self::analysable_functions`]
    /// (top-level + procedures), name-sorted for reproducibility.
    ///
    /// Exists for a pass that already reaches top-level + procedures through
    /// [`Self::analysable_functions`] elsewhere and wants *only* these two
    /// extra function kinds added, without double-visiting top-level or a
    /// procedure or double-counting a diagnostic. Used by
    /// `tcl-lsp-db::proc_taint_solve`'s `function_nontaint_checks` top-up loop:
    /// that memoised query's main per-function loop still iterates
    /// [`Self::analysable_functions`] (proc-only), unlike
    /// `compiler_checks::run_all_checks_with_solved_and_patterns`'s direct
    /// path, which iterates the wider [`Self::all_body_function_units`]
    /// (filtered) and so needs no separate top-up — adding this iterator's
    /// output there too would re-run `function_nontaint_checks` a second time
    /// over the methods/body units the direct path already covers.
    pub fn analysable_methods_and_body_units(&self) -> impl Iterator<Item = &FunctionUnit> {
        let mut v: Vec<&FunctionUnit> = self
            .methods
            .values()
            .chain(self.body_units.values())
            .filter(|fu| !fu.complexity_guarded)
            .collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v.into_iter()
    }
}

/// Fully-qualified names of every class defined in `source`.
///
/// Sourced from [`crate::signature_scan`] (which records `oo::class create` and
/// `itcl::class` definitions) so the standalone analyser build and the
/// incremental/db build derive an *identical* set from the same source — the
/// precondition for the two paths agreeing on constructor (`Foo new`) typing.
/// Gated on a cheap substring probe (`class`, the only token both class-defining
/// heads share) so the overwhelmingly common non-OO source skips the scan
/// entirely.  A false-positive probe just runs the (still fast) scan; the probe
/// can never miss a real definition because both heads contain `class`.
pub(crate) fn collect_known_classes(source: &str, registry: &CommandRegistry) -> HashSet<String> {
    // Cheap gate before the full signature scan.  A class is created by
    // `oo::class` / `itcl::class` (both contain "class") **or** by another stock
    // `TclOO` metaclass — `oo::configurable` / `oo::abstract` / `oo::singleton`,
    // none of which contain the word "class" — so also admit any `oo::` head
    // — skipping one would leave its `[Class new]` untyped.  snit definers
    // (`snit::type` / `snit::widget` /
    // `snit::widgetadaptor`) contain neither "class" nor "oo::", so admit
    // `snit::` too, or a pure-snit file's `[Name create obj]` stays untyped.
    if !source.contains("class") && !source.contains("oo::") && !source.contains("snit::") {
        return HashSet::new();
    }
    crate::signature_scan::extract_signatures(source, registry)
        .classes
        .into_keys()
        .collect()
}

/// Encode interprocedural `param_constants` (caller-uniform-literal SCCP seeds)
/// into the deterministic, hashable form interned into the salsa-native
/// `FnLatticeKey`.  [`params_constants_from_call_sites`] only ever emits
/// `Const(String)` seeds, so the encoding is a sorted vec of `(param, version,
/// string)` triples; sorting makes the encoding independent of hash-map
/// iteration order so equal seeds always intern to the same key.
///
/// `None` input (no seeds) encodes to an empty vec.  Returns `None` only if a
/// seed has some other lattice shape — a shape we can't faithfully intern, so
/// the caller falls back to a fresh build rather than silently dropping it.
/// Defensive: the current producer never emits a non-string seed.
#[must_use]
pub(crate) fn encode_param_constants(
    param_constants: Option<&HashMap<(String, crate::ssa::Version), crate::analyses::LatticeValue>>,
) -> Option<Vec<(String, u32, String)>> {
    use crate::analyses::{ConstValue, LatticeValue};
    let Some(map) = param_constants else {
        return Some(Vec::new());
    };
    let mut out = Vec::with_capacity(map.len());
    for ((name, version), val) in map {
        let LatticeValue::Const(ConstValue::String(s)) = val else {
            return None;
        };
        out.push((name.clone(), *version, s.clone()));
    }
    out.sort();
    Some(out)
}

/// Inverse of [`encode_param_constants`]: rebuild the SCCP seed map a
/// `function_lattice` build feeds to [`FunctionUnit::build_with_param_constants`].
/// An empty slice (no seeds) decodes to `None`.
#[must_use]
pub fn decode_param_constants(
    encoded: &[(String, u32, String)],
) -> Option<HashMap<(String, crate::ssa::Version), crate::analyses::LatticeValue>> {
    use crate::analyses::{ConstValue, LatticeValue};
    if encoded.is_empty() {
        return None;
    }
    Some(
        encoded
            .iter()
            .map(|(name, version, s)| {
                (
                    (name.clone(), *version),
                    LatticeValue::Const(ConstValue::String(s.clone())),
                )
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_context() -> SemanticContext {
        SemanticContext::for_environment("tcl8.6")
    }

    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    /// Regression: a *short* procedure name shared by two procedures must resolve
    /// in `prepare_cfg_context` deterministically (qualified-name-sorted-last
    /// wins), not by `HashMap` iteration order — otherwise the `function_lattice`
    /// memo key flakes and the per-procedure lattice cache hits or misses by
    /// random seed (found via the offset-invariance experiments).
    #[test]
    fn prepare_cfg_context_short_name_collision_is_deterministic() {
        let reg = registry();
        let src = "namespace eval ::a { proc x {p1} { set q $p1 } }
                   namespace eval ::b { proc x {p2 extra} { set q $p2 } }
";
        let m =
            crate::lowering::lower_to_ir_with_config(src, &reg, tcl_lexer::LexerConfig::default());
        let (_, proc_params, _, _) = crate::cfg_builder::prepare_cfg_context(&m);
        // `::b::x` sorts after `::a::x`, so the short name `x` deterministically
        // resolves to `::b::x`'s parameters on every run.
        assert_eq!(
            proc_params.get("x"),
            Some(&vec!["p2".to_string(), "extra".to_string()]),
        );
    }

    #[test]
    fn build_for_empty_source() {
        let cu = CompilationUnit::build_for("", &registry(), false);
        assert_eq!(cu.source, "");
        assert_eq!(cu.top_level.name, "::top");
        assert!(cu.procedures.is_empty());
    }

    #[test]
    fn prepared_binding_mutation_projection_matches_compatibility_scan() {
        let reg = registry();
        let cu = CompilationUnit::build_for(
            "rename string saved-string\nrename saved-string string\n",
            &reg,
            false,
        );
        assert_eq!(
            cu.command_mutations,
            crate::command_binding::scan_module_command_mutations(&cu.ir_module, &reg),
        );
    }

    /// Every method unit carries exactly one instance-state carrier
    /// (`method_facts`), and its content matches the typed IR — the
    /// invariant that keeps the existence fold (I230/O100/O101), the
    /// W210/W211/W220 `known_bound` set, and the optimiser's method-constants
    /// escaping set reading the same struct.
    #[test]
    fn method_units_carry_the_single_method_facts_carrier() {
        let src = "oo::class create C {\n\
                       variable state\n\
                       method m {arg} { ::return $arg }\n\
                   }\n";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let fu = cu.methods.get("::C::m").expect("method unit built");
        let facts = fu
            .method_facts
            .as_deref()
            .expect("a method unit must carry method_facts");
        assert_eq!(facts.params, vec!["arg".to_string()]);
        assert!(facts.instance_vars.contains("state"));
        let known = facts.known_bound_at_entry();
        assert!(known.contains("arg") && known.contains("state"));
        // The IR the carrier was built from agrees (same construction site).
        let ir = cu.ir_module.methods.get("::C::m").expect("method IR");
        assert_eq!(facts.instance_vars, ir.instance_vars);
        assert_eq!(facts.params, ir.params);
    }

    /// TN: bodies with no object state — the top level and plain
    /// procedures — carry no `method_facts`, so no consumer can mistake a
    /// proc frame for a method frame.
    #[test]
    fn non_method_units_carry_no_method_facts() {
        let src = "proc p {a} { return $a }\nset x 1\n";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        assert!(cu.top_level.method_facts.is_none());
        let fu = cu.procedures.get("::p").expect("proc unit built");
        assert!(fu.method_facts.is_none());
    }

    #[test]
    fn build_for_single_statement() {
        let cu = CompilationUnit::build_for("set x 1", &registry(), false);
        assert!(!cu.top_level.cfg.blocks.is_empty());
        // SCCP should mark entry executable for a non-empty CFG.
        assert!(
            cu.top_level
                .sccp
                .executable_blocks
                .contains(&cu.top_level.ssa.entry)
        );
    }

    /// Regression: a top-level bare name reassigned by *another* procedure's
    /// own `global NAME` must never resolve to a `Const` in the top-level
    /// unit's own SCCP lattice — top-level names already live in the global
    /// frame, so the write is visible there even though the top-level body
    /// itself never declares `global`. Confirmed against tclsh 8.6/9.0 as a
    /// real miscompile before `scan_module_global_names` fed into
    /// `sccp_with_extra_escaping`: the optimiser proposed folding a later
    /// `puts $g` / `if {$g == …}` to the stale pre-call literal.
    #[test]
    fn top_level_var_touched_by_callee_global_is_overdefined() {
        let reg = registry();
        let src = "set g 4\nproc helper {} { global g\nset g 17 }\nhelper\n";
        let cu = CompilationUnit::build_for(src, &reg, false);
        let sym = cu
            .top_level
            .ssa
            .var_symbol("g")
            .expect("top-level `g` should be interned");
        let all_overdefined = cu
            .top_level
            .sccp
            .values
            .iter()
            .filter(|((s, _), _)| *s == sym)
            .all(|(_, lv)| !matches!(lv, crate::analyses::LatticeValue::Const(_)));
        assert!(
            all_overdefined,
            "expected every `g` lattice entry to be non-Const, got {:?}",
            cu.top_level
                .sccp
                .values
                .iter()
                .filter(|((s, _), _)| *s == sym)
                .collect::<Vec<_>>()
        );
    }

    /// Regression, dual-ported-variable flavour of the above: C Tcl's
    /// interpreter-linked globals (`tcl_precision`, `auto_path`, `env`,
    /// `tcl_platform`, …) are ordinary Tcl variables from the analysed
    /// script's point of view — `global`/`set` on them lowers exactly like
    /// any other name — so they must get exactly the same
    /// `scan_module_global_names` protection as `g` above, with no
    /// special-casing needed anywhere in the compiler. `tcl_precision` is
    /// registered in `tcl_registry::special_vars` (confirmed by the
    /// `for name in [...]` list in that crate's own tests), so this also
    /// locks in that the read-side SCCP protection and the write-side
    /// `special_var_write_effect` side-effect tagging (`side_effects.rs`)
    /// compose correctly on the same variable rather than one substituting
    /// for the other.
    #[test]
    fn top_level_dual_ported_var_touched_by_callee_global_is_overdefined() {
        let reg = registry();
        let src = "set tcl_precision 4\nproc helper {} { global tcl_precision\nset tcl_precision 17 }\nhelper\n";
        let cu = CompilationUnit::build_for(src, &reg, false);
        let sym = cu
            .top_level
            .ssa
            .var_symbol("tcl_precision")
            .expect("top-level `tcl_precision` should be interned");
        let all_overdefined = cu
            .top_level
            .sccp
            .values
            .iter()
            .filter(|((s, _), _)| *s == sym)
            .all(|(_, lv)| !matches!(lv, crate::analyses::LatticeValue::Const(_)));
        assert!(
            all_overdefined,
            "expected every `tcl_precision` lattice entry to be non-Const, got {:?}",
            cu.top_level
                .sccp
                .values
                .iter()
                .filter(|((s, _), _)| *s == sym)
                .collect::<Vec<_>>()
        );
    }

    /// Control: a top-level name *no* procedure ever `global`-declares must
    /// still fold to a genuine `Const` — the whole-module scan must not
    /// over-widen every top-level variable (that would be a precision
    /// regression, not a soundness fix).
    #[test]
    fn top_level_var_untouched_by_any_callee_still_folds() {
        let reg = registry();
        let src = "set safe_const 42\nproc other {} { puts unrelated }\nother\n";
        let cu = CompilationUnit::build_for(src, &reg, false);
        let sym = cu
            .top_level
            .ssa
            .var_symbol("safe_const")
            .expect("top-level `safe_const` should be interned");
        let has_const =
            cu.top_level.sccp.values.iter().any(|((s, _), lv)| {
                *s == sym && matches!(lv, crate::analyses::LatticeValue::Const(_))
            });
        assert!(has_const, "expected `safe_const` to still fold to a Const");
    }

    /// Existence is a deep-tier fact: a procedure lattice requested
    /// at the fast tier runs no rung, so every read of it answers
    /// `Unavailable(Fast)` — neither bound nor unbound — and W210 and W213
    /// stay silent where the deep build reports both; a unit over the
    /// complexity ceiling answers `Unavailable(ComplexityGuarded)`.
    #[test]
    fn existence_is_unavailable_at_the_fast_tier() {
        use tcl_core_types::DiagCode;
        let reg = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        let src = "proc p {} {set x 1; unset x; unset x; puts $x}\n";
        let lifecycle = |cu: CompilationUnit| -> Vec<DiagCode> {
            let mut analyser = crate::analyser::Analyser::new();
            analyser.set_cu_override(Arc::new(cu));
            analyser
                .analyse(src, "tcl8.6")
                .diagnostics
                .into_iter()
                .map(|d| d.code)
                .filter(|code| matches!(code, DiagCode::W210 | DiagCode::W213))
                .collect()
        };
        let deep = CompilationUnit::build_for_dialect(src, reg, false, "tcl8.6");
        let deep_p = deep.function("::p").expect("::p built");
        assert_eq!(deep_p.tier, AnalysisTier::Deep);
        let x = deep_p.ssa.var_symbol("x").expect("x interned");
        let entry = deep_p.cfg.entry;
        let cfg = deep_p.cfg.clone();
        assert!(matches!(
            deep_p.existence(x, ExistencePoint::Exit(entry)),
            FactView::Domain(DomainFact::Existence(_))
        ));

        let key = crate::value_transfer::AnalysisContextKey::detached().at_tier(AnalysisTier::Fast);
        let fast_p = FunctionUnit::build_with_param_constants_and_classes_under(
            "::p",
            cfg.clone(),
            &[],
            UnitDialect {
                registry: reg,
                config: tcl_lexer::LexerConfig::default(),
            },
            None,
            &HashSet::new(),
            ModuleAnalysisFacts {
                trace: ModuleTraceFacts::none(),
                analysis_context: &key,
                command_trust: &crate::command_binding::ModuleCommandMutations::default(),
            },
        );
        assert_eq!(fast_p.tier, AnalysisTier::Fast);
        assert!(fast_p.sccp.existence.is_empty());
        for point in [
            ExistencePoint::Exit(entry),
            ExistencePoint::Before(entry, 0),
            ExistencePoint::Version(1),
        ] {
            assert_eq!(
                fast_p.existence(x, point),
                FactView::Top(DeclineReason::Unavailable(AnalysisTier::Fast))
            );
        }
        let mut fast = deep.clone();
        fast.procedures.insert("::p".to_owned(), fast_p);

        let found = lifecycle(deep);
        assert!(
            found.contains(&DiagCode::W213) && found.contains(&DiagCode::W210),
            "{found:?}"
        );
        assert_eq!(lifecycle(fast), Vec::<DiagCode>::new());

        let guarded = FunctionUnit::trivial_guarded("::p", cfg);
        assert_eq!(
            guarded.existence(x, ExistencePoint::Exit(entry)),
            FactView::Top(DeclineReason::Unavailable(AnalysisTier::ComplexityGuarded))
        );
    }

    #[test]
    fn complexity_guard_flags_byte_huge_proc() {
        // A normal proc is analysed (not guarded), with real SSA + SCCP.
        let normal = CompilationUnit::build_for("proc small {} { set x 1 }", &registry(), false);
        let small = normal.function("::small").expect("::small built");
        assert!(!small.complexity_guarded);
        assert!(!small.ssa.blocks.is_empty());

        // A block-light but byte-huge body (one statement with a ~270 KB
        // literal) trips the body-byte half of the complexity guard: the unit
        // is flagged and carries a trivial SSA, so the O(blocks·vars) walk and
        // the dataflow passes never run on it.
        let big_literal = "A".repeat(270_000);
        let src = format!("proc big {{}} {{ set x \"{big_literal}\" }}");
        let cu = CompilationUnit::build_for(&src, &registry(), false);
        let big = cu.function("::big").expect("::big built");
        assert!(big.complexity_guarded, "byte-huge body must be guarded");
        assert!(big.ssa.blocks.is_empty(), "guarded unit has trivial SSA");
        assert!(big.sccp.values.is_empty());
        // Guarded functions are excluded from the analysable-function view the
        // per-proc diagnostic and optimiser passes iterate.
        assert!(
            cu.analysable_functions().all(|fu| fu.name != "::big"),
            "guarded ::big must be skipped by analysable_functions"
        );
    }

    /// An editor that only reports on the document does not pay for the
    /// second build (#3568).
    #[test]
    fn the_unit_for_rewrites_is_built_when_asked_for_3568() {
        let registry = registry();
        let build = |source: &str| {
            CompilationUnit::build_for(source, &registry, false)
                .with_interprocedural(&registry, None)
        };
        let unit = build("proc $n {} {}\nproc p {} {set x 1; puts a}\n");
        let rewrite = unit.rewrite_unit.as_ref().expect("a computed definition");
        assert!(rewrite.unit.get().is_none());
        let same = unit.clone();
        let careful = unit.for_rewrites(&registry);
        assert!(careful.interproc.is_some());
        assert_ne!(careful.procedures["::p"], unit.procedures["::p"]);
        assert!(rewrite.unit.get().is_some());
        assert_eq!(unit, same);

        let plain = build("proc p {} {set x 1; puts a}\n");
        assert!(std::ptr::eq(
            plain.for_rewrites(&registry),
            &raw const plain
        ));
    }

    /// A wrapper of `if` runs its body like `if`, so a report reads it, but a
    /// rewrite may not change its words (#3592).
    #[test]
    fn only_a_rewrite_reads_a_rebound_if_as_a_call() {
        let registry = registry();
        let unit = CompilationUnit::build_for(
            "rename if _if\nproc if args {uplevel 1 [linsert $args 0 _if]}\n\
             proc p {l} {if {$l eq {}} {set y 1}; puts $y}\n",
            &registry,
            false,
        );
        let branches = |unit: &CompilationUnit| {
            unit.procedures["::p"].cfg.blocks.values().any(|block| {
                matches!(
                    block.terminator,
                    Some(crate::cfg::Terminator::Branch { .. })
                )
            })
        };
        assert!(branches(&unit));
        assert!(!branches(unit.for_rewrites(&registry)));
    }

    #[test]
    fn build_for_captures_procedures() {
        let cu = CompilationUnit::build_for("proc greet {name} {puts $name}", &registry(), false);
        assert!(!cu.procedures.is_empty());
        assert!(cu.function("::greet").is_some());
        assert!(
            cu.function("::top").is_none(),
            "the script has no procedure name"
        );
        // No OO methods in a plain proc source.
        assert!(cu.methods.is_empty());
    }

    #[test]
    fn build_for_lowers_oo_methods_to_function_units() {
        // TclOO method bodies get their own
        // FunctionUnit (CFG → SSA → analysis) in `cu.methods`, kept
        // separate from `procedures` so the optimiser's O126 gate can
        // iterate them. `procedures` stays free of method qnames.
        let src = "oo::class create Counter {\n\
                   \x20   variable n\n\
                   \x20   method bump {} { ::incr n }\n\
                   \x20   method get {} { ::return $n }\n\
                   }\n";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let mut keys: Vec<&String> = cu.methods.keys().collect();
        keys.sort();
        assert_eq!(
            keys,
            vec![
                &"::Counter::bump".to_string(),
                &"::Counter::get".to_string()
            ],
            "method units: {keys:?}",
        );
        // Each method unit carries a real analysis pipeline (its CFG
        // has the entry block at minimum).
        let get = &cu.methods["::Counter::get"];
        assert_eq!(get.name, "::Counter::get");
        assert!(!get.cfg.blocks.is_empty());
        // Methods are NOT mixed into the per-proc map.
        assert!(!cu.procedures.contains_key("::Counter::get"));
    }

    #[test]
    fn runtime_selected_method_commands_guard_deep_cfg_analysis() {
        // #2607: an unresolved head or an alias no longer refuses the module
        // rule on its own, so the computed `proc` below supplies the shadow
        // risk these guards exist for: it may define `set` in any object's
        // namespace (tclsh 8.6.18 / 9.0.4: `[C new] relative` then runs the
        // shadow). Without that line `relative` is admitted — see
        // `a_module_without_shadow_risk_admits_relative_heads`.
        let cu = CompilationUnit::build_for(
            "interp alias {} e {} expr\n\
             proc [info object namespace [C new]]::set args {}\n\
             oo::class create C {\n\
                 method relative {} {set x 1}\n\
                 method absolute {} {::set x 1}\n\
                 method absolute_dispatch {} {::set x [my absolute]}\n\
                 method absolute_expr {p} {::return [::expr {$p + 1}]}\n\
                 method absolute_info {p} {::if {[::info exists p]} {::puts yes}}\n\
                 method absolute_regex {s} {::set re {a+}; ::regexp $re $s}\n\
                 method nested_alias {p} {::set x [e {$p + 1}]}\n\
             }",
            &registry(),
            false,
        );
        assert!(
            cu.methods["::C::relative"].complexity_guarded,
            "a receiver-local command may shadow the lexical builtin"
        );
        assert!(
            !cu.methods["::C::absolute"].complexity_guarded,
            "an absolute-only method is independent of the receiver namespace"
        );
        assert!(
            cu.methods["::C::absolute_dispatch"].complexity_guarded,
            "the receiver namespace can shadow TclOO's injected dispatch commands"
        );
        for name in [
            "::C::absolute_expr",
            "::C::absolute_info",
            "::C::absolute_regex",
        ] {
            assert!(
                !cu.methods[name].complexity_guarded,
                "absolute-only method {name} must retain deep analysis: {:#?}",
                cu.methods[name]
            );
        }
        assert!(
            cu.methods["::C::nested_alias"].complexity_guarded,
            "a relative nested binding consumed by typed lowering remains runtime-selected"
        );
    }

    /// #2607: with no way for a command to reach an object's namespace or
    /// `::oo::Helpers` out of sight of the per-head check, a relative head
    /// resolves as the global namespace does (tclsh 8.6.18 / 9.0.4: `[C new]
    /// relative` sets `x` through the builtin `set`), so the body keeps the
    /// deep pipeline.
    #[test]
    fn a_module_without_shadow_risk_admits_relative_heads() {
        let cu = CompilationUnit::build_for(
            "interp alias {} e {} expr\noo::class create C {\n    method relative {} {set x 1}\n}",
            &registry(),
            false,
        );
        assert!(!cu.methods["::C::relative"].complexity_guarded);
    }

    #[test]
    fn switch_subject_counts_as_param_use() {
        // The `switch -- $col` subject lowers to an
        // `ExprNode::Raw` branch condition.  The expr var-scan now
        // recovers `$col`, so the parameter's def-use chain has a
        // live (terminator) use instead of looking dead — the precise
        // path behind W214 (unused parameter).  `col` is referenced
        // *only* as the switch subject here, so a live chain proves
        // the Raw scan reached the def-use builder.
        let cu = CompilationUnit::build_for(
            "proc p {col} { switch -- $col { a {set y 1} } }",
            &registry(),
            false,
        );
        let fu = cu.function("::p").expect("proc ::p should exist");
        let col_live = fu
            .def_use
            .chains
            .iter()
            .any(|(k, c)| k.0 == "col" && !c.is_dead());
        assert!(
            col_live,
            "switch subject `$col` should register a live use; chains: {:?}",
            fu.def_use.chains.keys().collect::<Vec<_>>(),
        );
    }

    #[test]
    fn switch_glob_arm_body_read_counts_as_param_use() {
        // A `switch -glob`/`-regexp` arm body is a real analysed CFG region,
        // so a parameter referenced *only* inside a glob-arm body has a live
        // def-use chain — the precise path behind W214.
        // Multi-arg arm form (the single-braced-body form is a separate,
        // pre-existing lowering gap affecting every mode equally).
        for (mode, pat) in [("-glob", "a*"), ("-regexp", "a.*")] {
            let src = format!("proc p {{val}} {{ switch {mode} -- $col {pat} {{puts $val}} }}");
            let cu = CompilationUnit::build_for(&src, &registry(), false);
            let fu = cu.function("::p").expect("proc ::p should exist");
            let val_live = fu
                .def_use
                .chains
                .iter()
                .any(|(k, c)| k.0 == "val" && !c.is_dead());
            assert!(
                val_live,
                "{mode} arm-body read `$val` should register a live use; chains: {:?}",
                fu.def_use.chains.keys().collect::<Vec<_>>(),
            );
        }
    }

    #[test]
    fn return_type_infers_int_literal() {
        let cu = CompilationUnit::build_for("proc f {} { return 1 }", &registry(), false);
        let fu = cu.function("::f").expect("proc ::f");
        assert_eq!(fu.return_type, TypeLattice::of(tcl_registry::TclType::Int));
    }

    #[test]
    fn return_type_infers_string_literal() {
        let cu = CompilationUnit::build_for("proc f {} { return \"hi\" }", &registry(), false);
        let fu = cu.function("::f").expect("proc ::f");
        assert_eq!(
            fu.return_type,
            TypeLattice::of(tcl_registry::TclType::String)
        );
    }

    #[test]
    fn return_type_follows_local_var() {
        let cu = CompilationUnit::build_for("proc f {} { set x 1; return $x }", &registry(), false);
        let fu = cu.function("::f").expect("proc ::f");
        assert_eq!(fu.return_type, TypeLattice::of(tcl_registry::TclType::Int));
    }

    #[test]
    fn return_type_joins_branches_to_common_int() {
        let cu = CompilationUnit::build_for(
            "proc f {a} { if {$a} { return 1 } else { return 2 } }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").expect("proc ::f");
        assert_eq!(fu.return_type, TypeLattice::of(tcl_registry::TclType::Int));
    }

    #[test]
    fn return_type_partial_return_widens_via_fallthrough() {
        // `if {$a} { return 1 }` with no else: the false path falls off
        // the end of the body (Tcl returns the last command's result),
        // so the joined return type must not be a confident `Int` — the
        // fall-through exit widens it to Overdefined.
        let cu =
            CompilationUnit::build_for("proc f {a} { if {$a} { return 1 } }", &registry(), false);
        let fu = cu.function("::f").expect("proc ::f");
        assert_eq!(
            fu.return_type,
            TypeLattice::overdefined(),
            "partial-return proc must widen, got {:?}",
            fu.return_type,
        );
    }

    #[test]
    fn with_memory_ssa_populates_optional() {
        let cu = CompilationUnit::build_for("set x 1", &registry(), false)
            .with_memory_ssa(&registry(), Some(test_context()));
        assert!(cu.top_level.memory_ssa.is_some());
    }

    #[test]
    fn semantic_bundle_keeps_dialect_and_defers_unneeded_world_state() {
        let linear = CompilationUnit::build_for_profile(
            "puts hello",
            &registry(),
            false,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let facts = &linear.top_level.semantic_facts;
        assert_eq!(facts.context(), Some(test_context()));
        let executable = facts.executable();
        assert_eq!(executable.invocations().count(), 1);
        assert!(executable.world_state_ssa().is_none());
        assert!(matches!(
            executable,
            crate::semantic_analysis::ExecutableAnalysisAvailability::WorldStateNotRequired { .. }
        ));
        assert_eq!(executable.completion_inputs().count(), 1);
        assert_eq!(executable.effect_inputs().count(), 1);

        let structured = CompilationUnit::build_for_profile(
            "if {1} { puts hello }",
            &registry(),
            false,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let structured = structured.top_level.semantic_facts.executable();
        assert!(structured.function().is_some());
        // `if` is projected into executable edges, so it is a structured
        // region rather than an opaque compatibility barrier.
        assert_eq!(structured.opaque_regions().count(), 0);
        assert_eq!(structured.structured_regions().count(), 1);
        assert!(structured.world_state_ssa().is_none());

        let ir = crate::lowering::lower_to_ir("puts hello", &registry());
        let explicit = crate::semantic_analysis::SemanticAnalysisBundle::build(
            &registry(),
            Some(test_context()),
            &ir.top_level,
            crate::dispatch_proof::DispatchEntryAssumption::PristineRegistryWorld,
        );
        assert!(explicit.executable().world_state_ssa().is_some());

        let legacy = CompilationUnit::build_for("puts hello", &registry(), false);
        assert!(matches!(
            legacy.top_level.semantic_facts.executable(),
            crate::semantic_analysis::ExecutableAnalysisAvailability::ContextUnavailable
        ));
    }

    #[test]
    fn a_method_and_a_lambda_with_the_same_label_keep_their_own_cfgs() {
        let source = r"oo::class create ::oo {
    method apply#0 {} {set methodLocal method; return $methodLocal}
}
apply {{} {set lambdaLocal lambda; return $lambdaLocal} ::oo}
";
        let context = tcl_registry::model::ingress::static_context_for("tcl9.0");
        let registry = context.commands();
        let profile = registry.profile().expect("Tcl 9.0 profile");
        let cu = CompilationUnit::build_for_profile(source, registry, false, profile);
        let label = "::oo::apply#0";
        let method = cu.methods.get(label).expect("matching method");
        let lambda = cu.body_units.get(label).expect("matching lambda");
        assert!(method.ssa.var_symbol("methodLocal").is_some());
        assert!(
            lambda.ssa.var_symbol("lambdaLocal").is_some(),
            "the lambda must retain its own local even when a method has its label",
        );
    }

    #[test]
    fn deep_semantic_analysis_materialises_every_retained_body_sidecar() {
        let deep = CompilationUnit::build_for_profile(
            "proc p {} { puts hello }\nnamespace eval ::n { puts body }\n",
            &registry(),
            false,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
        .with_deep_semantic_analysis(&registry(), Some(test_context()));
        // The top-level source contains a structural `namespace eval` whose
        // completion switch is not yet representable by the common world-SSA
        // planner. Deep inspection must still retain executable facts and the
        // typed `WorldStateDeclined` outcome rather than requiring a graph.
        assert!(
            deep.top_level
                .semantic_facts
                .executable()
                .function()
                .is_some()
        );
        assert!(
            deep.procedures
                .get("::p")
                .unwrap()
                .semantic_facts
                .executable()
                .function()
                .is_some()
        );
        assert!(
            deep.body_units.values().all(|unit| unit
                .semantic_facts
                .executable()
                .function()
                .is_some())
        );
    }

    #[test]
    fn functions_iterator_yields_top_plus_procs() {
        let cu = CompilationUnit::build_for(
            "proc foo {} {return 1}\nproc bar {} {return 2}",
            &registry(),
            false,
        );
        let count = cu.functions().count();
        assert_eq!(count, cu.procedures.len() + 1);
    }

    /// Interprocedural call-site literal seeding (TP/FP/TN/FN suite for
    /// [`collect_call_site_constants`] / [`params_constants_from_call_sites`]).
    ///
    /// The units are built as the whole program (`build_closed_world`): a
    /// unit on its own seeds nothing (#2134), so every verdict would hold
    /// vacuously.
    mod call_site_param_constants {
        use super::*;
        use crate::analyses::LatticeValue;

        /// FN regression: a call from inside a `TclOO` method body to an
        /// ordinary user proc is a real caller with a differing argument,
        /// but methods are built in a *separate* pass that runs after the
        /// call-site scan. Without
        /// `build_extra_call_site_scan_contexts` the scan sees only the one
        /// external `helper a` call and wrongly seeds `mode` as the constant
        /// `"a"`.
        #[test]
        fn call_site_inside_tcloo_method_body_is_not_missed() {
            let reg = registry();
            let src = "
                proc helper {mode} {
                    if {$mode eq \"a\"} { set r 1 } else { set r 2 }
                }
                oo::class create Widget {
                    method go {} { helper b }
                }
                helper a
                [Widget new] go
            ";
            let cu = build_closed_world(src, &reg);
            let f = cu.procedures.get("::helper").expect("helper analysed");
            assert!(
                !folds_condition_mentioning(f, "mode"),
                "helper is called with both \"a\" (external) and \"b\" (from the method body); must not fold: {:?}",
                f.sccp.constant_branches,
            );
        }

        /// FN regression: a call reached only via a `namespace import` alias
        /// is a real caller with a differing argument, but
        /// `resolve_internal_call` alone only tries the caller's own
        /// namespace and the global one — it doesn't know about imports, so
        /// the call site would vanish from the evidence.
        #[test]
        fn call_site_via_namespace_import_alias_is_not_missed() {
            let reg = registry();
            let src = "
                namespace eval ::lib {
                    namespace export helper
                    proc helper {mode} {
                        if {$mode eq \"a\"} { set r 1 } else { set r 2 }
                    }
                }
                namespace eval ::app {
                    namespace import ::lib::helper
                    proc go {} { helper b }
                }
                ::lib::helper a
                ::app::go
            ";
            let cu = build_closed_world(src, &reg);
            let f = cu.procedures.get("::lib::helper").expect("helper analysed");
            assert!(
                !folds_condition_mentioning(f, "mode"),
                "helper is called with both \"a\" (direct) and \"b\" (via the ::app import); must not fold: {:?}",
                f.sccp.constant_branches,
            );
        }

        /// `::lib::helper` has two resolvable callers — one direct, one
        /// through a `namespace import ::lib::*` wildcard alias — and both
        /// pass `"prod"`.  Carries no `namespace export`: the scan resolves
        /// the import from the recorded directive (export *enforcement* is
        /// not modelled), and an export would cross the `EXPORTS_COMMAND`
        /// boundary the sibling test below exercises deliberately.
        const WILDCARD_IMPORT_SRC: &str = "
            namespace eval ::lib {
                proc helper {mode} {
                    if {$mode eq \"prod\"} { set r 1 } else { set r 2 }
                }
            }
            namespace eval ::app {
                namespace import ::lib::*
                proc go {} { helper prod }
            }
            ::lib::helper prod
            ::app::go
        ";

        /// TP control: a wildcard `namespace import ::lib::*` alias must
        /// still resolve correctly (not just exact-name imports), and the
        /// mechanism must still fold when every resolved caller — direct and
        /// imported — genuinely agrees on the literal.
        #[test]
        fn wildcard_namespace_import_alias_resolves_and_still_folds_when_uniform() {
            let reg = registry();
            let cu = build_closed_world(WILDCARD_IMPORT_SRC, &reg);
            let f = cu.procedures.get("::lib::helper").expect("helper analysed");
            assert!(
                folds_condition_mentioning(f, "mode"),
                "both the direct and the wildcard-imported caller pass \"prod\": {:?}",
                f.sccp.constant_branches,
            );
        }

        /// FP guard: adding `namespace export *` to the very
        /// same source must stop the fold — and, unlike a `source` boundary,
        /// must keep stopping it even when a host supplies a workspace view.
        /// An export publishes `::lib::helper` for *any* other unit to import
        /// and call with a different literal, including one in a different
        /// checkout that no project enumeration can reach.
        #[test]
        fn exported_namespace_declines_the_seed_even_with_a_workspace_view() {
            let reg = registry();
            let exported = WILDCARD_IMPORT_SRC.replace(
                "namespace eval ::lib {",
                "namespace eval ::lib {\n                namespace export *",
            );
            for cu in [
                CompilationUnit::build_for(&exported, &reg, false),
                build_closed_world(&exported, &reg),
            ] {
                let f = cu.procedures.get("::lib::helper").expect("helper analysed");
                assert!(
                    !folds_condition_mentioning(f, "mode"),
                    "`namespace export *` publishes helper beyond any enumerable project: {:?}",
                    f.sccp.constant_branches,
                );
            }
        }

        /// A proc reached only through a
        /// `namespace ensemble` `-map` redirection is a real caller the
        /// call-site scan cannot resolve — it has no model of ensemble
        /// dispatch. tclsh8.6/9.0-confirmed: with `namespace ensemble
        /// create -command myens -map {go helper}`, `myens go dev` prints
        /// `helper mode=dev`, so `mode` genuinely varies and must not fold.
        ///
        /// Nothing pinned that today. What makes it safe is *indirect*: the
        /// registry marks `namespace ensemble` with `Traits::EXPORTS_COMMAND`,
        /// which `params_constants_from_call_sites` treats as a boundary
        /// publishing the file's commands to callers it cannot enumerate, so
        /// the whole module declines seeding. Sound but blunt — narrowing
        /// that trait, or resolving *some* ensemble maps, would silently
        /// reopen the false-fold shape here. This test guards the mechanism,
        /// whatever replaces it: the fold must stay off unless a real
        /// ensemble-map resolution exists.
        #[test]
        fn ensemble_map_redirected_caller_does_not_fold_issue_979() {
            let reg = registry();
            let src = "
                proc helper {mode} {
                    if {$mode eq \"prod\"} { set r 1 } else { set r 2 }
                }
                helper prod
                helper prod
                namespace ensemble create -command myens -map {go helper}
                myens go dev
            ";
            for cu in [
                CompilationUnit::build_for(src, &reg, false),
                build_closed_world(src, &reg),
            ] {
                let f = cu.procedures.get("::helper").expect("helper analysed");
                assert!(
                    !folds_condition_mentioning(f, "mode"),
                    "`myens go dev` reaches helper with \"dev\" (tclsh8.6/9.0-confirmed), \
                     so mode is not caller-invariant: {:?}",
                    f.sccp.constant_branches,
                );
            }
        }

        /// FP guard: a `TclOO` method body resolves
        /// bare commands against the GLOBAL namespace, never the class's own
        /// namespace — tclsh8.6-confirmed live: `[::foo::Widget new] go`
        /// (method body `helper b`) calls `::helper`, never
        /// `::foo::Widget::helper`, even though the latter exists and is
        /// exactly what naively deriving the caller's namespace from the
        /// method's own qualified name (`::foo::Widget::go` → `::foo::Widget`)
        /// would try first. Before forcing method bodies to resolve against
        /// global, this misattributed the method's call to
        /// `::foo::Widget::helper` (folding a condition on a call that never
        /// actually happens) while simultaneously losing it as evidence for
        /// the real target `::helper` (which then wrongly folded on its one
        /// remaining, external-only literal).
        #[test]
        fn method_body_bare_call_resolves_against_global_not_class_namespace() {
            let reg = registry();
            let src = "
                namespace eval ::foo {
                    oo::class create Widget {
                        method go {} { helper b }
                    }
                }
                namespace eval ::foo::Widget {
                    proc helper {mode} {
                        if {$mode eq \"WRONG\"} { set r 1 } else { set r 2 }
                    }
                }
                proc helper {mode} {
                    if {$mode eq \"a\"} { set r 1 } else { set r 2 }
                }
                helper a
                [::foo::Widget new] go
            ";
            let cu = build_closed_world(src, &reg);
            let global_helper = cu.procedures.get("::helper").expect("::helper analysed");
            let ns_helper = cu
                .procedures
                .get("::foo::Widget::helper")
                .expect("::foo::Widget::helper analysed");
            assert!(
                !folds_condition_mentioning(global_helper, "mode"),
                "::helper is called with both \"a\" and \"b\" (the method body, once \
                 correctly resolved to global): {:?}",
                global_helper.sccp.constant_branches,
            );
            assert!(
                !folds_condition_mentioning(ns_helper, "mode"),
                "::foo::Widget::helper is never actually called by real Tcl semantics, \
                 so no call-site evidence should ever reach it: {:?}",
                ns_helper.sccp.constant_branches,
            );
        }

        /// FN regression: `uplevel #0
        /// { … }`'s body resolves bare commands against the GLOBAL
        /// namespace — tclsh8.6/9.0-confirmed live: `uplevel #0 { helper b
        /// }` inside `::foo::runIt` prints `GLOBAL helper mode=b`, never the
        /// `::foo::helper` sitting in the enclosing namespace.
        /// `Statement::UpFrame`'s body survives CFG construction as a block
        /// *statement*, which `scan_cfg_callers` (walking only
        /// `Call`/`Barrier`) skips entirely, so this real, differing call
        /// site would vanish from `::helper`'s evidence, leaving its one
        /// remaining caller's `"a"` to fold the condition.
        ///
        /// `build_extra_call_site_scan_contexts` builds a bare CFG for
        /// every *absolute* shift-`0` `UpFrame` body, resolved as `"::top"`
        /// — mirroring how a `TclOO` method body is forced global.
        ///
        /// `uplevel N` for any relative (non-`#0`) level stays out of scope:
        /// the target frame's namespace depends on the live call stack,
        /// which single-file static analysis cannot decide — a documented,
        /// permanent approximation.
        #[test]
        fn uplevel_zero_body_resolves_against_global_not_enclosing_namespace() {
            let reg = registry();
            let src = "
                namespace eval ::foo {
                    proc helper {mode} {
                        if {$mode eq \"WRONG\"} { set r 1 } else { set r 2 }
                    }
                    proc runIt {} {
                        uplevel #0 { helper b }
                    }
                }
                proc helper {mode} {
                    if {$mode eq \"a\"} { set r 1 } else { set r 2 }
                }
                helper a
                ::foo::runIt
            ";
            let cu = build_closed_world(src, &reg);
            let global_helper = cu.procedures.get("::helper").expect("::helper analysed");
            let ns_helper = cu
                .procedures
                .get("::foo::helper")
                .expect("::foo::helper analysed");
            assert!(
                !folds_condition_mentioning(global_helper, "mode"),
                "::helper is called with both \"a\" and \"b\" (uplevel #0, once correctly \
                 resolved to global): {:?}",
                global_helper.sccp.constant_branches,
            );
            assert!(
                !folds_condition_mentioning(ns_helper, "mode"),
                "::foo::helper is never actually called by real Tcl semantics: {:?}",
                ns_helper.sccp.constant_branches,
            );
        }

        /// MISCOMPILE regression: `uplevel 0 { … }` is the *relative*
        /// current-frame form and must NOT be treated as the absolute global
        /// form. Encoding `#0` and `0` as the same `frame_shift == 0` resolves
        /// this body against `"::top"`, losing `::foo::helper`'s only varying
        /// call site — folding a branch that real Tcl reaches both ways.
        ///
        /// On tclsh8.6 and tclsh9.0: inside
        /// `::foo::runIt`, `uplevel #0 { helper b }` prints `GLOBAL helper`
        /// while `uplevel 0 { helper c }` prints `FOO helper`.
        #[test]
        fn uplevel_bare_zero_body_resolves_against_the_enclosing_namespace() {
            let reg = registry();
            let src = "
                namespace eval ::foo {
                    proc helper {mode} {
                        if {$mode eq \"a\"} { set r 1 } else { set r 2 }
                    }
                    proc runIt {} {
                        uplevel 0 { helper b }
                    }
                }
                ::foo::helper a
                ::foo::runIt
            ";
            let cu = build_closed_world(src, &reg);
            let helper = cu
                .procedures
                .get("::foo::helper")
                .expect("::foo::helper analysed");
            assert!(
                !folds_condition_mentioning(helper, "mode"),
                "`uplevel 0` runs in the current frame, so ::foo::helper sees both \
                 \"a\" (direct) and \"b\" (the uplevel body): {:?}",
                helper.sccp.constant_branches,
            );
        }

        /// Approximation pin: a *relative* `uplevel N { … }`
        /// keeps resolving against the enclosing unit's own namespace. The
        /// target frame's namespace depends on the live call stack, so this
        /// is a deliberate, permanent approximation — but it must stay an
        /// approximation that still *counts* the call site, not one that
        /// drops it. `::foo::helper` here sees both `"a"` and `"b"`.
        #[test]
        fn uplevel_relative_body_keeps_the_enclosing_units_namespace() {
            let reg = registry();
            let src = "
                namespace eval ::foo {
                    proc helper {mode} {
                        if {$mode eq \"a\"} { set r 1 } else { set r 2 }
                    }
                    proc runIt {} {
                        uplevel 1 { helper b }
                    }
                }
                ::foo::helper a
                ::foo::runIt
            ";
            let cu = build_closed_world(src, &reg);
            let helper = cu
                .procedures
                .get("::foo::helper")
                .expect("::foo::helper analysed");
            assert!(
                !folds_condition_mentioning(helper, "mode"),
                "::foo::helper sees both \"a\" (direct) and \"b\" (the relative uplevel \
                 body, approximated to the enclosing namespace): {:?}",
                helper.sccp.constant_branches,
            );
        }

        /// FN guard for the `Traits::DEFINES_PROCEDURE` body-recursion skip
        /// a definition body is not re-walked from the
        /// definition site, so its call sites must still arrive through the
        /// defined procedure's *own* CFG. A conditionally-defined proc is
        /// the shape most at risk — its `proc` call is not a plain top-level
        /// statement.
        #[test]
        fn conditionally_defined_proc_body_call_sites_are_still_counted() {
            let reg = registry();
            let src = "
                proc helper {mode} {
                    if {$mode eq \"a\"} { set r 1 } else { set r 2 }
                }
                if {[info exists ::env(X)]} {
                    proc runIt {} { helper b }
                }
                helper a
                runIt
            ";
            let cu = build_closed_world(src, &reg);
            let helper = cu.procedures.get("::helper").expect("::helper analysed");
            assert!(
                !folds_condition_mentioning(helper, "mode"),
                "::helper is called with both \"a\" and \"b\" (the conditionally-defined \
                 runIt's body): {:?}",
                helper.sccp.constant_branches,
            );
        }

        /// FP guard: `namespace eval ::other { … }`
        /// runs its body in `::other`, never the enclosing proc's own
        /// namespace — tclsh8.6-confirmed live: a bare call inside such a
        /// block, nested arbitrarily deep inside an unrelated proc, still
        /// resolves against `::other`. Before threading the block's real
        /// target namespace into its body-unit qname
        /// (`register_body_unit`/`lower_namespace_eval`), every
        /// `namespace eval` body unit's qname reduced to the *global*
        /// namespace regardless of its actual target, so this call would
        /// have resolved (or misattributed) against global instead of
        /// `::other`.
        #[test]
        fn namespace_eval_body_nested_in_a_proc_resolves_against_its_own_namespace() {
            let reg = registry();
            let src = "
                namespace eval ::other {
                    proc helper {mode} {
                        if {$mode eq \"a\"} { set r 1 } else { set r 2 }
                    }
                }
                proc runIt {} {
                    namespace eval ::other { helper b }
                }
                ::other::helper a
                runIt
            ";
            let cu = build_closed_world(src, &reg);
            let helper = cu
                .procedures
                .get("::other::helper")
                .expect("::other::helper analysed");
            assert!(
                !folds_condition_mentioning(helper, "mode"),
                "::other::helper is called with both \"a\" (direct) and \"b\" (via the \
                 namespace eval block nested inside runIt): {:?}",
                helper.sccp.constant_branches,
            );
        }

        /// Namespace-resolution regression: `apply {params body
        /// ns}`'s third element names the namespace the body runs in, so a
        /// bare command word inside it resolves against *that* namespace.
        /// `lower_apply` computed the right `body_ns` and lowered the body
        /// against it, then registered the body unit under the bare `apply`
        /// marker — whose qname puts it in the global namespace. The call
        /// site was attributed to a `::helper` that does not exist and
        /// vanished from `::foo::helper`'s evidence, folding a branch real
        /// Tcl reaches both ways.
        ///
        /// On tclsh8.6 and tclsh9.0: inside `::foo::runIt`,
        /// `apply {{x} { helper $x } ::foo} b`
        /// returns 2 — the `else` arm of `::foo::helper` — while the direct
        /// `::foo::helper a` returns 1.
        #[test]
        fn apply_with_a_namespace_element_resolves_the_body_against_it() {
            let reg = registry();
            let src = "
                namespace eval ::foo {
                    proc helper {mode} {
                        if {$mode eq \"a\"} { set r 1 } else { set r 2 }
                    }
                    proc runIt {} {
                        apply {{x} { helper $x } ::foo} b
                    }
                }
                ::foo::helper a
                ::foo::runIt
            ";
            let cu = build_closed_world(src, &reg);
            let helper = cu
                .procedures
                .get("::foo::helper")
                .expect("::foo::helper analysed");
            assert!(
                !folds_condition_mentioning(helper, "mode"),
                "::foo::helper is called with both \"a\" (direct) and \"b\" (through the \
                 ::foo-pinned lambda): {:?}",
                helper.sccp.constant_branches,
            );
        }

        /// The two-element form is unchanged: with no namespace element,
        /// `apply` runs the body in the *global* namespace, not the caller's
        /// (Tcl `apply` manual). So the enclosing namespace's `helper` is
        /// genuinely never called from the lambda and keeps its fold.
        #[test]
        fn apply_without_a_namespace_element_still_resolves_globally() {
            let reg = registry();
            let src = "
                namespace eval ::foo {
                    proc helper {mode} {
                        if {$mode eq \"a\"} { set r 1 } else { set r 2 }
                    }
                    proc runIt {} {
                        apply {{x} { helper $x }} b
                    }
                }
                ::foo::helper a
                ::foo::runIt
            ";
            let cu = build_closed_world(src, &reg);
            let helper = cu
                .procedures
                .get("::foo::helper")
                .expect("::foo::helper analysed");
            assert!(
                folds_condition_mentioning(helper, "mode"),
                "an unpinned lambda body resolves globally, so ::foo::helper only ever \
                 sees the direct \"a\": {:?}",
                helper.sccp.constant_branches,
            );
        }

        /// Build `src` under a **closed world**: an empty cross-file evidence
        /// set, which is the host asserting "I enumerated the project and no
        /// other file calls into this one" — the semantics for a file that is
        /// genuinely the whole program.
        fn build_closed_world(src: &str, reg: &CommandRegistry) -> CompilationUnit {
            CompilationUnit::build_closed_world(src, reg, None)
        }

        /// True if any constant-branch condition recorded for `fu` mentions
        /// `needle` (a variable name) — the ambient SCCP-fold check the I230
        /// diagnostic, and the O101/O107 optimiser suggestions, all key off.
        fn folds_condition_mentioning(fu: &FunctionUnit, needle: &str) -> bool {
            fu.sccp
                .constant_branches
                .iter()
                .any(|b| b.condition.contains(needle))
        }

        /// FN: a proc declared inside a `namespace eval` block recurses into
        /// itself by its *bare* name. A resolver that only tries
        /// global-qualified spellings of the command word can never match the
        /// proc's namespaced qualified name — the recursive call (whose
        /// argument necessarily varies call to call) vanishes from the
        /// call-site scan, leaving only the one external caller's literal `0`
        /// visible. `params_constants_from_call_sites` would then seed `count`
        /// as the compile-time constant `0`, folding the always-alternating
        /// `$count & 1` parity check to a fixed `false` — exactly the
        /// reported false positive.
        #[test]
        fn namespaced_recursive_proc_parity_check_is_not_constant_folded() {
            let reg = registry();
            let src = "
                namespace eval ::graph {
                    proc dfs {count} {
                        if {$count & 1} {
                            set parity odd
                        } else {
                            set parity even
                        }
                        if {$count < 3} {
                            dfs [expr {$count + 1}]
                        }
                    }
                }
                ::graph::dfs 0
            ";
            let cu = build_closed_world(src, &reg);
            let dfs = cu.procedures.get("::graph::dfs").expect("dfs analysed");
            assert!(
                !folds_condition_mentioning(dfs, "count"),
                "recursive parity check on `count` must not fold to a constant: {:?}",
                dfs.sccp.constant_branches,
            );
        }

        /// TN control: the same shape at the *top level* (no namespace),
        /// where a bare recursive call resolves to the right un-namespaced
        /// qualified name on its own, must stay sound.
        #[test]
        fn top_level_recursive_proc_parity_check_is_not_constant_folded() {
            let reg = registry();
            let src = "
                proc count_up {n} {
                    if {$n & 1} { set p odd } else { set p even }
                    if {$n < 3} { count_up [expr {$n + 1}] }
                }
                count_up 0
            ";
            let cu = build_closed_world(src, &reg);
            let f = cu.procedures.get("::count_up").expect("count_up analysed");
            assert!(
                !folds_condition_mentioning(f, "n"),
                "recursive parity check on `n` must not fold to a constant: {:?}",
                f.sccp.constant_branches,
            );
        }

        /// TP control: the interprocedural seed must still fire for a
        /// genuinely proc-call-invariant parameter — two callers (one via a
        /// same-namespace bare call, proving the namespace-aware resolver
        /// still positively resolves, not just negatively declines) passing
        /// the identical literal. The top level calls both, as only a
        /// procedure code in the program enters is seeded (#2522).
        #[test]
        fn two_same_namespace_callers_with_uniform_literal_still_folds() {
            let reg = registry();
            let src = "
                namespace eval ::a {
                    proc go {mode} {
                        if {$mode eq \"prod\"} { set r 1 } else { set r 2 }
                    }
                    proc caller1 {} { go prod }
                    proc caller2 {} { go prod }
                }
                ::a::caller1
                ::a::caller2
            ";
            let cu = build_closed_world(src, &reg);
            let go = cu.procedures.get("::a::go").expect("go analysed");
            assert!(
                folds_condition_mentioning(go, "mode"),
                "two same-namespace callers passing the identical literal should still fold: {:?}",
                go.sccp.constant_branches,
            );
        }

        /// FP guard: two same-leaf-name procs in different namespaces must
        /// never be conflated by a bare same-namespace call — `::a::go`'s
        /// only caller passes `"same"`; `::b::go`'s only caller passes
        /// `"different"`. Each must fold to *its own* literal, not the
        /// other's — a namespace-blind resolver matches neither bare call to a
        /// real proc. The top level calls `::a::caller`, as only a procedure
        /// code in the program enters is seeded (#2522).
        #[test]
        fn sibling_namespace_procs_with_same_leaf_name_are_not_conflated() {
            let reg = registry();
            let src = "
                namespace eval ::a {
                    proc go {mode} {
                        if {$mode eq \"same\"} { set r 1 } else { set r 2 }
                    }
                    proc caller {} { go same }
                }
                namespace eval ::b {
                    proc go {mode} {
                        if {$mode eq \"same\"} { set r 1 } else { set r 2 }
                    }
                }
                ::b::go different
                ::a::caller
            ";
            let cu = build_closed_world(src, &reg);
            let a_go = cu.procedures.get("::a::go").expect("::a::go analysed");
            let b_go = cu.procedures.get("::b::go").expect("::b::go analysed");
            assert!(
                folds_condition_mentioning(a_go, "mode"),
                "::a::go's sole caller passes a uniform literal, should fold: {:?}",
                a_go.sccp.constant_branches,
            );
            assert!(
                b_go.sccp
                    .constant_branches
                    .iter()
                    .any(|b| b.condition.contains("mode") && !b.value),
                "::b::go's sole caller passes \"different\", condition should fold false: {:?}",
                b_go.sccp.constant_branches,
            );
        }

        /// FP guard: a `rename` that could redirect a *different* command
        /// onto the callee's own name must disqualify the seed, even though
        /// every call site this scan can see (all made before the rename,
        /// textually) passes a uniform literal — `trusts_proc_binding` is
        /// flow-insensitive/whole-module by design (matching the identical
        /// gate already trusted for the optimiser's O103 proc-call fold), so
        /// it can't assume the calls happen before the rename takes effect.
        #[test]
        fn rename_onto_callee_name_disqualifies_call_site_seed() {
            let reg = registry();
            let src = "
                proc helper {mode} {
                    if {$mode eq \"prod\"} { set x 1 } else { set x 2 }
                }
                proc other {mode} {
                    if {$mode eq \"prod\"} { set y 3 } else { set y 4 }
                }
                helper prod
                helper prod
                rename other helper
            ";
            let cu = build_closed_world(src, &reg);
            let helper = cu.procedures.get("::helper").expect("helper analysed");
            assert!(
                !folds_condition_mentioning(helper, "mode"),
                "a callee whose name is later rebound must not fold on stale call-site evidence: {:?}",
                helper.sccp.constant_branches,
            );
        }

        /// TN control and documented scope boundary: a dynamic (non-literal)
        /// call-site head elsewhere in the module is simply unresolvable —
        /// it contributes no evidence for or against any proc's params,
        /// exactly like any other call this scan can't attribute to a
        /// specific callee. `helper`'s own two uniform-literal callers still
        /// fold. Closing the residual "the dynamic call might secretly
        /// target `helper` too" gap would need a value-set fact for `$cmd`
        /// this pass runs too early in the pipeline to have (it produces
        /// the very SCCP seed such a fact would depend on) — a pre-existing
        /// limitation of this call-site scan, not a regression.
        #[test]
        fn dynamic_dispatch_elsewhere_does_not_disqualify_an_unrelated_seed() {
            let reg = registry();
            let src = "
                proc helper {mode} {
                    if {$mode eq \"prod\"} { set x 1 } else { set x 2 }
                }
                helper prod
                helper prod
                set cmd helper
                $cmd prod
            ";
            let cu = build_closed_world(src, &reg);
            let helper = cu.procedures.get("::helper").expect("helper analysed");
            assert!(
                folds_condition_mentioning(helper, "mode"),
                "an unrelated dynamic call site must not disqualify helper's own uniform-literal seed: {:?}",
                helper.sccp.constant_branches,
            );
        }

        /// FN regression: a call site embedded inside a `catch { … }` body is
        /// a real caller with a differing argument, but `catch`'s body is an
        /// `ArgRole::Body` argument of the *builtin* `catch` — never a user
        /// proc — so a flat, one-level call-site walk resolves `catch`,
        /// finds no matching proc, and moves on without ever noticing the
        /// `isEven 4` sitting inside it. Before recursing into `ArgRole::Body`
        /// arguments, this scan only ever saw the one external `isEven 3`
        /// call, so it wrongly seeded `n` as the constant `3`.
        #[test]
        fn call_site_inside_catch_body_is_not_missed() {
            let reg = registry();
            let src = "
                proc is_even {n} {
                    if {$n % 2 == 0} { return 1 } else { return 0 }
                }
                proc main {} {
                    is_even 3
                    catch { is_even 4 }
                }
            ";
            let cu = build_closed_world(src, &reg);
            let f = cu.procedures.get("::is_even").expect("is_even analysed");
            assert!(
                !folds_condition_mentioning(f, "n"),
                "is_even is called with both 3 and 4 (the latter inside `catch`); must not fold: {:?}",
                f.sccp.constant_branches,
            );
        }

        /// FN regression, `uplevel` flavour: a literal `uplevel {…}` body is
        /// an `ArgRole::Body` argument of the builtin `uplevel`, exactly like
        /// `catch`'s.
        #[test]
        fn call_site_inside_uplevel_body_is_not_missed() {
            let reg = registry();
            let src = "
                proc is_even {n} {
                    if {$n % 2 == 0} { return 1 } else { return 0 }
                }
                proc main {} {
                    is_even 3
                    uplevel 1 { is_even 4 }
                }
            ";
            let cu = build_closed_world(src, &reg);
            let f = cu.procedures.get("::is_even").expect("is_even analysed");
            assert!(
                !folds_condition_mentioning(f, "n"),
                "is_even is called with both 3 and 4 (the latter inside `uplevel`); must not fold: {:?}",
                f.sccp.constant_branches,
            );
        }

        /// TN control: an unrelated call inside a `catch` body must not
        /// disqualify a *different*, genuinely call-site-invariant proc's
        /// seed — the recursive Body-arg scan must attribute evidence to the
        /// right callee, not blanket-disqualify everything the way the
        /// (reverted) dynamic-dispatch wildcard did.
        #[test]
        fn unrelated_catch_body_does_not_disqualify_a_different_proc() {
            let reg = registry();
            let src = "
                proc helper {mode} {
                    if {$mode eq \"prod\"} { set x 1 } else { set x 2 }
                }
                proc noisy {} {
                    catch { nonexistentCommand abc }
                }
                helper prod
                helper prod
                noisy
            ";
            let cu = build_closed_world(src, &reg);
            let helper = cu.procedures.get("::helper").expect("helper analysed");
            assert!(
                folds_condition_mentioning(helper, "mode"),
                "an unrelated catch body must not disqualify helper's own uniform-literal seed: {:?}",
                helper.sccp.constant_branches,
            );
        }

        /// FP guard: a `package provide` file may export procs another file
        /// calls with a different literal — this (single-file) compilation
        /// unit can never see that caller, so it must never seed from the
        /// call sites it happens to see locally.
        #[test]
        fn package_provide_file_disqualifies_every_seed() {
            let reg = registry();
            let src = "
                package provide mylib 1.0
                proc helper {mode} {
                    if {$mode eq \"prod\"} { set x 1 } else { set x 2 }
                }
                helper prod
                helper prod
            ";
            let cu = build_closed_world(src, &reg);
            let helper = cu.procedures.get("::helper").expect("helper analysed");
            assert!(
                !folds_condition_mentioning(helper, "mode"),
                "a package-providing file must not seed from locally-visible call sites: {:?}",
                helper.sccp.constant_branches,
            );
        }

        /// TN control: a plain script with no `package provide` keeps
        /// folding — the guard above must be scoped to the specific
        /// evidence (`package provide` presence), not silently disable the
        /// whole mechanism.
        #[test]
        fn non_package_file_is_unaffected_by_package_provide_guard() {
            let reg = registry();
            let src = "
                proc helper {mode} {
                    if {$mode eq \"prod\"} { set x 1 } else { set x 2 }
                }
                helper prod
                helper prod
            ";
            let cu = build_closed_world(src, &reg);
            let helper = cu.procedures.get("::helper").expect("helper analysed");
            assert!(
                folds_condition_mentioning(helper, "mode"),
                "no package-provide in this file, seed should still fold: {:?}",
                helper.sccp.constant_branches,
            );
        }

        /// FP guard: `package provide` merely *mentioned* in a comment must
        /// not disable the interprocedural seed — the guard checks the lowered
        /// IR for a real, resolved invocation, not a raw-text substring match
        /// over the whole file.
        #[test]
        fn package_provide_mentioned_only_in_a_comment_does_not_disqualify() {
            let reg = registry();
            let src = "
                # this file does not package provide anything itself
                proc helper {mode} {
                    if {$mode eq \"prod\"} { set x 1 } else { set x 2 }
                }
                helper prod
                helper prod
            ";
            let cu = build_closed_world(src, &reg);
            let helper = cu.procedures.get("::helper").expect("helper analysed");
            assert!(
                folds_condition_mentioning(helper, "mode"),
                "a comment merely mentioning the phrase must not disqualify: {:?}",
                helper.sccp.constant_branches,
            );
        }

        /// FN guard: a real `package provide` invocation must still
        /// disqualify the seed even when it is spelled with unusual
        /// whitespace or fully namespace-qualified — cases a
        /// `source.contains("package provide")` substring check would miss.
        #[test]
        fn package_provide_with_unusual_spelling_still_disqualifies() {
            let reg = registry();
            let src = "
                ::package\tprovide mylib 1.0
                proc helper {mode} {
                    if {$mode eq \"prod\"} { set x 1 } else { set x 2 }
                }
                helper prod
                helper prod
            ";
            let cu = build_closed_world(src, &reg);
            let helper = cu.procedures.get("::helper").expect("helper analysed");
            assert!(
                !folds_condition_mentioning(helper, "mode"),
                "a real (if oddly-spelled) package provide must still disqualify: {:?}",
                helper.sccp.constant_branches,
            );
        }

        /// Two-file repro: `lib.tcl` has **no** `package provide`, so the
        /// provide guard never fires; its only two visible callers both pass
        /// `"prod"`, so seeding `mode` as that constant folds the condition —
        /// even though `main.tcl` `source`s it and calls `helper dev`.
        mod cross_file {
            use super::*;
            use crate::unit_scope::CallSiteEvidence;

            /// A plain library file, no `package provide`, whose in-file
            /// callers agree.
            const LIB: &str = "
                proc helper {mode} {
                    if {$mode eq \"prod\"} { set r 1 } else { set r 2 }
                }
                helper prod
                helper prod
            ";

            /// Sources the library and calls its proc with a literal
            /// `lib.tcl` never sees.
            const MAIN: &str = "
                source lib.tcl
                helper dev
            ";

            /// Cross-file evidence a host builds from `other`, resolved
            /// against the procedures `LIB` declares.
            fn evidence_from(other: &str, reg: &CommandRegistry) -> CallSiteEvidence {
                let known: HashSet<String> = ["::helper".to_owned()].into_iter().collect();
                crate::unit_scope::scan_source_call_sites(
                    other,
                    reg,
                    None,
                    tcl_registry::model::ingress::resolve_environment("").analyser_profile(),
                    &known,
                    &[],
                )
            }

            fn build_with_evidence(
                src: &str,
                reg: &CommandRegistry,
                evidence: &CallSiteEvidence,
            ) -> CompilationUnit {
                CompilationUnit::build_with_options(
                    src,
                    UnitBuildOptions {
                        registry: reg,
                        defer_top_level: false,
                        config: tcl_lexer::LexerConfig::default(),
                        dialect: None,
                        external_call_sites: Some(evidence),
                        source_binding_files: None,
                        declared_commands: None,
                        other_irules: None,
                    },
                )
            }

            /// A unit built without a view says whether an empty one would
            /// seed it, and agrees with the unit that has the view (#3556).
            #[test]
            fn a_unit_knows_whether_an_empty_view_would_seed_it() {
                let reg = registry();
                let empty = CallSiteEvidence::default();
                for (tail, seeded) in [
                    ("helper prod", true),
                    ("helper prod\nhelper dev", false),
                    ("package provide lib 1.0\nhelper prod", false),
                    ("", false),
                ] {
                    let src = format!("proc helper {{mode}} {{ return $mode }}\n{tail}\n");
                    let alone = CompilationUnit::build_for(&src, &reg, false);
                    let viewed = build_with_evidence(&src, &reg, &empty);
                    assert_eq!(alone.host_view_would_seed(), seeded, "{tail}");
                    assert_eq!(
                        !viewed.caller_scope.param_constants_by_proc.is_empty(),
                        seeded,
                        "{tail}"
                    );
                    assert!(!viewed.host_view_would_seed(), "{tail}");
                }
            }

            /// FP guard — the reported bug. With `main.tcl`'s `helper dev`
            /// merged in, `mode` has two distinct literals and must not fold.
            #[test]
            fn sourcing_file_with_a_differing_literal_retracts_the_fold() {
                let reg = registry();
                let evidence = evidence_from(MAIN, &reg);
                let cu = build_with_evidence(LIB, &reg, &evidence);
                let helper = cu.procedures.get("::helper").expect("helper analysed");
                assert!(
                    !folds_condition_mentioning(helper, "mode"),
                    "main.tcl calls helper with \"dev\"; lib.tcl must not fold on \"prod\": {:?}",
                    helper.sccp.constant_branches,
                );
            }

            /// The evidence itself, before any lattice: the cross-file scan
            /// must attribute `helper dev` to `::helper` at position 0.
            #[test]
            fn cross_file_scan_attributes_the_call_to_the_library_proc() {
                let reg = registry();
                let evidence = evidence_from(MAIN, &reg);
                let helper = evidence.get("::helper").expect("helper call recorded");
                assert_eq!(helper.uniform_literal_at(0), Some("dev"));
            }

            /// TP control — the mechanism must still fold when the other file
            /// agrees. `main.tcl` passing `prod` too leaves one literal
            /// across the whole project, so the seed is sound and fires.
            #[test]
            fn sourcing_file_agreeing_on_the_literal_still_folds() {
                let reg = registry();
                let evidence = evidence_from("source lib.tcl\nhelper prod\n", &reg);
                let cu = build_with_evidence(LIB, &reg, &evidence);
                let helper = cu.procedures.get("::helper").expect("helper analysed");
                assert!(
                    folds_condition_mentioning(helper, "mode"),
                    "every caller in the project passes \"prod\"; the seed is sound: {:?}",
                    helper.sccp.constant_branches,
                );
            }

            /// TN control — a workspace file that never mentions `helper`
            /// contributes no evidence and must not disturb the fold.
            #[test]
            fn unrelated_workspace_file_contributes_nothing() {
                let reg = registry();
                let evidence = evidence_from("proc other {x} { return $x }\nother 1\n", &reg);
                assert!(evidence.is_empty(), "no call to ::helper was written");
                let cu = build_with_evidence(LIB, &reg, &evidence);
                let helper = cu.procedures.get("::helper").expect("helper analysed");
                assert!(
                    folds_condition_mentioning(helper, "mode"),
                    "an unrelated file must not retract a sound fold: {:?}",
                    helper.sccp.constant_branches,
                );
            }

            /// FN guard — a cross-file caller reached through a *dynamic*
            /// argument is still a caller. `helper $mode` in `main.tcl`
            /// poisons position 0, so the fold is retracted even though no
            /// second literal was ever written.
            #[test]
            fn cross_file_dynamic_argument_poisons_the_position() {
                let reg = registry();
                let evidence = evidence_from("set m dev\nhelper $m\n", &reg);
                let cu = build_with_evidence(LIB, &reg, &evidence);
                let helper = cu.procedures.get("::helper").expect("helper analysed");
                assert!(
                    !folds_condition_mentioning(helper, "mode"),
                    "a cross-file caller with a non-literal argument must retract the fold: {:?}",
                    helper.sccp.constant_branches,
                );
            }

            /// FN guard — a cross-file *deferred* caller (`after 0 helper`,
            /// a `-command` callback, `trace add variable`) invokes the proc
            /// with words appended at runtime, so no position is uniform.
            /// The callback slot comes from `ArgRole::CommandPrefix`, not a
            /// command-name list in the compiler.
            #[test]
            fn cross_file_command_prefix_callback_poisons_every_position() {
                let reg = registry();
                let evidence = evidence_from("after 0 helper\n", &reg);
                let cu = build_with_evidence(LIB, &reg, &evidence);
                let helper = cu.procedures.get("::helper").expect("helper analysed");
                assert!(
                    !folds_condition_mentioning(helper, "mode"),
                    "a deferred cross-file callback appends unknown words: {:?}",
                    helper.sccp.constant_branches,
                );
            }

            /// FN guard — a cross-file `rename` moves `helper`'s binding, so
            /// a call reaching it need not be one any scan attributed to it.
            /// `command_mutations` only sees the file being compiled, so
            /// without this the rebinding is invisible across files.
            #[test]
            fn cross_file_rename_poisons_the_callee() {
                let reg = registry();
                let evidence = evidence_from("rename helper legacy_helper\n", &reg);
                let cu = build_with_evidence(LIB, &reg, &evidence);
                let helper = cu.procedures.get("::helper").expect("helper analysed");
                assert!(
                    !folds_condition_mentioning(helper, "mode"),
                    "another file renamed helper; its binding has moved: {:?}",
                    helper.sccp.constant_branches,
                );
            }

            /// A `source`ing file declines the seed on its own, as any unit
            /// without a host view does (#2134); with the project enumerated,
            /// its `source` boundary (`LOADS_EXTERNAL_UNIT`) is no longer a
            /// blind spot and the seed applies.
            #[test]
            fn a_file_that_sources_another_declines_the_seed_on_its_own() {
                let reg = registry();
                let src = "
                    source lib.tcl
                    proc local {mode} {
                        if {$mode eq \"prod\"} { set r 1 } else { set r 2 }
                    }
                    local prod
                    local prod
                ";
                let cu = CompilationUnit::build_for(src, &reg, false);
                let f = cu.procedures.get("::local").expect("local analysed");
                assert!(
                    !folds_condition_mentioning(f, "mode"),
                    "the sourced file's script can call ::local with anything: {:?}",
                    f.sccp.constant_branches,
                );
                // …and with a workspace view that says otherwise, it folds.
                let empty = CallSiteEvidence::default();
                let closed = build_with_evidence(src, &reg, &empty);
                let f = closed.procedures.get("::local").expect("local analysed");
                assert!(
                    folds_condition_mentioning(f, "mode"),
                    "with the project enumerated, the boundary is no longer a blind spot: {:?}",
                    f.sccp.constant_branches,
                );
            }
        }

        /// FN regression pinned at the `LatticeValue` level (not just
        /// "no constant branch"): the seed for a genuinely-recursive
        /// parameter must never even reach `Const` for the parameter's
        /// version-0 lattice entry, confirming the fix operates at the SCCP
        /// seed itself (the deepest layer), not merely suppressing the
        /// downstream diagnostic.
        #[test]
        fn recursive_param_version_zero_is_never_const_in_lattice() {
            let reg = registry();
            let src = "
                namespace eval ::graph {
                    proc dfs {count} {
                        if {$count & 1} { set p odd } else { set p even }
                        if {$count < 3} { dfs [expr {$count + 1}] }
                    }
                }
                ::graph::dfs 0
            ";
            let cu = build_closed_world(src, &reg);
            let dfs = cu.procedures.get("::graph::dfs").expect("dfs analysed");
            let sym = dfs
                .ssa
                .var_symbol("count")
                .expect("count should be interned");
            let v0 = dfs.sccp.values.get(&(sym, 0));
            assert!(
                !matches!(v0, Some(LatticeValue::Const(_))),
                "recursive param's version-0 lattice entry must not be Const, got {v0:?}",
            );
        }
    }
}

#[cfg(test)]
mod smoke {
    use tcl_registry::CommandRegistry;

    use super::CompilationUnit;

    /// The canonical "lex -> parse -> segment -> IR -> CFG -> codegen-ready"
    /// pipeline on one tiny script, exercised through the same top-level
    /// entry point every real caller (analyser, optimiser, explorer) uses.
    #[test]
    fn smoke_compile_canonical_snippet() {
        let registry = CommandRegistry::build_default();
        let src = "proc double {n} { return [expr {$n * 2}] }\nset r [double 21]\n";
        let unit = CompilationUnit::build_for(src, &registry, false);
        assert!(
            unit.procedures.contains_key("::double"),
            "expected a lowered ::double procedure, got {:?}",
            unit.procedures.keys().collect::<Vec<_>>()
        );
        assert!(
            !unit.top_level.cfg.blocks.is_empty(),
            "top-level script must lower to a non-empty CFG"
        );
    }
}

/// A unit built for the *string* `"jim"` is built under Jim's grammar and
/// hands codegen the name `jim` — not the permissive fallback's grammar and
/// the name `tcl`, which would bypass the centralised resolution entirely.
#[cfg(test)]
mod jim_ingress_tests {
    use super::*;

    #[test]
    fn a_jim_unit_is_built_as_jim_end_to_end() {
        let registry = CommandRegistry::build_default();
        let unit = CompilationUnit::build_for_dialect("set x 1\n", &registry, false, "jim");
        assert_eq!(
            unit.ir_module.dialect.as_deref(),
            Some("jim"),
            "lowering hands codegen the document's own dialect name"
        );
        // (the unit does not expose its lexer config; the ingress test pins it)
        // And codegen, resolving that name, lands on Jim's grammar.
        let grammar = tcl_dialect::grammar_of_dialect_name(unit.ir_module.dialect.as_deref());
        assert_eq!(grammar.numbers, tcl_dialect::NumberSyntax::Jim080);
        assert_eq!(grammar.list_parse, tcl_dialect::ListParse::Lenient);
    }

    /// The alias spellings reach the same place.
    #[test]
    fn jim_aliases_build_the_same_unit() {
        let registry = CommandRegistry::build_default();
        for spelling in ["jimsh", "jimtcl"] {
            let unit = CompilationUnit::build_for_dialect("set x 1\n", &registry, false, spelling);
            assert_eq!(unit.ir_module.dialect.as_deref(), Some("jim"), "{spelling}");
        }
    }
}
