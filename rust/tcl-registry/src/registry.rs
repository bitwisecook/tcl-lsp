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

//! Command registry — lookup facade.
//!
//! Built once at startup from command spec modules, then queried by
//! every consumer. Supports dialect filtering and trait-membership
//! queries.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use rustc_hash::{FxHashMap, FxHashSet};

use crate::abbrev::{Keyword, KeywordTable, PrefixMatching};
use crate::arg_role::{AppendedArity, ArgRole};
use crate::arity::Arity;
use crate::body_kind::{BodyInterpreter, BodyKind};
use crate::definer::DefinitionBodyGrammar;
use crate::events::{
    DataCollectionAction, DataCollectionOperation, DataCollectionProtocol, EventHandlerPriority,
};
use crate::forms::CommandForm;
use crate::hooks::{AnalyserHookId, CodegenHookId, InlineCodegenHookId, LoweringHookId};
use crate::hover::CallbackTaintInput;
use crate::invocation_words::{
    CommandPrefixArguments, InvocationWord, VariableReadProjection, VariableWriteProjection,
};
use crate::lifecycle::{Lifecycle, LifecycleState};
use crate::resolved_invocation::{
    InvocationResolutionUnresolved, ResolvedInvocation, ResolvedSubcommand,
    StructuredInvocationResolution, SubcommandResolution,
};
use crate::side_effects::SideSwitchTarget;
use crate::spec::{BytePayloadSpec, ClassObjectReceiver, CommandSpec, OoContextFact, SubCommand};
use crate::stamp_window::StampSelection;
use crate::state_transition::{StateTransition, StateTransitions, TransitionSubject};
use crate::traits::Traits;
use crate::types::VarWriteTyping;
use crate::value_transfer::completion::ReturnDecoding;
use crate::{InvocationArguments, InvocationWords};
use tcl_dialect::model::Family;
use tcl_dialect::model::PackageFloor;
use tcl_dialect::model::SurfaceQuery;
use tcl_dialect::model::surface_admits;
use tcl_dialect::model::surface_breadth;
use tcl_dialect::model::surface_nearness;
use tcl_dialect::model::{SpecProvider, SpecSurface, SurfaceLayer, surface_provided_by};
use tcl_dialect::version_satisfies;

/// The trait union defining a **frame-sensitive** command — see
/// [`CommandRegistry::is_frame_sensitive`].
const FRAME_SENSITIVE_TRAITS: Traits = Traits::TERMINATES_BLOCK
    .union(Traits::TRANSFERS_CONTROL)
    .union(Traits::CREATES_SCOPE_ALIAS)
    .union(Traits::CREATES_BARRIER);

/// Resolved metadata for an iRules event — the result of
/// [`CommandRegistry::event_info`].
#[derive(Debug, Clone)]
pub struct EventInfo {
    /// The upper-cased event name as queried.
    pub event: String,
    /// Introduction / deprecation / retirement releases on the BIG-IP axis —
    /// explicit data, with an absent introducing release inheriting the axis
    /// baseline (15.0.0). Entirely unspecified for an unknown event.
    pub lifecycle: Lifecycle,
    /// The event's lifecycle state at the queried BIG-IP release.
    pub lifecycle_state: LifecycleState,
    /// Whether the event is a recognised iRules event.
    pub known: bool,
    /// `"init"` / `"once_per_connection"` / `"per_request"` / `"unknown"`.
    pub multiplicity: &'static str,
    /// Description prose, or `""` when none is recorded.
    pub description: String,
    /// Connection-side label, or `"unknown"` for an unrecognised event.
    pub side: &'static str,
    /// Transport string (`"tcp"`, `"tcp/udp"`, `""`), or `None` for an
    /// unrecognised event.
    pub transport: Option<String>,
    /// Profile types implied by the event, sorted.
    pub implied_profiles: Vec<&'static str>,
    /// Sorted names of every command valid in this event (empty when the
    /// event is unknown).
    pub valid_commands: Vec<String>,
}

/// How a registry-described control-flow body relates to its enclosing call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlArmSemantics {
    /// The body always runs once the enclosing command is reached.
    Always,
    /// Run-time selection decides whether the body runs.
    Selected,
    /// The body runs, but in a frame that cannot inherit caller locals.
    FrameBoundary,
    /// The body runs, but its completion is contained by the enclosing call.
    CompletionBoundary,
    /// The body is repeated over a **finite** collection the invocation
    /// itself supplies — `foreach` / `lmap` / the `foreach`-line family.
    ///
    /// Like [`Self::Uncertain`] it names no *selectable* execution: which
    /// iteration (or whether any at all) a body run belongs to is not
    /// statically decidable, so nothing may be read out of the body's
    /// environment. It differs in the one fact that *is* decidable — the loop
    /// runs a bounded number of times, so the construct terminates whenever
    /// its body does. A consumer asking "does control reach the next
    /// statement?" can therefore answer from the body alone, which it cannot
    /// do for [`Self::Uncertain`].
    BoundedIteration,
    /// The body is conditional or repeated in a way this descriptor does not
    /// statically select, and whose trip count it cannot bound either — a
    /// condition-driven `for` / `while`.
    Uncertain,
}

/// Registry-parsed kind of one `try` clause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TryClauseKind {
    /// `on code variableList script`, with the completion code the clause's
    /// selector names — one of the five standard spellings or an integer
    /// code, decoded by [`crate::completion::completion_code_selector`].
    On(crate::completion::CompletionCode),
    /// `trap pattern variableList script`.
    Trap,
    /// `finally script`.
    Finally,
}

/// Registry-owned word layout for one validated `try` clause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TryControlClause<'word> {
    /// Typed clause kind and, for `on`, its completion selector.
    pub kind: TryClauseKind,
    /// Selector word (`code` / error-code pattern), absent for `finally`.
    pub selector_index: Option<usize>,
    /// Handler variable-list word, absent for `finally`.
    pub variable_list_index: Option<usize>,
    /// Validated handler binding names in list order.
    pub variable_names: Vec<Cow<'word, str>>,
    /// An empty `trap` pattern is valid but has no specialised compile path.
    pub empty_trap_prefix: bool,
    /// Handler or finally body word.
    pub body_index: usize,
    /// Whether this handler's body is the `-` fallthrough marker.
    pub fallthrough: bool,
}

/// Registry-owned parsed layout of a complete valid `try` invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TryControlInvocation<'word> {
    /// Main try-body word.
    pub body_index: usize,
    /// Handler clauses followed by an optional final `finally` clause.
    pub clauses: Vec<TryControlClause<'word>>,
}

/// The completion effect of one concrete registry invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvocationCompletion {
    /// Execution may continue with the following statement.
    FallsThrough,
    /// A normal procedure result, optionally naming its result argument.
    ReturnsResult(Option<usize>),
    /// A non-normal or otherwise non-result completion ends this path.
    Terminates,
    /// Dynamic or invalid completion options prevent a sound classification.
    Unknown,
}

/// An exact control completion available from registry-declared semantics and
/// literal invocation options.
///
/// Unlike [`InvocationCompletion`], this retains the Tcl completion code a
/// surrounding `try` may match.  `ProcessExit` is intentionally separate:
/// `exit` does not produce a catchable Tcl completion and bypasses `finally`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExactInvocationCompletion {
    /// A Tcl completion code propagated through enclosing control constructs.
    Tcl(crate::completion::CompletionCode),
    /// Immediate interpreter-process termination.
    ProcessExit,
}

/// Registry-owned completion knowledge for a source-aware invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvocationCompletionKnowledge {
    /// A fully determined Tcl completion or process exit.
    Exact(ExactInvocationCompletion),
    /// `return -code $value` can either propagate return or reject the code.
    DynamicReturnOrError,
    /// A dynamic `exit` status either terminates the process or raises
    /// catchable Tcl error; it never has a normal continuation.
    ExitOrError,
    /// The invocation has a runtime-dependent completion.
    Dynamic,
}

/// Parse `exit ?returnCode?` after its descriptor has established the exact
/// one-word-or-omitted shape.  Tcl 8.x passes its argument through
/// `Tcl_GetIntFromObj`, which accepts `-UINT_MAX..=UINT_MAX` before the C cast;
/// Tcl 9.0+ instead uses `TclGetWideBitsFromObj`, accepting every integer
/// (including bignums) before truncating its low bits to the C exit status.
/// A literal rejected by its release's conversion is an ordinary catchable
/// error, not a process termination.
enum ExactProcessExitCompletion {
    ProcessExit,
    StaticError,
    Dynamic,
}

fn exact_process_exit_completion(
    args: crate::invocation_words::InvocationArguments<'_>,
    numbers: tcl_syntax::number::Numbers,
    version: Option<tcl_dialect::TclVersion>,
) -> ExactProcessExitCompletion {
    match args.get(0) {
        None => ExactProcessExitCompletion::ProcessExit,
        Some(_) => match args.literal_at(0) {
            // Tcl 9 intentionally asks its bit-preserving wide conversion,
            // not `Tcl_GetIntFromObj`: bignums are accepted and truncated to
            // a C `int` only at `Tcl_Exit`. Tcl 8.x's public conversion has
            // the fixed asymmetric `-UINT_MAX..=UINT_MAX` (32-bit) range.
            Some(value)
                if matches!(
                    version,
                    Some(tcl_dialect::TclVersion::V9_0 | tcl_dialect::TclVersion::V9_1)
                ) && matches!(
                    numbers.parse_whole(value),
                    Some(
                        tcl_syntax::number::Number::Int(_) | tcl_syntax::number::Number::Big { .. }
                    )
                ) =>
            {
                ExactProcessExitCompletion::ProcessExit
            }
            Some(value)
                if numbers.parse_wide(value).is_some_and(|value| {
                    (-i64::from(u32::MAX)..=i64::from(u32::MAX)).contains(&value)
                }) =>
            {
                ExactProcessExitCompletion::ProcessExit
            }
            Some(_) => ExactProcessExitCompletion::StaticError,
            None => ExactProcessExitCompletion::Dynamic,
        },
    }
}

fn parse_try_control_invocation<'word>(
    plan: &crate::ClausePlan,
    args: &[&'word str],
    numbers: tcl_syntax::number::Numbers,
) -> Option<TryControlInvocation<'word>> {
    // The clause grammar's walk decides the chain — which words introduce a
    // handler, which is `finally`, where the chain stops making sense — and
    // this reads each clause by its timing and its handler vocabulary, never
    // by a keyword.
    if plan.defect.is_some() {
        return None;
    }
    let (head, rest) = plan.clauses.split_first()?;
    let body_index = head.operand(ArgRole::Body)?;
    let mut clauses = Vec::with_capacity(rest.len());
    for (offset, clause) in rest.iter().enumerate() {
        let body_index = clause.operand(ArgRole::Body)?;
        match clause.timing {
            crate::clause_grammar::ClauseTiming::Always => clauses.push(TryControlClause {
                kind: TryClauseKind::Finally,
                selector_index: None,
                variable_list_index: None,
                variable_names: Vec::new(),
                empty_trap_prefix: false,
                body_index,
                fallthrough: false,
            }),
            crate::clause_grammar::ClauseTiming::Selected => {
                let (selector_index, handler) = clause.handler()?;
                let selector = *args.get(selector_index)?;
                let (kind, empty_trap_prefix) = match handler {
                    crate::value_transfer::HandlerMatch::CompletionCode => (
                        TryClauseKind::On(crate::completion::completion_code_selector(
                            selector, numbers,
                        )?),
                        false,
                    ),
                    crate::value_transfer::HandlerMatch::ErrorCodePrefix => {
                        if tcl_syntax::naming::is_dynamic_word(selector) {
                            return None;
                        }
                        let prefix = tcl_syntax::list::split_list(selector).ok()?;
                        (TryClauseKind::Trap, prefix.is_empty())
                    }
                };
                let variable_list_index = clause.operand(ArgRole::LoopVarList)?;
                let variable_list = *args.get(variable_list_index)?;
                if tcl_syntax::naming::is_dynamic_word(variable_list) {
                    return None;
                }
                let variable_names = tcl_syntax::list::split_list(variable_list).ok()?;
                if variable_names.len() > 2 {
                    return None;
                }
                // A marker with no later handler to run is Tcl's "last
                // non-finally clause must not have a body of `-`".
                let fallthrough = plan.falls_through(offset + 1);
                if fallthrough && clause.falls_through_to.is_none() {
                    return None;
                }
                clauses.push(TryControlClause {
                    kind,
                    selector_index: Some(selector_index),
                    variable_list_index: Some(variable_list_index),
                    variable_names,
                    empty_trap_prefix,
                    body_index,
                    fallthrough,
                });
            }
            _ => return None,
        }
    }
    Some(TryControlInvocation {
        body_index,
        clauses,
    })
}

/// Whether a typed control invocation's clause chain is well formed: the
/// clause grammar's walk, else the `clause_shape_check` escape hatch. `None`
/// means the command states no chain grammar at all.
fn control_chain_is_well_formed(
    spec: &CommandSpec,
    args: &[&str],
    dialect: Option<SurfaceQuery<'_>>,
) -> Option<bool> {
    if let Some(plan) = spec.clause_plan(args, dialect) {
        return Some(plan.defect.is_none());
    }
    spec.clause_shape_check.map(|check| check(args).is_none())
}

fn try_control_arms(
    plan: &crate::ClausePlan,
    args: &[&str],
    numbers: tcl_syntax::number::Numbers,
) -> Option<Vec<(usize, ControlArmSemantics)>> {
    let invocation = parse_try_control_invocation(plan, args, numbers)?;
    let mut arms = vec![(invocation.body_index, ControlArmSemantics::Always)];
    arms.extend(invocation.clauses.into_iter().filter_map(|clause| {
        (!clause.fallthrough).then_some((
            clause.body_index,
            if clause.kind == TryClauseKind::Finally {
                ControlArmSemantics::Always
            } else {
                ControlArmSemantics::Selected
            },
        ))
    }));
    Some(arms)
}

impl EventInfo {
    /// Number of commands valid in this event.
    #[must_use]
    pub fn valid_command_count(&self) -> usize {
        self.valid_commands.len()
    }
}

/// Number of commands declaring a taint source — computed at compile
/// time so [`TAINT_SOURCE_INDEX`] can be a fixed-size `const` array.
const fn count_taint_sources(specs: &[CommandSpec]) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < specs.len() {
        if specs[i].taint_source.is_some() {
            n += 1;
        }
        i += 1;
    }
    n
}

/// Build the taint-source index at compile time by scanning the const
/// [`crate::commands::irules::IRULES_SPECS`] array for every spec's
/// [`crate::CommandSpec::taint_source`].
const fn build_taint_source_index()
-> [(&'static str, crate::taint::TaintColour); TAINT_SOURCE_COUNT] {
    let specs = crate::commands::irules::IRULES_SPECS;
    let mut out = [("", crate::taint::TaintColour::empty()); TAINT_SOURCE_COUNT];
    let mut i = 0;
    let mut k = 0;
    while i < specs.len() {
        if let Some(colour) = specs[i].taint_source {
            out[k] = (specs[i].name, colour);
            k += 1;
        }
        i += 1;
    }
    out
}

const TAINT_SOURCE_COUNT: usize = count_taint_sources(crate::commands::irules::IRULES_SPECS);

/// The taint-source index: command name → getter-form source colour, a
/// **compile-time** table derived from every iRules spec's
/// [`crate::CommandSpec::taint_source`] — the data's single home is each
/// `CommandSpec`, so this never drifts from the spec definitions.
///
/// Independent of which dialects a registry has loaded: a `tcl8.6`
/// document still
/// sees `HTTP::path` as a source. (The core Tcl sources `gets` / `read` /
/// `exec` / … are classified by [`crate::Traits::TAINT_SOURCE`] instead,
/// so they carry no index entry.)
const TAINT_SOURCE_INDEX: [(&str, crate::taint::TaintColour); TAINT_SOURCE_COUNT] =
    build_taint_source_index();

/// Where the words of one procedure definition sit — see
/// [`CommandRegistry::procedure_definition_words`]. Indices count words after
/// the command head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcedureWords {
    /// The procedure's name.
    pub name: usize,
    /// Its parameter list.
    pub params: usize,
    /// Its static-variable list, for a definer that takes one and a call that
    /// supplies it.
    pub statics: Option<usize>,
    /// Its body.
    pub body: usize,
}

impl ProcedureWords {
    /// Tcl's `proc name args body`, for a consumer that has no registry to ask.
    pub const TCL_PROC: Self = Self {
        name: 0,
        params: 1,
        statics: None,
        body: 2,
    };
}

/// Lookup facade over command specs.
///
/// The registry is built once from the command spec modules and then
/// queried read-only. All command-specific knowledge lives in the
/// specs — consumers never match on command name strings.
pub struct CommandRegistry {
    by_name: FxHashMap<&'static str, Vec<&'static CommandSpec>>,
    /// Specs installed through the public insertion seam, in registration
    /// order. These are authored overlays (including `SpecTcl` commands), not
    /// rows from the compiled-in command universe.
    ///
    /// Keeping that provenance beside the index lets an explicit-profile
    /// compiler projection filter the shipped surface exactly while retaining
    /// an authored `surface: None` override as the effective command binding.
    overlay_specs: Vec<&'static CommandSpec>,
    loaded_layers: Vec<SurfaceLayer>,
    /// The dialect profile this registry was built for, when it came from
    /// `registry_for_profile` / `registry_for_dialect`. `None` for
    /// hand-assembled registries (tests, ad-hoc tools), which fall back to
    /// the `loaded_layers`-derived behaviour answers.
    profile: Option<&'static tcl_dialect::DialectProfile>,
    /// Packages a `SpecTcl` pack declared **ambient** in this registry's
    /// dialect, with the version the runtime provides — `(package, version)`,
    /// in installation order.
    ///
    /// Empty for every compiled-in registry. A pack fills it through
    /// [`Self::insert_ambient_package`], which is how a package that comes
    /// *with* a dialect rather than being `package require`d gets a version
    /// floor at all.
    ///
    /// This is the pack-authored twin of [`tcl_dialect::LibraryPin`] with
    /// `ambient: true`. The profile axis is compiled in and describes the
    /// dialects this repository models; this one is authored outside it, which
    /// is the axis that has to exist before `tk` / `tcllib` / `iapps` can move
    /// to packs — a package's own version floor must not depend
    /// on whether this crate happens to know the package's name.
    ambient_packages: Vec<(&'static str, &'static str)>,
    /// The packages this registry's own point carries and the floor the
    /// registry guarantees of each — what [`Self::own_surface_query`] lends
    /// as the query's packages.
    ///
    /// Derived from [`Self::profile`] (which packages) and
    /// [`Self::package_floor`] (which release), so every seam that moves
    /// either refreshes it. Empty for a profile-less registry and for a
    /// profile whose point carries no package.
    own_packages: Vec<PackageFloor<'static>>,
    /// Special variables a `SpecTcl` pack declared with `special_var`, in
    /// installation order — the pack-authored rows [`Self::special_vars`]
    /// reads beside the shipped table.
    ///
    /// Empty for every compiled-in registry; a pack fills it through
    /// [`Self::insert_special_var`].
    special_vars: Vec<&'static crate::special_vars::SpecialVarSpec>,
    /// The member grammar of a **document** in this registry's dialect, when
    /// its command surface declares one.
    ///
    /// An authoring dialect whose file is itself a declaration body — a
    /// `.sslictcl` document, a `.tclspec` pack — has a fixed set of words that
    /// are legal at the root and nothing else. That is the same fact a
    /// [`DefinitionBodyGrammar`] states about a *nested* body, so it is stated
    /// the same way, and the generic consumers (completion, the token walker,
    /// folding) answer the root question with the machinery they already use
    /// for every level below it.
    ///
    /// `None` for an ordinary Tcl dialect, where the root is an open command
    /// position and the whole registry is the answer.
    document_grammar: Option<&'static DefinitionBodyGrammar>,
    /// Lazily-built facts for the one effective spec selected for every
    /// command in this exact registry generation.
    ///
    /// Registry construction and `SpecTcl` overlays are mutable, while all
    /// compiler consumers receive the completed registry read-only. Every
    /// mutation seam invalidates this cell, so a profile change or an authored
    /// override can never reuse facts from the preceding generation. Once the
    /// registry is frozen, command-binding and CFG consumers share the same
    /// `Arc` instead of independently walking the full command universe.
    effective_semantics: OnceLock<Arc<EffectiveRegistrySemantics>>,
    /// Last-registered specs that can classify constructor invocations.
    construction_specs: OnceLock<Vec<&'static CommandSpec>>,
    /// The specs behind [`Self::object_command_method`].
    object_surface_specs: OnceLock<Vec<&'static CommandSpec>>,
    /// See [`Self::rebinding_commands`].
    rebinding_commands: OnceLock<Vec<(&'static str, &'static CommandSpec)>>,
    /// See [`Self::variable_tracers`].
    variable_tracers: OnceLock<Vec<&'static CommandSpec>>,
    availability_windows: tcl_dialect::model::AvailabilityWindows,
    /// The workspace pack overlay this registry was built with
    /// ([`crate::registry_for_profile_with_overlay`]), when it was one.
    overlay: Option<u64>,
    /// The spec pack each installed pack command came from, keyed by the
    /// installed spec's address ([`Self::pack_origin`]). Every spec the
    /// registry indexes is `&'static` and never freed, so an address names
    /// one spec for the life of the process.
    pack_origins: FxHashMap<usize, crate::pack_origin::PackOrigin>,
    /// The text of the definition a `TclBody`-backed pack command's
    /// `PackageSource` pointer resolved to at load, keyed by the installed
    /// spec's address as [`Self::pack_origins`] is ([`Self::reference_body`]).
    reference_texts: FxHashMap<usize, Arc<str>>,
    /// This registry's generation: a number no other registry, and no
    /// earlier state of this one, has had. Every mutation draws a new one,
    /// so a memo keyed by it names exactly the command surface it resolved
    /// against.
    generation: u64,
}

/// A registry generation no registry has had.
fn next_registry_generation() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Descriptor facts from the effective command spec selected by a registry.
///
/// This is deliberately registry-owned: consumers can ask generic trait and
/// lowering questions without constructing their own per-command indexes or
/// reproducing release/dialect selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveCommandSemantics {
    traits: Traits,
    lowering_hook: Option<LoweringHookId>,
}

impl EffectiveCommandSemantics {
    /// The full effective command trait set.
    #[must_use]
    pub const fn traits(self) -> Traits {
        self.traits
    }

    /// Whether the effective command spec carries every flag in `traits`.
    #[must_use]
    pub const fn has_traits(self, traits: Traits) -> bool {
        self.traits.contains(traits)
    }

    /// The effective command's structured lowering hook, if any.
    #[must_use]
    pub const fn lowering_hook(self) -> Option<LoweringHookId> {
        self.lowering_hook
    }
}

/// Cached semantic projection of one complete [`CommandRegistry`] generation.
///
/// The projection is built in one pass over registry spellings. Its compact
/// per-command facts select the same effective row as
/// [`CommandRegistry::get_for_surface`] for the registry's own profile. Its
/// binding domain deliberately preserves the command-binding lattice's
/// historical union semantics (`command_names` plus last-registered unknown
/// handlers): profile registries retain all release rows so compiler binding
/// analysis has always treated every indexed spelling as initially bound.
/// Dynamic pack registries get their own projection; authored insertion and
/// profile changes invalidate it before the next read.
#[derive(Debug, Default)]
pub struct EffectiveRegistrySemantics {
    commands: FxHashMap<&'static str, EffectiveCommandSemantics>,
    binding_names: BTreeSet<String>,
    unresolved_command_handlers: BTreeSet<String>,
    autoloaded_library_commands: BTreeSet<String>,
    procedure_invokers: BTreeSet<String>,
    namespace_exports: BTreeSet<String>,
    /// The namespaces and ensemble implementation namespaces a fresh
    /// interpreter holds, seeded together so the two agree.
    topology: NamespaceTopology,
    binding_fingerprint: u64,
}

/// The registry-derived namespace topology of a fresh interpreter: which
/// namespaces exist before a script runs, and which of them hold the
/// commands an ensemble dispatches to. One seed builds both, so every
/// implementation namespace a builtin ensemble reads from (`::tcl::string`,
/// `::tcl::binary::encode`) is also a namespace that exists.
#[derive(Debug, Default)]
struct NamespaceTopology {
    /// Canonical namespaces a fresh interpreter already holds, because a
    /// builtin it ships lives there (`::tcl::mathfunc` from 8.5) or a core
    /// ensemble keeps its implementation there (`::tcl::string`), with their
    /// ancestors. A package's commands, an autoloaded library procedure, or a
    /// name the registry knows only for analysis (`regex::quote`) do not count.
    interpreter_namespaces: BTreeSet<String>,
    /// Canonical implementation namespace to the ensemble whose subcommands
    /// are its commands (`::tcl::dict` to `::dict`, `::tcl::binary::encode`
    /// to `::binary`'s `encode`).
    ensembles_by_implementation: FxHashMap<String, EnsembleImplementation>,
}

/// The ensemble an implementation namespace backs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct EnsembleImplementation {
    /// The canonical top-level ensemble command (`::binary`).
    ensemble: String,
    /// For a nested ensemble, the top-level subcommand it implements
    /// (`encode`); `None` when the namespace's commands are the top-level
    /// subcommands themselves.
    nested: Option<&'static str>,
}

impl NamespaceTopology {
    /// Record that `namespace` exists in a fresh interpreter, with every
    /// ancestor but `::`.
    fn add_namespace(&mut self, namespace: &str) {
        let mut holder = namespace;
        while !holder.is_empty()
            && holder != "::"
            && self.interpreter_namespaces.insert(holder.to_owned())
        {
            holder = tcl_syntax::naming::key_holder_and_tail(holder).0;
        }
    }

    /// Record that `namespace`'s commands implement `ensemble` (or its
    /// `nested` subcommand). An earlier, spec-declared mapping wins.
    fn add_implementation(
        &mut self,
        namespace: String,
        ensemble: String,
        nested: Option<&'static str>,
    ) {
        self.ensembles_by_implementation
            .entry(namespace)
            .or_insert(EnsembleImplementation { ensemble, nested });
    }

    /// Seed Tcl's core ensembles, whether or not the registry carries their
    /// implementation spellings as commands of their own: each maps its
    /// subcommands to the commands of those names in `::tcl::<ensemble>`
    /// (`proc ::tcl::string::length` changes what `string length` runs),
    /// and a nested one to its own namespace (`::tcl::binary::encode`).
    /// Each namespace exists from its own release, even where the public
    /// command is not yet an ensemble (`::tcl::clock` on 8.5).
    fn seed_core_ensembles(
        &mut self,
        commands: &FxHashMap<&'static str, EffectiveCommandSemantics>,
        query: Option<&SurfaceQuery<'_>>,
    ) {
        use crate::private_tcl_namespaces::{
            NESTED_CORE_ENSEMBLES, OTHER_CORE_NAMESPACES, PRIVATE_TCL_NAMESPACES,
        };
        if commands.contains_key("namespace") {
            for (namespace, surface) in OTHER_CORE_NAMESPACES {
                if surface_admits(surface, query) {
                    self.add_namespace(namespace);
                }
            }
        }
        for private in PRIVATE_TCL_NAMESPACES {
            if !commands.contains_key(private.namespace) {
                continue;
            }
            let namespace = format!("::tcl::{}", private.namespace);
            if surface_admits(private.namespace_surface, query) {
                self.add_namespace(&namespace);
            }
            if surface_admits(private.ensemble_surface, query) {
                self.add_implementation(namespace, format!("::{}", private.namespace), None);
            }
        }
        for nested in NESTED_CORE_ENSEMBLES {
            if commands.contains_key(nested.ensemble) && surface_admits(nested.surface, query) {
                self.add_namespace(nested.namespace);
                self.add_implementation(
                    nested.namespace.to_owned(),
                    format!("::{}", nested.ensemble),
                    Some(nested.subcommand),
                );
            }
        }
    }
}

impl EffectiveRegistrySemantics {
    /// Canonical, rooted command names in this registry's indexed binding
    /// domain (the historical `command_names` union across release rows).
    #[must_use]
    pub const fn binding_names(&self) -> &BTreeSet<String> {
        &self.binding_names
    }

    /// Canonical, rooted fallback carriers for unresolved command heads.
    #[must_use]
    pub const fn unresolved_command_handlers(&self) -> &BTreeSet<String> {
        &self.unresolved_command_handlers
    }

    /// Rooted spellings whose effective library implementation is autoloaded.
    #[must_use]
    pub const fn autoloaded_library_commands(&self) -> &BTreeSet<String> {
        &self.autoloaded_library_commands
    }

    /// Rooted spellings of the commands that run the procedure their first
    /// argument names ([`Traits::INVOKES_USER_PROC`]).
    #[must_use]
    pub const fn procedure_invokers(&self) -> &BTreeSet<String> {
        &self.procedure_invokers
    }

    /// Rooted spellings of the commands their namespace exports
    /// ([`CommandSpec::is_namespace_exported`]), which `namespace import`
    /// binds.
    #[must_use]
    pub const fn namespace_exports(&self) -> &BTreeSet<String> {
        &self.namespace_exports
    }

    /// Canonical namespaces other than `::` that exist before a script runs:
    /// those holding a builtin the interpreter ships (not a package's), and
    /// their ancestors. `proc ::tcl::mathfunc::f` needs no `namespace eval`
    /// on 8.5 and later; `proc ip::version` raises `unknown namespace` until
    /// something creates `::ip`.
    #[must_use]
    pub const fn interpreter_namespaces(&self) -> &BTreeSet<String> {
        &self.topology.interpreter_namespaces
    }

    /// Stable fingerprint of the command-binding domain.
    ///
    /// Callers must still compare the sets for equality; this value exists
    /// so state hashes never walk the full registry universe.
    #[must_use]
    pub const fn binding_fingerprint(&self) -> u64 {
        self.binding_fingerprint
    }

    /// Facts for `name`'s effective command spec, or `None` when the spelling
    /// is unavailable in this registry's exact release/dialect surface.
    #[must_use]
    pub fn command(&self, name: &str) -> Option<EffectiveCommandSemantics> {
        self.commands.get(name).copied()
    }

    /// Effective command names carrying `traits`.
    ///
    /// This iterator is principally useful for drift tests and reports. Hot
    /// consumers should query [`Self::command`] at the call site instead of
    /// rebuilding another complete classification set.
    pub fn command_names_with_traits(
        &self,
        traits: Traits,
    ) -> impl Iterator<Item = &'static str> + '_ {
        self.commands
            .iter()
            .filter_map(move |(&name, facts)| facts.has_traits(traits).then_some(name))
    }
}

/// Command names registered by *every* dialect. Backs
/// [`CommandRegistry::known_in_any_dialect`] — the dialect-agnostic existence
/// check over every loaded dialect. `rootable` is the subset whose bare spec
/// can also denote a rooted singleton command; method-context-only spellings
/// such as `my` are deliberately absent from it.
/// Built from the same spec functions [`CommandRegistry::build_default`]
/// and [`CommandRegistry::load_surface`] draw from, so it stays in lock-step
/// with the registry's command universe, plus the core-surface specs a crate
/// above the registry has registered ([`crate::register_core_surface_specs`]).
#[derive(Clone)]
struct AllDialectCommandNames {
    known: FxHashSet<&'static str>,
    rootable: FxHashSet<&'static str>,
    providers: FxHashMap<&'static str, NameProviders>,
}

/// Who offers a command name across the command universe — see
/// [`CommandRegistry::providers_in_any_dialect`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NameProviders {
    /// Some spec of this name states no surface, so it is offered to every
    /// dialect and no family is unrelated to it.
    pub unrestricted: bool,
    /// The providers the surface rows of every spec of this name name.
    pub providers: Vec<SpecProvider>,
    /// The surface rows of every spec of this name, for naming the dialects
    /// that offer it.
    pub rows: Vec<SpecSurface>,
}

impl AllDialectCommandNames {
    fn add(&mut self, spec: &CommandSpec) {
        // Normalise away a leading `::` so a spec registered only in
        // its fully-qualified spelling (e.g.
        // `::tcl::unsupported::corotype`, which has no separate bare
        // registration) still matches `known_in_any_dialect`'s
        // already-bare query — the caller strips a literal `::` head
        // from the source text before calling in, so the set must be
        // bare-normalised too or the two never agree.
        let name = spec.name.strip_prefix("::").unwrap_or(spec.name);
        self.known.insert(name);
        if name.contains("::") || !spec.traits.contains(Traits::TCLOO_METHOD_CONTEXT) {
            self.rootable.insert(name);
        }
        let offered = self.providers.entry(name).or_default();
        match spec.surface {
            None => offered.unrestricted = true,
            Some(rows) => {
                for row in rows {
                    if !offered.providers.contains(&row.provider) {
                        offered.providers.push(row.provider);
                    }
                    if !offered.rows.contains(row) {
                        offered.rows.push(*row);
                    }
                }
            }
        }
    }
}

/// The names every compiled-in spec set offers.
fn compiled_command_names() -> &'static AllDialectCommandNames {
    static NAMES: OnceLock<AllDialectCommandNames> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut names = AllDialectCommandNames {
            known: FxHashSet::default(),
            rootable: FxHashSet::default(),
            providers: FxHashMap::default(),
        };
        let mut add = |specs: Vec<CommandSpec>| {
            for spec in &specs {
                names.add(spec);
            }
        };
        add(crate::commands::bpf::bpf_command_specs());
        add(crate::commands::tcl::tcl_command_specs());
        add(crate::commands::stdlib::stdlib_command_specs());
        add(crate::commands::tcllib::tcllib_command_specs());
        add(crate::commands::argparse::argparse_command_specs());
        add(crate::commands::ticklecharts::ticklecharts_command_specs());
        add(crate::commands::itcl::itcl_command_specs());
        add(crate::commands::tk::tk_command_specs());
        add(crate::commands::irules::irules_command_specs());
        add(crate::commands::iapps::iapps_command_specs());
        add(crate::commands::expect::expect_command_specs());
        // The EDA vendor libraries are deliberately NOT added: they ship as
        // bundled `.tclspec` loadables (`docs/design/registry/spec-packs.md`), so this
        // crate does not know their names at compile time and W002 reports an
        // EDA command outside an EDA profile as an ordinary unknown command
        // rather than as "exists, but not here". The pack is what knows.
        // SpecTcl is deliberately NOT added. This set answers "is this name a
        // command in *some* dialect", and W002 turns a `true` into "exists,
        // but not here". SpecTcl's statement words are ordinary English nouns
        // (`arity`, `traits`, `value`, `detail`) that mean nothing outside a
        // pack body, so claiming them here would rewrite an honest
        // unknown-command report on a user's `proc arity` call into a
        // misleading dialect-availability one — the exact opposite of the
        // context-sensitivity the SpecTcl grammars exist to provide.
        names
    })
}

/// The command universe: the compiled-in names plus the registered
/// core-surface specs' (a family's own commands, such as Jim's `loop`), built
/// once per registered generation.
fn all_dialect_command_names() -> &'static AllDialectCommandNames {
    static WITH_CORE_SURFACE: RwLock<Option<(u64, &'static AllDialectCommandNames)>> =
        RwLock::new(None);
    let compiled = compiled_command_names();
    let registered = crate::cache::core_surface_generation();
    if registered == 0 {
        return compiled;
    }
    let held = WITH_CORE_SURFACE
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .filter(|&(built, _)| built == registered)
        .map(|(_, names)| names);
    if let Some(names) = held {
        return names;
    }
    let (generation, specs) = crate::cache::core_surface_specs();
    let mut merged = compiled.clone();
    for spec in specs {
        merged.add(spec);
    }
    // One allocation per registered generation, held for the process.
    let merged: &'static AllDialectCommandNames = Box::leak(Box::new(merged));
    *WITH_CORE_SURFACE
        .write()
        .unwrap_or_else(PoisonError::into_inner) = Some((generation, merged));
    merged
}

/// Whether `spec` may serve as the bare-name fallback for a rooted spelling.
/// Tcl's global built-ins are authored under bare registry keys, so `::set`
/// must fall back to `set`; `TclOO` method-context commands are also authored
/// bare but do not exist as `::my`, `::self`, and so on. A namespaced spelling
/// such as `::oo::Helpers::self` remains an ordinary qualified fallback.
/// The global spelling of a relative qualified name (`tcl::dict::set` →
/// `::tcl::dict::set`): Tcl falls back to the global namespace when the
/// current one has no such child, so a builtin's relative spelling is the
/// builtin (#2233, #2247). `None` for a rooted or unqualified name.
fn relative_qualified_rooted(name: &str) -> Option<String> {
    (!name.starts_with("::") && name.contains("::")).then(|| format!("::{name}"))
}

fn rooted_fallback_allowed(rooted: &str, spec: &CommandSpec) -> bool {
    rooted.strip_prefix("::").is_none_or(|unrooted| {
        unrooted.contains("::") || !spec.traits.contains(Traits::TCLOO_METHOD_CONTEXT)
    })
}

/// Append `(index, role)` for every index `layouts` covers whose declared
/// role `wanted` admits.
///
/// `tail_len` is the number of argument words the layouts index over (the
/// whole post-head list, or the words after a subcommand word), and `offset`
/// is added to each result to convert back into an absolute `args` index —
/// the same `+1`-for-the-subcommand-word convention every other role source
/// here uses.
fn push_repeated_roles(
    out: &mut Vec<(usize, ArgRole)>,
    layouts: &[crate::repeated::RepeatedArgLayout],
    tail_len: usize,
    offset: usize,
    wanted: &impl Fn(ArgRole) -> bool,
) {
    for layout in layouts.iter().filter(|l| wanted(l.role)) {
        out.extend(
            layout
                .indices(tail_len)
                .into_iter()
                .map(|i| (i + offset, layout.role)),
        );
    }
}

/// Append `(index, role)` for the `args` indices consumed by value-taking
/// options whose value role (primary or secondary) `wanted` admits.
///
/// Walks `args` from `scan_start` (1 to skip a subcommand word, else 0),
/// resolving option names, aliases, and unique abbreviations through the
/// declared table — so `-1`, `$x`, `[cmd]`, and ambiguous abbreviations are
/// treated as positionals — and advancing past each recognised option and the
/// value word(s) it consumes ([`OptionSpec::value_indices`], which honours
/// arity and the `--` terminator). The emitted indices are absolute into `args`,
/// exactly like the positional roles, so consumers map them via `argv[idx + 1]`
/// unchanged. A two-way binding (`role: VarWrite, also_role: VarRead`) emits its
/// index under both roles — the multi-role convention.
fn push_option_value_roles(
    out: &mut Vec<(usize, ArgRole)>,
    options: &[crate::hover::OptionSpec],
    args: &[&str],
    scan_start: usize,
    wanted: &impl Fn(ArgRole) -> bool,
) {
    let mut i = scan_start;
    while i < args.len() {
        if args[i] == "--" {
            break;
        }
        if let Some(opt) = crate::spec::resolve_option_prefix(options, args[i]) {
            let vals = opt.value_indices(args, i);
            for role in [opt.value_role(), opt.value_also_role()]
                .into_iter()
                .flatten()
                .filter(|&role| wanted(role))
            {
                out.extend(vals.iter().map(|&value| (value, role)));
            }
            i += 1 + vals.len();
        } else {
            i += 1;
        }
    }
}

/// Return the timing of the script-valued option that consumes `index`.
///
/// The scan deliberately mirrors [`push_option_value_roles`]: aliases and
/// unique abbreviations resolve through the same table, and value arity / `--`
/// handling comes from [`OptionSpec::value_indices`].  `None` means either that
/// `index` is not an option value or that the consuming value is not a script.
fn option_script_timing_at(
    options: &[crate::hover::OptionSpec],
    args: &[&str],
    scan_start: usize,
    index: usize,
) -> Option<crate::hover::ScriptTiming> {
    let mut i = scan_start;
    while i < args.len() {
        if args[i] == "--" {
            break;
        }
        if let Some(opt) = crate::spec::resolve_option_prefix(options, args[i]) {
            let vals = opt.value_indices(args, i);
            if vals.contains(&index) {
                return opt.value_script_timing();
            }
            i += 1 + vals.len();
        } else {
            i += 1;
        }
    }
    None
}

/// Return the external callback substitutions declared by the option value
/// that consumes `index`. The empty slice is a meaningful answer: the option
/// is a callback, but it carries no user-controlled replacement value.
fn option_callback_taint_inputs_at(
    options: &[crate::hover::OptionSpec],
    args: &[&str],
    scan_start: usize,
    index: usize,
) -> Option<&'static [CallbackTaintInput]> {
    let mut i = scan_start;
    while i < args.len() {
        if args[i] == "--" {
            break;
        }
        if let Some(opt) = crate::spec::resolve_option_prefix(options, args[i]) {
            let vals = opt.value_indices(args, i);
            if vals.contains(&index) {
                return Some(opt.value_callback_taint_inputs());
            }
            i += 1 + vals.len();
        } else {
            i += 1;
        }
    }
    None
}

/// Return the variable frame of the option value that consumes `index`.
///
/// The scan is identical to [`option_script_timing_at`] and
/// [`push_option_value_roles`], so aliases, unique prefixes, arity, and the
/// option terminator cannot disagree between role and scope consumers.
fn option_variable_scope_at(
    options: &[crate::hover::OptionSpec],
    args: &[&str],
    scan_start: usize,
    index: usize,
) -> Option<crate::hover::VariableScope> {
    let mut i = scan_start;
    while i < args.len() {
        if args[i] == "--" {
            break;
        }
        if let Some(opt) = crate::spec::resolve_option_prefix(options, args[i]) {
            let vals = opt.value_indices(args, i);
            if vals.contains(&index) {
                return opt.value_variable_scope();
            }
            i += 1 + vals.len();
        } else {
            i += 1;
        }
    }
    None
}

/// Collect option values whose role is [`ArgRole::CommandPrefix`], paired with
/// the option's [`AppendedArity`] — the option-side companion to
/// [`push_option_value_roles`], used by [`CommandRegistry::command_prefixes`].
fn push_command_prefix_options(
    out: &mut Vec<(usize, AppendedArity)>,
    options: &[crate::hover::OptionSpec],
    args: &[&str],
    scan_start: usize,
) {
    let mut i = scan_start;
    while i < args.len() {
        if args[i] == "--" {
            break;
        }
        if let Some(opt) = crate::spec::resolve_option_prefix(options, args[i]) {
            let vals = opt.value_indices(args, i);
            if opt.value_role() == Some(ArgRole::CommandPrefix) {
                let arity = opt.value_appended_arity();
                out.extend(vals.iter().map(|&v| (v, arity)));
            }
            i += 1 + vals.len();
        } else {
            i += 1;
        }
    }
}

/// The command-prefix positions of one call to `spec` (post-head
/// coordinates, the selecting word first) and the arity each receives
/// appended: `sub`'s own table when the call selected one — a subcommand, or
/// an instance method — else the command's (a resolver, else the static
/// table), plus every command-prefix option value. The one rule behind
/// [`CommandRegistry::command_prefixes`] and
/// [`crate::ResolvedInvocation::arg_roles`]; the caller selects `sub`.
pub(crate) fn command_prefixes_in(
    spec: &CommandSpec,
    sub: Option<&SubCommand>,
    args: CommandPrefixArguments<'_>,
) -> Vec<(usize, AppendedArity)> {
    if let Some(sub) = sub {
        return sub_command_prefixes(sub, args.slice_from(1))
            .into_iter()
            .map(|(index, arity)| (index + 1, arity))
            .collect();
    }
    let n = args.len();
    let mut out: Vec<(usize, AppendedArity)> = Vec::new();
    if let Some(resolver) = spec.command_prefix_resolver {
        out.extend(resolver(args).into_iter().map(|(i, a)| (i as usize, a)));
    } else {
        out.extend(spec.command_prefixes.iter().map(|(i, a)| (*i as usize, *a)));
    }
    push_command_prefix_options(&mut out, spec.options, args.spellings(), 0);
    out.retain(|&(idx, _)| idx < n);
    out
}

/// The command-prefix positions of a subcommand's (or an instance method's)
/// own words — `args` are the words after its selecting word, and so are the
/// indices returned.
fn sub_command_prefixes(
    sub: &SubCommand,
    args: CommandPrefixArguments<'_>,
) -> Vec<(usize, AppendedArity)> {
    let n = args.len();
    let mut out: Vec<(usize, AppendedArity)> = Vec::new();
    if let Some(resolver) = sub.command_prefix_resolver {
        out.extend(resolver(args).into_iter().map(|(i, a)| (i as usize, a)));
    } else {
        out.extend(sub.command_prefixes.iter().map(|(i, a)| (*i as usize, *a)));
    }
    push_command_prefix_options(&mut out, sub.options, args.spellings(), 0);
    out.retain(|&(idx, _)| idx < n);
    out
}

/// Put a role table in its one order — by position, and the roles one
/// position carries in [`ArgRole::ALL`] order — with each pair once.
pub(crate) fn sort_role_table(roles: &mut Vec<(usize, ArgRole)>) {
    roles.sort_by_key(|&(index, role)| {
        (
            index,
            ArgRole::ALL
                .iter()
                .position(|&known| known == role)
                .unwrap_or(usize::MAX),
        )
    });
    roles.dedup();
}

/// Whether an option of `options` gives its value `role`.
fn options_may_have_role(options: &[crate::hover::OptionSpec], role: ArgRole) -> bool {
    options
        .iter()
        .any(|option| option.value_role() == Some(role) || option.value_also_role() == Some(role))
}

/// Whether `spec`'s own layouts, its subcommands' aside, can assign `role`.
fn spec_may_have_arg_role(spec: &CommandSpec, role: ArgRole) -> bool {
    spec.arg_role_resolver_roles.contains(&role)
        || spec.arg_roles.iter().any(|(_, found)| *found == role)
        || spec
            .clause_grammar
            .is_some_and(|grammar| grammar.may_assign(role))
        || spec.repeated_args.iter().any(|layout| layout.role == role)
        || role == ArgRole::CommandPrefix
            && (!spec.command_prefixes.is_empty() || spec.command_prefix_resolver.is_some())
        || options_may_have_role(spec.options, role)
        || spec.command_forms.iter().any(|form| {
            form.arg_roles.iter().any(|(_, found)| *found == role)
                || options_may_have_role(form.options, role)
        })
}

/// Whether a layout of `sub` can assign `role`.
fn subcommand_may_have_arg_role(sub: &crate::spec::SubCommand, role: ArgRole) -> bool {
    sub.arg_role_resolver_roles.contains(&role)
        || sub.arg_roles.iter().any(|(_, found)| *found == role)
        || sub
            .clause_grammar
            .is_some_and(|grammar| grammar.may_assign(role))
        || sub.repeated_args.iter().any(|layout| layout.role == role)
        || role == ArgRole::CommandPrefix
            && (!sub.command_prefixes.is_empty() || sub.command_prefix_resolver.is_some())
        || options_may_have_role(sub.options, role)
}

/// The `(position, role)` pairs one call to `spec` carries, for every role
/// `wanted` admits — post-head coordinates, the selecting word first, in
/// [`sort_role_table`]'s order: the one rule behind
/// [`CommandRegistry::arg_indices_for_role`] (one role) and
/// [`crate::ResolvedInvocation::arg_roles`] (every role).
///
/// `sub` is the subcommand (or instance method) the caller selected for
/// `args[0]`; `dialect` gates the clause grammars. The sources are the clause
/// grammar's walk, the resolver or the static table, repeated tails, and
/// option values. The two answers that need a lookup of their own are the
/// caller's, asked only when a wanted role needs them: whether a case-list
/// command's call reads as one (its body roles stand only then), and an
/// option-selected command's pattern positions. `ArgRole::CommandPrefix` is
/// [`command_prefixes_in`]'s, never answered here.
pub(crate) fn arg_roles_in(
    spec: &CommandSpec,
    sub: Option<&SubCommand>,
    args: &[&str],
    wanted: impl Fn(ArgRole) -> bool,
    dialect: Option<SurfaceQuery<'_>>,
    case_body_roles_allowed: impl FnOnce() -> bool,
    option_selected_patterns: impl FnOnce() -> Vec<usize>,
) -> Vec<(usize, ArgRole)> {
    let wanted = |role: ArgRole| role != ArgRole::CommandPrefix && wanted(role);
    let n = args.len();
    let mut out: Vec<(usize, ArgRole)> = Vec::new();
    if let Some(sub) = sub {
        let own = args.get(1..).unwrap_or_default();
        // Positional roles, offset by +1 for the subcommand word.
        if let Some(resolver) = sub.arg_role_resolver {
            out.extend(
                resolver(own)
                    .into_iter()
                    .filter(|&(_, role)| wanted(role))
                    .map(|(i, role)| (i as usize + 1, role)),
            );
        } else {
            out.extend(
                sub.arg_roles
                    .iter()
                    .filter(|&&(_, role)| wanted(role))
                    .map(|&(i, role)| (usize::from(i) + 1, role)),
            );
        }
        // The clause structure the subcommand's grammar states.
        if let Some(plan) = sub.clause_plan(own, dialect) {
            out.extend(
                plan.roles
                    .iter()
                    .filter(|&&(_, role)| wanted(role))
                    .map(|&(i, role)| (i + 1, role)),
            );
        }
        // Repeated tails, over the words after the subcommand word.
        push_repeated_roles(&mut out, sub.repeated_args, n.saturating_sub(1), 1, &wanted);
        // Value-taking options on the subcommand (scan past the sub word).
        push_option_value_roles(&mut out, sub.options, args, 1, &wanted);
    } else {
        // A case-list command's body roles stand only when the call reads as
        // a case list — asked once, and only when a body role appears.
        let body_gate = std::cell::OnceCell::new();
        let mut gate = Some(case_body_roles_allowed);
        let mut admits = |role: ArgRole| {
            wanted(role)
                && (role != ArgRole::Body
                    || spec.case_list.is_none()
                    || *body_gate.get_or_init(|| gate.take().is_some_and(|gate| gate())))
        };
        // Option-selected pattern layouts are owned by the pattern answer —
        // the option effects' projection, or a resolver escape hatch.
        // Reusing that answer keeps role consumers aligned with hover and
        // semantic-token consumers, including profile-gated option
        // abbreviations and reserved positional suffixes.
        let option_selected =
            spec.pattern_arg_resolver.is_some() || spec.option_selects_pattern_language();
        if option_selected && wanted(ArgRole::Pattern) {
            out.extend(
                option_selected_patterns()
                    .into_iter()
                    .map(|i| (i, ArgRole::Pattern)),
            );
        }
        let positional = |role: ArgRole| !(option_selected && role == ArgRole::Pattern);
        // Top-level positional roles.
        if let Some(resolver) = spec.arg_role_resolver {
            out.extend(
                resolver(args)
                    .into_iter()
                    .filter(|&(_, role)| positional(role) && admits(role))
                    .map(|(i, role)| (i as usize, role)),
            );
        } else {
            out.extend(
                spec.arg_roles
                    .iter()
                    .filter(|&&(_, role)| positional(role) && admits(role))
                    .map(|&(i, role)| (usize::from(i), role)),
            );
        }
        // The clause structure the command's grammar states — first in the
        // resolution order, and additive: the walk names where keywords,
        // conditions and scripts sit, and the tables above name the rest.
        if let Some(plan) = spec.clause_plan(args, dialect) {
            out.extend(plan.roles.iter().copied().filter(|&(_, role)| admits(role)));
        }
        // Repeated tails (`global a b c`, `upvar ?level? o l o l`).
        push_repeated_roles(&mut out, spec.repeated_args, n, 0, &wanted);
        // Value-taking options carry roles at their (dynamic) value positions.
        push_option_value_roles(&mut out, spec.options, args, 0, &wanted);
    }
    out.retain(|&(idx, _)| idx < n);
    sort_role_table(&mut out);
    out
}

/// The pattern-bearing arguments of one call to `spec` — the one rule behind
/// [`CommandRegistry::pattern_args_for_dialect`] and
/// [`crate::ResolvedInvocation::pattern_args`]. `options` supplies the
/// option table available at `dialect`, read only by an option-selected
/// layout; `sub` is the caller's selection for `args[0]`, whose pattern
/// language overrides the command's. A static layout reads `ArgRole::Pattern`
/// from these same selected descriptors.
pub(crate) fn pattern_args_in(
    spec: &CommandSpec,
    sub: Option<&SubCommand>,
    args: &[&str],
    options: impl FnOnce() -> Vec<&'static crate::hover::OptionSpec>,
    dialect: Option<SurfaceQuery<'_>>,
) -> Vec<crate::patterns::PatternArg> {
    if spec.pattern_arg_resolver.is_some() || spec.option_selects_pattern_language() {
        let options = options();
        if let Some(resolve) = spec.pattern_arg_resolver {
            return resolve(
                args,
                crate::patterns::PatternArgResolverContext {
                    options: &options,
                    reserved_trailing_words: spec.reserved_trailing_words,
                },
            );
        }
        let effects =
            spec.option_effects_over(&options, InvocationArguments::literals(args), dialect);
        return crate::patterns::option_selected_pattern_args(
            &effects,
            spec.reserved_trailing_words,
            args.len(),
        );
    }
    let Some(kind) = sub.and_then(|sub| sub.pattern_type).or(spec.pattern_type) else {
        return Vec::new();
    };
    arg_roles_in(
        spec,
        sub,
        args,
        |role| role == ArgRole::Pattern,
        dialect,
        || true,
        Vec::new,
    )
    .into_iter()
    .filter_map(|(index, _)| u8::try_from(index).ok())
    .map(|index| crate::patterns::PatternArg { index, kind })
    .collect()
}

/// Whether source words prove the option layout a resolver-derived role of
/// `spec` (or its selected `sub`) depends on — the one rule behind the
/// registry's source-aware role, pattern and format queries and the
/// resolution's derived queries. The option tables are the caller's,
/// filtered to its release.
pub(crate) fn layout_is_proven_in(
    spec: &CommandSpec,
    sub: Option<&SubCommand>,
    args: InvocationArguments<'_>,
    spec_options: impl FnOnce() -> Vec<&'static crate::hover::OptionSpec>,
    sub_options: impl FnOnce(&SubCommand) -> Vec<&'static crate::hover::OptionSpec>,
) -> bool {
    if !args.has_exact_argv_len() {
        return false;
    }
    // Static role positions and generic option-value roles remain stable
    // once expansion is excluded. Only a resolver can reinterpret a
    // source word as a positional operand, so a `clock format $time
    // -format %Y` time value does not suppress the independently-owned
    // `-format` value role.
    let resolver_depends_on_options = sub.map_or(
        spec.arg_role_resolver.is_some()
            || spec.pattern_arg_resolver.is_some()
            || spec.option_selects_pattern_language(),
        |sub| sub.arg_role_resolver.is_some(),
    );
    if !resolver_depends_on_options {
        return true;
    }
    let (options, option_args, prefix_matching, reserved_trailing_words) = match sub {
        Some(sub) => (
            sub_options(sub),
            args.slice_from(1),
            sub.prefix_matching,
            sub.reserved_trailing_words,
        ),
        None => (
            spec_options(),
            args,
            spec.prefix_matching,
            spec.reserved_trailing_words,
        ),
    };
    options.is_empty()
        || source_option_layout_is_proven(
            &options,
            option_args,
            prefix_matching,
            reserved_trailing_words,
        )
}

/// The options of `sub` (of `spec`) available at `dialect`, in declaration
/// order — the profile-less option table the layout proof reads for a
/// selected subcommand.
pub(crate) fn sub_options_at(
    spec: &CommandSpec,
    sub: &SubCommand,
    dialect: Option<SurfaceQuery<'_>>,
) -> Vec<&'static crate::hover::OptionSpec> {
    sub.options
        .iter()
        .filter(|option| option.supports_dialect(dialect, sub.surface.or(spec.surface)))
        .collect()
}

/// Whether source words prove a command's leading option layout.
///
/// A literal option consumes its descriptor-declared values before scanning
/// continues. A dynamic word while that scan is live might evaluate to a
/// value-taking option, so every resolver-derived positional role must
/// abstain. A literal invalid or ambiguous dash word is likewise not a
/// positional operand: treating it as one would describe an invocation Tcl
/// rejects. The profile-filtered descriptor table, its abbreviation policy,
/// and the command's reserved trailing operands are inputs, so every pattern
/// and format consumer makes this decision from the same owner data.
fn source_option_layout_is_proven(
    options: &[&crate::hover::OptionSpec],
    args: InvocationArguments<'_>,
    prefix_matching: PrefixMatching,
    reserved_trailing_words: usize,
) -> bool {
    if !args.has_exact_argv_len() {
        return false;
    }
    let spellings: Vec<_> = (0..args.len())
        .map(|index| args.literal_at(index).unwrap_or_default())
        .collect();
    let mut index = 0;
    let option_scan_end = args.len().saturating_sub(reserved_trailing_words);
    while index < option_scan_end {
        if matches!(args.get(index), Some(InvocationWord::DynamicNonOption)) {
            return true;
        }
        let Some(word) = args.literal_at(index) else {
            return false;
        };
        let Some(option) =
            crate::patterns::resolve_available_option_prefix_with(options, word, prefix_matching)
        else {
            return !word.starts_with('-');
        };
        // A hook-defined arity reads following values to decide how many
        // words it consumes. A substituted value would make that boundary
        // runtime-dependent, unlike an ordinary fixed-arity option such as
        // `-start $index`.
        if option.value_arity_hook().is_some()
            && (index + 1..args.len()).any(|value| args.literal_at(value).is_none())
        {
            return false;
        }
        index += 1 + option.value_word_count(&spellings, index);
        if option.name == "--" {
            return true;
        }
    }
    true
}

/// The shipped specs of one command group, built once and leaked.
///
/// Every group below is a `fn() -> Vec<CommandSpec>` over `const` data, so it
/// returns byte-identical specs however often it is called — and it was called
/// often: once per `build_default`, which the cache's own docs note runs per
/// CFG build on some paths, and once more per dialect layer per registry
/// generation. Building each group once and handing out `&'static` slices
/// makes a registry an index over shared data instead of an owner of a private
/// copy of it.
fn shared_specs(
    cell: &'static OnceLock<&'static [CommandSpec]>,
    build: fn() -> Vec<CommandSpec>,
) -> &'static [CommandSpec] {
    cell.get_or_init(|| {
        let mut specs = build();
        for spec in &mut specs {
            if spec.semantics.alias_frame().is_some() {
                spec.traits |= Traits::CREATES_SCOPE_ALIAS;
            }
            if spec
                .subcommands
                .iter()
                .any(|sub| !sub.creates_scope_alias && sub.creates_scope_alias())
            {
                let mut subcommands = spec.subcommands.to_vec();
                for sub in &mut subcommands {
                    sub.creates_scope_alias = sub.creates_scope_alias();
                }
                spec.subcommands = subcommands.leak();
            }
        }
        specs.leak()
    })
}

/// Declare a `fn() -> &'static [CommandSpec]` wrapping one group's builder in
/// its own `OnceLock`.
macro_rules! shared_group {
    ($name:ident, $build:expr) => {
        fn $name() -> &'static [CommandSpec] {
            static CELL: OnceLock<&'static [CommandSpec]> = OnceLock::new();
            shared_specs(&CELL, $build)
        }
    };
}

shared_group!(tcl_specs, crate::commands::tcl::tcl_command_specs);

/// The shipped spec of the core Tcl command `name`, the one
/// [`CommandRegistry::get`] finds, without assembling a registry.
pub(crate) fn core_spec(name: &str) -> Option<&'static CommandSpec> {
    tcl_specs().iter().rev().find(|spec| spec.name == name)
}

/// Whether the plain Tcl `release` has the subcommand `sub` of the core
/// command `spec`. An engine asks this while it runs a script, so it reads the
/// release's profile and leaves the document contexts, which place every
/// Tcllib module, unassembled.
pub(crate) fn release_has_subcommand(
    release: tcl_dialect::TclVersion,
    spec: &CommandSpec,
    sub: &SubCommand,
) -> bool {
    sub.surface.or(spec.surface).is_none_or(|gate| {
        let profile = tcl_dialect::DialectProfile::find(release.dialect_profile_name())
            .expect("every Tcl release has a catalogue profile");
        surface_admits(gate, Some(&profile.surface_query()))
    })
}

shared_group!(stdlib_specs, crate::commands::stdlib::stdlib_command_specs);
shared_group!(tcllib_specs, crate::commands::tcllib::tcllib_command_specs);
shared_group!(
    argparse_specs,
    crate::commands::argparse::argparse_command_specs
);
shared_group!(
    ticklecharts_specs,
    crate::commands::ticklecharts::ticklecharts_command_specs
);
shared_group!(itcl_specs, crate::commands::itcl::itcl_command_specs);
shared_group!(tk_specs, crate::commands::tk::tk_command_specs);
shared_group!(bpf_specs, crate::commands::bpf::bpf_command_specs);
shared_group!(irules_specs, crate::commands::irules::irules_command_specs);
shared_group!(iapps_specs, crate::commands::iapps::iapps_command_specs);
shared_group!(tmsh_specs, crate::commands::iapps::tmsh_command_specs);
shared_group!(expect_specs, crate::commands::expect::expect_command_specs);
shared_group!(
    spectcl_specs,
    crate::commands::spectcl::spectcl_command_specs
);
shared_group!(
    sslictcl_specs,
    crate::commands::sslictcl::sslictcl_command_specs
);

/// Which authoring pack declares each shipped command, built once from the
/// same leaked `shared_group!` slices the registry inserts.
///
/// Keyed **by spec identity**, not by name. Seventeen names are declared in
/// two or three packs — `close` in `tcl`, `expect` and `irules`; `send` in
/// `tk`, `expect` and `irules` — and each dialect registers exactly one of
/// them. Asking by name could only answer with a fixed winner and would file
/// the iRules `close` under `tcl` in the iRules dialect; asking with the very
/// `&'static CommandSpec` the registry handed back cannot be wrong.
fn spec_pack_by_identity() -> &'static FxHashMap<usize, &'static str> {
    static INDEX: OnceLock<FxHashMap<usize, &'static str>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut index = FxHashMap::default();
        for (pack, specs) in authored_groups() {
            for spec in specs {
                index.insert(std::ptr::from_ref(spec) as usize, pack);
            }
        }
        index
    })
}

/// Which packs declare each name, in [`SPEC_PACKS`](crate::commands::SPEC_PACKS)
/// order. Backs the "also declared in" answer, where the question really is
/// about the name rather than about one resolved spec.
fn spec_packs_by_name() -> &'static FxHashMap<&'static str, Vec<&'static str>> {
    static INDEX: OnceLock<FxHashMap<&'static str, Vec<&'static str>>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut index: FxHashMap<&'static str, Vec<&'static str>> = FxHashMap::default();
        for (pack, specs) in authored_groups() {
            for spec in specs {
                // The same bare-normalisation `all_dialect_command_names`
                // applies, for the same reason: a caller strips a literal
                // `::` head before asking.
                let name = spec.name.strip_prefix("::").unwrap_or(spec.name);
                let packs = index.entry(name).or_default();
                if !packs.contains(&pack) {
                    packs.push(pack);
                }
            }
        }
        index
    })
}

/// Every authored group paired with the pack directory it lives in.
///
/// `tmsh_specs` is a filtered view of the same `commands/iapps/` sources, so
/// it reports `iapps` — the directory a spec author would open.
pub(crate) fn authored_groups() -> [(&'static str, &'static [CommandSpec]); 14] {
    [
        ("tcl", tcl_specs()),
        ("stdlib", stdlib_specs()),
        ("tcllib", tcllib_specs()),
        ("argparse", argparse_specs()),
        ("ticklecharts", ticklecharts_specs()),
        ("itcl", itcl_specs()),
        ("tk", tk_specs()),
        ("expect", expect_specs()),
        ("bpf", bpf_specs()),
        ("irules", irules_specs()),
        ("iapps", iapps_specs()),
        ("iapps", tmsh_specs()),
        ("spectcl", spectcl_specs()),
        ("sslictcl", sslictcl_specs()),
    ]
}

/// The `commands/<pack>/` module that declares `spec`.
///
/// `None` for a spec that reached the registry from a `.tclspec` pack — the
/// bundled EDA libraries, a workspace pack, the document under a spec
/// author's cursor. Provenance for those is the pack file, which the loader
/// reports; this deliberately does not guess one.
#[must_use]
pub fn spec_pack_of(spec: &'static CommandSpec) -> Option<&'static str> {
    spec_pack_by_identity()
        .get(&(std::ptr::from_ref(spec) as usize))
        .copied()
}

/// Every authoring pack that declares `name`, in browser order.
///
/// Nearly always one, and empty for a pack-loaded name. More than one means
/// a vendor or DSL surface re-declares the name with its own facts, and a
/// browser can say so instead of silently filing it under one of them.
#[must_use]
pub fn spec_packs_of(name: &str) -> &'static [&'static str] {
    spec_packs_by_name()
        .get(name.strip_prefix("::").unwrap_or(name))
        .map_or(&[][..], |packs| packs.as_slice())
}

/// The one numeral grammar `family` has at `release`, or across its whole
/// ladder when no release is pinned. `None` when the release is unknown or
/// the ladder's releases disagree.
fn point_number_syntax(
    family: Family,
    release: Option<&str>,
) -> Option<tcl_syntax::number::NumberSyntax> {
    let grammar_for = |release| tcl_dialect::model::grammar(family, release).numbers;
    if let Some(spelling) = release {
        family
            .releases()
            .iter()
            .find(|release| release.as_str() == spelling)
            .map(|&release| grammar_for(release))
            .or_else(|| {
                if family == Family::Tcl {
                    tcl_dialect::TclVersion::from_package_version(spelling)
                        .map(tcl_dialect::TclVersion::number_syntax)
                } else {
                    None
                }
            })
    } else {
        let mut releases = family.releases().iter().copied();
        let first = releases.next().map(grammar_for);
        first.filter(|&first| releases.all(|release| grammar_for(release) == first))
    }
}

/// The operation that two ensemble words select (`info object class`), each
/// a unique prefix, as `Tcl_GetIndexFromObj` resolves them.
fn second_level_operation<'a>(
    spec: &'a CommandSpec,
    sub_word: &str,
    op_word: &str,
) -> Option<&'a crate::spec::SubSubCommand> {
    let operations = spec.resolve_subcommand(sub_word)?.sub_subcommands;
    if let Some(exact) = operations.iter().find(|op| op.name == op_word) {
        return Some(exact);
    }
    let mut prefixed = operations
        .iter()
        .filter(|op| !op_word.is_empty() && op.name.starts_with(op_word));
    let first = prefixed.next()?;
    prefixed.next().is_none().then_some(first)
}

impl CommandRegistry {
    /// Build the default registry with core Tcl + stdlib + tcllib commands.
    #[must_use]
    pub fn build_default() -> Self {
        let mut registry = Self {
            by_name: FxHashMap::default(),
            overlay_specs: Vec::new(),
            loaded_layers: Vec::new(),
            profile: None,
            ambient_packages: Vec::new(),
            own_packages: Vec::new(),
            special_vars: Vec::new(),
            document_grammar: None,
            effective_semantics: OnceLock::new(),
            construction_specs: OnceLock::new(),
            object_surface_specs: OnceLock::new(),
            rebinding_commands: OnceLock::new(),
            variable_tracers: OnceLock::new(),
            availability_windows: tcl_dialect::model::AvailabilityWindows::default(),
            overlay: None,
            pack_origins: FxHashMap::default(),
            reference_texts: FxHashMap::default(),
            generation: next_registry_generation(),
        };
        for spec in tcl_specs() {
            registry.insert_shipped_static(spec);
        }
        for spec in stdlib_specs() {
            registry.insert_shipped_static(spec);
        }
        for spec in tcllib_specs() {
            registry.insert_shipped_static(spec);
        }
        for spec in argparse_specs() {
            registry.insert_shipped_static(spec);
        }
        for spec in ticklecharts_specs() {
            registry.insert_shipped_static(spec);
        }
        for spec in itcl_specs() {
            registry.insert_shipped_static(spec);
        }
        // Tk geometry/widget commands (`grid` / `pack` / `wm` / `button` / …)
        // are part of the always-known command universe: a `.tcl` script may
        // `package require Tk` at runtime, and the diagnostics treat them as
        // recognised under every Tcl dialect, so Tk is folded into the base
        // registry.  Mark the layer loaded so a later `load_surface(Tk)` is
        // a no-op rather than a double-insert.
        for spec in tk_specs() {
            registry.insert_shipped_static(spec);
        }
        registry.loaded_layers.push(SurfaceLayer::Package("Tk"));
        registry
    }

    /// Load a surface's commands into the registry (idempotent).
    pub fn load_surface(&mut self, layer: SurfaceLayer) {
        if self.loaded_layers.contains(&layer) {
            return;
        }
        let specs: &'static [CommandSpec] = match layer {
            SurfaceLayer::Package("bpf") => bpf_specs(),
            SurfaceLayer::Core(Family::F5Irules, _) => irules_specs(),
            SurfaceLayer::Package("iapps") => iapps_specs(),
            // The tmsh shell's own pack: the `tmsh::` surface shared with
            // iApps, without the iApp-only commands.
            SurfaceLayer::Package("tmsh") => tmsh_specs(),
            SurfaceLayer::Package("Tk") => tk_specs(),
            SurfaceLayer::Package("expect") => expect_specs(),
            // SpecTcl: the `.tclspec` DSL's own statement words. A pack file
            // is an ordinary Tcl script, so the base Tcl surface stays loaded
            // underneath (hook bodies are real Tcl); this layer adds the
            // declaration vocabulary on top of it.
            SurfaceLayer::Package("spectcl") => {
                self.document_grammar = Some(&crate::definer::SPECTCL_DOCUMENT_GRAMMAR);
                spectcl_specs()
            }
            // SslicTcl: the `.sslictcl` DSL's own declaration words. A
            // document is an ordinary Tcl script that is read and never
            // evaluated, so the base Tcl surface stays loaded underneath —
            // the grammar is what says a word is not an SslicTcl declaration.
            SurfaceLayer::Package("sslictcl") => {
                self.document_grammar = Some(&crate::definer::SSLICTCL_DOCUMENT_GRAMMAR);
                sslictcl_specs()
            }
            // A core release brings no pack of its own — it records which
            // language the registry is. The EDA shells are such a release
            // plus `required_package`-gated command libraries, which ship as
            // bundled `.tclspec` loadables (`docs/design/registry/spec-packs.md`).
            _ => &[],
        };
        for spec in specs {
            self.insert_shipped_static(spec);
        }
        self.loaded_layers.push(layer);
    }

    /// The member grammar of a document in this registry's dialect, when its
    /// command surface declares one — see the field's own documentation.
    ///
    /// A consumer asking "what may appear at the root of this file?" reads
    /// this; `None` means the root is an ordinary open command position.
    #[must_use]
    pub const fn document_grammar(&self) -> Option<&'static DefinitionBodyGrammar> {
        self.document_grammar
    }

    /// Load iRules dialect commands (convenience wrapper).
    pub fn load_irules(&mut self) {
        self.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    }

    /// Load BPF-Tcl dialect commands (convenience wrapper).
    pub fn load_bpf(&mut self) {
        self.load_surface(SurfaceLayer::Package("bpf"));
    }

    /// Whether this registry's dialect reads a bare leading-zero integer
    /// (`08`, `010`) as **octal**.
    ///
    /// Tcl 9.0 dropped the leading-zero octal rule (TIP 114): `08` parses as
    /// decimal 8 and `010` as decimal 10. Every earlier Tcl (8.4/8.5/8.6) and
    /// every 8.x-derived dialect (f5-irules ≈ 8.4, f5-iapps ≈ 8.5/8.6, the EDA
    /// dialects) keeps the octal rule, where `08`/`09` are *invalid* octal
    /// (treated as a string in `==`/`!=`) and `010` is 8.
    ///
    /// TIP 114 lands in tcl9.0 and stays in tcl9.1 (and any later 9.x), so the
    /// decimal rule applies to *every* Tcl 9 dialect, not tcl9.0 alone. The
    /// per-dialect registry built by `registry_for_dialect` records its Tcl
    /// version via [`Self::load_surface`], so a registry whose
    /// `loaded_layers` names a 9.x core release (tcl9.0, tcl9.1, …) is
    /// decimal; every other dialect (8.4/8.5/8.6 and the F5/EDA registries,
    /// which never load a Tcl-9 release row) reads leading zeros as octal.
    #[must_use]
    pub fn leading_zero_is_octal(&self) -> bool {
        self.octal_fold_policy().unwrap_or(true)
    }

    /// The release this registry's dialect runs, if it names one.
    ///
    /// The registry-level mirror of [`DialectProfile::runtime_version`], so a
    /// consumer holding a registry never spells out `profile().and_then(…)`.
    #[must_use]
    pub fn runtime_version(&self) -> Option<tcl_dialect::TclVersion> {
        self.profile()
            .and_then(tcl_dialect::DialectProfile::runtime_version)
    }

    /// The string/character model of the release this registry's dialect runs.
    #[must_use]
    pub fn character_model(&self) -> Option<tcl_dialect::StringCharacterModel> {
        self.profile()
            .and_then(tcl_dialect::DialectProfile::character_model)
    }

    /// The numeral grammar of the dialect this registry serves, or the
    /// permissive 9.x default when no profile is loaded.
    ///
    /// The single way a registry-holding consumer names its release for number
    /// parsing — the hand-written `profile().map_or(Tcl90, …)` had six copies.
    #[must_use]
    pub fn numbers(&self) -> tcl_dialect::NumberSyntax {
        tcl_dialect::NumberSyntax::of_profile(self.profile())
    }

    /// The three-valued leading-zero fold policy for this registry's
    /// dialect. A profile-built registry (`registry_for_profile` /
    /// `registry_for_dialect`) answers from the profile's runtime base:
    /// `Some(true)` = 8.x octal, `Some(false)` = 9.x decimal (`bpf`
    /// included, D7), `None` = abstain — no Tcl runtime to have an opinion
    /// (`f5-bigip`, the unknown-dialect fallback; §11.1 of the
    /// dialect-profile model). A hand-assembled registry keeps the
    /// historical `loaded_layers` derivation (a version pack records its
    /// release, so a 9.x load reads decimal).
    #[must_use]
    pub fn octal_fold_policy(&self) -> Option<bool> {
        match self.profile {
            Some(p) => p.leading_zero_is_octal.as_bool(),
            None => Some(!self.loaded_core_is_tcl9()),
        }
    }

    /// Stamp the dialect profile this registry serves. Called by the
    /// per-profile cache (`registry_for_profile`) so behaviour queries
    /// (`octal_policy`, future runtime projections) answer from the
    /// profile rather than re-deriving from loaded packs.
    pub(crate) fn set_profile(&mut self, profile: &'static tcl_dialect::DialectProfile) {
        self.profile = Some(profile);
        self.refresh_own_packages();
        self.invalidate_effective_semantics();
    }

    /// Re-derive [`Self::own_packages`] from the profile and the floors this
    /// registry now guarantees.
    fn refresh_own_packages(&mut self) {
        let carried = self
            .profile
            .map_or(&[][..], |profile| profile.surface_packages);
        self.own_packages = carried
            .iter()
            .map(|package| PackageFloor {
                name: package.name,
                version: self.package_floor(package.name),
            })
            .collect();
    }

    /// Derive an exact registry view for `profile`, preserving this registry's
    /// authored overrides.
    ///
    /// The ordinary registry deliberately retains every release row so tools
    /// can ask cross-dialect questions. Compiler passes also have a few
    /// target-neutral lookups, however, so an explicit-profile compile needs a
    /// physically exact view: every spelling indexes only the one spec selected
    /// by the profile's surface query. Authored specs are selected separately
    /// from the compiled-in universe and replace a visible shipped row even
    /// when the authored override is deliberately surface-less. This preserves
    /// the public insertion contract used by custom `SpecTcl` commands without
    /// weakening release or dialect filtering for shipped commands.
    #[must_use]
    pub fn project_for_profile(&self, profile: &'static tcl_dialect::DialectProfile) -> Self {
        let mut projected = Self::build_default();
        for &layer in profile.base_layers {
            projected.load_surface(layer);
        }
        for &(package, version) in &self.ambient_packages {
            projected.insert_ambient_package(package, version);
        }
        for &layer in &self.loaded_layers {
            if !projected.loaded_layers.contains(&layer) {
                projected.loaded_layers.push(layer);
            }
        }
        projected.set_profile(profile);

        let own_packages = projected.own_packages.clone();
        let query = profile.surface_query().with_packages(&own_packages);
        projected.by_name = projected
            .by_name
            .iter()
            .filter_map(|(&name, specs)| {
                projected
                    .best_visible(specs, Some(query))
                    .map(|spec| (name, vec![spec]))
            })
            .collect();
        let mut overlays_by_name: FxHashMap<_, Vec<_>> = FxHashMap::default();
        for &spec in &self.overlay_specs {
            overlays_by_name.entry(spec.name).or_default().push(spec);
        }
        for (name, specs) in overlays_by_name {
            if let Some(spec) = projected.best_visible(&specs, Some(query)) {
                projected.by_name.insert(name, vec![spec]);
            }
        }
        projected.overlay_specs.clone_from(&self.overlay_specs);
        // The same authored world, projected: its overlay generation and the
        // pack each authored spec came from travel with the specs themselves.
        projected.overlay = self.overlay;
        projected.pack_origins.clone_from(&self.pack_origins);
        projected.reference_texts.clone_from(&self.reference_texts);
        projected.invalidate_effective_semantics();
        projected
    }

    /// The dialect profile this registry was built for, if any.
    #[must_use]
    pub fn profile(&self) -> Option<&'static tcl_dialect::DialectProfile> {
        self.profile
    }

    /// `spec`'s signature shape at this registry's release
    /// ([`CommandSpec::arity_at`]); the unversioned shape where the profile
    /// names no release.
    #[must_use]
    pub fn release_arity(&self, spec: &CommandSpec) -> Arity {
        let release = self
            .profile
            .and_then(tcl_dialect::TclVersion::from_profile)
            .map(tcl_dialect::TclVersion::version_string);
        spec.arity_at(release)
    }

    /// The point a consumer resolves hooks and calls at when honouring
    /// **this registry's own** dialect: the attached profile's, or `None`
    /// — surface-blind — for a profile-less registry.
    ///
    /// This is what lets a version-pinned compile pipeline suppress a
    /// structured lowering or codegen hook for a
    /// command the emulated release does not have — `lmap` under a tcl8.4
    /// registry resolves to no spec, so the call reaches the runtime's
    /// availability gate as a generic dispatch instead of being inlined.
    #[must_use]
    pub fn own_surface_query(&self) -> Option<SurfaceQuery<'_>> {
        self.profile.map(|profile| {
            profile
                .surface_query()
                .with_packages(&self.own_packages)
                .with_availability_windows(&self.availability_windows)
        })
    }

    /// Whether a loaded core layer is a Tcl 9.x release — the derivation a
    /// profile-less registry falls back to for the octal question.
    fn loaded_core_is_tcl9(&self) -> bool {
        self.loaded_layers.iter().any(|layer| {
            matches!(layer, SurfaceLayer::Core(Family::Tcl, release)
                if version_satisfies(release, "9.0-"))
        })
    }

    /// Insert an owned command spec, **leaking it** for the process lifetime.
    ///
    /// The registry indexes `&'static CommandSpec`, so an owned spec has to be
    /// given somewhere permanent to live. That is the right trade for the two
    /// callers that need it — a test building a registry by hand, and a
    /// `.tclspec` pack whose specs are already leaked by the loader — and the
    /// wrong one for the hundreds of shipped specs, which are indexed through
    /// the registry's private compiled-universe seam.
    ///
    /// A caller in a loop over user input wants `insert_static` and an arena
    /// it controls, not this.
    pub fn insert(&mut self, spec: CommandSpec) {
        self.insert_static(Box::leak(Box::new(spec)));
    }

    /// A copy of this registry with `specs` — a family's own compiled-in
    /// surface — indexed after every shipped spec under their names, and
    /// `overlaid`'s authored overlay indexed after them.
    ///
    /// `self` is the store before any pack overlay and `overlaid` is that
    /// store with the overlay installed (the same store when there is none).
    /// The compiled-in specs are not a pack's contribution, so a pack's row
    /// for the same name outranks them where registration order breaks a
    /// tie, as it outranks the shipped data it shadows. The copy shares every
    /// `&'static CommandSpec` with its sources, records only the overlay's
    /// specs as authored, and takes every other field from `overlaid`.
    /// Availability-aware queries rank by the query's core points before
    /// registration order is consulted.
    #[must_use]
    pub(crate) fn with_core_surface(
        &self,
        specs: &[&'static CommandSpec],
        overlaid: &Self,
    ) -> Self {
        let mut by_name = self.by_name.clone();
        for spec in specs.iter().chain(&overlaid.overlay_specs) {
            by_name.entry(spec.name).or_default().push(spec);
        }
        Self {
            by_name,
            overlay_specs: overlaid.overlay_specs.clone(),
            loaded_layers: overlaid.loaded_layers.clone(),
            profile: overlaid.profile,
            ambient_packages: overlaid.ambient_packages.clone(),
            own_packages: overlaid.own_packages.clone(),
            special_vars: overlaid.special_vars.clone(),
            document_grammar: overlaid.document_grammar,
            effective_semantics: OnceLock::new(),
            construction_specs: OnceLock::new(),
            object_surface_specs: OnceLock::new(),
            rebinding_commands: OnceLock::new(),
            variable_tracers: OnceLock::new(),
            availability_windows: tcl_dialect::model::AvailabilityWindows::default(),
            overlay: overlaid.overlay,
            pack_origins: overlaid.pack_origins.clone(),
            reference_texts: overlaid.reference_texts.clone(),
            // A surface neither source has had.
            generation: next_registry_generation(),
        }
    }

    /// Insert an authored overlay spec the caller already owns permanently —
    /// no copy, no leak.
    ///
    /// This is what makes a per-pack-edit registry affordable. A registry is
    /// rebuilt from scratch for every distinct pack-set content the server
    /// sees, and a `CommandSpec` is 1,296 bytes: copying the ~2,400 shipped
    /// specs into each generation cost megabytes a keystroke. Sharing one
    /// leaked copy of every shipped spec reduces a generation to its index —
    /// the names, and one pointer each.
    pub fn insert_static(&mut self, spec: &'static CommandSpec) {
        self.by_name.entry(spec.name).or_default().push(spec);
        self.overlay_specs.push(spec);
        self.invalidate_effective_semantics();
    }

    /// Record that the installed `spec` came from a spec pack — the facts a
    /// site specialised on it stamps ([`Self::pack_origin`]). The installer
    /// calls this for each pack command it inserts.
    pub fn insert_pack_origin(
        &mut self,
        spec: &'static CommandSpec,
        origin: crate::pack_origin::PackOrigin,
    ) {
        self.pack_origins
            .insert(std::ptr::from_ref(spec).addr(), origin);
        // Selection ranks a pack spec by its origin ([`Self::best_visible`]).
        self.invalidate_effective_semantics();
    }

    /// The spec pack `spec` was installed from, or `None` for a shipped spec
    /// and for one an embedder inserted itself.
    #[must_use]
    pub fn pack_origin(&self, spec: &CommandSpec) -> Option<&crate::pack_origin::PackOrigin> {
        self.pack_origins.get(&std::ptr::from_ref(spec).addr())
    }

    /// Record the definition text a pack command's `PackageSource` backing
    /// resolved to — what the loader read from the package at load, so that
    /// nothing downstream reads a file ([`Self::reference_body`]).
    pub fn insert_reference_text(&mut self, spec: &'static CommandSpec, text: Arc<str>) {
        self.reference_texts
            .insert(std::ptr::from_ref(spec).addr(), text);
    }

    /// The Tcl definition `spec`'s backing says defines the command: the text
    /// a `PackText` backing carries, or the file a `PackageSource` backing
    /// resolved to at load. `None` for every other backing, and for a
    /// `PackageSource` the loader had no package to read.
    #[must_use]
    pub fn reference_body(&self, spec: &CommandSpec) -> Option<&str> {
        use crate::runtime_backing::{BodySource, RuntimeBacking};
        match spec.runtime_backing {
            RuntimeBacking::TclBody {
                source: BodySource::PackText { text },
                ..
            } => Some(text),
            RuntimeBacking::TclBody {
                source: BodySource::PackageSource { .. },
                ..
            } => self
                .reference_texts
                .get(&std::ptr::from_ref(spec).addr())
                .map(AsRef::as_ref),
            _ => None,
        }
    }

    /// Every spec a pack installed whose backing is a Tcl body this registry
    /// holds the text of, with the text — the commands a compile may inline
    /// the definition of. A spec a later insertion shadowed is not among them.
    pub fn reference_bodies(&self) -> impl Iterator<Item = (&'static CommandSpec, &str)> {
        self.overlay_specs.iter().filter_map(|&spec| {
            let text = self.reference_body(spec)?;
            self.pack_origin(spec)?;
            self.get_exact(spec.name)
                .is_some_and(|live| std::ptr::eq(live, spec))
                .then_some((spec, text))
        })
    }

    /// Index one row from the compiled-in command universe without recording
    /// it as an authored overlay.
    fn insert_shipped_static(&mut self, spec: &'static CommandSpec) {
        self.by_name.entry(spec.name).or_default().push(spec);
        self.invalidate_effective_semantics();
    }

    /// Record that `package` is ambient in this registry's dialect at
    /// `version` — the `ambient_package` statement of a `SpecTcl` pack.
    pub fn insert_ambient_package(&mut self, package: &'static str, version: &'static str) {
        self.ambient_packages.push((package, version));
        self.refresh_own_packages();
        self.generation = next_registry_generation();
    }

    /// Whether `package` is **ambient** — provided by the runtime, with no
    /// `package require` needed to reach it.
    ///
    /// The union of the two things that can make that true: the dialect
    /// profile shipping it (an F5 surface is part of the runtime, §7.1 axis
    /// C), and a loaded `SpecTcl` pack declaring it with `ambient_package`.
    /// This is the one place that union is taken — every consumer that used
    /// to ask the profile alone must ask here instead, or a pack's ambient
    /// declaration registers a floor while the same package still draws a
    /// "needs a `package require`" diagnostic.
    #[must_use]
    pub fn is_ambient_package(&self, package: &str) -> bool {
        self.profile
            .is_some_and(|profile| profile.is_ambient_package(package))
            || self
                .ambient_packages
                .iter()
                .any(|(name, _)| *name == package)
    }

    /// Whether requiring `package` only confirms what the interpreter already
    /// holds: an ambient package, the core itself, or one compiled into this
    /// dialect's release (`TclOO` from 8.6). Such a require loads nothing.
    #[must_use]
    pub fn interpreter_provides_package(&self, package: &str) -> bool {
        package == "Tcl"
            || self.is_ambient_package(package)
            || self
                .profile
                .and_then(tcl_dialect::DialectProfile::runtime_version)
                .is_some_and(|version| version.interpreter_provides_package(package))
    }

    /// The version floor a pack declared for `package` as ambient, if any.
    ///
    /// The **highest** declared version wins when several packs name the same
    /// package: each is a claim that the runtime provides at least that
    /// version, and the strongest such claim is the one that holds. This is
    /// the same max-composition an explicit `package require` goes through,
    /// and for the same reason — a floor is a lower bound, so combining two
    /// lower bounds takes the greater.
    #[must_use]
    pub fn ambient_package_floor(&self, package: &str) -> Option<&'static str> {
        self.ambient_packages
            .iter()
            .filter(|(name, _)| *name == package)
            .map(|(_, version)| *version)
            .max_by(|a, b| crate::version::compare(a, b))
    }

    /// Every `(package, declared floor)` row loaded packs registered with
    /// `ambient_package`, in registration order. The enumeration face of
    /// [`Self::is_ambient_package`] / [`Self::ambient_package_floor`], for
    /// the model layer's context assembly
    /// ([`crate::model::assembly::ContextRegistry`]) — the resolved context
    /// carries these rows so pack-ambient floors answer from the context
    /// rather than from a live registry borrow.
    #[must_use]
    pub fn ambient_package_rows(&self) -> &[(&'static str, &'static str)] {
        &self.ambient_packages
    }

    /// Record a special variable a `SpecTcl` pack declares — the pack's
    /// `special_var` statement.
    pub fn insert_special_var(&mut self, spec: &'static crate::special_vars::SpecialVarSpec) {
        self.special_vars.push(spec);
        self.generation = next_registry_generation();
    }

    /// Every special variable this registry knows: the rows loaded packs
    /// declared, the latest first, then the shipped table
    /// ([`crate::special_vars::SPECIAL_VARS`]) less any name a pack row
    /// already answers for — the one door a consumer reads, so a variable a
    /// pack declares answers exactly as a shipped one does. A pack row
    /// shadows a shipped row of the same name, as an authored command spec
    /// shadows a shipped one.
    pub fn special_vars(
        &self,
    ) -> impl Iterator<Item = &'static crate::special_vars::SpecialVarSpec> + '_ {
        let declared = || self.special_vars.iter().rev().copied();
        declared().chain(
            crate::special_vars::SPECIAL_VARS
                .iter()
                .filter(move |shipped| !declared().any(|pack| pack.name == shipped.name)),
        )
    }

    /// The special variable named `name`, ignoring dialect — the registry
    /// face of [`crate::special_vars::special_var`], pack rows included.
    #[must_use]
    pub fn special_var(&self, name: &str) -> Option<&'static crate::special_vars::SpecialVarSpec> {
        self.special_vars().find(|spec| spec.name == name)
    }

    /// The special variable named `name` when `dialect` provides it — the
    /// registry face of [`crate::special_vars::special_var_in_dialect`].
    #[must_use]
    pub fn special_var_in_dialect(
        &self,
        name: &str,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<&'static crate::special_vars::SpecialVarSpec> {
        self.special_var(name)
            .filter(|spec| spec.available_in(dialect))
    }

    /// The special variables `dialect` provides, pack rows first — the
    /// registry face of [`crate::special_vars::special_vars_for_dialect`].
    pub fn special_vars_for_dialect<'a>(
        &'a self,
        dialect: Option<SurfaceQuery<'a>>,
    ) -> impl Iterator<Item = &'static crate::special_vars::SpecialVarSpec> + 'a {
        self.special_vars()
            .filter(move |spec| spec.available_in(dialect))
    }

    /// Whether a bare global `name` is readable before user code in
    /// `dialect` — the registry face of
    /// [`crate::special_vars::is_readable_at_startup`], so a pack-declared
    /// startup binding answers too.
    #[must_use]
    pub fn is_readable_at_startup(&self, name: &str, dialect: Option<SurfaceQuery<'_>>) -> bool {
        self.special_var(name)
            .is_some_and(|spec| spec.readable_at_startup_in(dialect))
    }

    /// Whether `name` is eagerly bound before user code in `dialect` — the
    /// registry face of [`crate::special_vars::is_initially_bound`], so a
    /// pack-declared startup binding answers too.
    #[must_use]
    pub fn is_initially_bound(&self, name: &str, dialect: Option<SurfaceQuery<'_>>) -> bool {
        self.special_var(name)
            .is_some_and(|spec| surface_admits(spec.initially_bound, dialect.as_ref()))
    }

    /// Whether a read of `name` in `dialect` runs a declared read trace that
    /// materialises its value again after `unset` — the registry face of
    /// [`crate::special_vars::is_lazily_readable`], pack rows included.
    #[must_use]
    pub fn is_lazily_readable(&self, name: &str, dialect: Option<SurfaceQuery<'_>>) -> bool {
        self.special_var(name)
            .is_some_and(|spec| surface_admits(spec.lazily_readable, dialect.as_ref()))
    }

    /// Whether the runtime writes the special variable `name` of this
    /// registry's profile while a script runs
    /// ([`crate::special_vars::SpecialVarSpec::runtime_written`]).
    #[must_use]
    pub fn is_runtime_written(&self, name: &str) -> bool {
        let dialect = crate::special_vars::surface_query_for_profile(self.profile());
        self.special_var_in_dialect(name, Some(dialect))
            .is_some_and(|spec| spec.runtime_written)
    }

    /// Whether a command that fails gives the special variable `name` a value,
    /// caught or not ([`crate::special_vars::SpecialVarSpec::records_errors`]).
    #[must_use]
    pub fn records_errors(&self, name: &str) -> bool {
        let dialect = crate::special_vars::surface_query_for_profile(self.profile());
        self.special_var_in_dialect(name, Some(dialect))
            .is_some_and(crate::special_vars::SpecialVarSpec::records_errors)
    }

    /// Whether the runtime observes a write to `name` in `dialect` — the
    /// registry face of [`crate::special_vars::is_externally_read`], pack
    /// rows included.
    #[must_use]
    pub fn is_externally_read(&self, name: &str, dialect: Option<SurfaceQuery<'_>>) -> bool {
        self.special_var_in_dialect(name, dialect)
            .is_some_and(|spec| spec.externally_read)
    }

    /// Whether `name` exists as a command in *any* dialect, independent of
    /// which dialects this registry instance loaded.
    ///
    /// Looks up the global by-name index across every dialect's specs.
    /// Like [`Self::taint_source`], this is deliberately dialect-agnostic:
    /// an iRules command such as `when` is "known" even when analysing a
    /// `tcl8.6` document whose registry never loaded the iRules specs — the
    /// W002 disabled-in-dialect check needs to distinguish "exists, but not
    /// in this dialect" (→ DISALLOWED) from "exists nowhere" (→ W123's
    /// concern). A leading `::` follows [`Self::get`]'s bare-name fallback,
    /// including its exclusion for method-context-only singleton commands.
    #[must_use]
    pub fn known_in_any_dialect(&self, name: &str) -> bool {
        let names = all_dialect_command_names();
        match name.strip_prefix("::") {
            Some(unrooted) => names.rootable.contains(unrooted),
            None => names.known.contains(name),
        }
    }

    /// Who offers `name` across every compiled-in dialect: the providers its
    /// specs' surface rows name, and whether any spec of the name is offered
    /// to every dialect. `None` exactly when
    /// [`Self::known_in_any_dialect`] is `false`.
    ///
    /// The other half of the W002 question. "Exists in some dialect, not this
    /// one" says the name is disabled here only when this document's
    /// environment stands in some relation to the dialect that has it; a name
    /// only an unrelated environment offers (Expect's `system` in a Jim
    /// document) is unknown here, not disabled here. The universe is the one
    /// [`Self::known_in_any_dialect`] reads, so a runtime pack's own names are
    /// absent from both.
    #[must_use]
    pub fn providers_in_any_dialect(&self, name: &str) -> Option<&'static NameProviders> {
        if !self.known_in_any_dialect(name) {
            return None;
        }
        let unrooted = name.strip_prefix("::").unwrap_or(name);
        all_dialect_command_names().providers.get(unrooted)
    }

    /// Look up a command spec by name (dialect-agnostic).
    ///
    /// A leading `::` (global qualifier) falls back to the bare name, so an
    /// explicitly-global call to a built-in (`::foreach`, `::for`, …)
    /// resolves to the same spec as its unqualified form. The fallback rejects
    /// a method-context-only singleton: Tcl has a contextual `my` but no
    /// global `::my`. Real qualified commands such as
    /// `::oo::Helpers::self` retain their namespaced fallback.
    ///
    /// The return is `&'static` because the registry stores only interned
    /// static specs — the identity [`crate::model::SpecKey`] keys the realm
    /// binding layer; the generation work re-keys dynamic pack
    /// specs when non-`'static` specs join.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&'static CommandSpec> {
        if let Some(spec) = self.by_name.get(name).and_then(|v| v.last().copied()) {
            return Some(spec);
        }
        // A relative spelling reaches the global command only where this
        // registry's own profile has it; elsewhere it stays unknown, as the
        // spelling Tcl would fail to resolve.
        if let Some(rooted) = relative_qualified_rooted(name) {
            let specs = self.by_name.get(rooted.as_str())?;
            return match self.own_surface_query() {
                Some(query) => self.best_visible(specs, Some(query)),
                None => specs.last().copied(),
            };
        }
        let unrooted = name.strip_prefix("::")?;
        let spec = self.by_name.get(unrooted)?.last().copied()?;
        rooted_fallback_allowed(name, spec).then_some(spec)
    }

    /// Exact spelling lookup; unlike [`Self::get`], does not apply rooted
    /// global-name fallback.
    #[must_use]
    pub fn get_exact(&self, name: &str) -> Option<&'static CommandSpec> {
        self.by_name.get(name).and_then(|v| v.last().copied())
    }

    /// Whether a **fresh interpreter** of this registry's dialect already holds
    /// a command at exactly `qualified_name` — the question `namespace
    /// import`'s "already exists" conflict asks, and the one `info commands
    /// ::x` answers.
    ///
    /// Deliberately *not* [`Self::get`], which resolves every **spelling** a
    /// call site may legally write, including spellings that only become
    /// callable after an explicit `namespace import`.  The bare operator forms
    /// are exactly that case, and conflating the two inverts a real answer:
    ///
    /// ```text
    /// # oracle, tclsh 9.0.4 and 8.6.14, byte-identical
    /// info commands ::+            ;# -> {}          (empty!)
    /// + 1 2                        ;# -> invalid command name "+"
    /// info commands ::set          ;# -> ::set
    ///
    /// namespace eval ::Ops { proc + {a b} {…}; namespace export + }
    /// namespace import ::Ops::*    ;# -> OK, namespace origin ::+ is ::Ops::+
    ///
    /// namespace eval ::Foo { proc set {a b} {…}; namespace export set }
    /// namespace import ::Foo::*    ;# -> can't import command "set": already exists
    /// ```
    ///
    /// So `set` blocks an unforced import and `+` does not, even though
    /// [`Self::get`] answers `Some` for both.  A bare
    /// [`Traits::OPERATOR_COMMAND`] spelling is the post-`namespace import
    /// ::tcl::mathop::*` form and is excluded here; the namespaced
    /// `::tcl::mathop::+` spelling is a genuine member of a fresh
    /// interpreter's command table and is kept.
    ///
    /// The name must also *be* the spec's own canonical name, so `get`'s
    /// leading-`::` fallback cannot make a namespaced command answer for a
    /// global one.
    ///
    /// # Known imprecision
    ///
    /// A command a *package* provides (`::csv::split`, `::math::statistics::mean`)
    /// is declared here whether or not the script `package require`s it, so
    /// asking about a package's own namespace can over-claim.  The registry
    /// carries no "needs a `package require`" marker to gate on yet.  Reaching
    /// that case means importing *into* a package's own namespace, which is
    /// why it is documented rather than worked around.
    #[must_use]
    pub fn declares_command_at(&self, qualified_name: &str) -> bool {
        let bare = qualified_name.trim_start_matches("::");
        self.get(bare).is_some_and(|spec| {
            // `get` resolves spellings; this asks about one exact name, so the
            // spec has to be the one that *is* that command.
            if spec.name.trim_start_matches("::") != bare {
                return false;
            }
            if !bare.contains("::") && spec.traits.contains(Traits::TCLOO_METHOD_CONTEXT) {
                return false;
            }
            // `memory` needs a debug build, `registry` a Windows package, and
            // `http` or `filename` name a package and a manual page.
            if spec.traits.contains(Traits::ABSENT_FROM_STOCK_INTERP) {
                return false;
            }
            // The namespaced `::tcl::mathop::+` is in a fresh interpreter's
            // command table; the bare `+` it can be imported to is not.
            bare.contains("::") || !spec.traits.contains(Traits::OPERATOR_COMMAND)
        })
    }

    /// The typed BPF-Tcl lowering descriptor for `name`, when `name` is a
    /// BPF-dialect command (see [`crate::bpf_op`]).  The BPF-Tcl front-end
    /// dispatches on this — never on the command name.
    #[must_use]
    pub fn bpf_op(&self, name: &str) -> Option<&'static crate::bpf_op::BpfOpSpec> {
        self.get(name).and_then(|s| s.bpf_op)
    }

    /// Find the registered spelling for a typed BPF-Tcl operation.
    ///
    /// This is the reverse lookup companion to [`Self::bpf_op`].  Tools that
    /// generate BPF-Tcl source can select an operation by its registry-owned
    /// [`crate::bpf_op::BpfOpKind`] instead of embedding a command spelling.
    /// It deliberately returns the first registered spelling: aliases must
    /// share an operation descriptor, and the canonical command specs are
    /// registered before any compatibility aliases.
    #[must_use]
    pub fn bpf_command_for(&self, kind: crate::bpf_op::BpfOpKind) -> Option<&'static str> {
        self.by_name
            .values()
            .flat_map(|specs| specs.iter())
            .find_map(|spec| (spec.bpf_op.is_some_and(|op| op.kind == kind)).then_some(spec.name))
    }

    /// Look up a command spec filtered by dialect, picking the
    /// **most-specific** visible spec (`best_visible` — §5.3's single
    /// selection rule).
    ///
    /// As with [`Self::get`], a leading `::` falls back to the bare name while
    /// rejecting method-context-only singleton spellings.
    ///
    /// A registry built for a dialect profile additionally applies that
    /// profile's operator-head exclusion ([`Self::spec_visible`]) whenever
    /// the query is about the profile's own surface — so an f5-irules query
    /// on the f5-irules registry sees exactly the specs iRules ships, no
    /// matter which consumer asks (dialect-profile-model.md §9.2).
    #[must_use]
    pub fn get_for_surface(
        &self,
        name: &str,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<&'static CommandSpec> {
        self.lookup_for_surface(name, dialect).0
    }

    /// Whether a runtime builtin is available under this surface. Private
    /// ensemble members read their parent's release gate. Other names without
    /// registry declarations retain their runtime visibility.
    #[must_use]
    pub fn builtin_visible_for_surface(
        &self,
        name: &str,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> bool {
        let (visible, declared) = self.lookup_for_surface(name, dialect);
        if declared || visible.is_some() {
            // A command the library loads on first use is not built in, nor is
            // Tcllib's stand-in for a command of a later release.
            return visible.is_some_and(|spec| {
                !spec.traits.contains(Traits::AUTOLOADED_LIBRARY_PROC)
                    && (spec.tcllib_package.is_none() || !self.has_core_spec(name))
            });
        }
        let Some((ensemble, member, member_surface)) =
            crate::commands::tcl::release_gated_runtime_member(name)
        else {
            return true;
        };
        if !member_surface.is_empty() && !surface_admits(member_surface, dialect.as_ref()) {
            return false;
        }
        self.get_for_surface(ensemble, dialect)
            .and_then(|spec| spec.resolve_subcommand_for_dialect(member, dialect))
            .is_some_and(|sub| sub.name == member)
    }

    /// Whether Tcl itself has `name` in any release.
    fn has_core_spec(&self, name: &str) -> bool {
        let bare = name.strip_prefix("::").unwrap_or(name);
        let mut specs = [name, bare]
            .into_iter()
            .filter_map(|name| self.by_name.get(name))
            .flatten();
        specs.any(|spec| spec.tcllib_package.is_none())
    }

    /// Resolve the visible spec and distinguish a hidden declaration from an unknown name.
    fn lookup_for_surface(
        &self,
        name: &str,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> (Option<&'static CommandSpec>, bool) {
        let dialect = dialect.map(|query| {
            query.with_availability_windows(
                query
                    .availability_windows
                    .unwrap_or(&self.availability_windows),
            )
        });
        if let Some(specs) = self.by_name.get(name) {
            return (self.best_visible(specs, dialect), true);
        }
        if let Some(rooted) = relative_qualified_rooted(name) {
            return self
                .by_name
                .get(rooted.as_str())
                .map_or((None, false), |specs| {
                    (self.best_visible(specs, dialect), true)
                });
        }
        let Some(specs) = name
            .strip_prefix("::")
            .and_then(|bare| self.by_name.get(bare))
        else {
            return (None, false);
        };
        let visible = self
            .best_visible(specs, dialect)
            .filter(|spec| rooted_fallback_allowed(name, spec));
        let declared = specs
            .last()
            .is_some_and(|spec| rooted_fallback_allowed(name, spec));
        (visible, declared)
    }

    /// Resolve `head` the way this registry's own availability rules
    /// resolve it: through [`Self::get_for_surface`] against the dialect
    /// profile this registry was built for, or through the dialect-agnostic
    /// [`Self::get`] when it has no profile.
    ///
    /// The single place the "same availability rules as `get`" promise made
    /// by the profile-aware behaviour queries is implemented, so a query
    /// added later cannot quietly answer for a command the profile's
    /// dialect does not have.
    fn spec_for_this_registry(&self, head: &str) -> Option<&CommandSpec> {
        match self.own_surface_query() {
            Some(query) => self.get_for_surface(head, Some(query)),
            None => self.get(head),
        }
    }

    /// Whether this registry's **own dialect** has a command spelled `head`.
    ///
    /// The public face of [`Self::spec_for_this_registry`], for callers that
    /// only need the yes/no: a constant-folder deciding whether it may
    /// pre-compute a call, say. Folding is a rewrite that skips the runtime's
    /// availability gate entirely, so a fold that does not ask this question
    /// silently *adds* the command to releases that never had it — a
    /// `tcl8.4` compile folded `[dict create a 1 a 2]` to a literal instead of
    /// raising `invalid command name "dict"`.
    ///
    /// A profile-less registry (`build_default`) answers dialect-agnostically,
    /// exactly as [`Self::get`] does.
    #[must_use]
    pub fn has_command_in_this_dialect(&self, head: &str) -> bool {
        self.spec_for_this_registry(head).is_some()
    }

    /// Which `TclOO` method-context keyword `head` is, if it is one.
    ///
    /// The single source of truth other consumers would otherwise duplicate as
    /// `head == "my"` / `matches!(head, "my" | "next" | "nextto")` literals.
    /// Every consumer that needs "is this word a method
    /// dispatch or introspection keyword, and which kind" asks here, so a
    /// dialect that gains or loses one of them propagates through the specs
    /// rather than through a walker edit.
    ///
    /// Only the bare, contextual spelling is a dispatch keyword. `TclOO` installs
    /// `my` in the receiving object's namespace and exposes `next` / `nextto` /
    /// `self` through that namespace's path; it does not install global
    /// `::my`, `::next`, `::nextto`, or `::self` commands. Qualified
    /// `::oo::Helpers::...` commands are separate registry entries with the
    /// dispatch traits removed. [`Self::get`] owns that distinction and does
    /// not apply its leading-`::` fallback to a method-context-only singleton.
    ///
    /// Dialect-aware through the registry instance itself: a registry built
    /// by `registry_for_dialect` / `registry_for_profile` answers at that
    /// profile's point, so all four keywords — every one of them 8.6-and-
    /// later — return `None` from a `tcl8.4` or `tcl8.5` registry. A
    /// profile-less registry (`CommandRegistry::build_default`) answers
    /// dialect-agnostically, exactly as [`Self::get`] does.
    ///
    /// `link` is **not** a keyword here and must not be added: it creates
    /// per-class bareword commands rather than dispatching one. Nor is
    /// `self`'s definer-grammar homonym — the `self` word
    /// inside an `oo::define` body is a member-grammar wrapper, resolved
    /// through [`crate::definer`], not a command head.
    #[must_use]
    pub fn method_dispatch_keyword(&self, head: &str) -> Option<MethodDispatchKind> {
        let traits = self.spec_for_this_registry(head)?.traits;
        if traits.contains(Traits::TCLOO_SELF_DISPATCH) {
            Some(MethodDispatchKind::SelfDispatch)
        } else if traits.contains(Traits::TCLOO_NEXT_CHAIN) {
            Some(MethodDispatchKind::NextChain)
        } else if traits.contains(Traits::TCLOO_INTROSPECTION) {
            Some(MethodDispatchKind::Introspection)
        } else {
            None
        }
    }

    /// Whether a bracketed command substitution `[cmd ?arg?]` denotes the
    /// current `TclOO` receiving object — so a consumer resolving what a
    /// dispatch head (`[cmd ?arg?] method`) means should treat it exactly
    /// like `my method`: the enclosing class, not a structurally-inferred
    /// type. `arg` is the substitution's own first word, `None` for a bare
    /// call (`[self]` as opposed to `[self object]`).
    ///
    /// Registry data via [`CommandSpec::self_receiver_words`]
    /// (`self`/`object` today) rather than name-matching `cmd` — a
    /// `TCLOO_INTROSPECTION` command answers `Introspection` from
    /// [`Self::method_dispatch_keyword`] (its argument is a closed
    /// subcommand set, never a method name) for every *other* word, since
    /// this is a narrower, additional fact about specific words of that
    /// same closed set, not a fourth [`MethodDispatchKind`] axis: unlike
    /// `my`, the value only dispatches once *substituted* as a command
    /// head, and unlike plain introspection, this one specific word's
    /// result is the receiver itself.
    #[must_use]
    pub fn is_self_receiver_call(&self, cmd: &str, arg: Option<&str>) -> bool {
        let Some(spec) = self.spec_for_this_registry(cmd) else {
            return false;
        };
        if spec.self_receiver_words.is_empty() {
            return false;
        }
        match arg {
            None => spec.arity.min == 0,
            Some(word) => spec.self_receiver_words.contains(&word),
        }
    }

    /// What a bracketed command substitution `[cmd args…]` used as a dispatch
    /// head names when its value is a **class object** — so `[cmd args…]
    /// method` is a class-side method call (`self method` / `classmethod`)
    /// on that class (#2599). Registry data only:
    ///
    /// * [`ClassObjectReceiver::DefiningClass`] — the one keyword word whose
    ///   [`CommandSpec::oo_context_facts`] fact is
    ///   [`OoContextFact::DefiningClass`] (`[self class]`).
    /// * [`ClassObjectReceiver::ClassOfObject`] — a subcommand's second-level
    ///   operation marked [`SubSubCommand::returns_object_class`], called with
    ///   only its object word (`[info object class $o]`). Both levels resolve
    ///   as unique prefixes, as `Tcl_GetIndexFromObj` does.
    #[must_use]
    pub fn class_object_receiver(&self, cmd: &str, args: &[&str]) -> Option<ClassObjectReceiver> {
        let spec = self.spec_for_this_registry(cmd)?;
        if let [word] = args
            && spec
                .oo_context_facts
                .iter()
                .any(|(w, fact)| w == word && *fact == OoContextFact::DefiningClass)
        {
            return Some(ClassObjectReceiver::DefiningClass);
        }
        let [sub_word, op_word, _object] = args else {
            return None;
        };
        second_level_operation(spec, sub_word, op_word)?
            .returns_object_class
            .then_some(ClassObjectReceiver::ClassOfObject { object_arg: 2 })
    }

    /// The word of `args` that must name an object or, where the second value
    /// is true, a class: `info object methods OBJECT`, `info class methods
    /// CLASS`. `None` for an operation that also answers for other words.
    #[must_use]
    pub fn introspected_object(&self, cmd: &str, args: &[&str]) -> Option<(usize, bool)> {
        use crate::commands::tcl::InfoOoEnsembleKind;

        let spec = self.spec_for_this_registry(cmd)?;
        let [sub_word, op_word, _object, ..] = args else {
            return None;
        };
        let sub = spec.resolve_subcommand(sub_word)?;
        let kind = InfoOoEnsembleKind::of_command(&format!("{} {}", spec.name, sub.name))?;
        // `info object isa CATEGORY NAME` answers 0.
        let operation = second_level_operation(spec, sub_word, op_word)?;
        (operation.name != "isa").then_some((2, kind == InfoOoEnsembleKind::Class))
    }

    /// Whether `cmd word …` asks about a class or an object: `info class`,
    /// `info object`.
    #[must_use]
    pub fn introspects_objects(&self, cmd: &str, word: &str) -> bool {
        self.spec_for_this_registry(cmd).is_some_and(|spec| {
            spec.resolve_subcommand(word).is_some_and(|sub| {
                let name = format!("{} {}", spec.name, sub.name);
                crate::commands::tcl::InfoOoEnsembleKind::of_command(&name).is_some()
            })
        })
    }

    /// Whether a call of `cmd` runs a method of the current object's class:
    /// `myclass m` ([`OoContextFact::ClassOfObject`]).
    #[must_use]
    pub fn dispatches_on_class_of_object(&self, cmd: &str) -> bool {
        self.spec_for_this_registry(cmd).is_some_and(|spec| {
            spec.oo_context_facts
                .iter()
                .any(|(word, fact)| word.is_empty() && *fact == OoContextFact::ClassOfObject)
        })
    }

    /// Whose method the fourth argument of `cmd args…` names, when the call
    /// asks about one method: `info class definition CLS m`. The object word
    /// is argument 2 and the method word argument 3.
    #[must_use]
    pub fn introspected_method(
        &self,
        cmd: &str,
        args: &[&str],
    ) -> Option<crate::spec::MethodSubject> {
        let [sub_word, op_word, _object, _method, ..] = args else {
            return None;
        };
        second_level_operation(self.spec_for_this_registry(cmd)?, sub_word, op_word)?
            .names_method_of
    }

    /// Whether the call `cmd args…` answers the names of members
    /// (`info class methods CLS`).
    #[must_use]
    pub fn lists_member_names(&self, cmd: &str, args: &[&str]) -> bool {
        let [sub_word, op_word, ..] = args else {
            return false;
        };
        self.spec_for_this_registry(cmd)
            .and_then(|spec| second_level_operation(spec, sub_word, op_word))
            .is_some_and(|operation| operation.lists_member_names)
    }

    /// The fixed set of words that the third argument of `cmd args…` comes
    /// from: the categories of `info object isa`. Empty for any other call.
    #[must_use]
    pub fn operation_values(&self, cmd: &str, args: &[&str]) -> &'static [crate::hover::ArgValue] {
        let [sub_word, op_word, ..] = args else {
            return &[];
        };
        self.spec_for_this_registry(cmd)
            .filter(|spec| spec.name == "info")
            .and_then(|spec| {
                let ensemble = spec.resolve_subcommand(sub_word)?;
                let operation = second_level_operation(spec, sub_word, op_word)?;
                Some(crate::commands::tcl::info_operation_values(
                    ensemble.name,
                    operation.name,
                ))
            })
            .unwrap_or_default()
    }

    /// Whether the command only shows its text to a reader, as `puts` and
    /// `log::debug` do.
    #[must_use]
    pub fn only_shows_text(&self, name: &str) -> bool {
        let log = crate::commands::tcllib::log_text::TEXT_COMMANDS;
        log.contains(&name.trim_start_matches("::"))
            || self.spec_for_this_registry(name).is_some_and(|spec| {
                spec.taint_output_sink.is_some() && spec.taint_output_sink_subcommands.is_empty()
            })
    }

    /// Whether the argument at `index` of `name` describes what the command
    /// defines, as the second argument of `tcltest::test` does. A file whose
    /// import can't be seen writes the bare name.
    #[must_use]
    pub fn describes_a_symbol(&self, name: &str, index: usize) -> bool {
        let describes = |spec: &CommandSpec| {
            spec.defines_symbol
                .and_then(|symbol| symbol.detail_arg)
                .is_some_and(|detail| {
                    usize::from(detail) == index
                        && !spec.command_prefixes.iter().any(|(at, _)| *at == detail)
                })
        };
        let name = name.trim_start_matches("::");
        match self.spec_for_this_registry(name) {
            Some(spec) => describes(spec),
            None => self.by_name.iter().any(|(known, specs)| {
                tcl_syntax::naming::key_tail(known) == name
                    && specs
                        .iter()
                        .any(|spec| spec.is_namespace_exported && describes(spec))
            }),
        }
    }

    /// Whether `op_word` is the operation of the call `cmd sub_word op_word…`
    /// (`methods` of `info class methods`).
    #[must_use]
    pub fn is_operation_word(&self, cmd: &str, sub_word: &str, op_word: &str) -> bool {
        self.spec_for_this_registry(cmd)
            .is_some_and(|spec| second_level_operation(spec, sub_word, op_word).is_some())
    }

    /// Whether `head`'s **bare** spelling resolves only from inside a
    /// `TclOO` method context; see [`Traits::TCLOO_METHOD_CONTEXT`] for the oracle
    /// transcripts.
    ///
    /// Consumers pair this with their own "is this call site inside a
    /// `TclOO` method body?" fact
    /// (`tcl_compiler::analyser::scope::innermost_scope_reaches_oo_helpers`)
    /// — the registry knows *which* commands are scoped, the call site
    /// knows *where* it is, and neither needs the other's command names.
    ///
    /// Dialect-aware exactly like [`Self::method_dispatch_keyword`]: a
    /// registry built for a profile answers at that profile's point, so a
    /// `tcl8.4` registry — which has no `TclOO` at all — answers `false`
    /// for every one of them.
    ///
    /// A qualified spelling (`oo::Helpers::link`, `::oo::Helpers::link`) is
    /// a separate, unscoped spec, so it answers `false`: the command really
    /// does exist globally, and calling it outside a method is a runtime
    /// error rather than an unknown command.
    #[must_use]
    pub fn resolves_only_in_method_context(&self, head: &str) -> bool {
        self.spec_for_this_registry(head)
            .is_some_and(|spec| spec.traits.contains(Traits::TCLOO_METHOD_CONTEXT))
    }

    /// Whether **calling** `head` needs a real `TclOO` method invocation,
    /// not merely a frame that can resolve it — see
    /// [`Traits::TCLOO_REQUIRES_METHOD_FRAME`] for the oracle transcript.
    ///
    /// The narrower companion to [`Self::resolves_only_in_method_context`],
    /// and the two answer differently in exactly one place: a Tcl 9 class
    /// `initialise` / `initialize` body, where the whole family resolves
    /// (so `W123` must stay silent) but only `my` actually runs (so
    /// completion and hover must offer only `my`).
    ///
    /// A consumer deciding "may I offer this word here / does it hover"
    /// wants **both**: the word must resolve at the call site *and*, when
    /// this answers `true`, the call site must be a method frame rather
    /// than a bare object frame. `tcl_lsp_core::oo_dispatch` pairs them
    /// once so no consumer re-derives the rule.
    ///
    /// Dialect-aware exactly like [`Self::resolves_only_in_method_context`].
    #[must_use]
    pub fn requires_oo_method_frame(&self, head: &str) -> bool {
        self.spec_for_this_registry(head)
            .is_some_and(|spec| spec.traits.contains(Traits::TCLOO_REQUIRES_METHOD_FRAME))
    }

    /// Resolve `word` against the registry-declared universal object-command
    /// surface.
    ///
    /// `TclOO` receiver commands are runtime values, so their source head is not
    /// itself a static registry command.  This query gives common consumers
    /// the inherited method metadata without encoding the registry entry that
    /// owns that surface.  A dialect may supply at most one such surface; an
    /// accidental duplicate is treated conservatively as no unique answer.
    #[must_use]
    pub fn object_command_method(&self, word: &str) -> Option<&SubCommand> {
        let specs = self.object_surface_specs.get_or_init(|| {
            self.by_name
                .values()
                .filter_map(|specs| specs.last().copied())
                .filter(|spec| spec.traits.contains(Traits::OBJECT_COMMAND_SURFACE))
                .collect()
        });
        let mut matches = specs
            .iter()
            .filter_map(|spec| spec.resolve_subcommand(word));
        let method = matches.next()?;
        matches.next().is_none().then_some(method)
    }

    /// The methods of the universal object-command surface that delete their
    /// receiver.
    pub fn object_command_destructors(&self) -> impl Iterator<Item = &SubCommand> {
        self.by_name
            .values()
            .filter_map(|specs| specs.last())
            .filter(|spec| spec.traits.contains(Traits::OBJECT_COMMAND_SURFACE))
            .flat_map(|spec| spec.subcommands.iter())
            .filter(|method| method.destructive)
    }

    /// Whether `word` is a destructive operation on the universal object
    /// command surface.
    #[must_use]
    pub fn is_destructive_object_method(&self, word: &str) -> bool {
        self.object_command_method(word)
            .is_some_and(|method| method.destructive)
    }

    /// Whether `word` is a **manufacturer method** of any definer family the
    /// registry models — `create` / `new` / `createWithNamespace` for
    /// `TclOO`, `create` for snit.
    ///
    /// The union over every definer grammar, for the one consumer that has a
    /// class name but not the family it belongs to: a *pure consumer*
    /// document holding `set w [Widget create x]` where `Widget` is declared
    /// in another file. A consumer that knows the family must
    /// ask its grammar
    /// ([`crate::definer::DefinitionBodyGrammar::manufacturer`]) instead —
    /// that answer is exact, this one is a union.
    #[must_use]
    pub fn is_manufacturer_method(&self, word: &str) -> bool {
        self.manufacturer_methods(word)
            .any(|method| method.visibility == crate::definer::MemberVisibility::Exported)
    }

    /// Every definer family's declaration of the manufacturer method `word`
    /// — the iterator behind [`Self::is_manufacturer_method`], for a consumer
    /// that needs the layout (which argument names the instance) and not just
    /// the yes/no.
    pub fn manufacturer_methods<'a>(
        &'a self,
        word: &'a str,
    ) -> impl Iterator<Item = &'static crate::definer::ManufacturerMethod> + 'a {
        self.construction_specs().iter().filter_map(move |spec| {
            spec.manufacturer_methods
                .iter()
                .find(|method| method.keyword == word)
                .or_else(|| {
                    spec.definition_body
                        .and_then(|grammar| grammar.manufacturer(word))
                })
        })
    }

    /// The exact manufacturer descriptor for registered command `head` and
    /// method `word`. This covers both definition-body commands and package
    /// class factories carrying standalone manufacturer data.
    #[must_use]
    pub fn manufacturer_method(
        &self,
        head: &str,
        word: &str,
    ) -> Option<&'static crate::definer::ManufacturerMethod> {
        let spec = self.get(head)?;
        if !spec.manufacturer_methods.is_empty() {
            return spec
                .manufacturer_methods
                .iter()
                .find(|method| method.keyword == word);
        }
        spec.definition_body
            .and_then(|grammar| grammar.manufacturer(word))
    }

    /// The exact manufacturer descriptor when ordinary external dispatch
    /// through registered command `head` may reach it.
    ///
    /// This is the call-classification counterpart of
    /// [`Self::manufacturer_method`]. Consumers examining a real command
    /// invocation should normally use this method; definition-body analysis
    /// that models `self export` / `self unexport` needs the unfiltered
    /// descriptor and applies the class-local visibility changes itself.
    #[must_use]
    pub fn exported_manufacturer_method(
        &self,
        head: &str,
        word: &str,
    ) -> Option<&'static crate::definer::ManufacturerMethod> {
        self.manufacturer_method(head, word)
            .filter(|method| method.visibility == crate::definer::MemberVisibility::Exported)
    }

    /// The first constructor-payload argument for manufacturer `word`, when
    /// every definer family declaring that word agrees on the layout.
    ///
    /// Consumers that know the exact family should query its grammar
    /// directly. Scope-blind flow analyses use this conservative union: a
    /// future family reusing a keyword with a different layout makes the
    /// answer `None`, so parameter flow abstains instead of skipping the
    /// wrong structural words.
    #[must_use]
    pub fn uniform_manufacturer_constructor_args_from(&self, word: &str) -> Option<usize> {
        let mut methods = self.manufacturer_methods(word);
        let first = usize::from(methods.next()?.constructor_args_from);
        methods
            .all(|method| usize::from(method.constructor_args_from) == first)
            .then_some(first)
    }

    /// The instance-name argument for manufacturer `word`, when every
    /// definer family declaring that word agrees on the layout.
    ///
    /// `None` is deliberately ambiguous: the method may generate its own
    /// name, or different families may use different layouts. Consumers
    /// that need to distinguish those cases should use
    /// [`Self::manufacturer_methods`] and require agreement themselves.
    #[must_use]
    pub fn uniform_manufacturer_names_instance_at(&self, word: &str) -> Option<usize> {
        let mut methods = self.manufacturer_methods(word);
        let first = methods.next()?.names_instance_at?;
        methods
            .all(|method| method.names_instance_at == Some(first))
            .then_some(usize::from(first))
    }

    /// Whether `word` can conservatively identify a constructor call when a
    /// consumer knows only that the head names some class, not which definer
    /// family created it.
    ///
    /// Named manufacturer methods and family-specific bare-word naming hints
    /// are both registry data. Exact class-aware consumers should use the
    /// class grammar instead of this union.
    #[must_use]
    pub fn is_possible_class_construction_word(&self, word: &str) -> bool {
        self.is_manufacturer_method(word)
            || self.construction_specs().iter().any(|spec| {
                spec.definition_body
                    .and_then(|grammar| grammar.bare_word_construction_hint)
                    .is_some_and(|recognises| recognises(word))
            })
    }

    /// Every command with a declared effect on the command table or on a
    /// namespace, its own or a subcommand's.
    pub fn rebinding_commands(&self) -> &[(&'static str, &'static CommandSpec)] {
        self.rebinding_commands.get_or_init(|| {
            self.by_name
                .keys()
                .filter_map(|&name| Some((name, self.get(name)?)))
                .filter(|(_, spec)| {
                    spec.states_table_effect()
                        || spec
                            .subcommands
                            .iter()
                            .any(crate::SubCommand::states_table_effect)
                })
                .collect()
        })
    }

    /// What the `TclOO` definition word `keyword` does on `side`, in a
    /// sentence for hover and completion. The words after `oo::define C` and
    /// `oo::objdefine $o` are the same commands that a definition body runs.
    #[must_use]
    pub fn definition_word_help(
        &self,
        keyword: &str,
        side: crate::definer::TclOoDefinitionSide,
    ) -> Option<&'static str> {
        self.get(side.namespace())?
            .arg_values_at(1)
            .iter()
            .find(|value| value.value == keyword)
            .map(|value| value.detail)
            .filter(|detail| !detail.is_empty())
    }

    fn construction_specs(&self) -> &[&'static CommandSpec] {
        self.construction_specs.get_or_init(|| {
            self.by_name
                .values()
                .filter_map(|specs| specs.last().copied())
                .filter(|spec| {
                    !spec.manufacturer_methods.is_empty() || spec.definition_body.is_some()
                })
                .collect()
        })
    }

    /// Whether `head` binds bareword aliases for methods of the current
    /// object — `TclOO`'s `link`; see [`Traits::TCLOO_BINDS_METHOD_ALIAS`].
    ///
    /// The registry-first replacement for a `texts[0] == "link"` literal an
    /// analyser's class-body walk would otherwise carry, and dialect-aware
    /// for the same reason [`Self::method_dispatch_keyword`]
    /// is: `link` is 9.0-core / 8.6-via-`ooutil`, so an 8.5 registry answers
    /// `false`.
    #[must_use]
    pub fn binds_method_alias(&self, head: &str) -> bool {
        self.spec_for_this_registry(head)
            .is_some_and(|spec| spec.traits.contains(Traits::TCLOO_BINDS_METHOD_ALIAS))
    }

    /// The single spec-selection rule (§5.3, D6): among the specs of one
    /// name visible under `dialect`, a spec a pack installed beats a
    /// compiled-in one whatever their scopes — the installer admitted it
    /// past the collision policy, so it is a new name or an `-override`
    /// (#2270) — and among specs of the same provenance pick the **most
    /// specific** — a dialect-scoped spec beats a catch-all (`surface: None`), a spec
    /// offered by a nearer core point of the query beats one offered only
    /// by a farther one (a document's own family over its ancestry
    /// anchor), a narrower surface beats a wider one, and among equals the
    /// *last-registered* spec wins, so curated pack overrides keep beating
    /// the data they shadow. `get_for_surface`, the iRules event
    /// cross-product, and (via `ProfileQueries::resolve_command`) the CLI
    /// snapshot all resolve through this one rule.
    fn best_visible(
        &self,
        specs: &[&'static CommandSpec],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<&'static CommandSpec> {
        let mut best: Option<(usize, &CommandSpec)> = None;
        // Breadth only breaks a tie between two scoped candidates. Most names
        // have one visible spec, so calculating it before a tie is known
        // repeatedly walks their authored availability windows for no effect.
        // The best candidate's nearness is held for the same reason: it is
        // compared against every later candidate.
        let mut best_breadth: Option<u32> = None;
        let mut best_nearness: Option<usize> = None;
        // Nearness only distinguishes candidates when the query has more
        // than one core point; with one, every admitted row ranks `0`.
        let nearness_query = dialect.filter(|query| query.core.len() > 1);
        let nearness = |rows| {
            nearness_query.map_or(0, |query| {
                surface_nearness(rows, &query).unwrap_or(usize::MAX)
            })
        };

        // Provenance is read only once a second visible candidate appears.
        let mut best_from_pack: Option<bool> = None;
        let from_pack = |spec: &CommandSpec| self.pack_origin(spec).is_some();

        for (index, spec) in specs.iter().copied().enumerate() {
            if !self.spec_visible(spec, dialect) {
                continue;
            }
            let Some((best_index, best_spec)) = best else {
                best = Some((index, spec));
                continue;
            };
            let held = *best_from_pack.get_or_insert_with(|| from_pack(best_spec));
            let candidate = from_pack(spec);
            if candidate != held {
                if candidate {
                    best = Some((index, spec));
                    best_from_pack = Some(true);
                    best_breadth = None;
                    best_nearness = None;
                }
                continue;
            }
            match (best_spec.surface, spec.surface) {
                (None, Some(_)) => {
                    best = Some((index, spec));
                    best_breadth = None;
                    best_nearness = None;
                }
                (Some(_), None) => {}
                (None, None) => {
                    // Equal catch-all scopes still use last registration.
                    best = Some((index, spec));
                }
                (Some(best_rows), Some(rows)) => {
                    let held = *best_nearness.get_or_insert_with(|| nearness(best_rows));
                    let candidate = nearness(rows);
                    match candidate.cmp(&held) {
                        Ordering::Less => {
                            best = Some((index, spec));
                            best_breadth = None;
                            best_nearness = Some(candidate);
                        }
                        Ordering::Greater => {}
                        Ordering::Equal => {
                            let old_breadth =
                                *best_breadth.get_or_insert_with(|| surface_breadth(best_rows));
                            let breadth = surface_breadth(rows);
                            if breadth < old_breadth
                                || (breadth == old_breadth && index > best_index)
                            {
                                best = Some((index, spec));
                                best_breadth = Some(breadth);
                            }
                        }
                    }
                }
            }
        }
        best.map(|(_, spec)| spec)
    }

    /// Whether `spec` is visible to any of `providers` — the coarse,
    /// version-blind twin of [`Self::spec_visible`] the static grammars use.
    ///
    /// First-paint highlighting has no resolved release to ask about, so it
    /// asks which providers the profile's language spans. The operator-head
    /// exclusion still applies: math operators are not command heads under
    /// iRules at any release.
    #[must_use]
    pub fn spec_visible_to(&self, spec: &CommandSpec, providers: &[SpecProvider]) -> bool {
        spec.surface
            .is_none_or(|rows| surface_provided_by(rows, providers))
            && self.profile.is_none_or(|profile| {
                profile.operators_as_commands
                    || !spec
                        .traits
                        .contains(crate::traits::Traits::OPERATOR_COMMAND)
            })
    }

    /// The full availability test for a point query on this registry: the
    /// spec's own surface gate, plus — when this registry was built for a
    /// profile and the query is that profile's own point — the
    /// operator-command exclusion (§9), for a profile whose math operators
    /// are not command heads.
    ///
    /// There is no disable list: availability is fully explicit in each
    /// spec's surface rows, so a sandbox-banned command such as `exec`
    /// simply never names the iRules family.
    ///
    /// Public because generators projecting a command surface for an
    /// explicit point need the same exclusion semantics `get_for_surface`
    /// applies internally.
    #[must_use]
    pub fn spec_visible(&self, spec: &CommandSpec, dialect: Option<SurfaceQuery<'_>>) -> bool {
        if !spec.supports_dialect(dialect) {
            return false;
        }
        let Some(profile) = self.profile else {
            return true;
        };
        if dialect.is_none_or(|query| !query.same_point(&profile.surface_query())) {
            // The query is about some other surface's availability; this
            // profile's operator-exclusion does not apply to it.
            return true;
        }
        // iRules availability is stated positively by each spec, so there
        // is no subtractive ban list — the only profile-level exclusion left
        // is the operator-command one (math operators are not command heads
        // under iRules).
        profile.operators_as_commands
            || !spec
                .traits
                .contains(crate::traits::Traits::OPERATOR_COMMAND)
    }

    /// Return all registered command names.
    pub fn command_names(&self) -> impl Iterator<Item = &str> {
        self.by_name.keys().copied()
    }

    /// Whether the variable `cell`, a qualified name, is the array a test
    /// package keeps its constraints in.
    #[must_use]
    pub fn is_constraint_array(&self, cell: &str) -> bool {
        let Some((namespace, array)) = cell.trim_start_matches("::").rsplit_once("::") else {
            return false;
        };
        self.by_name
            .keys()
            .filter(|name| {
                name.rsplit_once("::")
                    .is_some_and(|(package, _)| package == namespace)
            })
            .filter_map(|name| self.get(name)?.test_call)
            .any(|call| call.constraint_array == array)
    }

    /// Whether an import can give a command one of `names`.
    #[must_use]
    pub fn has_importable(&self, names: &std::collections::HashSet<&str>) -> bool {
        self.command_names().any(|command| {
            (command.rsplit_once("::")).is_some_and(|(_, name)| names.contains(name))
        })
    }

    /// The commands that `namespace import SOURCE::PATTERN` gives a bare name
    /// that has no command yet, as `(bare name, command)`. `source` may have a
    /// leading `::`.
    pub fn importable_commands<'a>(
        &'a self,
        source: &'a str,
        pattern: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a str)> {
        let source = source.trim_start_matches("::");
        self.command_names().filter_map(move |command| {
            let (namespace, name) = command.rsplit_once("::")?;
            (namespace.trim_start_matches("::") == source
                && tcl_syntax::glob::string_match(pattern, name)
                && self.specs(name).is_empty())
            .then_some((name, command))
        })
    }

    /// The one-pass semantic projection of this exact registry generation.
    ///
    /// Repeated calls return the same `Arc`. Any later authored insertion or
    /// profile change invalidates the registry's cell, so the next call builds
    /// a fresh projection while existing readers safely retain the old,
    /// immutable generation.
    #[must_use]
    pub fn effective_semantics(&self) -> Arc<EffectiveRegistrySemantics> {
        Arc::clone(self.effective_semantics.get_or_init(|| {
            let query = self.own_surface_query();
            let mut commands = FxHashMap::default();
            let mut binding_names = BTreeSet::new();
            let mut unresolved_command_handlers = BTreeSet::new();
            let mut autoloaded_library_commands = BTreeSet::new();
            let mut procedure_invokers = BTreeSet::new();
            let mut namespace_exports = BTreeSet::new();
            let mut topology = NamespaceTopology::default();
            for (&name, specs) in &self.by_name {
                let canonical = tcl_syntax::naming::normalise_qualified_name(name);
                binding_names.insert(canonical.clone());
                if specs
                    .last()
                    .is_some_and(|spec| spec.traits.contains(Traits::UNRESOLVED_COMMAND_HANDLER))
                {
                    unresolved_command_handlers.insert(canonical);
                }
                let selected = match query {
                    Some(query) => self.best_visible(specs, Some(query)),
                    None => specs.last().copied(),
                };
                let Some(spec) = selected else {
                    continue;
                };
                let shipped = matches!(
                    spec.runtime_backing,
                    crate::runtime_backing::RuntimeBacking::ShippedBuiltin { .. }
                ) && spec
                    .owning_package()
                    .is_none_or(|package| self.is_ambient_package(package));
                let canonical = tcl_syntax::naming::normalise_qualified_name(name);
                if spec.traits.contains(Traits::AUTOLOADED_LIBRARY_PROC) {
                    autoloaded_library_commands.insert(canonical.clone());
                }
                if spec.traits.contains(Traits::INVOKES_USER_PROC) {
                    procedure_invokers.insert(canonical.clone());
                }
                if spec.is_namespace_exported {
                    namespace_exports.insert(canonical.clone());
                }
                if shipped {
                    topology.add_namespace(tcl_syntax::naming::key_holder_and_tail(&canonical).0);
                }
                if let Some(namespace) = spec.implementation_namespace {
                    let namespace = tcl_syntax::naming::normalise_qualified_name(namespace);
                    // The implementation commands carry the namespace too;
                    // only a command outside it is the ensemble.
                    if tcl_syntax::naming::key_holder_and_tail(&canonical).0 != namespace {
                        if shipped {
                            topology.add_namespace(&namespace);
                        }
                        topology.add_implementation(namespace, canonical, None);
                    }
                }
                commands.insert(
                    name,
                    EffectiveCommandSemantics {
                        traits: spec.traits,
                        lowering_hook: spec.lowering_hook,
                    },
                );
            }

            topology.seed_core_ensembles(&commands, query.as_ref());

            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            binding_names.hash(&mut hasher);
            unresolved_command_handlers.hash(&mut hasher);
            autoloaded_library_commands.hash(&mut hasher);
            procedure_invokers.hash(&mut hasher);
            namespace_exports.hash(&mut hasher);
            Arc::new(EffectiveRegistrySemantics {
                commands,
                binding_names,
                unresolved_command_handlers,
                autoloaded_library_commands,
                procedure_invokers,
                namespace_exports,
                topology,
                binding_fingerprint: hasher.finish(),
            })
        }))
    }

    /// The ensemble that runs the command `name` as one of its subcommands,
    /// canonical: `::tcl::dict::size` gives `::dict` and
    /// `::tcl::string::length` gives `::string`, so whatever rebinds the
    /// implementation command changes what the ensemble spelling runs too
    /// (tclsh 8.5 to 9.1 run a `proc ::tcl::dict::size` for `dict size`).
    ///
    /// The tail must be one of the ensemble's subcommands: the core
    /// ensembles dispatch through a fixed map, so `::tcl::dict::mycustom`
    /// never becomes `dict mycustom`.
    #[must_use]
    pub fn ensemble_implemented_by(&self, name: &str) -> Option<String> {
        let canonical = tcl_syntax::naming::normalise_qualified_name(name);
        let (holder, tail) = tcl_syntax::naming::key_holder_and_tail(&canonical);
        if tail.is_empty() {
            return None;
        }
        let semantics = self.effective_semantics();
        let implementation = semantics.topology.ensembles_by_implementation.get(holder)?;
        let spec = self.get(&implementation.ensemble)?;
        let dispatches = match implementation.nested {
            None => spec.subcommand(tail).is_some(),
            // A nested ensemble's own subcommands are the closed first
            // argument of the top-level subcommand where the spec closes it
            // (`binary encode base64`); otherwise any tail may be one.
            Some(subcommand) => spec.subcommand(subcommand).is_some_and(|sub| {
                !sub.closed_value_args.contains(&0)
                    || sub
                        .arg_values
                        .iter()
                        .filter(|(index, _)| *index == 0)
                        .any(|(_, values)| values.iter().any(|value| value.value == tail))
            }),
        };
        dispatches.then(|| implementation.ensemble.clone())
    }

    /// Discard derived command facts after a mutation to the command
    /// surface, and draw the registry's next generation.
    fn invalidate_effective_semantics(&mut self) {
        self.effective_semantics = OnceLock::new();
        self.construction_specs = OnceLock::new();
        self.object_surface_specs = OnceLock::new();
        self.rebinding_commands = OnceLock::new();
        self.variable_tracers = OnceLock::new();
        self.generation = next_registry_generation();
    }

    /// Whether the bare `name` is `command`, imported by a file that the
    /// document loads ([`crate::overlay_with_imports`]).
    #[must_use]
    pub fn is_loaded_import(&self, name: &str, command: &str) -> bool {
        self.overlay_generation()
            .is_some_and(|overlay| crate::cache::overlay_imports(overlay, name, Some(command)))
    }

    /// Whether a file that the document loads imports a command as the bare
    /// `name`.
    #[must_use]
    pub fn has_loaded_import(&self, name: &str) -> bool {
        self.overlay_generation()
            .is_some_and(|overlay| crate::cache::overlay_imports(overlay, name, None))
    }

    /// Record the workspace pack overlay this registry carries; `0` is none.
    pub(crate) fn set_overlay(&mut self, overlay: u64) {
        self.overlay = (overlay != 0).then_some(overlay);
        self.generation = next_registry_generation();
    }

    /// This registry's generation: the command surface an analysis resolved
    /// against, as the value-transfer context keys it. Every mutation draws
    /// a new one, and no two registries share one.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// The workspace pack overlay this registry was built with, as its
    /// content key (`PackSet::key`), or `None` for a registry with none.
    #[must_use]
    pub const fn overlay_generation(&self) -> Option<u64> {
        self.overlay
    }

    /// Whether an authored overlay contributes rows to this dialect.
    #[must_use]
    pub fn has_overlay_rows(&self) -> bool {
        !(self.overlay_specs.is_empty()
            && self.ambient_packages.is_empty()
            && self.special_vars.is_empty())
    }

    /// Return command names whose command-level descriptor selects `operation`
    /// at some release.
    ///
    /// This uses the same target-neutral descriptor precedence as structured
    /// invocation resolution, over the stamps a command carries plain and in
    /// every window. It is intended for whole-module trust proofs that need to
    /// quantify over every registry spelling of one semantic operation, at
    /// whichever release the module is compiled for.
    pub fn command_names_for_semantic_operation(
        &self,
        operation: crate::SemanticOperationId,
    ) -> impl Iterator<Item = &str> {
        self.by_name.iter().filter_map(move |(name, specs)| {
            specs
                .iter()
                .any(|spec| {
                    spec.descriptor_combinations()
                        .any(|(semantic, codegen, inline_codegen)| {
                            crate::resolved_invocation::descriptor_operation(
                                semantic,
                                spec.lowering_hook,
                                codegen,
                                inline_codegen,
                            ) == Some(operation)
                        })
                })
                .then_some(*name)
        })
    }

    /// The [`ObjectClassSpec`] for a `TclOO` / megawidget class named
    /// `class_name`, or `None` when it is not a registry-modelled class.
    ///
    /// For a `TclOO` class the class name is the factory command name
    /// (`oo::class create Foo` binds command `Foo`), so this resolves through
    /// the ordinary command table — no separate index.  A leading `::` falls
    /// back to the bare name, as with [`Self::get`].
    #[must_use]
    pub fn object_class(&self, class_name: &str) -> Option<&crate::spec::ObjectClassSpec> {
        self.get(class_name).and_then(|s| s.object_class)
    }

    /// Class and name argument of an instance created by a subcommand. The
    /// count and returned index are both relative to the subcommand word.
    #[must_use]
    pub fn subcommand_instance_factory(
        &self,
        spec: &CommandSpec,
        word: &str,
        argument_count: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<(&'static crate::spec::ObjectClassSpec, usize)> {
        let class = spec.object_class?;
        let release = self.package_floor_for_spec(spec);
        let canonical = spec
            .resolve_subcommand_word(word, dialect, release, None)
            .unique()?;
        let sub = spec.subcommand(canonical)?;
        let at = usize::from(sub.creates_instance_at?);
        let count = u16::try_from(argument_count).ok()?;
        let arity = crate::arity::ArityWindow::select(sub.arity_windows, release)
            .map_or(sub.arity, |window| window.arity);
        arity.accepts(count).then_some((class, at))
    }

    /// The version floor this registry itself guarantees for `spec`'s owning
    /// package. A profile supplies its pinned runtime library version; a
    /// `SpecTcl` ambient-package declaration supplies the pack equivalent.
    /// When both make a claim, their strongest floor wins.
    ///
    /// Request-time consumers that have `package require` facts can raise this
    /// floor through `DocumentFloor`; registry-only lookup deliberately keeps
    /// the static, resolved-profile answer. `None` remains permissive for an
    /// unpinned package or a hand-assembled registry with no ambient claim.
    fn package_floor_for_spec(&self, spec: &CommandSpec) -> Option<&'static str> {
        self.package_floor(spec.owning_package()?)
    }

    /// The version floor this registry itself guarantees for `package`: the
    /// profile's pinned runtime library version and the highest a loaded
    /// pack declared with `ambient_package`, the stronger of the two when
    /// both are stated.
    ///
    /// The one place the two claims are combined: a spec's owning package
    /// ([`Self::package_floor_for_spec`]) and a package the registry's own
    /// point carries ([`Self::own_surface_query`]) ask it alike.
    fn package_floor(&self, package: &str) -> Option<&'static str> {
        let profile_floor = self
            .profile
            .and_then(|profile| profile.library_floor_default(package));
        let ambient_floor = self.ambient_package_floor(package);
        match (profile_floor, ambient_floor) {
            (Some(profile), Some(ambient)) => (crate::version::compare(profile, ambient).is_lt())
                .then_some(ambient)
                .or(Some(profile)),
            (profile, ambient) => profile.or(ambient),
        }
    }

    /// The stronger of the registry's own package floor and a caller's
    /// document-resolved floor. `package_version` is intentionally supplied
    /// by the caller rather than inferred from a command spelling: an explicit
    /// `package require` is document data, while the profile/ambient floor is
    /// registry data.
    fn package_floor_for_spec_at<'a>(
        &self,
        spec: &CommandSpec,
        package_version: Option<&'a str>,
    ) -> Option<&'a str> {
        match (self.package_floor_for_spec(spec), package_version) {
            (Some(registry), Some(document)) => {
                if crate::version::compare(registry, document).is_lt() {
                    Some(document)
                } else {
                    Some(registry)
                }
            }
            (Some(registry), None) => Some(registry),
            (None, document) => document,
        }
    }

    /// Assemble the visible instance-method table for `class_name`, walking
    /// declared superclasses breadth-first.
    ///
    /// The owning *class command* supplies the lifecycle axis for each row,
    /// rather than assuming every inherited method belongs to the receiver's
    /// package. This is the object-method counterpart of normal subcommand
    /// filtering: a Tk 9.1-only widget operation must not become a hover,
    /// semantic-token, taint, or completion fact in a profile that resolves
    /// Tk 9.0. The filter is entirely descriptor-driven, so the registry knows
    /// no widget or method spellings.
    #[must_use]
    pub fn instance_methods(&self, class_name: &str) -> Vec<&'static SubCommand> {
        self.instance_methods_at(class_name, None, self.own_surface_query())
    }

    /// [`Self::instance_methods`] with a document-resolved floor for the
    /// owning package and an explicit surface point.
    ///
    /// A request-time caller obtains `package_version` from its document's
    /// package-require facts for the class command, which can only raise the
    /// profile/ambient floor. Passing `None` retains the registry's static
    /// profile answer. `dialect` similarly lets an unprofiled, hand-assembled
    /// registry honour a caller's resolved command surface.
    #[must_use]
    pub fn instance_methods_at(
        &self,
        class_name: &str,
        package_version: Option<&str>,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Vec<&'static SubCommand> {
        // FIFO so the walk is genuinely breadth-first and visits siblings in
        // declaration order — `Vec::pop` would make this a reversed-sibling
        // depth-first search, contradicting the documented contract.
        let mut queue = std::collections::VecDeque::from([class_name.to_string()]);
        let mut seen = std::collections::HashSet::new();
        let mut method_names = std::collections::HashSet::new();
        let mut visible_methods = Vec::new();
        while let Some(cls) = queue.pop_front() {
            if !seen.insert(cls.clone()) {
                continue;
            }
            // Resolve the owning command through this registry's profile,
            // then gate each of its method descriptors on that command's
            // package axis. A class absent from this profile cannot donate
            // inherited methods either.
            let Some(class_spec) = self.spec_for_this_registry(&cls) else {
                continue;
            };
            let Some(class) = class_spec.object_class else {
                continue;
            };
            let package_floor = self.package_floor_for_spec_at(class_spec, package_version);
            for candidate in class.instance_methods {
                let method_dialects = candidate.surface.or(class_spec.surface);
                if !candidate.available_for_version(package_floor)
                    || !method_dialects.is_none_or(|gate| surface_admits(gate, dialect.as_ref()))
                {
                    continue;
                }
                // Breadth-first order implements ordinary override lookup:
                // the first declaration of a canonical name is the visible
                // one. Prefix ambiguity is resolved only after the complete
                // visible method table has been assembled.
                if method_names.insert(candidate.name) {
                    visible_methods.push(candidate);
                }
            }
            for sup in class.superclasses {
                queue.push_back((*sup).to_string());
            }
        }
        visible_methods
    }

    /// Resolve an instance method `method` on class `class_name`, walking
    /// declared superclasses breadth-first. Lifecycle-gated methods are
    /// filtered against their owning class command's resolved package floor.
    /// Returns the owning class's [`SubCommand`] method spec, or `None` when
    /// unresolved.
    #[must_use]
    pub fn instance_method(
        &self,
        class_name: &str,
        method: &str,
    ) -> Option<&crate::spec::SubCommand> {
        self.instance_method_at(class_name, method, None, self.own_surface_query())
    }

    /// [`Self::instance_method`] with a document-resolved owning-package
    /// floor and explicit surface point. See [`Self::instance_methods_at`]
    /// for the two axes' composition.
    #[must_use]
    pub fn instance_method_at(
        &self,
        class_name: &str,
        method: &str,
        package_version: Option<&str>,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<&crate::spec::SubCommand> {
        let visible_methods = self.instance_methods_at(class_name, package_version, dialect);
        let method_prefix_matching = self
            .spec_for_this_registry(class_name)
            .and_then(|spec| spec.object_class)
            .map_or(crate::abbrev::PrefixMatching::Strict, |class| {
                class.method_prefix_matching
            });
        let table = KeywordTable::from_keywords(
            visible_methods.iter().map(|candidate| Keyword {
                name: candidate.name,
                min_abbrev: candidate.min_abbrev,
            }),
            method_prefix_matching,
        );
        let canonical = table.resolve(method).unique()?;
        visible_methods
            .into_iter()
            .find(|candidate| candidate.name == canonical)
    }

    /// Resolve a concrete object-instance invocation to the same
    /// target-neutral semantic projection used for ordinary commands.
    ///
    /// `args` starts with the method word and is followed by its arguments.
    /// The class/factory command supplies the registry-owned method table, but
    /// constructor-only command traits and effects are deliberately not
    /// inherited by the instance call. A matching [`SubCommandForm`] may
    /// replace the method row's coarse traits, mutator flag, and legacy side
    /// effects for the concrete argument shape.
    ///
    /// [`SubCommandForm`]: crate::forms::SubCommandForm
    #[must_use]
    pub fn resolve_instance_invocation<'r, 'w>(
        &'r self,
        class_name: &str,
        receiver: &'w str,
        args: &'w [&'w str],
        dialect: Option<SurfaceQuery<'w>>,
    ) -> Option<ResolvedInvocation<'r, 'w>> {
        self.resolve_structured_instance_invocation(
            class_name,
            InvocationWords::literals(receiver, args),
            dialect,
        )
    }

    /// Source-aware companion to [`Self::resolve_instance_invocation`].
    ///
    /// The receiver is the invocation head. Only a literal method word can
    /// select the class method table. Form-level literal selectors likewise
    /// inspect only known literal words; a substituted operation word keeps
    /// the conservative method-row semantics rather than guessing a form.
    #[must_use]
    pub fn resolve_structured_instance_invocation<'r, 'w>(
        &'r self,
        class_name: &str,
        words: InvocationWords<'w>,
        dialect: Option<SurfaceQuery<'w>>,
    ) -> Option<ResolvedInvocation<'r, 'w>> {
        let arguments = words.arguments();
        let method_spelling = arguments.literal_at(0)?;
        let class_spec = if dialect.is_none() {
            self.get(class_name)?
        } else {
            self.get_for_surface(class_name, dialect)?
        };
        class_spec.object_class?;
        let method = self.instance_method(class_name, method_spelling)?;
        let form = pick_form(method.subcommand_forms, arguments, 1, dialect);
        let resolved_method = ResolvedSubcommand {
            spelling: method_spelling,
            canonical_name: method.name,
        };
        let subcommand = if method_spelling == method.name {
            SubcommandResolution::Exact(resolved_method)
        } else {
            SubcommandResolution::UniquePrefix(resolved_method)
        };
        Some(ResolvedInvocation::new_instance(
            words, class_spec, method, form, subcommand, dialect,
        ))
    }

    /// Resolve the [`ArgRole::CommandPrefix`] positions and appended arities for
    /// an instance-method dispatch `$obj method method_args…`.
    ///
    /// `method_args` are the words *after* the method name.  Mirrors the
    /// subcommand arm of [`Self::command_prefixes`] (static
    /// [`SubCommand::command_prefixes`] table ∪ `command_prefix_resolver` ∪
    /// command-prefix options), but keyed on the object's class + method rather
    /// than a top-level command — so `$g walk … -command cb` (option value) and
    /// `$t walkproc … cb` (trailing positional, resolver) light up the same
    /// references / call-graph / W123 / arity substrate.  Returned indices are
    /// relative to `method_args` (0 = first word after the method name).
    ///
    /// [`SubCommand::command_prefixes`]: crate::spec::SubCommand::command_prefixes
    #[must_use]
    pub fn instance_method_command_prefixes(
        &self,
        class_name: &str,
        method: &str,
        method_args: &[&str],
    ) -> Vec<(usize, AppendedArity)> {
        self.instance_method_command_prefixes_with_arguments(
            class_name,
            method,
            CommandPrefixArguments::literals(method_args),
        )
    }

    /// Source-aware companion to [`Self::instance_method_command_prefixes`].
    /// Literal-sensitive resolvers can distinguish runtime substitutions from
    /// values proved at the call site.
    #[must_use]
    pub fn instance_method_command_prefixes_structured<'w>(
        &self,
        class_name: &str,
        method: &str,
        spellings: &'w [&'w str],
        words: &'w [InvocationWord<'w>],
    ) -> Vec<(usize, AppendedArity)> {
        let Some(arguments) = CommandPrefixArguments::structured(spellings, words) else {
            return Vec::new();
        };
        self.instance_method_command_prefixes_with_arguments(class_name, method, arguments)
    }

    fn instance_method_command_prefixes_with_arguments(
        &self,
        class_name: &str,
        method: &str,
        method_args: CommandPrefixArguments<'_>,
    ) -> Vec<(usize, AppendedArity)> {
        self.instance_method(class_name, method)
            .map_or_else(Vec::new, |m| sub_command_prefixes(m, method_args))
    }

    /// Whether `pkg` is a package the registry knows about — i.e. at
    /// least one registered command declares it as its
    /// [`required_package`](crate::CommandSpec::required_package).
    ///
    /// Used by the W120 (missing-`package require`) check: a `package
    /// require` of an *unknown* third-party package may itself pull in
    /// arbitrary commands (e.g. a wrapper that `package require Tk`s
    /// internally), so the analyser cannot prove a Tk/extension command
    /// is unprovided and must suppress W120.
    #[must_use]
    pub fn provides_package(&self, pkg: &str) -> bool {
        self.by_name
            .values()
            .flat_map(|specs| specs.iter())
            .any(|spec| spec.required_package == Some(pkg))
    }

    /// Return every registered [`CommandSpec`] for `name` (all dialects),
    /// in registration order. Empty when the name is unknown.
    ///
    /// This is the raw data view — resolution (which spec *wins* under a
    /// dialect) goes through [`Self::get_for_surface`]'s most-specific
    /// rule.
    #[must_use]
    pub fn specs(&self, name: &str) -> &[&'static CommandSpec] {
        self.by_name.get(name).map_or(&[], Vec::as_slice)
    }

    /// The taint-source colour declared by `command`'s spec, or `None`
    /// when it is not a source.
    ///
    /// Reads the compile-time [`TAINT_SOURCE_INDEX`] — a table *derived*
    /// from every command spec's [`crate::CommandSpec::taint_source`],
    /// built at compile time. It is deliberately **dialect-agnostic and
    /// independent of which dialects are loaded into this registry**:
    /// an iRules
    /// getter such as `HTTP::path` is a known source even when analysing a
    /// `tcl8.6` document whose registry never loaded the iRules commands.
    #[must_use]
    pub fn taint_source(&self, command: &str) -> Option<crate::taint::TaintColour> {
        TAINT_SOURCE_INDEX
            .iter()
            .find(|(name, _)| *name == command)
            .map(|(_, colour)| *colour)
    }

    /// Return the names of `command`'s subcommands whose traits include
    /// `t` — the subcommand-level counterpart of [`Self::commands_with_trait`].
    /// Empty when the command is unknown or has no matching subcommand.
    #[must_use]
    pub fn subcommands_with_trait(&self, command: &str, t: Traits) -> Vec<&str> {
        self.get(command).map_or_else(Vec::new, |spec| {
            spec.subcommands
                .iter()
                .filter(|s| s.traits.contains(t))
                .map(|s| s.name)
                .collect()
        })
    }

    /// Return the sorted names of every f5-irules command valid in `event`.
    ///
    /// The valid-command set: a command
    /// is valid when it supports the iRules dialect, the event is not in its
    /// `excluded_events`, and either it carries no `event_requires` or the
    /// event's [`crate::events::EventProps`] satisfy them.  Returns an empty
    /// vector for an unknown event.
    #[must_use]
    pub fn valid_irules_commands_for_event<'a>(
        &'a self,
        event: &str,
        events: &crate::events::EventRegistry,
        profiles: &crate::profiles::ProfileRegistry,
        bigip_version: Option<&str>,
    ) -> Vec<&'a str> {
        let Some(props) = events.get_props(event) else {
            return Vec::new();
        };
        // The declared version range for an F5-surface spec: explicit
        // introduction/removal data, or the axis baseline (15.0) for a
        // spec with none. `bigip_version: None` keeps the pre-version
        // behaviour (no filtering) so digest-stable callers opt in.
        let version_ok = |spec: &CommandSpec| {
            let Some(version) = bigip_version else {
                return true;
            };
            spec.lifecycle
                .with_baseline(tcl_dialect::VersionKey::BigipVersion.baseline_version())
                .available_at(Some(version))
        };
        let mut names: Vec<&str> = self
            .by_name
            .iter()
            .filter_map(|(name, specs)| {
                // Best spec for the dialect — the §5.3 most-specific rule,
                // matching `get_for_surface`.
                let spec =
                    self.best_visible(specs, Some(SurfaceQuery::any_release(Family::F5Irules)))?;
                if !version_ok(spec) {
                    return None;
                }
                if spec.excluded_events.contains(&event) {
                    return None;
                }
                if let Some(req) = spec.event_requires.as_ref()
                    && !crate::events::event_satisfies(props, req, event, profiles)
                {
                    return None;
                }
                Some(*name)
            })
            .collect();
        names.sort_unstable();
        names
    }

    /// Whether `command` is legal in iRules `event` — the O(1) legality-matrix
    /// test.
    ///
    /// A command is legal when the event is known, the command supports the
    /// iRules dialect, the event is not in the command's `excluded_events`,
    /// and the command's [`crate::events::EventRequires`] (if any) are
    /// satisfied by the event's [`crate::events::EventProps`].  An unknown
    /// event is illegal for every command — an event with no props has an
    /// empty valid-command set.
    #[must_use]
    pub fn is_irules_command_legal_in_event(
        &self,
        command: &str,
        event: &str,
        events: &crate::events::EventRegistry,
        profiles: &crate::profiles::ProfileRegistry,
    ) -> bool {
        self.is_irules_call_legal_in_event(command, &[], event, events, profiles)
    }

    /// Whether a concrete iRules command call is legal in `event`.
    ///
    /// Unlike [`Self::is_irules_command_legal_in_event`], this resolves the
    /// command's registry-declared argument-prefix event forms before applying
    /// the common event matrix. Consumers pass the words after the command
    /// name; no consumer needs command-specific subcommand knowledge.
    #[must_use]
    pub fn is_irules_call_legal_in_event(
        &self,
        command: &str,
        args: &[&str],
        event: &str,
        events: &crate::events::EventRegistry,
        profiles: &crate::profiles::ProfileRegistry,
    ) -> bool {
        let Some(props) = events.get_props(event) else {
            return false;
        };
        let Some(spec) =
            self.get_for_surface(command, Some(SurfaceQuery::any_release(Family::F5Irules)))
        else {
            return false;
        };
        if spec.excluded_events.contains(&event) {
            return false;
        }
        let requirements = spec.event_requirements_for_args(args);
        if !requirements.only_in.is_empty() && !requirements.only_in.contains(&event) {
            return false;
        }
        requirements
            .requires
            .is_none_or(|req| crate::events::event_satisfies(props, req, event, profiles))
    }

    /// Sorted iRules events where `command` is legal — the inverse of
    /// [`Self::valid_irules_commands_for_event`].  Used by the IRULE1001
    /// "Available in: …" hint.
    #[must_use]
    pub fn irules_events_for_command<'a>(
        &self,
        command: &str,
        events: &'a crate::events::EventRegistry,
        profiles: &crate::profiles::ProfileRegistry,
    ) -> Vec<&'a str> {
        self.irules_events_for_call(command, &[], events, profiles)
    }

    /// Sorted iRules events where a concrete command call is legal. See
    /// [`Self::is_irules_call_legal_in_event`] for the argument-form-aware
    /// contract resolution.
    #[must_use]
    pub fn irules_events_for_call<'a>(
        &self,
        command: &str,
        args: &[&str],
        events: &'a crate::events::EventRegistry,
        profiles: &crate::profiles::ProfileRegistry,
    ) -> Vec<&'a str> {
        let mut names: Vec<&str> = events
            .all_event_names()
            .into_iter()
            .filter(|event| {
                self.is_irules_call_legal_in_event(command, args, event, events, profiles)
            })
            .collect();
        names.sort_unstable();
        names
    }

    /// Resolve full metadata for an iRules `event` — the engine behind
    /// `f5 irule event-info`.
    ///
    /// The event name is upper-cased and trimmed. `known` /
    /// `valid_commands` come from this registry (the cross-product is the
    /// same as [`Self::valid_irules_commands_for_event`]); the side /
    /// transport / implied-profiles / description / multiplicity come from
    /// `events`. `deprecated` is always `false` — the `when`-argument-value
    /// detail path carries no "deprecated" markers (independent of
    /// [`crate::events::EventProps::deprecated`]).
    #[must_use]
    pub fn event_info(
        &self,
        event: &str,
        events: &crate::events::EventRegistry,
        profiles: &crate::profiles::ProfileRegistry,
        bigip_version: Option<&str>,
    ) -> EventInfo {
        let name = event.trim().to_uppercase();
        let target = bigip_version
            .or(tcl_dialect::VersionKey::BigipVersion.default_version())
            .unwrap_or("16.1.0");
        let known =
            !name.is_empty() && events.is_known(&name) && events.event_available_at(&name, target);
        let valid_commands: Vec<String> = if known {
            self.valid_irules_commands_for_event(&name, events, profiles, Some(target))
                .into_iter()
                .map(ToOwned::to_owned)
                .collect()
        } else {
            Vec::new()
        };
        let props = events.get_props(&name);
        let lifecycle = events.event_lifecycle(&name).unwrap_or_default();
        EventInfo {
            lifecycle,
            lifecycle_state: lifecycle.state_at(Some(target)),
            known,
            multiplicity: events.multiplicity(&name),
            description: events.description(&name).unwrap_or("").to_owned(),
            side: props.map_or("unknown", crate::events::EventProps::side_label),
            // "No transport" is modelled as `None`, not an empty string.
            transport: props.and_then(|p| (!p.transport.is_empty()).then(|| p.transport.join("/"))),
            implied_profiles: {
                let mut v: Vec<&'static str> =
                    props.map_or_default(|p| p.implied_profiles.to_vec());
                v.sort_unstable();
                v
            },
            event: name,
            valid_commands,
        }
    }

    /// The symbol-definer descriptor for `name` in `dialect`, if the command
    /// binds a navigable definition name (a `tcltest::test` case, …).
    ///
    /// A leading `::` falls back to the bare name, as with [`Self::get`].  The
    /// analyser and signature scanner consult this to record outline symbols
    /// generically — the argument index and outline category come from the
    /// [`crate::symbol_def::SymbolDef`], never from a command-name check.
    #[must_use]
    pub fn defines_symbol(
        &self,
        name: &str,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<&crate::symbol_def::SymbolDef> {
        self.get_for_surface(name, dialect)
            .and_then(|s| s.defines_symbol.as_ref())
    }

    /// Every command name that declares a [`crate::symbol_def::SymbolDef`] in
    /// any registered spec, for consumers (the signature scanner) that
    /// precompute a symbol-definer lookup set rather than querying per-call.
    #[must_use]
    pub fn commands_defining_symbols(&self) -> Vec<&str> {
        self.by_name
            .iter()
            .filter_map(|(name, specs)| {
                specs
                    .iter()
                    .any(|s| s.defines_symbol.is_some())
                    .then_some(*name)
            })
            .collect()
    }

    /// Return all command specs whose traits include `t`.
    #[must_use]
    pub fn commands_with_trait(&self, t: Traits) -> Vec<&str> {
        self.by_name
            .iter()
            .filter_map(|(name, specs)| {
                specs.last().filter(|s| s.traits.contains(t)).map(|_| *name)
            })
            .collect()
    }

    /// Every command with a subcommand whose traits include `t`.
    #[must_use]
    pub fn commands_with_subcommand_trait(&self, t: Traits) -> Vec<&'static CommandSpec> {
        self.by_name
            .values()
            .filter_map(|specs| specs.last().copied())
            .filter(|spec| spec.subcommands.iter().any(|sub| sub.traits.contains(t)))
            .collect()
    }

    /// Every command with a subcommand that installs a variable trace. Each
    /// lowering asks, so the walk over the registry happens once.
    pub fn variable_tracers(&self) -> &[&'static CommandSpec] {
        self.variable_tracers
            .get_or_init(|| self.commands_with_subcommand_trait(Traits::ESTABLISHES_VARIABLE_TRACE))
    }

    /// Every instance method some registered metaclass **generates** from a
    /// class's declared `property` members — the union of
    /// [`DefinitionBodyGrammar::property_accessor_methods`] over the
    /// metaclasses that configure by property
    /// ([`Traits::CONFIGURES_BY_PROPERTY`]).
    ///
    /// The dialect-wide answer, for a consumer holding a class whose own
    /// metaclass it could not resolve to a grammar — a user metaclass derived
    /// from `oo::configurable` — but which demonstrably declares `property`
    /// members. Prefer the class's own grammar
    /// (`CommandSpec::definition_body`) whenever it resolves; this is the
    /// fallback that keeps such a class from being told its generated
    /// accessor does not exist, without any consumer spelling
    /// `configure` itself.
    ///
    /// Sorted and deduplicated. Empty for a dialect with no such metaclass
    /// (every pre-9.0 Tcl, where `oo::configurable` does not exist).
    ///
    /// [`DefinitionBodyGrammar::property_accessor_methods`]: crate::definer::DefinitionBodyGrammar::property_accessor_methods
    #[must_use]
    pub fn property_accessor_methods(&self) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = self
            .commands_with_trait(Traits::CONFIGURES_BY_PROPERTY)
            .into_iter()
            .filter_map(|name| self.get(name))
            .filter_map(|spec| spec.definition_body)
            .flat_map(|grammar| grammar.property_accessor_methods.iter().copied())
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// How a call to `name` binds a variable to an **object handle**, when it
    /// does — [`CommandSpec::binds_handle`], resolved through [`Self::get`] so
    /// the explicitly global spelling (`::set`) answers identically to the
    /// bare one.
    ///
    /// The member-body-only installers a class system injects (snit's
    /// `install NAME using TYPE …`) are **not** here: they are not global
    /// commands, and live on
    /// [`crate::definer::DefinitionBodyGrammar::member_body_commands`] —
    /// enumerate them with [`Self::member_body_handle_bindings`].
    ///
    /// [`CommandSpec::binds_handle`]: crate::spec::CommandSpec::binds_handle
    #[must_use]
    pub fn handle_binding(
        &self,
        name: &str,
    ) -> Option<&'static crate::handle_binding::HandleBindingSpec> {
        self.get(name).and_then(|spec| spec.binds_handle)
    }

    /// What role `name` plays in a **cross-language RPC family**, when it plays
    /// one — [`CommandSpec::remote_method`], resolved through [`Self::get`] so
    /// `::ILX::call` answers exactly as the bare spelling does.
    ///
    /// This is also the dialect gate for the whole relation: the ILX commands
    /// are `SpecSurface::IRULES` specs, so a registry built for stock Tcl holds
    /// no command of the name and this answers `None` — an ordinary Tcl
    /// document whose own `proc ILX::call` shadows nothing gets no
    /// remote-method navigation.
    ///
    /// [`CommandSpec::remote_method`]: crate::spec::CommandSpec::remote_method
    #[must_use]
    pub fn remote_method(
        &self,
        name: &str,
    ) -> Option<&'static crate::remote_method::RemoteMethodRole> {
        self.get(name).and_then(|spec| spec.remote_method)
    }

    /// Every command in this registry that takes part in a cross-language RPC
    /// family, by name.
    ///
    /// The membership test a consumer needs *before* it walks a document: if
    /// this is empty (every non-iRules registry), there is no relation to look
    /// for and the walk is skipped entirely; if it is not, a document that
    /// mentions none of the names cannot contain a site — a rename or an
    /// `interp alias` still has to spell the target once to create the binding.
    /// Enumerating them here is what keeps that gate out of the consumers,
    /// which would otherwise have to name `ILX::call` to ask the question.
    #[must_use]
    pub fn remote_method_commands(&self) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = self
            .by_name
            .values()
            .filter_map(|specs| specs.last())
            .filter(|spec| spec.remote_method.is_some())
            .map(|spec| spec.name)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Every member-body command that binds an object handle, as
    /// `(word, layout)` pairs collected from the definition-body grammars this
    /// registry's definers carry.
    ///
    /// These words exist only inside a class system's member bodies (snit's
    /// `install`), so they deliberately have no global `CommandSpec` — a
    /// consumer builds a small lookup from this list once per document instead
    /// of naming the keyword.  Deduplicated: the snit `type` and `widget`
    /// grammars share one member-body command set.
    #[must_use]
    pub fn member_body_handle_bindings(
        &self,
    ) -> Vec<(&'static str, crate::handle_binding::HandleBindingSpec)> {
        let mut out: Vec<_> = self
            .by_name
            .values()
            .filter_map(|specs| specs.last())
            .filter_map(|spec| spec.definition_body)
            .flat_map(|grammar| grammar.member_body_commands.iter())
            .filter_map(|cmd| cmd.binds_handle.map(|layout| (cmd.name, layout)))
            .collect();
        out.sort_unstable_by_key(|(name, _)| *name);
        out.dedup_by_key(|(name, _)| *name);
        out
    }

    /// The members that are commands inside the definitions of the `available`
    /// definers ([`crate::definer::DefinerFamily::members_are_commands`]).
    #[must_use]
    pub fn definition_commands(
        &self,
        available: impl Fn(&str) -> bool,
    ) -> std::collections::HashSet<&'static str> {
        self.by_name
            .iter()
            .filter(|(name, _)| available(name))
            .filter_map(|(_, specs)| specs.last()?.definition_body)
            .filter(|grammar| grammar.family.members_are_commands())
            .flat_map(|grammar| grammar.members.iter().map(|member| member.keyword))
            .collect()
    }

    /// Whether `name` **writes or modifies** the variable named by its
    /// first argument (`set` / `append` / `lappend` / `incr` / `lset`):
    /// [`Traits::FIRST_ARG_VARNAME`] minus the destroy-only `unset`
    /// ([`Traits::DESTROYS_VARIABLE`]).
    ///
    /// The single membership query for the write-command consumers —
    /// loop-bound checks, dead-store cancellation, embedded-script def
    /// collection, catch-body out-vars — rather than each keeping its own
    /// hardcoded (and easily inconsistent) name set.
    #[must_use]
    pub fn writes_first_arg_variable(&self, name: &str) -> bool {
        self.get(name).is_some_and(|s| {
            s.traits.contains(Traits::FIRST_ARG_VARNAME)
                && !s.traits.contains(Traits::DESTROYS_VARIABLE)
        })
    }

    /// Whether `name` **read-modify-writes** the variable named by its
    /// first argument (`append` / `lappend` / `incr` / `lset` — not the
    /// whole-value `set`): [`Traits::FIRST_ARG_VARNAME`] ∧
    /// [`Traits::READS_BEFORE_WRITE`].
    ///
    /// Drives the minifier's RMW target protection: a name-compaction
    /// must not rename a variable whose current value an RMW command is
    /// about to fold into, while a plain `set` target is rename-safe.
    #[must_use]
    pub fn rmw_first_arg_variable(&self, name: &str) -> bool {
        self.get(name).is_some_and(|s| {
            s.traits.contains(Traits::FIRST_ARG_VARNAME)
                && s.traits.contains(Traits::READS_BEFORE_WRITE)
        })
    }

    /// Whether `name` is a core Tcl built-in carrying the
    /// [`Traits::BYTE_COMPILED`] trait — i.e. the minifier must not
    /// rewrite this command head to a `$var` alias.  Checks every
    /// registered spec for the name (not just the dialect-preferred
    /// one) so the core stamp is honoured even when a dialect layers
    /// an additional spec under the same name.
    #[must_use]
    pub fn is_byte_compiled(&self, name: &str) -> bool {
        self.by_name.get(name).is_some_and(|specs| {
            specs
                .iter()
                .any(|s| s.traits.contains(Traits::BYTE_COMPILED))
        })
    }

    /// Whether `name` is unsafe in sandboxed dialects — it allows
    /// context escalation (`uplevel`, `history`).  Drives the IRULE2003
    /// "unsafe iRules command" check.  Checks every spec registered
    /// under the name.
    #[must_use]
    pub fn is_unsafe(&self, name: &str) -> bool {
        self.by_name
            .get(name)
            .is_some_and(|specs| specs.iter().any(|s| s.unsafe_command))
    }

    /// The [`crate::traits::UNIT_LINKAGE_TRAITS`] this concrete invocation
    /// carries — the registry's answer to "does this command widen the set
    /// of callers beyond the file it appears in?".
    ///
    /// `PROVIDES_PACKAGE` (`package provide` / `ifneeded`) and
    /// `EXPORTS_COMMAND` (`namespace export`, `namespace ensemble`) say the
    /// file publishes an API surface; `LOADS_EXTERNAL_UNIT` (`source`,
    /// `load`, `package require`, `auto_load`, `auto_import`, `namespace
    /// import`) says another unit's script runs in this interpreter and can
    /// call back in.  Any of the three sinks the "every caller of this
    /// file's procs is in this file" assumption that
    /// `tcl_compiler::unit_scope`'s interprocedural call-site seed rests on.
    ///
    /// Resolved through [`Self::resolve_call`], so the subcommand word is
    /// honoured (`package provide` is a boundary, `package names` is not)
    /// and `spec.traits | sub.traits` composes exactly as
    /// [`crate::spec::SubCommand::traits`] documents. An unknown command
    /// carries no linkage — a user proc named `source` is a user proc.
    #[must_use]
    pub fn unit_linkage(
        &self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Traits {
        self.invocation_traits(name, args, dialect)
            .intersection(crate::traits::UNIT_LINKAGE_TRAITS)
    }

    /// Every trait this concrete invocation carries — `spec.traits |
    /// sub.traits`, composed exactly as [`crate::spec::SubCommand::traits`]
    /// documents.
    ///
    /// The invocation-level counterpart of `self.get(name).traits`: a
    /// subcommand's traits are *additive* over its parent's, so a consumer
    /// asking a trait question about a compound command must compose them.
    /// `namespace eval` / `namespace inscope` / `interp eval` carry the
    /// eval-family traits ([`Traits::EVALUATES_CODE`],
    /// [`Traits::SCRIPT_CONCATENATES_ARGS`]) on the **subcommand**, not on
    /// the `namespace` / `interp` spec, so a parent-only trait test silently
    /// misses them.
    ///
    /// Resolved through [`Self::resolve_call`], so the subcommand word is
    /// honoured; pass `None` to skip dialect gating (the plain
    /// [`Self::get`] lookup) when the question is "what shape is this
    /// command" rather than "is it available here". An unknown command
    /// carries no traits.
    ///
    /// A pack's `stores` row states a write class as well
    /// ([`crate::value_transfer::DeclaredStores::write_class`]): a target
    /// declared `write_or_preserve` or `may_write` is a conditional write
    /// whether or not the pack spells the trait.
    #[must_use]
    pub fn invocation_traits(
        &self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Traits {
        let Some(resolved) = self.resolve_call(name, args, dialect) else {
            return Traits::empty();
        };
        resolved.spec.traits
            | resolved.sub.map_or_else(Traits::empty, |sub| sub.traits)
            | crate::value_transfer::resolve_semantics(resolved.spec, resolved.sub, resolved.form)
                .write_class()
    }

    /// The frame the invocation's scope-alias declaration links the locals
    /// its `VarWrite` operands name into — the global namespace for
    /// `global`, the current namespace for `variable` — where the resolved
    /// command declares one
    /// ([`crate::value_transfer::CommandSemantics::alias_frame`]).
    #[must_use]
    pub fn alias_frame(
        &self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<crate::value_transfer::AliasFrame> {
        let resolved = self.resolve_call(name, args, dialect)?;
        crate::value_transfer::resolve_semantics(resolved.spec, resolved.sub, resolved.form)
            .alias_frame()
    }

    /// When the script at 0-based argument `index` runs relative to this call.
    ///
    /// Callers that only need the invocation phase see a conditional body as
    /// same-invocation. Use [`Self::script_timing_with_reachability`] to check
    /// whether that body can be skipped.
    #[must_use]
    pub fn script_timing(
        &self,
        name: &str,
        args: &[&str],
        index: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<crate::hover::ScriptTiming> {
        use crate::hover::ScriptTiming;
        self.script_timing_with_reachability(name, args, index, dialect)
            .map(|timing| match timing {
                ScriptTiming::ConditionalInvocation => ScriptTiming::SameInvocation,
                other => other,
            })
    }

    /// The script's timing, retaining whether a same-invocation body may be skipped.
    ///
    /// Script-valued options carry an exact per-value [`ScriptTiming`] fact, so
    /// one invocation may safely mix immediate, deferred, and reference-only
    /// executable text. A command or subcommand [`ScriptTimingResolver`]
    /// supplies the same exact fact for positional forms whose timing depends
    /// on their written arguments.
    /// Invocation-wide [`Traits::DEFERS_BODY`] remains the compatibility
    /// fallback. `None` means `index` is not a supplied executable position.
    ///
    /// [`ScriptTiming`]: crate::hover::ScriptTiming
    /// [`ScriptTimingResolver`]: crate::spec::ScriptTimingResolver
    #[must_use]
    pub fn script_timing_with_reachability(
        &self,
        name: &str,
        args: &[&str],
        index: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<crate::hover::ScriptTiming> {
        let resolved = self.resolve_invocation(name, args, dialect)?;
        let spec = if dialect.is_none() {
            self.get(resolved.canonical_command)?
        } else {
            self.get_for_surface(resolved.canonical_command, dialect)?
        };
        let sub = resolved
            .subcommand
            .resolved()
            .and_then(|subcommand| spec.subcommand(subcommand.canonical_name));
        let is_executable = ArgRole::ALL
            .iter()
            .copied()
            .filter(|role| role.has_script_timing())
            .any(|role| self.arg_indices_for_role(name, args, role).contains(&index));
        if !is_executable {
            return None;
        }

        let (timing_resolver, offset) = sub.map_or((spec.script_timing_resolver, 0usize), |sub| {
            (sub.script_timing_resolver, 1usize)
        });
        if let Some(resolve) = timing_resolver
            && let Some(relative) = index.checked_sub(offset)
            && let Some((_, timing)) = resolve(args.get(offset..).unwrap_or(&[]))
                .into_iter()
                .find(|(position, _)| usize::from(*position) == relative)
        {
            return Some(timing);
        }

        // An invocation-sensitive resolver is the exact fact and therefore
        // precedes an option's static default. This matters for APIs such as
        // `bibtex::parse`: the same callback option runs synchronously for an
        // in-memory input but is stored when `-channel` selects background
        // parsing. Resolver silence deliberately falls through to the option.
        let options = resolved.semantics.options.base;
        let scan_start = resolved.semantics.argument_offset;
        if let Some(timing) = option_script_timing_at(options, args, scan_start, index) {
            return Some(timing);
        }

        Some(if resolved.semantics.traits.contains(Traits::DEFERS_BODY) {
            crate::hover::ScriptTiming::Deferred
        } else {
            crate::hover::ScriptTiming::SameInvocation
        })
    }

    /// The 0-based argument positions of this invocation that hold a script,
    /// command prefix or lambda the command stores as a **callback**: to run
    /// after it returns, at the global level or in the frame of whatever
    /// fires it, where a plain variable name can be one the registering code
    /// holds.
    ///
    /// The positions [`Self::script_timing`] calls
    /// [`Deferred`](crate::hover::ScriptTiming::Deferred), less those of a
    /// command that stores a definition. A `proc` body
    /// ([`Traits::BODY_RUNS_IN_OWN_FRAME`]) and a structural member body both
    /// run in frames of their own. A command that runs the script now
    /// ([`SameInvocation`](crate::hover::ScriptTiming::SameInvocation)) or
    /// only names a registration (`trace remove`,
    /// [`ReferenceOnly`](crate::hover::ScriptTiming::ReferenceOnly)) has none.
    /// Indices count as [`Self::script_timing`] counts them, the resolved
    /// subcommand word included.
    #[must_use]
    pub fn callback_script_indices(
        &self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Vec<usize> {
        // Find executable positions once. Timing resolution is only needed
        // for positions that have a script role. A definer's structural
        // bodies describe the definition and its members.
        let structural_definition = self.get(name).is_some_and(|spec| {
            spec.definition_body.is_some() && spec.body_kind == BodyKind::Structural
        });
        let mut indices: Vec<_> = self
            .arg_role_assignments(name, args, |role| {
                role.has_script_timing() && !(structural_definition && role == ArgRole::Body)
            })
            .into_iter()
            .map(|(index, _)| index)
            .chain(
                self.command_prefixes(name, args)
                    .into_iter()
                    .map(|(index, _)| index),
            )
            .collect();
        if indices.is_empty()
            || self
                .invocation_traits(name, args, dialect)
                .contains(Traits::BODY_RUNS_IN_OWN_FRAME)
        {
            return Vec::new();
        }
        indices.sort_unstable();
        indices.dedup();
        indices.retain(|&index| {
            index < args.len()
                && self.script_timing(name, args, index, dialect)
                    == Some(crate::hover::ScriptTiming::Deferred)
        });
        indices
    }

    /// The argument with the windows whose events run the script at `index`, and
    /// what the script names the window by (`bind .e <Key> {go %W}`).
    #[must_use]
    pub fn bound_window(
        &self,
        name: &str,
        args: &[&str],
        index: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<(usize, &'static str)> {
        let inputs = self.callback_taint_inputs(name, args, index, dialect);
        let creates = self.get(name)?.creates_instance_at;
        (creates.is_none() && inputs.contains(&CallbackTaintInput::TK_EVENT_CHAR))
            .then_some((0, "%W"))
    }

    /// The command that makes the widgets of a window class: `entry` for
    /// `Entry`, `ttk::entry` for `TEntry`.
    #[must_use]
    pub fn window_class_command(&self, class: &str) -> Option<&'static str> {
        let themed = class.strip_prefix('T').map(|rest| format!("ttk::{rest}"));
        let names = [class.to_owned(), themed.unwrap_or_default()];
        names.iter().find_map(|name| {
            let (path, tail) = name.rsplit_once("::").unwrap_or(("", name));
            if !tail.starts_with(|c: char| c.is_ascii_uppercase()) {
                return None;
            }
            let separator = if path.is_empty() { "" } else { "::" };
            let command = format!("{path}{separator}{}", tail.to_ascii_lowercase());
            let spec = self.get(&command)?;
            (spec.required_package == Some("Tk") && spec.creates_instance_at.is_some())
                .then_some(spec.name)
        })
    }

    /// User-controlled values that this concrete deferred callback host
    /// substitutes into argument `index` before Tcl evaluates it.
    ///
    /// This is deliberately a registry query rather than a Tk-specific
    /// compiler table. It unifies positional callback bodies (`bind`) and
    /// option values (`entry -validatecommand`), and only returns a non-empty
    /// list when the selected executable position is declared to receive an
    /// external value. Framework metadata is not inferred as taint.
    #[must_use]
    pub fn callback_taint_inputs(
        &self,
        name: &str,
        args: &[&str],
        index: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> &'static [CallbackTaintInput] {
        let Some(resolved) = self.resolve_invocation(name, args, dialect) else {
            return &[];
        };
        let Some(spec) = (if dialect.is_none() {
            self.get(resolved.canonical_command)
        } else {
            self.get_for_surface(resolved.canonical_command, dialect)
        }) else {
            return &[];
        };
        let sub = resolved
            .subcommand
            .resolved()
            .and_then(|subcommand| spec.subcommand(subcommand.canonical_name));
        let (table, offset) = sub.map_or((spec.callback_taint_inputs, 0usize), |sub| {
            (sub.callback_taint_inputs, 1usize)
        });
        let options = resolved.semantics.options.base;
        let scan_start = resolved.semantics.argument_offset;
        if let Some(inputs) = option_callback_taint_inputs_at(options, args, scan_start, index) {
            return if option_script_timing_at(options, args, scan_start, index)
                == Some(crate::hover::ScriptTiming::Deferred)
            {
                inputs
            } else {
                &[]
            };
        }
        if self
            .script_timing(name, args, index, dialect)
            .is_none_or(|timing| timing != crate::hover::ScriptTiming::Deferred)
        {
            return &[];
        }
        let Some(relative) = index.checked_sub(offset) else {
            return &[];
        };
        table
            .iter()
            .find_map(|(at, inputs)| (usize::from(*at) == relative).then_some(*inputs))
            .unwrap_or(&[])
    }

    /// Whether the script at 0-based argument `index` may begin with `+` to
    /// append to the script already stored there
    /// ([`CommandSpec::plus_append_args`]), as Tk's `bind tag sequence
    /// +script` does. A command or subcommand that does not declare the
    /// position treats a leading `+` as ordinary script text.
    #[must_use]
    pub fn plus_appends_script(
        &self,
        name: &str,
        args: &[&str],
        index: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> bool {
        let Some(resolved) = self.resolve_invocation(name, args, dialect) else {
            return false;
        };
        let Some(spec) = (if dialect.is_none() {
            self.get(resolved.canonical_command)
        } else {
            self.get_for_surface(resolved.canonical_command, dialect)
        }) else {
            return false;
        };
        let (table, offset) = match resolved
            .subcommand
            .resolved()
            .and_then(|subcommand| spec.subcommand(subcommand.canonical_name))
        {
            Some(sub) => (sub.plus_append_args, 1usize),
            None => (spec.plus_append_args, 0usize),
        };
        index
            .checked_sub(offset)
            .is_some_and(|relative| table.iter().any(|&at| usize::from(at) == relative))
    }

    /// User-controlled values that a resolved instance method substitutes
    /// into argument `index` before evaluating its deferred callback.
    ///
    /// `args` starts with the instance method word. The query is the
    /// object-dispatch counterpart of [`Self::callback_taint_inputs`]: it
    /// resolves the receiver class and method through the same registry table,
    /// then consults the method's positional callback table or its declared
    /// options. A method form carrying [`Traits::CONFIGURES_INSTANCE_OPTIONS`]
    /// inherits the owning class's option table, which is how widget
    /// `configure` setters expose constructor options without a command-name
    /// branch. Unknown/dynamic methods and non-deferred positions abstain.
    #[must_use]
    pub fn instance_callback_taint_inputs(
        &self,
        class_name: &str,
        receiver: &str,
        args: &[&str],
        index: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> &'static [CallbackTaintInput] {
        let Some(resolved) = self.resolve_instance_invocation(class_name, receiver, args, dialect)
        else {
            return &[];
        };
        let Some(method_spelling) = args.first() else {
            return &[];
        };
        let Some(method) = self.instance_method(class_name, method_spelling) else {
            return &[];
        };
        let Some(relative) = index.checked_sub(1) else {
            return &[];
        };

        let options = if resolved
            .semantics
            .traits
            .contains(Traits::CONFIGURES_INSTANCE_OPTIONS)
        {
            let class_spec = if dialect.is_none() {
                self.get(class_name)
            } else {
                self.get_for_surface(class_name, dialect)
            };
            let Some(class_spec) = class_spec else {
                return &[];
            };
            class_spec.options
        } else {
            method.options
        };
        let option_inputs = option_callback_taint_inputs_at(options, args, 1, index);
        if let Some(inputs) = option_inputs {
            return if option_script_timing_at(options, args, 1, index)
                == Some(crate::hover::ScriptTiming::Deferred)
            {
                inputs
            } else {
                &[]
            };
        }

        let timing = method
            .script_timing_resolver
            .and_then(|resolve| {
                resolve(args.get(1..).unwrap_or(&[]))
                    .into_iter()
                    .find_map(|(at, timing)| (usize::from(at) == relative).then_some(timing))
            })
            .unwrap_or_else(|| {
                if resolved.semantics.traits.contains(Traits::DEFERS_BODY) {
                    crate::hover::ScriptTiming::Deferred
                } else {
                    crate::hover::ScriptTiming::SameInvocation
                }
            });
        if timing != crate::hover::ScriptTiming::Deferred {
            return &[];
        }
        method
            .callback_taint_inputs
            .iter()
            .find_map(|(at, inputs)| (usize::from(*at) == relative).then_some(*inputs))
            .unwrap_or(&[])
    }

    /// Variable frame of the option value at 0-based argument `index`.
    ///
    /// `None` means that `index` is not a variable-name option value. The
    /// returned scope is registry data and therefore applies uniformly to
    /// lowering, SSA, and taint analysis without command-name branches.
    #[must_use]
    pub fn option_variable_scope(
        &self,
        name: &str,
        args: &[&str],
        index: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<crate::hover::VariableScope> {
        let resolved = self.resolve_call(name, args, dialect)?;
        let (options, scan_start) = resolved
            .sub
            .map_or((resolved.spec.options, 0), |sub| (sub.options, 1));
        option_variable_scope_at(options, args, scan_start, index)
    }

    /// Classify one body argument from its invocation's timing and control
    /// descriptors. Dynamic clause grammar stays beside the registry hook.
    #[must_use]
    pub fn control_arm_semantics(
        &self,
        name: &str,
        args: &[&str],
        body_index: usize,
    ) -> Option<ControlArmSemantics> {
        use crate::hooks::LoweringHookId;
        let resolved = self.resolve_call(name, args, None)?;
        if resolved.sub.is_none()
            && resolved.spec.definition_body.is_some()
            && resolved.spec.body_kind == crate::BodyKind::Structural
            && let Some(timing) = resolved.spec.script_timing_resolver
            && timing(args).into_iter().any(|(index, phase)| {
                usize::from(index) == body_index
                    && phase == crate::hover::ScriptTiming::SameInvocation
            })
        {
            return Some(ControlArmSemantics::FrameBoundary);
        }
        match resolved.lowering_hook? {
            LoweringHookId::If => {
                if !control_chain_is_well_formed(resolved.spec, args, None)? {
                    return None;
                }
                self.arg_indices_for_role(name, args, ArgRole::Body)
                    .contains(&body_index)
                    .then_some(ControlArmSemantics::Selected)
            }
            LoweringHookId::Switch => Some(ControlArmSemantics::Selected),
            LoweringHookId::NamespaceEval => Some(ControlArmSemantics::FrameBoundary),
            // `apply`'s lambda runs **now**, in a fresh procedure frame that
            // inherits none of the caller's locals — a frame boundary, and the
            // only [`ArgRole::LambdaLiteral`] position in the registry. The
            // role is one level removed from a body (the
            // argument is the `{argList body ?ns?}` *list*), so the index is
            // gated on the role rather than assumed, exactly as the `if` arm
            // above gates on `ArgRole::Body`.
            //
            // The boundary is not symmetric with `namespace eval`'s on one
            // point, and a consumer reading completion out of this descriptor
            // should know it: a `return` inside the lambda completes the
            // *lambda*, so control does reach the statement after the `apply`,
            // whereas `namespace eval`'s script propagates its `return` to the
            // enclosing procedure (tclsh 8.6.16 / 9.0.4 agree on both). Errors
            // propagate from either. The compiler's fall-through walk does not
            // separate an early *normal* completion from an abnormal one, so
            // it reads a lambda that returns as one it cannot walk past,
            // which is conservative and sound.
            LoweringHookId::Apply => self
                .arg_indices_for_role(name, args, ArgRole::LambdaLiteral)
                .contains(&body_index)
                .then_some(ControlArmSemantics::FrameBoundary),
            LoweringHookId::Catch => Some(ControlArmSemantics::CompletionBoundary),
            // A collection loop iterates a value the invocation itself
            // supplies, so it runs a *finite* number of times: it terminates
            // whenever its body does. A condition loop's trip count depends on
            // state this descriptor cannot read, so it stays uncertain.
            LoweringHookId::Foreach | LoweringHookId::Lmap | LoweringHookId::ForeachLine => {
                Some(ControlArmSemantics::BoundedIteration)
            }
            LoweringHookId::For | LoweringHookId::While => Some(ControlArmSemantics::Uncertain),
            LoweringHookId::Try => try_control_arms(
                &resolved.clause_plan(args, None)?,
                args,
                tcl_syntax::number::Numbers::of_profile(self.profile()),
            )?
            .into_iter()
            .find_map(|(idx, semantics)| (idx == body_index).then_some(semantics)),
            _ => None,
        }
    }

    /// Whether a typed control invocation's complete grammar is valid.
    /// `None` means the command has no typed control grammar.
    #[must_use]
    pub fn control_invocation_valid(
        &self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<bool> {
        use crate::hooks::LoweringHookId;
        let resolved = self.resolve_call(name, args, dialect)?;
        let hook = resolved.lowering_hook?;
        match hook {
            LoweringHookId::If => control_chain_is_well_formed(resolved.spec, args, dialect),
            LoweringHookId::Switch => Some(self.case_invocation(name, args, dialect).is_some()),
            LoweringHookId::Try => Some(
                resolved
                    .clause_plan(args, dialect)
                    .and_then(|plan| try_control_arms(&plan, args, self.control_numbers(dialect)))
                    .is_some(),
            ),
            LoweringHookId::NamespaceEval
            | LoweringHookId::Catch
            | LoweringHookId::For
            | LoweringHookId::While
            | LoweringHookId::Foreach
            | LoweringHookId::Lmap
            | LoweringHookId::ForeachLine => Some(true),
            _ => None,
        }
    }

    /// Parse the complete registry-owned `try` clause grammar and return its
    /// typed word layout. `None` means the command does not resolve to the
    /// profile's `try` lowering hook or the invocation is malformed.
    #[must_use]
    pub fn try_control_invocation<'word>(
        &self,
        name: &str,
        args: &[&'word str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<TryControlInvocation<'word>> {
        let resolved = self.resolve_call(name, args, dialect)?;
        if resolved.lowering_hook != Some(crate::hooks::LoweringHookId::Try) {
            return None;
        }
        parse_try_control_invocation(
            &resolved.clause_plan(args, dialect)?,
            args,
            self.control_numbers(dialect),
        )
    }

    /// Numeral grammar for a control invocation query.
    ///
    /// An explicit surface point is authoritative even when this registry is
    /// profile-less (the ordinary cross-dialect command universe). The
    /// nearest core point with one exact grammar answers; a query none of
    /// whose points has one abstains through
    /// [`tcl_syntax::number::Numbers::Unknown`]. Only an absent query falls
    /// back to the registry's attached profile/default.
    fn control_numbers(&self, dialect: Option<SurfaceQuery<'_>>) -> tcl_syntax::number::Numbers {
        use tcl_syntax::number::Numbers;

        let Some(query) = dialect else {
            return Numbers::of_profile(self.profile());
        };
        query
            .core
            .iter()
            .find_map(|(family, release)| point_number_syntax(family, release))
            .map_or(Numbers::Unknown, Numbers::Target)
    }

    /// Parse a case-list invocation using only options available in this
    /// registry profile. This is the dialect-aware entry point for consumers:
    /// the descriptor owns the layout, while [`crate::ProfileQueries`] owns
    /// option availability and value arity.
    #[must_use]
    pub fn case_invocation(
        &self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<(crate::spec::CaseListSpec, crate::spec::CaseInvocation)> {
        let resolved = self.resolve_call(name, args, dialect)?;
        let case = resolved.spec.case_list?;
        let options = self.case_options(resolved.spec, dialect);
        let effective_dialect = self.own_surface_query().or(dialect);
        Some((*case, case.invocation(args, &options, effective_dialect)?))
    }

    /// Whether `name args…` is a case list whose clauses the text doesn't
    /// show: one computed word, or a shape its command rejects.
    /// `is_literal(index)` says whether an argument is its own value.
    #[must_use]
    pub fn case_clauses_are_computed(
        &self,
        name: &str,
        args: &[&str],
        is_literal: impl Fn(usize) -> bool,
    ) -> bool {
        if self.get(name).is_none_or(|spec| spec.case_list.is_none()) {
            return false;
        }
        self.case_invocation(name, args, self.own_surface_query())
            .is_none_or(|(_, it)| it.clause_list_index.is_some_and(|index| !is_literal(index)))
    }

    /// Argument positions written before a case list's selected action runs.
    #[must_use]
    pub fn case_action_bindings(&self, name: &str, args: &[&str]) -> Option<Vec<usize>> {
        let dialect = self.own_surface_query();
        let resolved = self.resolve_call(name, args, dialect)?;
        let case = resolved.spec.case_list?;
        if case.action_binding_options.is_empty() {
            return None;
        }
        case.action_bindings(args, &self.case_options(resolved.spec, dialect), dialect)
    }

    fn case_options(
        &self,
        spec: &crate::spec::CommandSpec,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Vec<&'static crate::hover::OptionSpec> {
        self.profile().map_or_else(
            || spec.option_specs(dialect),
            |profile| crate::profile_queries::ProfileQueries::available_option_specs(profile, spec),
        )
    }

    /// Classify whether a concrete invocation falls through, returns a normal
    /// procedure result, or terminates with another completion code.
    #[must_use]
    pub fn invocation_completion(
        &self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> InvocationCompletion {
        use crate::hooks::LoweringHookId;
        let Some(resolved) = self.resolve_call(name, args, dialect) else {
            return InvocationCompletion::Unknown;
        };
        let positional_len = args
            .len()
            .saturating_sub(usize::from(resolved.sub.is_some()));
        let invocation_arity = u16::try_from(positional_len).unwrap_or(u16::MAX);
        if !resolved.arity().accepts(invocation_arity) {
            return InvocationCompletion::Unknown;
        }
        if resolved.lowering_hook == Some(LoweringHookId::Return) {
            // A normal completion at level 0 runs on, one a level up is the
            // procedure's result, and any other code, a deeper level or
            // options the release rejects ends the path.
            return match self.return_completion(InvocationArguments::literals(args)) {
                ReturnDecoding::Completes(returned)
                    if returned.code == crate::completion::CompletionCode::Ok =>
                {
                    match returned.level {
                        0 => InvocationCompletion::FallsThrough,
                        1 => InvocationCompletion::ReturnsResult(returned.result),
                        _ => InvocationCompletion::Terminates,
                    }
                }
                ReturnDecoding::Completes(_) | ReturnDecoding::Rejects => {
                    InvocationCompletion::Terminates
                }
                ReturnDecoding::Unknown(_) => InvocationCompletion::Unknown,
            };
        }

        let traits =
            resolved.spec.traits | resolved.sub.map_or_else(Traits::empty, |sub| sub.traits);
        if traits.intersects(
            Traits::TERMINATES_BLOCK
                | Traits::BREAKS_LOOP
                | Traits::CONTINUES_LOOP
                | Traits::REPLACES_FRAME,
        ) {
            InvocationCompletion::Terminates
        } else {
            InvocationCompletion::FallsThrough
        }
    }

    /// What a `return` with `args` completes with, decoded as this
    /// registry's release reads its options
    /// ([`crate::value_transfer::completion::decode_return_words`]): the one
    /// reading of `return`'s options the lowering, the CFG, the solver's
    /// route and the completion queries here share.
    #[must_use]
    pub fn return_completion(&self, args: InvocationArguments<'_>) -> ReturnDecoding {
        crate::value_transfer::completion::decode_return_words(self.profile(), args)
    }

    /// Return an exact Tcl completion code (or process exit) for a concrete,
    /// literal invocation when registry data and return options establish one.
    ///
    /// This is intentionally narrower than [`Self::invocation_completion`]:
    /// dynamic `return -options $dict`, dynamic `-code`/`-level` values, and
    /// ordinary calls with only a conservative completion descriptor return
    /// `None` rather than inventing a handler edge.
    #[must_use]
    pub fn exact_invocation_completion(
        &self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<ExactInvocationCompletion> {
        self.exact_invocation_completion_words(
            name,
            crate::invocation_words::InvocationArguments::literals(args),
            dialect,
        )
    }

    /// Source-aware counterpart to [`Self::exact_invocation_completion`].
    /// Dynamic words remain dynamic; literal brace words retain their literal
    /// value rather than being mistaken for a variable spelling.
    #[must_use]
    pub fn exact_invocation_completion_words(
        &self,
        name: &str,
        args: crate::invocation_words::InvocationArguments<'_>,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<ExactInvocationCompletion> {
        // An expansion can alter the final argv shape.  A descriptor for a
        // well-formed call (notably `exit`) must not override that unknown
        // arity, because an expanded call may instead raise TCL_ERROR.
        let argument_len = args.exact_argv_len()?;
        let literal_args = args.literal_values();
        // A non-expanded dynamic argument still has a known argv count.  It
        // cannot select a value-dependent subcommand, but a flat command such
        // as `error $message` retains its registry-owned exact completion.
        let resolved = self.resolve_call(name, literal_args.as_deref().unwrap_or(&[]), dialect)?;
        match resolved.admits_argument_count(args, argument_len, dialect) {
            Some(true) => {}
            // Tcl validates command arity before executing its declared
            // effect.  A known call with an exact invalid shape is therefore
            // an exact, catchable TCL_ERROR, not an unknown normal path.
            Some(false) => {
                return Some(ExactInvocationCompletion::Tcl(
                    crate::completion::CompletionCode::Error,
                ));
            }
            None => return None,
        }
        if resolved.lowering_hook == Some(LoweringHookId::Return) {
            return match self.return_completion(args) {
                ReturnDecoding::Completes(returned) => {
                    Some(ExactInvocationCompletion::Tcl(returned.own_code()))
                }
                ReturnDecoding::Rejects => Some(ExactInvocationCompletion::Tcl(
                    crate::completion::CompletionCode::Error,
                )),
                ReturnDecoding::Unknown(_) => None,
            };
        }
        let descriptor = resolved
            .form
            .and_then(|form| form.completion)
            .or(resolved.sub.and_then(|sub| sub.completion))
            .or(resolved.spec.completion);
        if descriptor.is_some_and(|descriptor| {
            descriptor.value_semantics
                == crate::completion::CompletionValueSemantics::ProcessExitStatus
        }) {
            return match exact_process_exit_completion(
                args,
                tcl_syntax::number::Numbers::of_profile(self.profile()),
                self.runtime_version(),
            ) {
                ExactProcessExitCompletion::ProcessExit => {
                    Some(ExactInvocationCompletion::ProcessExit)
                }
                ExactProcessExitCompletion::StaticError => Some(ExactInvocationCompletion::Tcl(
                    crate::completion::CompletionCode::Error,
                )),
                ExactProcessExitCompletion::Dynamic => None,
            };
        }
        let traits =
            resolved.spec.traits | resolved.sub.map_or_else(Traits::empty, |sub| sub.traits);
        if traits.contains(Traits::TERMINATES_PROCESS) {
            return Some(ExactInvocationCompletion::ProcessExit);
        }
        let descriptor = descriptor?;
        let crate::completion::CompletionCodeDomain::Exact(codes) = descriptor.codes else {
            return None;
        };
        (codes.len() == 1).then_some(ExactInvocationCompletion::Tcl(codes[0]))
    }

    /// Return source-aware completion knowledge without exposing return-option
    /// parsing to a consumer such as the diagram renderer.
    #[must_use]
    pub fn invocation_completion_knowledge(
        &self,
        name: &str,
        args: crate::invocation_words::InvocationArguments<'_>,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<InvocationCompletionKnowledge> {
        if let Some(exact) = self.exact_invocation_completion_words(name, args, dialect) {
            return Some(InvocationCompletionKnowledge::Exact(exact));
        }
        let literals = args.literal_values().unwrap_or_default();
        let resolved = self.resolve_call(name, &literals, dialect)?;
        let descriptor = resolved
            .form
            .and_then(|form| form.completion)
            .or(resolved.sub.and_then(|sub| sub.completion))
            .or(resolved.spec.completion);
        if descriptor.is_some_and(|descriptor| {
            descriptor.value_semantics
                == crate::completion::CompletionValueSemantics::ProcessExitStatus
        }) {
            // The exact path above already returned omitted / literal-valid
            // process exits and literal-invalid TCL_ERROR. Anything left is
            // source-dynamic (including `{*}` with an unknown argv length):
            // Tcl can only either parse a status and exit or reject the
            // invocation; it can never fall through normally.
            return Some(InvocationCompletionKnowledge::ExitOrError);
        }
        if resolved.lowering_hook != Some(LoweringHookId::Return) {
            return None;
        }
        let dynamic_code = (0..args.len()).any(|index| {
            args.literal_at(index) == Some("-code") && args.literal_at(index + 1).is_none()
        });
        let has_level = (0..args.len()).any(|index| args.literal_at(index) == Some("-level"));
        let has_options = (0..args.len()).any(|index| args.literal_at(index) == Some("-options"));
        Some(if dynamic_code && !has_level && !has_options {
            InvocationCompletionKnowledge::DynamicReturnOrError
        } else {
            InvocationCompletionKnowledge::Dynamic
        })
    }

    /// Whether `name` is valid only at the top level of an iRule script
    /// (`when`, `proc`, `priority`, `timing`).  Drives the IRULE5006 /
    /// IRULE5007 placement checks ([`Traits::IRULES_TOP_LEVEL_ONLY`]).
    #[must_use]
    pub fn is_irules_top_level_only(&self, name: &str) -> bool {
        self.get(name)
            .is_some_and(|spec| spec.traits.contains(Traits::IRULES_TOP_LEVEL_ONLY))
    }

    /// Apply the iRules command-placement contract to one resolved head.
    ///
    /// The only legal file-level forms carry
    /// [`Traits::IRULES_TOP_LEVEL_ONLY`]. Every other invocation, including a
    /// user-defined command absent from this registry, is executable and must
    /// occur inside an event or procedure. An invalid nested top-level body is
    /// not cascaded: its enclosing executable command already carries the
    /// placement finding, while declaration forms nested there remain
    /// independently reportable.
    #[must_use]
    pub fn irules_command_placement(
        &self,
        name: &str,
        context: crate::events::IrulesExecutionContext,
    ) -> crate::events::IrulesCommandPlacement {
        use crate::events::{IrulesCommandPlacement, IrulesExecutionContext};

        if self.is_irules_top_level_only(name) {
            return if context == IrulesExecutionContext::TopLevel {
                IrulesCommandPlacement::Allowed
            } else {
                IrulesCommandPlacement::RequiresTopLevel
            };
        }
        match context {
            IrulesExecutionContext::TopLevel => IrulesCommandPlacement::RequiresEventOrProcedure,
            IrulesExecutionContext::EventBody
            | IrulesExecutionContext::ProcedureBody
            | IrulesExecutionContext::InvalidNestedBody => IrulesCommandPlacement::Allowed,
        }
    }

    /// Validate and classify one invocation on iRules' top-level declaration
    /// surface. Arity, argument layout, declaration traits, and known-event
    /// membership are decided here so compiler/tooling consumers cannot admit
    /// different executable regions.
    #[must_use]
    pub fn irules_top_level_declaration(
        &self,
        name: &str,
        arguments: crate::events::IrulesDeclarationArguments<'_>,
        events: &crate::events::EventRegistry,
    ) -> Option<crate::events::IrulesTopLevelDeclaration> {
        use crate::events::IrulesTopLevelDeclaration as Declaration;

        let declaration = self.irules_top_level_declaration_shape(name, arguments)?;
        match &declaration {
            Declaration::Event { event, .. } if !events.is_known(event) => None,
            Declaration::Event { .. }
            | Declaration::Procedure { .. }
            | Declaration::Priority { .. }
            | Declaration::Timing { .. } => Some(declaration),
        }
    }

    /// Validate an iRules file-level declaration without requiring an event
    /// selector to be known.
    ///
    /// This is the source-aware declaration owner used by lowering, symbols,
    /// diagnostics, and inventories. It deliberately accepts an unknown event
    /// with a valid declaration shape so diagnostics can report that selector;
    /// executable inventories use [`Self::irules_top_level_declaration`],
    /// which additionally requires the event registry membership.
    #[must_use]
    pub fn irules_top_level_declaration_shape(
        &self,
        name: &str,
        arguments: crate::events::IrulesDeclarationArguments<'_>,
    ) -> Option<crate::events::IrulesTopLevelDeclaration> {
        use crate::events::IrulesTopLevelDeclaration as Declaration;

        let args = arguments.values();
        let spec = self.get(name)?;
        let argument_count = u16::try_from(args.len()).ok()?;
        if !spec.arity.accepts(argument_count)
            || self.irules_command_placement(name, crate::events::IrulesExecutionContext::TopLevel)
                != crate::events::IrulesCommandPlacement::Allowed
        {
            return None;
        }
        if let Some(effect) = self.irules_top_level_effect(name, args) {
            return Some(effect);
        }
        let bodies = self.arg_indices_for_role(name, args, crate::ArgRole::Body);
        let [body_index] = bodies.as_slice() else {
            return None;
        };
        if !arguments.is_braced_literal(*body_index) {
            return None;
        }
        if spec.traits.contains(crate::Traits::IS_EVENT_HANDLER) {
            return self.irules_event_declaration_shape(arguments);
        }
        if spec.traits.contains(crate::Traits::DEFINES_PROCEDURE) {
            let names = self.arg_indices_for_role(name, args, crate::ArgRole::Name);
            let [name_index] = names.as_slice() else {
                return None;
            };
            return Some(Declaration::Procedure {
                name_index: *name_index,
                body_index: *body_index,
            });
        }
        None
    }

    /// Parse a stateful iRules file-level declaration through its spec-owned
    /// effect descriptor.
    #[must_use]
    pub fn irules_top_level_effect(
        &self,
        name: &str,
        args: &[&str],
    ) -> Option<crate::events::IrulesTopLevelDeclaration> {
        use crate::events::IrulesTopLevelDeclaration as Declaration;

        let spec = self.get(name)?;
        let argument_count = u16::try_from(args.len()).ok()?;
        if !spec.arity.accepts(argument_count) {
            return None;
        }
        match spec.irules_top_level_effect {
            Some(crate::events::IrulesTopLevelEffect::Priority) => {
                let [value] = args else { return None };
                let value = value.parse::<u16>().ok()?;
                crate::events::BIGIP_EVENT_HANDLER_PRIORITY
                    .accepts(value)
                    .then_some(Declaration::Priority { value })
            }
            Some(crate::events::IrulesTopLevelEffect::Timing) => {
                let [value] = args else { return None };
                let enabled = match *value {
                    "on" | "enable" => true,
                    "off" | "disable" => false,
                    _ => return None,
                };
                Some(Declaration::Timing { enabled })
            }
            None => None,
        }
    }

    /// Validate the shared iRules event-handler argument grammar independent
    /// of its resolved registry spelling.
    #[must_use]
    pub fn irules_event_declaration(
        &self,
        arguments: crate::events::IrulesDeclarationArguments<'_>,
        events: &crate::events::EventRegistry,
    ) -> Option<crate::events::IrulesTopLevelDeclaration> {
        let declaration = self.irules_event_declaration_shape(arguments)?;
        let crate::events::IrulesTopLevelDeclaration::Event { event, .. } = &declaration else {
            return None;
        };
        events.is_known(event).then_some(declaration)
    }

    /// Validate event-handler layout without requiring the event name to be
    /// known. Diagnostic consumers use this to report an otherwise valid
    /// top-level declaration whose event selector is unknown.
    #[must_use]
    pub fn irules_event_declaration_shape(
        &self,
        arguments: crate::events::IrulesDeclarationArguments<'_>,
    ) -> Option<crate::events::IrulesTopLevelDeclaration> {
        use crate::events::IrulesTopLevelDeclaration as Declaration;
        let args = arguments.values();
        let (body_index, priority) = Self::irules_event_argument_layout(args)?;
        if !arguments.is_braced_literal(body_index) {
            return None;
        }
        let event = args.first()?.to_uppercase();
        Some(Declaration::Event {
            event,
            body_index,
            priority,
        })
    }

    /// Return the body slot for an editor's unfinished event declaration.
    ///
    /// The caller supplies the argument index of an original single braced
    /// word which is open at EOF. This query validates its role and the
    /// complete head and selector. It does not admit a runtime declaration.
    #[must_use]
    pub fn irules_open_event_body(
        &self,
        name: &str,
        args: &[&str],
        open_final_brace: usize,
        events: &crate::events::EventRegistry,
    ) -> Option<usize> {
        let spec = self.get(name)?;
        let count = u16::try_from(args.len()).ok()?;
        let (body, _) = Self::irules_event_argument_layout(args)?;
        if body != open_final_brace
            || !spec.traits.contains(crate::Traits::IS_EVENT_HANDLER)
            || !spec.arity.accepts(count)
            || self.irules_command_placement(name, crate::events::IrulesExecutionContext::TopLevel)
                != crate::events::IrulesCommandPlacement::Allowed
            || self.arg_indices_for_role(name, args, crate::ArgRole::Body) != [body]
            || !events.is_known(&args.first()?.to_uppercase())
        {
            return None;
        }
        Some(body)
    }

    fn irules_event_argument_layout(args: &[&str]) -> Option<(usize, Option<u16>)> {
        Some(match args {
            [_, _] => (1, None),
            [_, "priority", value, _] => {
                let priority = value.parse::<u16>().ok().filter(|priority| {
                    crate::events::BIGIP_EVENT_HANDLER_PRIORITY.accepts(*priority)
                })?;
                (3, Some(priority))
            }
            [_, "timing", value, _] => {
                matches!(*value, "on" | "off" | "enable" | "disable").then_some((3, None))?
            }
            [_, "priority", priority, "timing", timing, _] => {
                let priority = priority.parse::<u16>().ok().filter(|priority| {
                    crate::events::BIGIP_EVENT_HANDLER_PRIORITY.accepts(*priority)
                })?;
                matches!(*timing, "on" | "off" | "enable" | "disable")
                    .then_some((5, Some(priority)))?
            }
            _ => return None,
        })
    }

    /// Whether `name` should appear as a notable action node in a flow
    /// diagram ([`Traits::DIAGRAM_ACTION`]). Accepts both the bare
    /// (`HTTP::respond`) and the canonical (`::HTTP::respond`) spelling —
    /// the leading `::` stamped on `Statement::Call.canonical_command` by
    /// lowering is stripped to recover the bare registration form — and
    /// reflects the dialects loaded into this registry (the diagram-action
    /// set is part of the per-registry trait index, so a
    /// `--dialect f5-irules` registry recognises iRules actions).
    #[must_use]
    pub fn is_diagram_action(&self, name: &str) -> bool {
        let has = |n: &str| {
            self.by_name.get(n).is_some_and(|specs| {
                specs
                    .iter()
                    .any(|s| s.traits.contains(Traits::DIAGRAM_ACTION))
            })
        };
        has(name) || name.strip_prefix("::").is_some_and(has)
    }

    /// Whether `name` is explicitly marked **never** translatable to F5
    /// Distributed Cloud (XC) — any registered spec whose
    /// [`CommandSpec::xc_translatable`](crate::CommandSpec) is
    /// `Some(false)`. Consumed by the `f5-xc` iRule→XC translator.
    #[must_use]
    pub fn is_xc_never_translatable(&self, name: &str) -> bool {
        self.by_name
            .get(name)
            .is_some_and(|specs| specs.iter().any(|s| s.xc_translatable == Some(false)))
    }

    /// Whether `name` is explicitly marked translatable to XC despite an
    /// otherwise-untranslatable namespace prefix — any registered spec
    /// whose [`CommandSpec::xc_translatable`](crate::CommandSpec) is
    /// `Some(true)`.
    #[must_use]
    pub fn is_xc_translatable_override(&self, name: &str) -> bool {
        self.by_name
            .get(name)
            .is_some_and(|specs| specs.iter().any(|s| s.xc_translatable == Some(true)))
    }

    /// Whether `name` carries the [`Traits::NOT_PROC_FACTORY`] trait —
    /// a registered command head that incidentally matches the
    /// proc-factory token shape but is not a factory wrapper.  Like
    /// [`Self::is_byte_compiled`], checks every spec registered under
    /// the name.
    #[must_use]
    pub fn is_not_proc_factory(&self, name: &str) -> bool {
        self.by_name.get(name).is_some_and(|specs| {
            specs
                .iter()
                .any(|s| s.traits.contains(Traits::NOT_PROC_FACTORY))
        })
    }

    /// Whether `name` is an iRules side-switch — `clientside`,
    /// `serverside`, or `peer` — i.e. a command that evaluates its
    /// nesting-script body under a different connection-side context
    /// than the surrounding event ([`Traits::IS_SIDE_SWITCH`]).
    /// Consulted by the iRules collect/release/payload flow check when
    /// it descends into a side-switch body.  Like
    /// [`Self::is_byte_compiled`], checks every spec registered under
    /// the name.
    #[must_use]
    pub fn is_side_switch(&self, name: &str) -> bool {
        self.by_name.get(name).is_some_and(|specs| {
            specs
                .iter()
                .any(|s| s.traits.contains(Traits::IS_SIDE_SWITCH))
        })
    }

    /// Return the side context selected by `name`'s nesting-script body.
    ///
    /// This is more precise than [`Self::is_side_switch`]: callers that need
    /// to recurse into a body use the declared fixed/client/server/peer
    /// behaviour instead of matching a command spelling.
    #[must_use]
    pub fn side_switch_target(&self, name: &str) -> Option<SideSwitchTarget> {
        self.get(name)?.side_switch_target
    }

    /// Return the data-collection lifecycle fact declared by `name`.
    ///
    /// This is the only lookup consumers need for collect/release/payload
    /// analysis: command files opt in explicitly, so a similarly named custom
    /// command is never mistaken for an iRules buffer operation.
    #[must_use]
    pub fn data_collection_operation(&self, name: &str) -> Option<DataCollectionOperation> {
        self.get(name)?.data_collection
    }

    /// Return the declared protocol facts for `protocol`.
    ///
    /// A protocol can be known even when it has no `collect` command (UDP and
    /// ASM payloads are immediately available), so this scans all declared
    /// lifecycle operations rather than only collect commands.
    #[must_use]
    pub fn data_collection_protocol(&self, protocol: &str) -> Option<DataCollectionProtocol> {
        self.by_name
            .values()
            .flatten()
            .filter_map(|spec| spec.data_collection)
            .find(|operation| operation.protocol.name.eq_ignore_ascii_case(protocol))
            .map(|operation| operation.protocol)
    }

    /// Return the registered collect command for `protocol`, if it has one.
    ///
    /// Editor quick fixes use this to offer only commands that really exist;
    /// for example, UDP payload access deliberately returns `None` because
    /// BIG-IP provides each datagram without a `UDP::collect` command.
    #[must_use]
    pub fn data_collection_collect_command(&self, protocol: &str) -> Option<&CommandSpec> {
        self.by_name.values().flatten().copied().find(|spec| {
            spec.data_collection.is_some_and(|operation| {
                operation.action == DataCollectionAction::Collect
                    && operation.protocol.name.eq_ignore_ascii_case(protocol)
            })
        })
    }

    /// Return the event-handler priority policy declared by `name`.
    ///
    /// BIG-IP's `when` handler has a runtime default priority, so the policy
    /// records that omission is valid. Consumers can still honour a stricter
    /// policy for a dialect whose handler spec opts into one.
    #[must_use]
    pub fn event_handler_priority(&self, name: &str) -> Option<EventHandlerPriority> {
        self.get(name)?.event_handler_priority
    }

    /// Return the command spec that declares an event-handler priority grammar.
    ///
    /// Code generators and editor fixes use this when they need to create a
    /// handler rather than inspect an existing command. This keeps both the
    /// handler spelling and its priority grammar in the registry. Returns
    /// `None` if the dialect has no handler grammar or more than one, because
    /// choosing between multiple handlers requires additional registry data.
    #[must_use]
    pub fn event_handler_spec(&self) -> Option<&CommandSpec> {
        let mut handlers = self
            .by_name
            .values()
            .flatten()
            .filter(|spec| spec.event_handler_priority.is_some());
        let handler = handlers.next()?;
        handlers.next().is_none().then_some(handler)
    }

    /// Whether `name` is **frame-sensitive**: its meaning depends on the
    /// frame or scope it executes in, so moving a call across a proc
    /// boundary (inlining it into a caller) changes behaviour.  The union
    /// of the block-unwinding ([`Traits::TERMINATES_BLOCK`]),
    /// control-transferring ([`Traits::TRANSFERS_CONTROL`]),
    /// scope-aliasing ([`Traits::CREATES_SCOPE_ALIAS`]), and
    /// barrier-creating ([`Traits::CREATES_BARRIER`]) traits.  Like
    /// [`Self::is_byte_compiled`], checks every spec registered under the
    /// name.  Drives the inline-proc code action's safety decline and the
    /// negative half of [`Self::is_splice_safe`].  `::variable` is
    /// `variable`, as in [`Self::get`].
    #[must_use]
    pub fn is_frame_sensitive(&self, name: &str) -> bool {
        let sensitive = |spec: &CommandSpec| spec.traits.intersects(FRAME_SENSITIVE_TRAITS);
        match self.by_name.get(name) {
            Some(specs) => specs.iter().any(|spec| sensitive(spec)),
            None => self.get(name).is_some_and(sensitive),
        }
    }

    /// Which substitutions `name` performs over its own argument text for a
    /// call with `args`, or `None` when it performs none at all.
    ///
    /// [`Traits::PERFORMS_SUBSTITUTION`] says *that* a command substitutes;
    /// this answers *which kinds* for the call in hand, so a consumer asking
    /// "does this argument read a variable?" never has to match option
    /// spellings itself. The answer is the projection of the call's option
    /// effects onto the substitution axis
    /// ([`CommandSpec::substitutions_performed`]), under this registry's
    /// profile: a command whose options move no substitution axis performs
    /// every kind on every call, and an unreadable call — a computed switch,
    /// a spelling the release lacks, the two families mixed — answers every
    /// kind too, because assuming a substitution does not happen is the
    /// answer that loses a real read.
    #[must_use]
    pub fn substitutions_performed(
        &self,
        name: &str,
        args: &[&str],
    ) -> Option<crate::substitution::SubstitutionKinds> {
        self.get(name)?.substitutions_performed(
            InvocationArguments::literals(args),
            self.own_surface_query(),
        )
    }

    /// Every command name that is frame-sensitive ([`Self::is_frame_sensitive`]),
    /// for consumers that scan text for any member of the set (the
    /// inline-proc code action's body check) rather than querying one
    /// resolved head.
    #[must_use]
    pub fn frame_sensitive_commands(&self) -> Vec<&str> {
        self.by_name
            .iter()
            .filter_map(|(name, specs)| {
                specs
                    .iter()
                    .any(|s| s.traits.intersects(FRAME_SENSITIVE_TRAITS))
                    .then_some(*name)
            })
            .collect()
    }

    /// Whether `name` is **splice-safe**: a call to it can be lifted out of
    /// a wrapper proc and spliced into any caller's frame without changing
    /// observable behaviour.  A splice-safe command is fully lowered
    /// ([`Traits::FRAMELESS_RUNTIME`] — it never falls back to the
    /// interpreter, so it needs no frame) **and** frame-independent: not
    /// frame-sensitive ([`Self::is_frame_sensitive`]) and not operating on
    /// variables by name ([`Traits::FIRST_ARG_VARNAME`] writers,
    /// [`Traits::FRAME_HASH_BUILTIN`] hash-bucket binders, and
    /// [`Traits::DYNAMIC_EVAL_BODY`] body evaluators all observe the frame
    /// they run in).  Drives the inliner's verbatim-splice eligibility;
    /// membership is pinned by `splice_safe_membership` in
    /// `tests/registry_commands.rs`.
    #[must_use]
    pub fn is_splice_safe(&self, name: &str) -> bool {
        self.get(name).is_some_and(|s| {
            s.traits.contains(Traits::FRAMELESS_RUNTIME)
                && !s.traits.intersects(
                    FRAME_SENSITIVE_TRAITS
                        .union(Traits::FIRST_ARG_VARNAME)
                        .union(Traits::FRAME_HASH_BUILTIN)
                        .union(Traits::DYNAMIC_EVAL_BODY),
                )
        })
    }

    /// How *name* crosses stack frames, if it does — the registry's
    /// [`FrameEffectSpec`](crate::frame_effect::FrameEffectSpec).
    ///
    /// The single membership test for "is this a frame-crossing command?".
    /// A consumer reads the returned descriptor to find the level word and
    /// the affected arguments; it never names `upvar` / `uplevel` / `eval`
    /// itself.
    #[must_use]
    pub fn frame_effect(&self, name: &str) -> Option<crate::frame_effect::FrameEffectSpec> {
        self.get(name).and_then(|spec| spec.frame_effect)
    }

    /// The behavioural traits in force for one **concrete call** — the
    /// command's own set, unioned with those of the subcommand `args[0]`
    /// resolves to (exact or unique-prefix), when it has subcommands.
    ///
    /// The trait counterpart of [`Self::arg_indices_for_role`], and it takes
    /// the same `args` shape (subcommand first) for the same reason: a
    /// consumer asking "does *this* call declare a namespace / evaluate code"
    /// must not have to know whether the fact lives on the ensemble or on one
    /// of its subcommands. `namespace eval` carries
    /// [`Traits::DECLARES_NAMESPACE`] on the subcommand while `namespace`
    /// itself does not, and `namespace inscope` — identical argument layout,
    /// same analyser hook — does not carry it at all.
    #[must_use]
    pub fn call_traits(&self, name: &str, args: &[&str]) -> Traits {
        let Some(spec) = self.get(name) else {
            return Traits::empty();
        };
        let sub = (!spec.subcommands.is_empty())
            .then(|| args.first().and_then(|word| spec.resolve_subcommand(word)))
            .flatten();
        sub.map_or(spec.traits, |sub| spec.traits.union(sub.traits))
    }

    /// The declared [`ArgTypeHint`] for the 0-based argument `index` (after
    /// the command name) of a call to `name` with `args`.
    ///
    /// Resolves through the subcommand when the command is an ensemble and
    /// `args[0]` names one, so `dict for {k v} $d body` reports the `Dict`
    /// hint the `for` subcommand declares on its own argument 1.
    ///
    /// [`ArgTypeHint`]: crate::hooks::ArgTypeHint
    #[must_use]
    pub fn arg_type_hint(
        &self,
        name: &str,
        args: &[&str],
        index: usize,
    ) -> Option<&'static crate::hooks::ArgTypeHint> {
        let spec = self.get(name)?;
        let find = |types: &'static [(u8, crate::hooks::ArgTypeHint)], idx: usize| {
            u8::try_from(idx)
                .ok()
                .and_then(|i| types.iter().find(|(at, _)| *at == i).map(|(_, h)| h))
        };
        if !spec.subcommands.is_empty()
            && !args.is_empty()
            && let Some(sub) = spec.resolve_subcommand(args[0])
            && index >= 1
        {
            return find(sub.arg_types, index - 1);
        }
        find(spec.arg_types, index)
    }

    /// Resolve argument indices for a given role.
    ///
    /// For subcommand-based commands (e.g. `dict create`), pass the
    /// subcommand as the first element of `args`.
    ///
    /// Four role sources feed this, in the order the registry contract
    /// documents: the [`CommandSpec::clause_grammar`] walk's flat roles (the
    /// clause structure — keywords, conditions, scripts), a dynamic
    /// `arg_role_resolver` or else the static `arg_roles` table, and — for
    /// the unbounded regular tails a fixed table cannot express — the
    /// [`RepeatedArgLayout`]s of [`CommandSpec::repeated_args`].  The
    /// grammar and the repeated layouts are *additive*: a spec may pin its
    /// leading words with `arg_roles` (`namespace upvar`'s leading namespace
    /// word) and still declare the repeating pair tail, and `catch` states
    /// its clause structure in a grammar while its `arg_roles` keep the
    /// result words' `VarWrite`.
    ///
    /// [`RepeatedArgLayout`]: crate::repeated::RepeatedArgLayout
    #[must_use]
    pub fn arg_indices_for_role(&self, name: &str, args: &[&str], role: ArgRole) -> Vec<usize> {
        // `CommandPrefix` positions (with their appended arities) are owned by
        // [`Self::command_prefixes`]; delegate so highlighting, param-trait
        // inference, and the call-reference extractor all read one source.
        if role == ArgRole::CommandPrefix {
            return self
                .command_prefixes(name, args)
                .into_iter()
                .map(|(i, _)| i)
                .collect();
        }
        self.arg_role_assignments(name, args, |assigned| assigned == role)
            .into_iter()
            .map(|(index, _)| index)
            .collect()
    }

    /// The `(index, role)` pairs a call gives the roles admitted by `wanted`, from the
    /// sources [`Self::arg_indices_for_role`] documents, through the one rule
    /// [`arg_roles_in`] states. One walk answers every wanted role, so a
    /// consumer that needs several (a definer's name, parameter list and
    /// body) asks once.
    ///
    /// [`ArgRole::CommandPrefix`] is not answered here; see
    /// [`Self::command_prefixes`].
    fn arg_role_assignments(
        &self,
        name: &str,
        args: &[&str],
        wanted: impl Fn(ArgRole) -> bool,
    ) -> Vec<(usize, ArgRole)> {
        let Some(spec) = self.get(name) else {
            return Vec::new();
        };
        // The subcommand word resolves exactly or as a unique prefix.
        arg_roles_in(
            spec,
            Self::source_selected_subcommand(spec, InvocationArguments::literals(args)),
            args,
            wanted,
            self.own_surface_query(),
            || {
                self.case_invocation(name, args, self.own_surface_query())
                    .is_some()
            },
            || {
                self.pattern_args(name, args)
                    .into_iter()
                    .map(|pattern| usize::from(pattern.index))
                    .collect()
            },
        )
    }

    /// The clause plan of a call to `name` with `args` — the command's (or,
    /// when `args[0]` names one, the subcommand's) clause grammar walked under
    /// this registry's own profile, in the same post-head coordinates as
    /// [`Self::arg_indices_for_role`]. `None` when neither declares a grammar
    /// or it is unavailable at the profile.
    #[must_use]
    pub fn clause_plan(&self, name: &str, args: &[&str]) -> Option<crate::ClausePlan> {
        let spec = self.get(name)?;
        let dialect = self.own_surface_query();
        if !spec.subcommands.is_empty()
            && let Some(sub) = args.first().and_then(|word| spec.resolve_subcommand(word))
        {
            return sub
                .clause_plan(&args[1..], dialect)
                .map(|plan| plan.offset_by(1));
        }
        spec.clause_plan(args, dialect)
    }

    /// The structural defect a consumer reports for a call to `name` in place
    /// of the generic arity check — [`CommandSpec::clause_shape_defect`] under
    /// this registry's own profile (`if`'s E004).
    #[must_use]
    pub fn clause_shape_defect(
        &self,
        name: &str,
        args: &[&str],
    ) -> Option<crate::ClauseShapeError> {
        self.get(name)?
            .clause_shape_defect(args, self.own_surface_query())
    }

    /// Resolve the argument indices whose **brace-quoted** word this command
    /// nonetheless evaluates in the *calling* frame — `expr {$a} + 1`,
    /// `if {$c} …` — so a `$name` written inside one is a genuine read at
    /// the call site.
    ///
    /// Tcl substitutes nothing inside `{…}`; whether the callee then
    /// evaluates that text, and in whose frame, is the per-role fact
    /// [`ArgRole::braced_word_evaluated_in_frame`] owns. This is the one
    /// place that asks it over a call's argument words, so the SSA use
    /// classifier and the shimmer detectors share a single answer instead of
    /// each rebuilding the set.
    #[must_use]
    pub fn arg_indices_evaluated_in_frame(&self, name: &str, args: &[&str]) -> Vec<usize> {
        let mut out: Vec<usize> = ArgRole::ALL
            .iter()
            .filter(|role| role.braced_word_evaluated_in_frame())
            .flat_map(|&role| self.arg_indices_for_role(name, args, role))
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Whether a call to `name` takes its argument `index`, written in braces,
    /// as text: nothing in it is substituted, neither by Tcl nor by the
    /// command, now or later. False for a command not known here, and for one
    /// that hands its words to code (`my`, `coroutine`).
    #[must_use]
    pub fn takes_braced_word_as_text(&self, name: &str, args: &[&str], index: usize) -> bool {
        const RUNS_WORDS: Traits = Traits::EVALUATES_CODE
            .union(Traits::DYNAMIC_EVAL_BODY)
            .union(Traits::PERFORMS_SUBSTITUTION)
            .union(Traits::DEFERS_BODY)
            .union(Traits::INVOKES_TRAILING_WORDS)
            .union(Traits::INVOKES_USER_PROC)
            .union(Traits::TCLOO_SELF_DISPATCH)
            .union(Traits::TCLOO_NEXT_CHAIN);
        self.get(name).is_some_and(|spec| spec.case_list.is_none())
            && !self.call_traits(name, args).intersects(RUNS_WORDS)
            && self
                .arg_role_assignments(name, args, ArgRole::carries_script)
                .iter()
                .all(|&(position, _)| position != index)
            && self
                .command_prefixes(name, args)
                .iter()
                .all(|&(position, _)| position != index)
    }

    /// Resolve argument-role positions from source-aware invocation words.
    ///
    /// `None` means Tcl expansion, a computed subcommand, or an option-driven
    /// layout prevents a sound source-position projection. Dynamic ordinary
    /// operands remain usable: they occupy exactly one argv position and are
    /// represented by an inert placeholder while the registry-owned layout is
    /// resolved.
    #[must_use]
    pub fn arg_indices_for_role_words(
        &self,
        name: &str,
        args: InvocationArguments<'_>,
        role: ArgRole,
    ) -> Option<Vec<usize>> {
        let spec = self.get(name)?;
        if !args.has_exact_argv_len() {
            return None;
        }
        if !spec.subcommands.is_empty() && args.literal_at(0).is_none() {
            return None;
        }
        let sub = Self::source_selected_subcommand(spec, args);
        if !self.source_descriptor_layout_is_proven(spec, sub, args, self.own_surface_query()) {
            return None;
        }
        let spellings: Vec<&str> = (0..args.len())
            .map(|index| args.literal_at(index).unwrap_or(""))
            .collect();
        Some(self.arg_indices_for_role(name, &spellings, role))
    }

    /// Project the variable cells source-aware invocation words read **by
    /// name** — the read-only counterpart of
    /// [`Self::variable_write_projection`], and resolved the same way, so an
    /// alias or renamed spelling answers like the command it reaches.
    ///
    /// A name word that substitutes (`info exists $p`) denotes a cell only
    /// the runtime knows, so it widens [`VariableReadProjection::
    /// opaque_variable_frame`] rather than exposing its source spelling as a
    /// variable name.
    ///
    /// A destroyer's targets are read too (`unset x`, the
    /// [`Traits::DESTROYS_VARIABLE`] trait): an unbind reads its place's
    /// existence before it removes it — an absent place raises unless
    /// `-nocomplain` says otherwise — so the store feeding the place is
    /// observed. [`Self::variable_write_projection`] leaves a destroy out, a
    /// destroy being no value definition, so without this a nested `[unset
    /// x]` observed nothing and the store before it was deleted as dead.
    #[must_use]
    pub fn variable_read_projection(&self, words: InvocationWords<'_>) -> VariableReadProjection {
        let Some(name) = words.head_literal() else {
            return VariableReadProjection {
                opaque_variable_frame: true,
                ..VariableReadProjection::default()
            };
        };
        let Some(invocation) = self
            .resolve_structured_invocation(words, self.own_surface_query())
            .resolved()
        else {
            return VariableReadProjection::default();
        };
        let role = if invocation
            .semantics
            .traits
            .contains(Traits::DESTROYS_VARIABLE)
        {
            ArgRole::VarWrite
        } else {
            ArgRole::VarRead
        };
        let args = words.arguments();
        let Some(indices) = self.arg_indices_for_role_words(name, args, role) else {
            return VariableReadProjection {
                opaque_variable_frame: self.may_have_arg_role(name, role),
                ..VariableReadProjection::default()
            };
        };
        let mut projection = VariableReadProjection::default();
        for index in indices {
            match args.literal_at(index) {
                Some(variable) if !variable.is_empty() => {
                    if !projection.literal_names.iter().any(|f| f == variable) {
                        projection.literal_names.push(variable.to_owned());
                    }
                }
                _ => {
                    projection.opaque_variable_frame = true;
                    projection.unnamed_argument_indices.push(index);
                }
            }
        }
        projection
    }

    /// Project the variable-cell writes of source-aware invocation words.
    ///
    /// Command, subcommand, option, form, and repeated-tail selection stays
    /// owned by the registry. A dynamic or expanded target is never exposed
    /// as if its source spelling were its runtime variable name. A computed
    /// head is opaque because it may dispatch any variable-writing command.
    #[must_use]
    pub fn variable_write_projection(&self, words: InvocationWords<'_>) -> VariableWriteProjection {
        let Some(name) = words.head_literal() else {
            return VariableWriteProjection {
                opaque_variable_frame: true,
                ..VariableWriteProjection::default()
            };
        };
        let Some(invocation) = self
            .resolve_structured_invocation(words, self.own_surface_query())
            .resolved()
        else {
            return VariableWriteProjection::default();
        };

        // `incr` / `append` / `lappend` / `lset` / `lpop` / `ledit` fold the
        // target's current value into the one they store, so the write is
        // also a read of the same cell. Taken from the *resolved* invocation,
        // so an alias or rename spelling answers like the builtin it reaches.
        // Every VarWrite target of such a command is its read-modify-write
        // target — none of them carries a second, write-only variable role.
        let reads_before_write = invocation
            .semantics
            .traits
            .contains(Traits::READS_BEFORE_WRITE);
        let with_reads = |mut projection: VariableWriteProjection| {
            if reads_before_write {
                projection.read_before_write_names = projection.literal_names.clone();
            }
            projection
        };

        // A destroy is not a value definition. The registry's VarWrite role
        // intentionally covers both operations so name-aware consumers can
        // find their targets; this effect projection keeps their transfers
        // distinct.
        if invocation
            .semantics
            .traits
            .contains(Traits::DESTROYS_VARIABLE)
        {
            return VariableWriteProjection::default();
        }

        // A declared state-transition descriptor is the closed semantic owner
        // for variable-cell aliasing. In particular, `global`, `upvar`, trace
        // registration, and value-less `variable` forms may carry VarWrite
        // roles without writing a value. Only the descriptor's explicit
        // `writes_value` facts count here.
        if invocation.semantics.state_transitions.is_declared() {
            let mut projection = VariableWriteProjection::default();
            for fact in invocation.state_transitions().facts() {
                let StateTransition::VariableCellAlias(alias) = &fact.transition else {
                    continue;
                };
                if matches!(alias.local, TransitionSubject::Unknown { .. }) {
                    // Even declaration-only aliases make later writes land in
                    // an unnameable cell, so effect consumers must widen.
                    projection.opaque_variable_frame = true;
                }
                if !alias.writes_value {
                    continue;
                }
                match &alias.local {
                    TransitionSubject::Literal(name) => {
                        if !name.is_empty() && !projection.literal_names.contains(name) {
                            projection.literal_names.push(name.clone());
                        }
                    }
                    TransitionSubject::Unknown { .. } => {
                        projection.opaque_variable_frame = true;
                    }
                }
            }
            return with_reads(projection);
        }

        with_reads(self.arg_role_variable_writes(name, words, reads_before_write))
    }

    /// The [`ArgRole::VarWrite`] half of [`Self::variable_write_projection`]:
    /// the targets named by this invocation's argument words, once the
    /// declared-state-transition path has declined. Split out to keep each
    /// half readable on its own.
    fn arg_role_variable_writes(
        &self,
        name: &str,
        words: InvocationWords<'_>,
        reads_before_write: bool,
    ) -> VariableWriteProjection {
        let args = words.arguments();
        if (args.literal_at(0).is_some()
            || self
                .spec_for_this_registry(name)
                .is_some_and(|spec| spec.subcommands.is_empty()))
            && args.exact_argv_len().is_some_and(|count| {
                self.spec_for_this_registry(name)
                    .and_then(|spec| spec.variable_write_min_args)
                    .is_some_and(|minimum| count < usize::from(minimum))
            })
        {
            // Option-sensitive role resolution may have to abstain when a
            // dynamic leading word could be a switch. The command descriptor
            // can nevertheless prove that this exact argv is too short to
            // contain any variable target (for example `regexp $re $s`).
            return VariableWriteProjection::default();
        }
        let Some(indices) = self.arg_indices_for_role_words(name, args, ArgRole::VarWrite) else {
            return VariableWriteProjection {
                opaque_variable_frame: self.may_have_arg_role(name, ArgRole::VarWrite),
                ..VariableWriteProjection::default()
            };
        };
        let spellings: Vec<&str> = (0..args.len())
            .map(|index| args.literal_at(index).unwrap_or(""))
            .collect();
        let mut projection = VariableWriteProjection::default();
        for index in indices {
            match args.literal_at(index) {
                Some(variable) if !variable.is_empty() => {
                    let effective_name = if self.option_variable_scope(
                        name,
                        &spellings,
                        index,
                        self.own_surface_query(),
                    ) == Some(crate::hover::VariableScope::Global)
                        && !variable.starts_with("::")
                    {
                        format!("::{variable}")
                    } else {
                        variable.to_owned()
                    };
                    if !projection
                        .literal_names
                        .iter()
                        .any(|found| found == &effective_name)
                    {
                        projection.literal_names.push(effective_name);
                    }
                }
                _ => {
                    projection.opaque_variable_frame = true;
                    if reads_before_write {
                        projection.unnamed_read_before_write_indices.push(index);
                    }
                }
            }
        }
        projection
    }

    /// Whether any registry-owned layout for `name` can assign `role`.
    ///
    /// Dynamic role hooks are conservatively capable of every role; this is
    /// used only when source expansion makes their concrete answer unknowable.
    #[must_use]
    pub fn may_have_arg_role(&self, name: &str, role: ArgRole) -> bool {
        let Some(spec) = self.get(name) else {
            return false;
        };
        spec_may_have_arg_role(spec, role)
            || spec
                .subcommands
                .iter()
                .any(|sub| subcommand_may_have_arg_role(sub, role))
    }

    /// Whether some call of `name` runs a script, a template or an expression
    /// it is given in the caller's frame, for a consumer that cannot tell
    /// which word holds it (`if {*}$words`). `subcommand` is the first
    /// argument where it is known.
    #[must_use]
    pub fn may_evaluate_in_caller_frame(&self, name: &str, subcommand: Option<&str>) -> bool {
        use crate::frame_effect::FrameArgLayout;
        let Some(spec) = self.get(name) else {
            return false;
        };
        let assembles = Traits::PERFORMS_SUBSTITUTION | Traits::EXPR_CONCATENATES_ARGS;
        if spec.case_list.is_some()
            || spec.traits.intersects(assembles)
            || spec.frame_effect.is_some_and(|effect| {
                matches!(
                    effect.layout,
                    FrameArgLayout::ScriptInCurrentFrame | FrameArgLayout::ScriptInSelectedFrame
                )
            })
        {
            return true;
        }
        let evaluated = |body_kind, may_have: &dyn Fn(ArgRole) -> bool| {
            may_have(ArgRole::Expr)
                || (body_kind == crate::body_kind::BodyKind::Plain && may_have(ArgRole::Body))
        };
        if evaluated(spec.body_kind, &|role| spec_may_have_arg_role(spec, role)) {
            return true;
        }
        // A subcommand that isn't known here is as any unknown command.
        let selected = subcommand.map(|word| spec.resolve_subcommand(word));
        spec.subcommands
            .iter()
            .filter(|sub| {
                selected.is_none_or(|found| found.is_some_and(|found| found.name == sub.name))
            })
            .any(|sub| {
                evaluated(sub.body_kind, &|role| {
                    subcommand_may_have_arg_role(sub, role)
                })
            })
    }

    /// Whether source words prove the option-dependent descriptor layout of
    /// `spec` (or its selected subcommand).  This is deliberately shared by
    /// pattern and format queries: both families otherwise risk interpreting
    /// `$mode` as a positional word before Tcl has decided whether it is an
    /// option.
    fn source_descriptor_layout_is_proven(
        &self,
        spec: &CommandSpec,
        sub: Option<&SubCommand>,
        args: InvocationArguments<'_>,
        effective_dialect: Option<SurfaceQuery<'_>>,
    ) -> bool {
        layout_is_proven_in(
            spec,
            sub,
            args,
            || {
                self.profile().map_or_else(
                    || spec.option_specs(effective_dialect),
                    |profile| {
                        crate::profile_queries::ProfileQueries::available_option_specs(
                            profile, spec,
                        )
                    },
                )
            },
            |sub| {
                self.profile().map_or_else(
                    || sub_options_at(spec, sub, effective_dialect),
                    |profile| {
                        crate::profile_queries::ProfileQueries::available_sub_option_specs(
                            profile, spec, sub,
                        )
                    },
                )
            },
        )
    }

    /// Resolve a subcommand only when its source word has a known literal
    /// value. A dynamic selector cannot be projected into a selected
    /// descriptor's argument layout.
    fn source_selected_subcommand<'a>(
        spec: &'a CommandSpec,
        args: InvocationArguments<'_>,
    ) -> Option<&'a SubCommand> {
        (!spec.subcommands.is_empty())
            .then(|| {
                args.literal_at(0)
                    .and_then(|word| spec.resolve_subcommand(word))
            })
            .flatten()
    }

    /// The format-string words of **one concrete call**: which argument
    /// positions carry a conversion / field string, and which mini-language
    /// each is written in.
    ///
    /// The single registry answer, in place of matching command spellings —
    /// `match head { "format" => …, "scan" =>
    /// …, "clock" => …, "binary" => …, "regsub" => … }` — in both the
    /// semantic-token walk and the inlay-hint collector, each with its own
    /// copy of the argument layout. It combines the two facts
    /// the registry already models:
    ///
    /// * **Where** — the [`ArgRole::FormatString`] / [`ArgRole::ScanFormat`]
    ///   positions of the call, resolved through
    ///   [`Self::arg_indices_for_role`], so a fixed index (`format`), a
    ///   resolver-computed one (`scan`, `regsub` past its switches), a
    ///   subcommand-relative one (`binary format`), and an **option value**
    ///   (`clock format … -format FMT`) all answer the same way.
    /// * **Which language** — [`CommandSpec::format_string_type`], overridden
    ///   by [`SubCommand::format_string_type`] when a subcommand dispatches
    ///   (`clock format` ⇒ `Clock`, `binary scan` ⇒ `Binary`).
    ///
    /// Because the head is resolved through [`Self::get`], the explicitly
    /// global spellings (`::format`, `::clock`, …) answer identically to the
    /// bare ones — the false negative the spelling tests had. A command with
    /// no declared family answers empty, so a same-named user proc, an
    /// unknown command, or a dynamic head is never misread.
    ///
    /// `args` is the post-head argument list, subcommand first, the same
    /// shape [`Self::arg_indices_for_role`] takes; returned indices are into
    /// that list.
    #[must_use]
    pub fn format_string_args(&self, name: &str, args: &[&str]) -> Vec<FormatStringArg> {
        let Some(spec) = self.get(name) else {
            return Vec::new();
        };
        // A dispatching subcommand's family wins over the parent's.
        let sub = (!spec.subcommands.is_empty())
            .then(|| args.first().and_then(|word| spec.resolve_subcommand(word)))
            .flatten();
        let Some(kind) = sub
            .and_then(|s| s.format_string_type)
            .or(spec.format_string_type)
        else {
            return Vec::new();
        };
        let mut out: Vec<FormatStringArg> = Vec::new();
        for (role, scan) in [(ArgRole::FormatString, false), (ArgRole::ScanFormat, true)] {
            out.extend(
                self.arg_indices_for_role(name, args, role)
                    .into_iter()
                    .map(|index| FormatStringArg { index, kind, scan }),
            );
        }
        out.sort_by_key(|f| f.index);
        out
    }

    /// Source-aware counterpart to [`Self::format_string_args`].
    ///
    /// Unlike the compatibility string query, this method retains whether
    /// each source word is literal, dynamic, expanded, or opaque. The format
    /// family still comes entirely from the registry, but a dynamic leading
    /// word is never reinterpreted as a positional pattern or replacement
    /// before the profile-filtered option grammar has resolved it. This is
    /// the owner query for editors and other source-aware consumers.
    #[must_use]
    pub fn format_string_args_words(
        &self,
        name: &str,
        args: InvocationArguments<'_>,
    ) -> Vec<FormatStringArg> {
        self.format_string_args_words_for_dialect(name, args, self.own_surface_query())
    }

    /// Dialect-explicit counterpart to [`Self::format_string_args_words`].
    #[must_use]
    pub fn format_string_args_words_for_dialect(
        &self,
        name: &str,
        args: InvocationArguments<'_>,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Vec<FormatStringArg> {
        let effective_dialect = self.own_surface_query().or(dialect);
        let spec = if effective_dialect.is_none() {
            self.get(name)
        } else {
            self.get_for_surface(name, effective_dialect)
        };
        let Some(spec) = spec else {
            return Vec::new();
        };
        // A dynamic subcommand cannot select a concrete format family.
        if !spec.subcommands.is_empty() && !args.is_empty() && args.literal_at(0).is_none() {
            return Vec::new();
        }
        let sub = Self::source_selected_subcommand(spec, args);
        let Some(kind) = sub
            .and_then(|sub| sub.format_string_type)
            .or(spec.format_string_type)
        else {
            return Vec::new();
        };
        if !self.source_descriptor_layout_is_proven(spec, sub, args, effective_dialect) {
            return Vec::new();
        }
        let spellings: Vec<_> = (0..args.len())
            .map(|index| args.literal_at(index).unwrap_or_default())
            .collect();
        let mut out = Vec::new();
        for (role, scan) in [(ArgRole::FormatString, false), (ArgRole::ScanFormat, true)] {
            out.extend(
                self.arg_indices_for_role(name, &spellings, role)
                    .into_iter()
                    .map(|index| FormatStringArg { index, kind, scan }),
            );
        }
        out.sort_by_key(|format| format.index);
        out
    }

    /// The pattern-bearing arguments of one concrete invocation.
    ///
    /// This pairs each declared position with its embedded language. A static
    /// command derives the positions from [`ArgRole::Pattern`]; an
    /// option-selected command (`lsearch -regexp`) answers the projection of
    /// its option effects onto the pattern-language axis, and a layout no
    /// axis can express keeps the registry resolver escape hatch. Consumers
    /// therefore never need command-name or `-regexp` branches of their own.
    #[must_use]
    pub fn pattern_args(&self, name: &str, args: &[&str]) -> Vec<crate::patterns::PatternArg> {
        self.pattern_args_for_dialect(name, args, self.own_surface_query())
    }

    /// Dialect-explicit counterpart to [`Self::pattern_args`].
    ///
    /// A profile-bound registry always uses its attached profile.  A
    /// profile-less registry uses `dialect`, which is how editor consumers
    /// carrying one shared registry keep option-selected pattern layouts in
    /// sync with the current document's Tcl release.
    #[must_use]
    pub fn pattern_args_for_dialect(
        &self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Vec<crate::patterns::PatternArg> {
        let effective_dialect = self.own_surface_query().or(dialect);
        let spec = if effective_dialect.is_none() {
            self.get(name)
        } else {
            self.get_for_surface(name, effective_dialect)
        };
        let Some(spec) = spec else {
            return Vec::new();
        };
        pattern_args_in(
            spec,
            Self::source_selected_subcommand(spec, InvocationArguments::literals(args)),
            args,
            || {
                self.profile().map_or_else(
                    || spec.option_specs(effective_dialect),
                    |profile| {
                        crate::profile_queries::ProfileQueries::available_option_specs(
                            profile, spec,
                        )
                    },
                )
            },
            effective_dialect,
        )
    }

    /// Source-aware counterpart to [`Self::pattern_args`].
    ///
    /// A pattern descriptor may use a dedicated pattern resolver, a dynamic
    /// argument-role resolver, or static roles. Every option-dependent form
    /// goes through the same source-layout proof before the compatibility
    /// resolver sees a spelling projection, so `regexp $mode …`,
    /// `glob $mode …`, and `string match $mode …` all abstain consistently.
    #[must_use]
    pub fn pattern_args_words(
        &self,
        name: &str,
        args: InvocationArguments<'_>,
    ) -> Vec<crate::patterns::PatternArg> {
        self.pattern_args_words_for_dialect(name, args, self.own_surface_query())
    }

    /// Dialect-explicit counterpart to [`Self::pattern_args_words`].
    #[must_use]
    pub fn pattern_args_words_for_dialect(
        &self,
        name: &str,
        args: InvocationArguments<'_>,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Vec<crate::patterns::PatternArg> {
        let effective_dialect = self.own_surface_query().or(dialect);
        let spec = if effective_dialect.is_none() {
            self.get(name)
        } else {
            self.get_for_surface(name, effective_dialect)
        };
        let Some(spec) = spec else {
            return Vec::new();
        };
        if !spec.subcommands.is_empty() && !args.is_empty() && args.literal_at(0).is_none() {
            return Vec::new();
        }
        let sub = Self::source_selected_subcommand(spec, args);
        if !self.source_descriptor_layout_is_proven(spec, sub, args, effective_dialect) {
            return Vec::new();
        }
        let spellings: Vec<_> = (0..args.len())
            .map(|index| args.literal_at(index).unwrap_or_default())
            .collect();
        self.pattern_args_for_dialect(name, &spellings, effective_dialect)
    }

    /// How a formatter should **present** argument `index` of a call to
    /// `name` — the layout fact that refines the argument's semantic
    /// [`ArgRole`].
    ///
    /// Returns the declared override, or [`ArgPresentation::BlockScript`]
    /// (the default) when the spec says nothing. `for`'s `start` and `next`
    /// scripts answer [`ArgPresentation::InlineScript`], which is how the
    /// formatting engine keeps them on the header line without a
    /// `name == "for"` branch.
    ///
    /// Resolves through [`Self::get`], so the explicitly-global spelling
    /// `::for` answers identically to the bare `for` — the false negative
    /// the formatter's literal name comparison had. A command the registry
    /// does not know (a user proc, a dynamic head) answers the default,
    /// which is what leaves such a call formatted like any other command.
    ///
    /// `args` is the post-name argument list, in the same shape
    /// [`Self::arg_indices_for_role`] takes (subcommand first), so a
    /// subcommand-dispatching call resolves against the subcommand's own
    /// table with the same `+1` offset.
    #[must_use]
    pub fn arg_presentation(
        &self,
        name: &str,
        args: &[&str],
        index: usize,
    ) -> crate::presentation::ArgPresentation {
        use crate::presentation::ArgPresentation;
        let Some(spec) = self.get(name) else {
            return ArgPresentation::default();
        };
        // A dispatching subcommand owns the positions after its own word.
        if !spec.subcommands.is_empty()
            && let Some(sub) = args.first().and_then(|word| spec.resolve_subcommand(word))
            && index > 0
            && let Ok(sub_index) = u8::try_from(index - 1)
        {
            return sub
                .arg_presentation
                .iter()
                .find(|(i, _)| *i == sub_index)
                .map_or_else(ArgPresentation::default, |(_, p)| *p);
        }
        let Ok(idx) = u8::try_from(index) else {
            return ArgPresentation::default();
        };
        spec.arg_presentation
            .iter()
            .find(|(i, _)| *i == idx)
            .map_or_else(ArgPresentation::default, |(_, p)| *p)
    }

    /// The declared roles of the argument positions a call has **not**
    /// filled — the optional trailing words a caller could still append.
    ///
    /// [`Self::arg_indices_for_role`] answers "what role does each supplied
    /// argument play"; this answers the complementary question a
    /// splice-a-trailing-word quick-fix needs: "what would the *next* words
    /// mean if I added them".  Positions are returned in ascending order,
    /// starting at `args.len()` and stopping at the spec's arity ceiling, and
    /// only while the spec actually declares a role for the position — an
    /// unlimited-arity command with no declared tail role yields nothing
    /// rather than an unbounded run of `Value` slots.
    ///
    /// A subcommand-dispatching call resolves against the subcommand's own
    /// role table (offset by the subcommand word), exactly as
    /// [`Self::arg_indices_for_role`] does, so `chan gets`-shaped commands
    /// answer for the right spec.  Dynamic
    /// [`arg_role_resolver`](CommandSpec::arg_role_resolver) tables are
    /// consulted with the supplied argument list, which is what a resolver
    /// keyed on the *written* words can answer; positions the resolver does
    /// not name are simply absent from the result.
    #[must_use]
    pub fn unfilled_trailing_roles(&self, name: &str, args: &[&str]) -> Vec<(usize, ArgRole)> {
        let Some(spec) = self.get(name) else {
            return Vec::new();
        };
        // Resolve against the subcommand when one dispatches, mirroring
        // `arg_indices_for_role`: `sub_offset` is the number of leading words
        // (the subcommand itself) the subcommand's own indices sit after.
        let sub = (!spec.subcommands.is_empty())
            .then(|| args.first().and_then(|word| spec.resolve_subcommand(word)))
            .flatten();
        let (static_roles, dynamic_roles, sub_offset) = match sub {
            Some(sub) => (sub.arg_roles, sub.arg_role_resolver, 1usize),
            None => (spec.arg_roles, spec.arg_role_resolver, 0usize),
        };
        let own_args = args.get(sub_offset..).unwrap_or(&[]);
        let plan = match sub {
            Some(sub) => sub.clause_plan(own_args, self.own_surface_query()),
            None => spec.clause_plan(own_args, self.own_surface_query()),
        };
        let mut declared: Vec<(usize, ArgRole)> = match dynamic_roles {
            Some(resolve) => resolve(args.get(sub_offset..).unwrap_or(&[]))
                .into_iter()
                .map(|(idx, role)| (idx as usize + sub_offset, role))
                .collect(),
            None => static_roles
                .iter()
                .map(|(idx, role)| (*idx as usize + sub_offset, *role))
                .collect(),
        };
        declared.extend(
            plan.into_iter()
                .flat_map(|plan| plan.roles)
                .map(|(idx, role)| (idx + sub_offset, role)),
        );
        let ceiling = usize::from(spec.arity.max);
        (args.len()..ceiling)
            .map_while(|position| {
                declared
                    .iter()
                    .find(|(idx, _)| *idx == position)
                    .map(|(_, role)| (position, *role))
            })
            .collect()
    }

    /// The interpreter that runs the scripts of this call.
    #[must_use]
    pub fn body_interpreter(&self, name: &str, args: &[&str]) -> BodyInterpreter {
        self.get(name).map_or_default(|spec| {
            args.first()
                .and_then(|first| spec.resolve_subcommand(first))
                .map_or(spec.body_interpreter, |sub| sub.body_interpreter)
        })
    }

    /// [`Self::arg_indices_for_role`]`(name, args, `[`ArgRole::Body`]`)`,
    /// filtered to the indices whose [`BodyKind`] is
    /// [`Plain`](BodyKind::Plain) — a body that runs in the caller's own
    /// frame (`if`/`while`/`for`/`foreach`/`switch`/`try`/`catch`/`eval`, …).
    ///
    /// `Structural` bodies (`proc`, `oo::class create`, `oo::define`,
    /// `snit::method`, `uplevel`, `namespace eval`, …) execute in a
    /// definition or different-frame dispatch context, so are excluded —
    /// a command found inside one is *not* still running in the enclosing
    /// call's scope.  This is the generic test for "is a dispatch nested in
    /// this body argument still the same lexical/dispatch context as the
    /// caller": intra-class `my`/`next`/`nextto` `TclOO` dispatch and `$obj`
    /// method dispatch recursion both need this to decide which nested
    /// script regions still belong to the same enclosing method.
    ///
    /// Respects a subcommand's own `body_kind` override (e.g. a compound
    /// command whose subcommand's body is structural even though the
    /// top-level spec defaults to `Plain`), the same resolution order
    /// [`Self::arg_indices_for_role`] uses for the subcommand's other roles.
    #[must_use]
    pub fn plain_body_arg_indices(&self, name: &str, args: &[&str]) -> Vec<usize> {
        let Some(spec) = self.get(name) else {
            return Vec::new();
        };
        let sub_body_kind = if spec.subcommands.is_empty() {
            None
        } else {
            args.first()
                .and_then(|first| spec.resolve_subcommand(first))
                .map(|sub| sub.body_kind)
        };
        let body_kind = sub_body_kind.unwrap_or(spec.body_kind);
        if body_kind != BodyKind::Plain {
            return Vec::new();
        }
        self.arg_indices_for_role(name, args, ArgRole::Body)
    }

    /// Resolve [`ArgRole::CommandPrefix`] argument positions and their
    /// [`AppendedArity`] for a concrete call.
    ///
    /// The single source of truth for command-prefix callbacks — unions the
    /// three declaration mechanisms (static [`CommandSpec::command_prefixes`]
    /// table, [`CommandSpec::command_prefix_resolver`], and `command_prefix`
    /// option values), for the top-level command or its resolved subcommand.
    /// Mirrors [`Self::arg_indices_for_role`]'s subcommand offset / `--`
    /// handling. Consumers: highlighting, find-references / call-hierarchy /
    /// call-graph recording, and the callback-arity check.
    ///
    /// For subcommand-based commands pass the subcommand as `args[0]`.
    #[must_use]
    pub fn command_prefixes(&self, name: &str, args: &[&str]) -> Vec<(usize, AppendedArity)> {
        self.command_prefixes_with_arguments(name, CommandPrefixArguments::literals(args))
    }

    /// Source-aware command-prefix resolution.
    ///
    /// `spellings` supports existing position-only declarations; `words`
    /// carries the proof boundary for literal-sensitive arity resolvers. The
    /// slices must describe the same post-head source words.
    #[must_use]
    pub fn command_prefixes_structured<'w>(
        &self,
        name: &str,
        spellings: &'w [&'w str],
        words: &'w [InvocationWord<'w>],
    ) -> Vec<(usize, AppendedArity)> {
        let Some(arguments) = CommandPrefixArguments::structured(spellings, words) else {
            return Vec::new();
        };
        self.command_prefixes_with_arguments(name, arguments)
    }

    fn command_prefixes_with_arguments(
        &self,
        name: &str,
        args: CommandPrefixArguments<'_>,
    ) -> Vec<(usize, AppendedArity)> {
        let Some(spec) = self.get(name) else {
            return Vec::new();
        };
        command_prefixes_in(
            spec,
            Self::source_selected_subcommand(spec, args.words()),
            args,
        )
    }

    /// Resolve a concrete invocation to its target-neutral registry semantics.
    ///
    /// This is the common compiler entry point.  It retains the original head
    /// and argument spellings while selecting the registry command,
    /// subcommand, and form descriptors.  The returned projection contains no
    /// backend code-generation hook; target registries decide how to emit the
    /// already-resolved semantic operation later.
    ///
    /// Returns `None` when the command head is unknown or unavailable in
    /// `dialect`.
    #[must_use]
    pub fn resolve_invocation<'r, 'w>(
        &'r self,
        name: &'w str,
        args: &'w [&'w str],
        dialect: Option<SurfaceQuery<'w>>,
    ) -> Option<ResolvedInvocation<'r, 'w>> {
        self.resolve_structured_invocation(InvocationWords::literals(name, args), dialect)
            .resolved()
    }

    /// Resolve source-aware invocation words to target-neutral registry
    /// semantics.
    ///
    /// Only a literal command head can select a registry command. Likewise,
    /// only a literal first argument can select a subcommand. Expanded and
    /// opaque arguments make form arity indeterminate, so no form is matched.
    /// A substituted non-expanded argument still contributes exactly one argv
    /// entry and may therefore participate in an arity-only form selection;
    /// its spelling is never inspected as a value.
    ///
    /// The compatibility [`Self::resolve_invocation`] adapter constructs an
    /// all-literal view without allocation.
    #[must_use]
    pub fn resolve_structured_invocation<'r, 'w>(
        &'r self,
        words: InvocationWords<'w>,
        dialect: Option<SurfaceQuery<'w>>,
    ) -> StructuredInvocationResolution<'r, 'w> {
        let Some(name) = words.head_literal() else {
            return StructuredInvocationResolution::from_unresolved(
                InvocationResolutionUnresolved::ComputedHead {
                    word_kind: words.head().kind(),
                },
            );
        };
        let spec = if dialect.is_none() {
            self.get(name)
        } else {
            self.get_for_surface(name, dialect)
        };
        let Some(spec) = spec else {
            return StructuredInvocationResolution::from_unresolved(
                InvocationResolutionUnresolved::UnknownLiteralHead { spelling: name },
            );
        };
        let arguments = words.arguments();
        let (subcommand, sub) = resolve_semantic_subcommand(spec, arguments, dialect);
        let form = match (sub, spec.subcommands.is_empty(), arguments.is_empty()) {
            (Some(sub), _, _) => pick_form(sub.subcommand_forms, arguments, 1, dialect),
            (None, true, _) | (None, false, true) => {
                pick_form(spec.command_forms, arguments, 0, dialect)
            }
            (None, false, false) => None,
        };
        StructuredInvocationResolution {
            invocation: Some(ResolvedInvocation::new(
                words, spec, sub, form, subcommand, dialect,
            )),
            unresolved: None,
        }
    }

    /// The one resolution the derived-query layer projects from
    /// (`docs/design/compiler/registry-consumer-contracts.md` § *The
    /// derived-query layer*): `words` resolved under the surface query
    /// `ctx` fixes — its target profile's — so every query the resolution
    /// then answers (`clause_plan`, `option_effects`, `arg_roles`,
    /// `pattern_args`, `case_invocation`, `frame_effect`, `return_type`,
    /// `effects`, …) is asked under that one release. A context that names
    /// no profile resolves surface-blind.
    #[must_use]
    pub fn invocation<'r, 'w>(
        &'r self,
        words: InvocationWords<'w>,
        ctx: &crate::value_transfer::AnalysisContext,
    ) -> StructuredInvocationResolution<'r, 'w> {
        self.resolve_structured_invocation(words, ctx.surface_query())
    }

    /// Resolve a concrete call to its registry-described form.
    ///
    /// Given the command head `name` and the literal argument words
    /// `args`, returns a [`ResolvedCall`] describing which
    /// [`CommandSpec`] / [`SubCommand`] / [`CommandForm`] the call
    /// matches and which lowering / codegen hook applies. The
    /// returned reference borrows from the registry, so callers must
    /// not retain it across registry mutation.
    ///
    /// Returns `None` when the command is unknown to the registry.
    #[must_use]
    pub fn resolve_call<'r>(
        &'r self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<ResolvedCall<'r>> {
        let selection = self.resolve_legacy_call_selection(name, args, dialect)?;
        let spec = selection.spec;
        let sub = selection.sub;
        let form = selection.form;

        // A stamp is read at the point the call is resolved at: a level whose
        // windows that point does not settle declines, and the call is
        // dispatched plain rather than by the level above's stamp.
        let point = dialect.as_ref();
        let command_codegen = spec.codegen_hook_selection(point);
        let command_inline = spec.inline_codegen_hook_selection(point);
        let mut resolved = ResolvedCall {
            spec,
            sub,
            form,
            lowering_hook: spec.lowering_hook,
            codegen_hook: command_codegen.stamp(),
            inline_codegen_hook: command_inline.stamp(),
            analyser_hook: spec.analyser_hook,
        };

        if let Some(sub) = sub {
            resolved.lowering_hook = form
                .and_then(|f| f.lowering_hook)
                .or(sub.lowering_hook)
                .or(spec.lowering_hook);
            resolved.codegen_hook = StampSelection::stated(form.and_then(|f| f.codegen_hook))
                .or(sub.codegen_hook_selection(point))
                .or(command_codegen)
                .stamp();
            // Forms carry no inline hook — the inline emitters guard
            // their own applicability (arity / shape) at the dispatch
            // site, so subcommand-level wins over command-level.
            resolved.inline_codegen_hook = sub
                .inline_codegen_hook_selection(point)
                .or(command_inline)
                .stamp();
            // Forms carry no analyser hook either — the analyser
            // handlers keep their own shape guards, so the
            // subcommand-level stamp wins over the command-level one.
            resolved.analyser_hook = sub.analyser_hook.or(spec.analyser_hook);
            return Some(resolved);
        }

        if let Some(f) = form {
            resolved.lowering_hook = f.lowering_hook.or(spec.lowering_hook);
            resolved.codegen_hook = StampSelection::stated(f.codegen_hook)
                .or(command_codegen)
                .stamp();
            resolved.form = Some(f);
        }
        Some(resolved)
    }

    /// Select raw registry descriptors for the legacy call resolver.
    ///
    /// The exact subcommand lookup intentionally preserves the long-standing
    /// `resolve_call` compatibility behaviour.  The common
    /// [`ResolvedInvocation`] resolver instead uses
    /// [`CommandSpec::resolve_subcommand_word`] and records a typed outcome.
    fn resolve_legacy_call_selection<'r>(
        &'r self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<InvocationSelection<'r>> {
        let spec = if dialect.is_none() {
            self.get(name)?
        } else {
            self.get_for_surface(name, dialect)?
        };

        if !spec.subcommands.is_empty()
            && let Some(first) = args.first()
            && let Some(sub) = spec.subcommand(first)
        {
            return Some(InvocationSelection {
                spec,
                sub: Some(sub),
                form: pick_form(
                    sub.subcommand_forms,
                    InvocationArguments::literals(args),
                    1,
                    dialect,
                ),
            });
        }

        Some(InvocationSelection {
            spec,
            sub: None,
            form: pick_form(
                spec.command_forms,
                InvocationArguments::literals(args),
                0,
                dialect,
            ),
        })
    }

    /// Resolve the option-terminator profile for a command invocation.
    ///
    /// Matches the invocation's first argument against subcommands
    /// that declare an [`OptionSpec`](crate::hover::OptionSpec) with
    /// `name == "--"`, then falls back to form-level `--` declarations.
    /// Returns `None` when the command does not declare a `--`
    /// terminator at all (subcommand-scoped or form-scoped).
    ///
    /// Drives the W304 ("missing option terminator") diagnostic — the
    /// returned `scan_start` index, `subcommand` label, and
    /// `options` slice tell the caller where to start scanning for
    /// the first positional argument and which option specs to
    /// consult for value-consuming options (so they're not mistaken
    /// for positionals).  Returning a borrowed `&'static [OptionSpec]`
    /// rather than a freshly-allocated `HashSet` keeps the resolver
    /// allocation-free on the analyser hot path; per-command option
    /// counts are small (typically 1-3 value-consuming options per
    /// command), so a linear scan at the call site is cheaper than
    /// a `HashSet` build.
    ///
    #[must_use]
    pub fn resolve_option_terminator(
        &self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<ResolvedTerminator> {
        let spec = if dialect.is_none() {
            self.get(name)?
        } else {
            self.get_for_surface(name, dialect)?
        };

        // Subcommand-scoped first. Resolve the subcommand word the same way
        // ensemble dispatch does — accepting a unique prefix abbreviation
        // (`string le` ⇒ `length`) — so an abbreviated subcommand keeps its
        // `--` terminator profile, matching `arg_indices_for_role`.
        if let Some(first) = args.first()
            && let Some(sub) = if dialect.is_none() {
                spec.resolve_subcommand(first)
            } else {
                spec.resolve_subcommand_for_dialect(first, dialect)
            }
            && sub.options.iter().any(|o| o.name == "--")
        {
            return Some(ResolvedTerminator {
                scan_start: 1,
                subcommand: Some(sub.name),
                options: sub.options,
                reserved_trailing_words: sub
                    .reserved_trailing_words_at(self.own_surface_query().or(dialect)),
            });
        }

        // Form-level fallback — option specs live at the
        // `CommandSpec.options` level (a single set per spec), so we
        // consult that directly when no subcommand match was found.
        if spec.options.iter().any(|o| o.name == "--") {
            let effective_dialect = self.own_surface_query().or(dialect);
            let reserved_trailing_words =
                spec.case_list.map_or(spec.reserved_trailing_words, |case| {
                    case.option_scan_reserved_trailing_words(
                        args,
                        effective_dialect,
                        spec.reserved_trailing_words,
                    )
                });
            return Some(ResolvedTerminator {
                scan_start: 0,
                subcommand: None,
                options: spec.options,
                reserved_trailing_words,
            });
        }

        None
    }

    /// The **command-table transitions** one invocation establishes — the
    /// one vocabulary for "this call changed the command table".
    ///
    /// Every consumer that models command-name bindings reads this: the
    /// flow-sensitive lattice, the lowerer's alias table, the analyser's
    /// rename / alias records, the realm scan, the taint walk. None of them
    /// dispatches on a coarse effect word and re-destructures the argument
    /// layout for itself any more — the layout lives with the registry
    /// resolver, once, and a dynamic operand becomes a typed
    /// [`TransitionSubject::Unknown`] or a domain widening rather than each
    /// consumer's own `is_dynamic_word` test.
    ///
    /// Selection is the ordinary
    /// [`Self::resolve_structured_invocation`] at **this registry's own
    /// point**: command-table mutations are executable behaviour, so
    /// they must use the profile-visible command surface. In particular,
    /// iRules intentionally has no `rename` or `interp`, even though the
    /// dialect-agnostic catalogue knows their Tcl specs. A profile-less
    /// registry (`build_default`) answers dialect-agnostically, exactly as
    /// [`Self::get`] does.
    ///
    /// Reusing that primitive means a **subcommand-shaped** mutator now
    /// resolves by the ordinary ensemble rule rather than by exact
    /// spelling, which is a deliberate behavioural change from the retired
    /// `command_table_effect`: `interp ali {} a {} b` really does create an
    /// alias in C Tcl (`interp` is an ensemble), and the retired resolver's
    /// exact-word lookup made it invisible to every binding consumer.
    /// `interp aliases` is its own subcommand and still states nothing.
    ///
    /// The explicitly global spellings answer
    /// identically to the bare ones — `::rename format ::origfmt`,
    /// `::interp alias {} myfmt {} ::origfmt` and `::proc ::greet {} {…}`
    /// all really do mutate the command table (tclsh 9.0.4 and 8.6.16,
    /// byte-identical; `namespace which -command ::rename` → `::rename`).
    ///
    /// [`TransitionSubject::Unknown`]: crate::TransitionSubject::Unknown
    #[must_use]
    pub fn command_binding_transitions(&self, words: InvocationWords<'_>) -> StateTransitions {
        let query = self.own_surface_query();
        self.resolve_structured_invocation(words, query)
            .resolved()
            .map_or_else(StateTransitions::default, |invocation| {
                invocation.state_transitions()
            })
    }

    /// Whether `name` (or the compound key `"cmd sub"`) produces a
    /// canonical Tcl list — a list whose elements are properly
    /// quoted so re-parsing by ``eval`` / ``uplevel`` /
    /// ``interp eval`` doesn't trigger unwanted substitution.
    ///
    /// The canonical-list-command set is
    /// derived from `return_type == TclType::List` on the command
    /// (or its subcommand entry), minus the explicit exclusion
    /// `concat` whose join-strip-grouping semantics can leave
    /// unquoted specials in the output.
    ///
    /// Drives the W101 (`eval` with string concatenation) safe-
    /// idiom suppression — `eval [list ...]`, `eval [linsert ...]`,
    /// `eval [split ...]`, etc. shouldn't fire because the inner
    /// command's output is a properly-quoted list.
    #[must_use]
    pub fn is_canonical_list_command(&self, name: &str) -> bool {
        // Exclusion: concat returns LIST but isn't canonical.
        if name == "concat" {
            return false;
        }
        // Compound form ``"cmd sub"`` — split into head + sub.
        if let Some((head, sub_name)) = name.split_once(' ') {
            if let Some(spec) = self.get(head)
                && let Some(sub) = spec.subcommand(sub_name)
            {
                return sub.return_type == Some(crate::types::TclType::List);
            }
            return false;
        }
        // Bare command name.
        self.get(name)
            .and_then(|spec| spec.return_type)
            .is_some_and(|t| t == crate::types::TclType::List)
    }

    /// Whether `name` runs one of its body arguments more than once —
    /// [`Traits::HAS_LOOP_BODY`].
    ///
    /// The single answer for a consumer that needs "is this a loop?" without
    /// naming `while` / `for` / `foreach`, so a pack-declared loop command
    /// joins loop analysis with no consumer edit. Nothing else in the model
    /// says it: `NEVER_INLINE_BODY` marks a different, non-coextensive set —
    /// `timerate` and `array for` are loops without it, and consumers read the
    /// command's bits unioned with the resolved subcommand's, so `dict for`
    /// carries it from `dict` itself.
    #[must_use]
    pub fn is_loop_command(&self, name: &str) -> bool {
        self.get(name)
            .is_some_and(|spec| spec.traits.contains(Traits::HAS_LOOP_BODY))
    }

    /// Where the words of a procedure definition `head args…` sit, read from
    /// the definer's own argument roles: the procedure name, its parameter
    /// list, its optional static-variable list and its body.
    ///
    /// `None` when `head` does not define a procedure, or when `args` is too
    /// short for the roles to place a name, a parameter list and a body. The
    /// indices count words after the command head, so a consumer reads
    /// `args[layout.body]` without knowing whether the dialect's definer takes
    /// a static-variable list (`proc name args ?statics? body` in Jim) or not
    /// (`proc name args body`).
    #[must_use]
    pub fn procedure_definition_words(&self, head: &str, args: &[&str]) -> Option<ProcedureWords> {
        self.get(head)?
            .traits
            .contains(Traits::DEFINES_PROCEDURE)
            .then(|| self.definition_words(head, args))?
    }

    /// Where those words sit in a definition whose body runs later, in a frame
    /// of its own that its parameters are bound in: a procedure's, or a
    /// `snit::macro name arglist body`'s, which defines no procedure.
    #[must_use]
    pub fn framed_definition_words(&self, head: &str, args: &[&str]) -> Option<ProcedureWords> {
        let framed = Traits::DEFERS_BODY.union(Traits::BODY_RUNS_IN_OWN_FRAME);
        let traits = self.get(head)?.traits;
        (traits.contains(Traits::DEFINES_PROCEDURE) || traits.contains(framed))
            .then(|| self.definition_words(head, args))?
    }

    fn definition_words(&self, head: &str, args: &[&str]) -> Option<ProcedureWords> {
        let assignments = self.arg_role_assignments(head, args, |role| {
            matches!(
                role,
                ArgRole::Name | ArgRole::ParamList | ArgRole::StaticVarList | ArgRole::Body
            )
        });
        let first = |role: ArgRole| {
            assignments
                .iter()
                .find(|&&(_, assigned)| assigned == role)
                .map(|&(index, _)| index)
        };
        Some(ProcedureWords {
            name: first(ArgRole::Name)?,
            params: first(ArgRole::ParamList)?,
            statics: first(ArgRole::StaticVarList),
            body: first(ArgRole::Body)?,
        })
    }

    /// `{command: BytePayloadSpec}` for every registered `<proto>::payload`
    /// byte-array command — the getter is a binary source and `<cmd> replace`
    /// a byte sink for the S110 byte-array-corruption check.
    ///
    /// Only commands actually loaded into this registry are returned, so the
    /// set is implicitly gated by the active dialect: a plain-Tcl registry
    /// (no iRules pack loaded) yields an empty map — the payload layouts
    /// are intersected with the active dialect.
    #[must_use]
    pub fn byte_array_payload_layouts(&self) -> HashMap<&'static str, BytePayloadSpec> {
        let mut out = HashMap::new();
        for specs in self.by_name.values() {
            for spec in specs {
                if let Some(layout) = spec.byte_array_payload {
                    out.insert(spec.name, layout);
                }
            }
        }
        out
    }

    /// Number of registered commands.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    /// Whether the registry is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

/// Resolved option-terminator profile for a command invocation.
///
/// Returned by [`CommandRegistry::resolve_option_terminator`].  Drives
/// the W304 ("missing option terminator") diagnostic.  Carries
/// borrowed references into the registry's static spec table; do
/// not retain across registry mutation.
#[derive(Debug, Clone, Copy)]
pub struct ResolvedTerminator {
    /// Index in the `args` slice where positional-argument scanning
    /// begins.  `0` for form-level matches; `1` for subcommand-scoped
    /// matches (the first arg is the subcommand keyword).
    pub scan_start: usize,
    /// Subcommand keyword that owns the `--` declaration, if the
    /// match was subcommand-scoped.  `None` for form-level matches.
    pub subcommand: Option<&'static str>,
    /// Borrowed slice of every option declared on the matched
    /// command (or subcommand).  Callers consult [`crate::hover::OptionSpec::takes_value`]
    /// on each entry to determine whether an option name consumes a
    /// following value argument — done at the call site to avoid the
    /// per-resolve `HashSet` allocation a precomputed name set would
    /// require.  Per-command counts are small; a linear scan is
    /// cheaper than a heap-allocated set on the analyser hot path.
    pub options: &'static [crate::hover::OptionSpec],
    /// Trailing words (after the command name) that are never scanned as
    /// option candidates — see [`crate::spec::CommandSpec::reserved_trailing_words`].
    /// `0` for every subcommand-scoped match (no subcommand currently
    /// needs the reservation) and for any form without one declared.
    pub reserved_trailing_words: usize,
}

impl ResolvedTerminator {
    /// Whether the command takes the terminator in the queried release:
    /// `vwait` takes options, and so `--`, only from Tcl 9.0.
    #[must_use]
    pub fn is_supported(&self, dialect: SurfaceQuery<'_>) -> bool {
        self.options
            .iter()
            .any(|option| option.name == "--" && option.supports_dialect(Some(dialect), None))
    }
}

/// One format-string word of a concrete call — the answer
/// [`CommandRegistry::format_string_args`] returns.
///
/// The two facts a consumer needs are deliberately separate: `kind` names the
/// mini-language (a `clock` field string and a `format` %-string share
/// neither syntax nor version gates), while `scan` says which *direction* it
/// is written in (`format` and `scan` share the `Sprintf` family but not its
/// conversion set — `%b` is 8.6+ in both, `%p` is a `format`-only Tcl 9
/// addition). Collapsing them would make a consumer guess one from the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FormatStringArg {
    /// 0-based index into the post-head argument list.
    pub index: usize,
    /// Which mini-language the word is written in.
    pub kind: crate::patterns::FormatType,
    /// The word is a **scan**-direction spec ([`ArgRole::ScanFormat`]) rather
    /// than a format-direction one ([`ArgRole::FormatString`]).
    pub scan: bool,
}

/// Which `TclOO` method-context keyword a command word is — the answer
/// [`CommandRegistry::method_dispatch_keyword`] returns.
///
/// The three variants are three different axes, deliberately not merged: a
/// consumer that wants "does the next word name a method" wants
/// [`Self::SelfDispatch`] alone, and one that wants "is this a call into the
/// method chain" wants `SelfDispatch | NextChain` but never
/// [`Self::Introspection`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MethodDispatchKind {
    /// `my` — dispatches a method on the current object; the following word
    /// is a method name on the enclosing class
    /// ([`Traits::TCLOO_SELF_DISPATCH`]).
    SelfDispatch,
    /// `next` / `nextto` — invokes the next implementation of the
    /// *currently executing* method along the receiver's method resolution
    /// order, so no word names a method. `nextto`'s first word names the
    /// *class* to resume from, marked [`ArgRole::Name`] on the spec
    /// ([`Traits::TCLOO_NEXT_CHAIN`]).
    NextChain,
    /// `self` — introspects the current invocation and dispatches nothing;
    /// its argument is a closed subcommand set, never a method name
    /// ([`Traits::TCLOO_INTROSPECTION`]).
    Introspection,
}

impl MethodDispatchKind {
    /// Whether the dispatched method runs one call level below the
    /// dispatching body, so its `upvar 1` / `uplevel 1` land in the
    /// dispatcher's frame.
    ///
    /// A `my` dispatch pushes a level like any command call. A `next` chain
    /// does not: the next method runs at the dispatcher's own level, `info
    /// level` reads the same in both, and `upvar 1` binds the dispatcher's
    /// *caller* (tclsh 8.6.18 and 9.0.4: `proc caller {} {[C new] m}` where
    /// `C.m` is `next; info exists x` and the next method is
    /// `upvar 1 x x; set x 1` reports `0`, and `caller` sees `x`). No level,
    /// relative or absolute, reaches the dispatcher's frame from there.
    #[must_use]
    pub const fn callee_level_one_is_dispatcher(self) -> bool {
        matches!(self, Self::SelfDispatch)
    }
}

/// Outcome of [`CommandRegistry::resolve_call`].
///
/// Carries borrowed references into the registry's spec table; the
/// resolved call describes the matched command spec, optionally a
/// matched subcommand and form, and the effective lowering / codegen
/// hook identifiers (form-level wins over subcommand-level wins
/// over command-level).
#[derive(Debug, Clone, Copy)]
pub struct ResolvedCall<'r> {
    /// The matched top-level command spec.
    pub spec: &'r CommandSpec,
    /// The matched subcommand, if the call has one.
    pub sub: Option<&'r SubCommand>,
    /// The matched form descriptor, if any.
    pub form: Option<&'r CommandForm>,
    /// Effective lowering hook identifier.
    pub lowering_hook: Option<LoweringHookId>,
    /// Effective codegen hook identifier.
    pub codegen_hook: Option<CodegenHookId>,
    /// Effective inline (value-position / catch-body) codegen hook
    /// identifier (subcommand-level wins over command-level).
    pub inline_codegen_hook: Option<InlineCodegenHookId>,
    /// Effective analyser handler-family hook identifier
    /// (subcommand-level wins over command-level).
    pub analyser_hook: Option<AnalyserHookId>,
}

/// Raw descriptor selection shared by the legacy and target-neutral
/// invocation-resolution facades.
#[derive(Debug, Clone, Copy)]
struct InvocationSelection<'r> {
    spec: &'r CommandSpec,
    sub: Option<&'r SubCommand>,
    form: Option<&'r CommandForm>,
}

impl ResolvedCall<'_> {
    /// Effective arity for this resolved call: the form arity if a
    /// form matched, otherwise the subcommand arity, otherwise the
    /// top-level [`CommandSpec`] arity.
    #[must_use]
    pub fn arity(&self) -> Arity {
        if let Some(f) = self.form {
            return f.arity;
        }
        if let Some(s) = self.sub {
            return s.arity;
        }
        self.spec.arity
    }

    /// Whether this call's word count is one the command takes. The arity
    /// describes the words after the leading options, so those and their
    /// values are not counted (`switch -- a a {…} default {…}`).
    ///
    /// `None` when the count is wrong as written but a word whose value is
    /// not known may itself be an option, which would make it right.
    fn admits_argument_count(
        &self,
        args: crate::invocation_words::InvocationArguments<'_>,
        argument_len: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<bool> {
        let accepts =
            |arity: Arity, count: usize| arity.accepts(u16::try_from(count).unwrap_or(u16::MAX));
        if self.sub.is_none()
            && let Some(resolve_arity) = self.spec.raw_arity_resolver()
        {
            let Some(point) = dialect else {
                return accepts(self.arity(), argument_len).then_some(true);
            };
            return Some(accepts(resolve_arity(args, point), argument_len));
        }
        let args = args.slice_from(usize::from(self.sub.is_some()));
        let (surface, prefix_matching, placement, option_word_cap) = self.sub.map_or(
            (
                self.spec.surface,
                self.spec.prefix_matching,
                self.spec.option_placement,
                None,
            ),
            |sub| {
                (
                    sub.surface.or(self.spec.surface),
                    sub.prefix_matching,
                    sub.option_placement,
                    sub.max_leading_option_words,
                )
            },
        );
        let options: Vec<&crate::hover::OptionSpec> = self
            .sub
            .map_or(self.spec.options, |sub| sub.options)
            .iter()
            .chain(self.form.map_or(&[][..], |form| form.options))
            .filter(|option| option.supports_dialect(dialect, surface))
            .collect();
        let words: Vec<&str> = (0..args.len())
            .map(|index| args.literal_at(index).unwrap_or_default())
            .collect();
        let reserved = match (self.sub, self.spec.case_list) {
            (None, Some(case)) => case.option_scan_reserved_trailing_words(
                &words,
                dialect,
                self.spec.reserved_trailing_words,
            ),
            (None, None) => self.spec.reserved_trailing_words,
            (Some(sub), _) => sub.reserved_trailing_words_at(dialect),
        };
        let scanned = &words[..words.len().saturating_sub(reserved)];
        let mut start = 0;
        let mut unread = false;
        while !options.is_empty() && start < scanned.len() {
            if args.literal_at(start).is_none() {
                unread = args.get(start)
                    != Some(crate::invocation_words::InvocationWord::DynamicNonOption);
                break;
            }
            let Some(option) = crate::patterns::resolve_available_option_prefix_with(
                &options,
                scanned[start],
                prefix_matching,
            ) else {
                break;
            };
            start += 1 + option.value_word_count(&words, start);
            if option.name == "--" {
                break;
            }
        }
        let start = option_word_cap.map_or(start, |cap| start.min(usize::from(cap)));
        // A form is chosen by the words as written.
        if accepts(self.arity(), args.len().saturating_sub(start))
            || self
                .form
                .is_some_and(|form| accepts(form.arity, args.len()))
        {
            return Some(true);
        }
        let later_options =
            placement == crate::spec::OptionPlacement::Anywhere && !options.is_empty();
        (!unread && !later_options).then_some(false)
    }

    /// Effective [`VarWriteTyping`] for this resolved call: the matched
    /// subcommand's when one matched (`binary scan` destructures where the
    /// bare `binary` does not), otherwise the top-level [`CommandSpec`]'s.
    ///
    /// The compiler's type-inference pass consults this to type the
    /// variables a command writes as a side effect, rather than assuming
    /// they receive the command's return value.
    #[must_use]
    pub fn var_write_typing(&self) -> VarWriteTyping {
        self.sub
            .map_or(self.spec.var_write_typing, |s| s.var_write_typing)
    }

    /// The result↔element-structure fact for this call — the subcommand's
    /// when one matched, else the command's. See
    /// [`crate::types::ReturnElements`].
    #[must_use]
    pub fn return_elements(&self) -> Option<crate::types::ReturnElements> {
        self.sub
            .map_or(self.spec.return_elements, |s| s.return_elements)
    }

    /// The in-place element evolution of the written variable for this call —
    /// the subcommand's when one matched, else the command's. See
    /// [`crate::types::VarElementsEffect`].
    #[must_use]
    pub fn var_elements_effect(&self) -> Option<crate::types::VarElementsEffect> {
        self.sub
            .map_or(self.spec.var_elements_effect, |s| s.var_elements_effect)
    }

    /// The clause plan of this call: the matched subcommand's grammar walked
    /// over the words after the subcommand word, else the command's over
    /// `args`, in the post-head coordinates of `args` — the plan
    /// [`CommandRegistry::clause_plan`] answers for the same descriptors.
    /// `args` are source spellings (a braced `{-}` is the fall-through
    /// marker). `None` when neither declares a grammar or it is unavailable
    /// at `dialect`.
    #[must_use]
    pub fn clause_plan(
        &self,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<crate::ClausePlan> {
        match self.sub {
            Some(sub) => sub
                .clause_plan(args.get(1..).unwrap_or_default(), dialect)
                .map(|plan| plan.offset_by(1)),
            None => self.spec.clause_plan(args, dialect),
        }
    }
}

/// Select the [`CommandForm`] whose arity, dialect, and optional literal
/// argument-prefix selector match the invocation.
///
/// **No lifecycle filter, because there is nothing to filter on.**
/// [`CommandForm`] — the *semantic* form, which routes lowering / codegen
/// hooks and per-form descriptors — carries no [`crate::lifecycle::Lifecycle`]
/// field; only its documentation counterpart [`crate::hover::FormSpec`] does,
/// and that is what [`CommandSpec::primary_synopsis`] and
/// [`CommandSpec::optional_trailing_arg_names`] gate. If a semantic form ever
/// gains a lifecycle, this is where the same `package_version: Option<&str>`
/// parameter belongs — every caller here already threads a `dialect` through
/// and could thread a floor beside it.
fn pick_form<'r>(
    forms: &'r [CommandForm],
    arguments: InvocationArguments<'_>,
    argument_offset: usize,
    dialect: Option<SurfaceQuery<'_>>,
) -> Option<&'r CommandForm> {
    let argument_count = arguments.exact_argv_len()?.checked_sub(argument_offset)?;
    let n = u16::try_from(argument_count).unwrap_or(u16::MAX);
    let admits_dialect = |form: &CommandForm| !matches!(form.surface, Some(d) if dialect.is_some() && !surface_admits(d, dialect.as_ref()));
    // Resolve each selector word as its own Tcl keyword table. This matters
    // for nested operations: `tag c ...` is ambiguous between `cell` and
    // `configure` before a later word can be inspected, while `tag cell h`
    // first resolves `cell` exactly and then uniquely prefixes `has`.
    //
    // Keep walking after a selector completes: a sibling may extend it
    // (`tag` beside `tag bind`), and the longest statically matched selector
    // wins. A dynamic word while such an extension remains viable abstains;
    // it may turn out to be the longer selector at runtime.
    let mut active: Vec<&CommandForm> = forms
        .iter()
        .filter(|form| admits_dialect(form) && form.literal_argument_prefix.is_some())
        .collect();
    let mut selected = None;
    for selector_index in 0..argument_count {
        active.retain(|form| {
            form.literal_argument_prefix
                .is_some_and(|selector| selector.words.len() > selector_index)
        });
        if active.is_empty() {
            break;
        }
        let spelling = arguments.literal_at(argument_offset + selector_index)?;
        let mut has_exact_word = false;
        let mut abbreviated_word = None;
        let mut abbreviated_ambiguous = false;

        for form in &active {
            let selector = form
                .literal_argument_prefix
                .expect("active forms have literal selectors");
            let canonical = selector.words[selector_index];
            if spelling == canonical {
                has_exact_word = true;
            } else if selector.prefix_matching.accepts_prefixes()
                && !spelling.is_empty()
                && canonical.starts_with(spelling)
            {
                if abbreviated_word.is_some_and(|word| word != canonical) {
                    abbreviated_ambiguous = true;
                } else {
                    abbreviated_word = Some(canonical);
                }
            }
        }

        let canonical = if has_exact_word {
            spelling
        } else if abbreviated_ambiguous {
            return None;
        } else if let Some(abbreviated) = abbreviated_word {
            abbreviated
        } else {
            break;
        };
        active.retain(|form| {
            let selector = form
                .literal_argument_prefix
                .expect("active forms have literal selectors");
            selector.words[selector_index] == canonical
                && (spelling == canonical || selector.prefix_matching.accepts_prefixes())
        });
        if let Some(form) = active.iter().copied().find(|form| {
            form.arity.accepts(n)
                && form
                    .literal_argument_prefix
                    .is_some_and(|selector| selector.words.len() == selector_index + 1)
        }) {
            selected = Some(form);
        }
    }
    if selected.is_some() {
        return selected;
    }

    let selector_overlaps_arity = forms.iter().any(|form| {
        admits_dialect(form) && form.arity.accepts(n) && form.literal_argument_prefix.is_some()
    });
    if selector_overlaps_arity {
        return None;
    }
    forms.iter().find(|form| {
        admits_dialect(form) && form.arity.accepts(n) && form.literal_argument_prefix.is_none()
    })
}

/// Resolve a subcommand for the common semantic path.
///
/// The registry's keyword table determines prefix legality.  The legacy
/// [`ResolvedCall`] path intentionally remains exact-only because its callers
/// preserve historical hook-routing behaviour.
fn resolve_semantic_subcommand<'r, 'w>(
    spec: &'r CommandSpec,
    arguments: InvocationArguments<'w>,
    dialect: Option<SurfaceQuery<'_>>,
) -> (SubcommandResolution<'w>, Option<&'r SubCommand>) {
    if spec.subcommands.is_empty() || arguments.is_empty() {
        return (SubcommandResolution::NotApplicable, None);
    }

    let Some(spelling) = arguments.literal_at(0) else {
        let word_kind = arguments.get(0).map_or(
            crate::InvocationWordKind::Opaque,
            crate::InvocationWord::kind,
        );
        return (SubcommandResolution::Indeterminate { word_kind }, None);
    };
    let matched = spec.resolve_subcommand_word(spelling, dialect, None, None);
    match matched {
        crate::abbrev::KeywordMatch::Unique(canonical_name) => {
            // `resolve_subcommand_word` builds its table from `spec` itself,
            // so its canonical result is necessarily one of these entries.
            let sub = spec
                .subcommand(canonical_name)
                .expect("registry subcommand table and descriptor slice agree");
            let resolved = ResolvedSubcommand {
                spelling,
                canonical_name: sub.name,
            };
            let outcome = if spelling == sub.name {
                SubcommandResolution::Exact(resolved)
            } else {
                SubcommandResolution::UniquePrefix(resolved)
            };
            (outcome, Some(sub))
        }
        crate::abbrev::KeywordMatch::Ambiguous(_) => {
            (SubcommandResolution::Ambiguous { spelling }, None)
        }
        crate::abbrev::KeywordMatch::Unknown => (SubcommandResolution::Unknown { spelling }, None),
    }
}

impl std::fmt::Debug for CommandRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandRegistry")
            .field("commands", &self.by_name.len())
            .field("overlay_specs", &self.overlay_specs.len())
            .field("loaded_layers", &self.loaded_layers)
            .field("profile", &self.profile.map(|p| p.name))
            .field("ambient_packages", &self.ambient_packages)
            .field("own_packages", &self.own_packages)
            .field("special_vars", &self.special_vars)
            .field(
                "document_grammar",
                &self.document_grammar.map(|g| g.members.len()),
            )
            .field(
                "effective_semantics_cached",
                &self.effective_semantics.get().is_some(),
            )
            .field(
                "construction_specs_cached",
                &self.construction_specs.get().is_some(),
            )
            .field(
                "object_surface_specs_cached",
                &self.object_surface_specs.get().is_some(),
            )
            .field(
                "rebinding_commands_cached",
                &self.rebinding_commands.get().is_some(),
            )
            .field(
                "variable_tracers_cached",
                &self.variable_tracers.get().is_some(),
            )
            .field("availability_windows", &self.availability_windows)
            .field("overlay", &self.overlay)
            .field("pack_origins", &self.pack_origins.len())
            .field("reference_texts", &self.reference_texts.len())
            .field("generation", &self.generation)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::{CommandRegistry, MethodDispatchKind};
    use crate::ArgRole;
    use crate::forms::LiteralArgumentPrefix;
    use crate::spec::ArgRoleResolver;
    use std::collections::BTreeSet;
    use std::sync::Arc;
    use tcl_dialect::model::SpecProvider;
    use tcl_dialect::model::{Family, SpecSurface, SurfaceLayer, SurfaceQuery};
    use tcl_dialect::surface;

    fn body_backed(name: &'static str, backing: crate::RuntimeBacking) -> crate::CommandSpec {
        crate::CommandSpec {
            name,
            runtime_backing: backing,
            ..crate::CommandSpec::DEFAULT
        }
    }

    fn text_backing(text: &'static str) -> crate::RuntimeBacking {
        crate::RuntimeBacking::pack_text(text)
    }

    fn origin() -> crate::pack_origin::PackOrigin {
        crate::pack_origin::PackOrigin {
            pack: "vendor".to_owned(),
            content_hash: 7,
            vocabulary_version: "2".to_owned(),
        }
    }

    /// The reference bodies a registry offers are the specs a pack installed,
    /// whose backing is a Tcl body this registry holds the text of, and which
    /// are still the answer for their name: the text a `PackText` carries or a
    /// `PackageSource` resolved to at load, never an embedder's own spec, a
    /// backing of another kind, a `PackageSource` nobody read, or a spec a later
    /// insertion shadowed.
    #[test]
    fn a_registry_offers_the_live_pack_installed_bodies_it_holds_text_for() {
        let installed = |registry: &mut CommandRegistry, spec: crate::CommandSpec| {
            let spec: &'static crate::CommandSpec = Box::leak(Box::new(spec));
            registry.insert_static(spec);
            registry.insert_pack_origin(spec, origin());
            spec
        };
        let mut registry = CommandRegistry::build_default();
        let in_text = installed(
            &mut registry,
            body_backed("vendor::text", text_backing("proc vendor::text {} {}")),
        );
        let from_file = installed(
            &mut registry,
            body_backed(
                "vendor::file",
                crate::RuntimeBacking::package_source("lib.tcl"),
            ),
        );
        registry.insert_reference_text(from_file, Arc::from("proc vendor::file {} {}"));
        // Not offered: nobody read the file; the host owns the command; the
        // embedder inserted it; and a later spec shadowed it.
        installed(
            &mut registry,
            body_backed(
                "vendor::unread",
                crate::RuntimeBacking::package_source("absent.tcl"),
            ),
        );
        installed(
            &mut registry,
            body_backed("vendor::native", crate::RuntimeBacking::HostNative),
        );
        registry.insert(body_backed(
            "embedder::text",
            text_backing("proc embedder::text {} {}"),
        ));
        installed(
            &mut registry,
            body_backed(
                "vendor::shadowed",
                text_backing("proc vendor::shadowed {} {}"),
            ),
        );
        registry.insert(body_backed(
            "vendor::shadowed",
            crate::RuntimeBacking::HostNative,
        ));

        let offered: Vec<(&str, &str)> = registry
            .reference_bodies()
            .map(|(spec, text)| (spec.name, text))
            .collect();
        assert_eq!(
            offered,
            vec![
                ("vendor::text", "proc vendor::text {} {}"),
                ("vendor::file", "proc vendor::file {} {}"),
            ]
        );
        assert_eq!(
            registry.reference_body(in_text),
            Some("proc vendor::text {} {}")
        );
        assert_eq!(
            registry.reference_body(from_file),
            Some("proc vendor::file {} {}")
        );
        // A projection for a profile carries the text with the spec.
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        assert_eq!(
            registry
                .project_for_profile(profile)
                .reference_bodies()
                .count(),
            2
        );
    }

    /// Tcl 9.0.4: inside a method the bare words resolve to the receiving
    /// object's `my` command or the `::oo::Helpers` namespace path, while every
    /// global `::keyword` spelling is absent. Generic registry lookup must not
    /// turn those contextual bare specs into nonexistent global commands.
    #[test]
    fn rooted_contextual_commands_do_not_fall_back_to_bare_specs() {
        let registry = crate::model::ingress::static_context_for("tcl9.0").commands();
        for (head, expected) in [
            ("my", MethodDispatchKind::SelfDispatch),
            ("next", MethodDispatchKind::NextChain),
            ("nextto", MethodDispatchKind::NextChain),
            ("self", MethodDispatchKind::Introspection),
        ] {
            assert_eq!(registry.method_dispatch_keyword(head), Some(expected));
            assert_eq!(
                registry.method_dispatch_keyword(&format!("::{head}")),
                None,
                "tclsh9.0.4 has no global ::{head} command"
            );
        }
        for qualified in [
            "oo::Helpers::next",
            "::oo::Helpers::next",
            "oo::Helpers::nextto",
            "::oo::Helpers::nextto",
            "oo::Helpers::self",
            "::oo::Helpers::self",
        ] {
            assert_eq!(registry.method_dispatch_keyword(qualified), None);
        }

        assert!(registry.is_self_receiver_call("self", None));
        assert!(registry.is_self_receiver_call("self", Some("object")));
        assert!(!registry.is_self_receiver_call("::self", None));
        assert!(!registry.is_self_receiver_call("::self", Some("object")));
        for qualified in ["oo::Helpers::self", "::oo::Helpers::self"] {
            assert!(
                registry.is_self_receiver_call(qualified, None),
                "no-argument {qualified} is the real qualified helper command"
            );
            assert!(
                registry.is_self_receiver_call(qualified, Some("object")),
                "{qualified} is the real qualified helper command"
            );
        }

        for head in [
            "callback",
            "classvariable",
            "link",
            "my",
            "mymethod",
            "next",
            "nextto",
            "self",
        ] {
            let rooted = format!("::{head}");
            assert!(registry.get(head).is_some(), "bare {head}");
            assert!(registry.get(&rooted).is_none(), "rooted {head}");
            assert!(
                registry
                    .get_for_surface(&rooted, registry.own_surface_query())
                    .is_none(),
                "profiled rooted {head}"
            );
            assert!(!registry.has_command_in_this_dialect(&rooted), "{rooted}");
            assert_eq!(
                registry.known_in_any_dialect(&rooted),
                head == "next",
                "only BPF-Tcl independently declares a non-contextual global {rooted}"
            );
            assert!(!registry.declares_command_at(&rooted), "{rooted}");
            assert!(
                !registry.resolves_only_in_method_context(&rooted),
                "{rooted}"
            );
            assert!(!registry.requires_oo_method_frame(&rooted), "{rooted}");
        }
        assert!(!registry.binds_method_alias("::link"));

        for (rooted, canonical) in [
            ("::set", "set"),
            ("::oo::Helpers::self", "oo::Helpers::self"),
        ] {
            assert_eq!(registry.get(rooted).map(|spec| spec.name), Some(canonical));
            assert!(registry.has_command_in_this_dialect(rooted), "{rooted}");
            assert!(registry.known_in_any_dialect(rooted), "{rooted}");
            assert!(registry.declares_command_at(rooted), "{rooted}");
        }
    }

    /// Dynamic-role capability declarations are a closed, conservative
    /// registry contract.  Source-aware callers cannot run a resolver after
    /// expansion, so every emitted role must be declared here instead of
    /// assuming a particular command's fallback shape.
    /// Every shipped surface, not just the always-loaded Tcl, stdlib, tcllib,
    /// Itcl, and Tk catalogue.  Resolver capability metadata is equally
    /// load-bearing for optional dialect/package overlays.
    fn registry_with_every_resolver_surface() -> CommandRegistry {
        let mut registry = CommandRegistry::build_default();
        for layer in [
            SurfaceLayer::Package("bpf"),
            SurfaceLayer::Core(Family::F5Irules, ""),
            SurfaceLayer::Package("iapps"),
            SurfaceLayer::Package("tmsh"),
            SurfaceLayer::Package("expect"),
            SurfaceLayer::Package("spectcl"),
        ] {
            registry.load_surface(layer);
        }
        registry
    }

    #[test]
    fn dynamic_role_capabilities_cover_every_resolver_and_representative_output() {
        let registry = registry_with_every_resolver_surface();
        let mut resolver_count = 0;
        for specs in registry.by_name.values() {
            for spec in specs {
                if spec.arg_role_resolver.is_some() {
                    resolver_count += 1;
                    assert!(
                        !spec.arg_role_resolver_roles.is_empty(),
                        "{} has a dynamic role resolver without its closed capability set",
                        spec.name
                    );
                }
                for sub in spec.subcommands {
                    if sub.arg_role_resolver.is_some() {
                        resolver_count += 1;
                        assert!(
                            !sub.arg_role_resolver_roles.is_empty(),
                            "{} {} has a dynamic role resolver without its closed capability set",
                            spec.name,
                            sub.name
                        );
                    }
                }
            }
        }
        assert!(
            resolver_count >= 52,
            "the resolver catalogue unexpectedly shrank"
        );

        let assert_outputs_are_declared =
            |resolver: ArgRoleResolver, declared: &[ArgRole], args: &[&str]| {
                for (_, role) in resolver(args) {
                    assert!(
                        declared.contains(&role),
                        "resolver emitted {role:?} for {args:?}, outside {declared:?}"
                    );
                }
            };
        let command = |name: &str| registry.get(name).expect("registered command");
        let subcommand = |command_name: &str, sub_name: &str| {
            command(command_name)
                .subcommands
                .iter()
                .find(|sub| sub.name == sub_name)
                .expect("registered subcommand")
        };
        let check_command = |name: &str, args: &[&str]| {
            let spec = command(name);
            assert_outputs_are_declared(
                spec.arg_role_resolver.expect("dynamic role resolver"),
                spec.arg_role_resolver_roles,
                args,
            );
        };
        let check_subcommand = |command_name: &str, sub_name: &str, args: &[&str]| {
            let sub = subcommand(command_name, sub_name);
            assert_outputs_are_declared(
                sub.arg_role_resolver.expect("dynamic role resolver"),
                sub.arg_role_resolver_roles,
                args,
            );
        };

        // Representative resolver families, including the multi-role and
        // discriminator-dependent rows most likely to drift.
        check_command("set", &["name"]);
        check_command("set", &["name", "value"]);
        check_command("regexp", &["pattern", "text", "whole", "capture"]);
        check_command("regsub", &["pattern", "text", "replacement", "out"]);
        // A clause grammar took the retired `if` / `try` resolvers' place; its
        // walk's flat roles stay inside the same closed capability set.
        let check_grammar = |name: &str, args: &[&str]| {
            let spec = command(name);
            let plan = spec.clause_plan(args, None).expect("a clause grammar");
            for (_, role) in plan.roles {
                assert!(
                    spec.arg_role_resolver_roles.contains(&role)
                        || spec.arg_roles.iter().any(|(_, found)| *found == role),
                    "{name}'s grammar emitted {role:?} for {args:?}, outside its declared roles"
                );
            }
        };
        check_grammar("if", &["expr", "then", "body", "else", "fallback"]);
        check_grammar("try", &["body", "on", "0", "result", "handler"]);
        check_subcommand("binary", "scan", &["bytes", "a*", "out"]);
        check_subcommand("dict", "update", &["d", "key", "local", "body"]);
        check_subcommand("namespace", "which", &["-variable", "name"]);
        check_subcommand("namespace", "which", &["-command", "name"]);
        check_subcommand("trace", "add", &["variable", "name", "write", "callback"]);
    }

    /// A clause grammar's flat roles are part of `may_have_arg_role`'s answer,
    /// so every role a grammar can assign is one its spec already declares —
    /// in the resolver's closed set (the set a grammar that replaced a
    /// resolver keeps) or in the static table. Otherwise an expansion-blocked
    /// call would abstain differently from a literal one.
    #[test]
    fn clause_grammar_roles_are_declared_capabilities() {
        let registry = registry_with_every_resolver_surface();
        let mut grammars = 0;
        let declared = |roles: &[ArgRole], table: &[(u8, ArgRole)], role: ArgRole| {
            roles.contains(&role) || table.iter().any(|(_, found)| *found == role)
        };
        for specs in registry.by_name.values() {
            for spec in specs {
                let owners = std::iter::once((
                    spec.name.to_owned(),
                    spec.clause_grammar,
                    spec.arg_role_resolver_roles,
                    spec.arg_roles,
                ))
                .chain(spec.subcommands.iter().map(|sub| {
                    (
                        format!("{} {}", spec.name, sub.name),
                        sub.clause_grammar,
                        sub.arg_role_resolver_roles,
                        sub.arg_roles,
                    )
                }));
                for (owner, grammar, roles, table) in owners {
                    let Some(grammar) = grammar else { continue };
                    grammars += 1;
                    for &role in ArgRole::ALL {
                        assert!(
                            !grammar.may_assign(role) || declared(roles, table, role),
                            "{owner}'s clause grammar can assign {role:?}, which it does not declare"
                        );
                    }
                }
            }
        }
        assert!(
            grammars >= 11,
            "the clause-grammar catalogue unexpectedly shrank"
        );
    }

    /// The representative rows in the sibling test are hand-picked, so a
    /// resolver nobody thought to list stays unchecked — `control::do` emitted
    /// `ArgRole::Expr` without declaring it for exactly that reason (#2068).
    /// Sweep every resolver instead: feed each one the literals its own spec
    /// knows about (option names, `arg_values` words, sibling subcommand
    /// names), at every position of every arity up to the widest form a
    /// resolver in this tree inspects, and require the closed capability set
    /// to cover the result.
    #[test]
    fn dynamic_role_capabilities_cover_every_resolver_argument_shape() {
        let registry = registry_with_every_resolver_surface();
        let mut swept = 0;
        for specs in registry.by_name.values() {
            for spec in specs {
                if let Some(resolver) = spec.arg_role_resolver {
                    swept += 1;
                    sweep_resolver(
                        resolver,
                        spec.arg_role_resolver_roles,
                        &resolver_literals(spec, None),
                        spec.name,
                    );
                }
                for sub in spec.subcommands {
                    if let Some(resolver) = sub.arg_role_resolver {
                        swept += 1;
                        sweep_resolver(
                            resolver,
                            sub.arg_role_resolver_roles,
                            &resolver_literals(spec, Some(sub)),
                            &format!("{} {}", spec.name, sub.name),
                        );
                    }
                }
            }
        }
        // The same floor the capability test asserts, so the two stay in
        // step: a resolver added without a capability set fails there, and
        // one whose emitted roles drift fails here.
        assert!(swept >= 52, "the resolver catalogue unexpectedly shrank");
    }

    /// The literal words a resolver is plausibly handed: the option names and
    /// `arg_values` of the spec it belongs to, plus its sibling subcommand
    /// names, which discriminator-dependent resolvers (`trace add`,
    /// `namespace which`) branch on.  Deduplicated and bounded so the sweep
    /// stays a fast unit test.
    fn resolver_literals(
        spec: &'static crate::CommandSpec,
        sub: Option<&'static crate::spec::SubCommand>,
    ) -> Vec<&'static str> {
        let mut out: BTreeSet<&'static str> = BTreeSet::new();
        let collect = |options: &'static [crate::hover::OptionSpec],
                       arg_values: &'static [(u8, &'static [crate::hover::ArgValue])],
                       out: &mut BTreeSet<&'static str>| {
            for option in options {
                out.insert(option.name);
            }
            for (_, values) in arg_values {
                for value in *values {
                    out.insert(value.value);
                }
            }
        };
        collect(spec.options, spec.arg_values, &mut out);
        if let Some(sub) = sub {
            collect(sub.options, sub.arg_values, &mut out);
        }
        for sibling in spec.subcommands {
            out.insert(sibling.name);
        }
        // A bare word and a lone dash stand in for "some value" and "an
        // option-shaped word the table does not know".
        out.insert("x");
        out.insert("-");
        out.into_iter().take(48).collect()
    }

    /// Call `resolver` with every one-literal substitution into an
    /// all-placeholder argument vector, for each arity up to `MAX_WORDS`, and
    /// assert each emitted role is declared.
    fn sweep_resolver(
        resolver: ArgRoleResolver,
        declared: &[ArgRole],
        literals: &[&'static str],
        label: &str,
    ) {
        // The widest form any resolver in this tree inspects is `trace add
        // variable name ops callback` plus a trailing word; six covers it
        // with room to spare, and a resolver that only reads a prefix is
        // exercised by the shorter arities in the same loop.
        const MAX_WORDS: usize = 6;
        let check = |args: &[&str]| {
            for (_, role) in resolver(args) {
                assert!(
                    declared.contains(&role),
                    "`{label}`'s resolver emitted {role:?} for {args:?}, outside its declared {declared:?}"
                );
            }
        };
        for len in 0..=MAX_WORDS {
            let base = vec!["x"; len];
            check(&base);
            for position in 0..len {
                for literal in literals {
                    let mut args = base.clone();
                    args[position] = literal;
                    check(&args);
                }
            }
        }
    }

    // Cross-language RPC roles.

    /// The remote-method relation is registry data on the iRules surface, so
    /// it exists there and nowhere else. A consumer asking the registry —
    /// rather than naming `ILX::call` — is what makes the dialect gate
    /// automatic.
    #[test]
    fn remote_method_commands_are_an_irules_only_surface() {
        let plain = CommandRegistry::build_default();
        assert!(
            plain.remote_method_commands().is_empty(),
            "stock Tcl has no cross-language RPC commands"
        );
        assert!(plain.remote_method("ILX::call").is_none());

        let mut irules = CommandRegistry::build_default();
        irules.load_irules();
        assert_eq!(
            irules.remote_method_commands(),
            vec!["ILX::call", "ILX::init", "ILX::notify"]
        );
        // The explicitly-global spelling is the same command.
        assert!(irules.remote_method("::ILX::call").is_some());
        assert!(
            irules
                .remote_method("ILX::init")
                .is_some_and(|role| role.opens_handle().is_some())
        );
        assert!(
            irules
                .remote_method("ILX::notify")
                .is_some_and(|role| role.calls_method().is_some())
        );
    }

    // Ambient packages.

    /// Two packs naming the same package are two claims that the runtime
    /// provides at least that version. The strongest claim is the one that
    /// holds, so the floor is the greatest — never the last declared, which
    /// would make the answer depend on pack load order.
    #[test]
    fn the_highest_declared_ambient_version_is_the_floor() {
        let mut registry = CommandRegistry::build_default();
        assert_eq!(
            registry.ambient_package_floor("Tk"),
            None,
            "a compiled-in registry declares none"
        );

        registry.insert_ambient_package("Tk", "8.6");
        registry.insert_ambient_package("Tk", "8.5");
        registry.insert_ambient_package("Itcl", "4.0");
        assert_eq!(registry.ambient_package_floor("Tk"), Some("8.6"));
        assert_eq!(registry.ambient_package_floor("Itcl"), Some("4.0"));
        assert_eq!(registry.ambient_package_floor("Expect"), None);

        // Order-independent: declaring the higher one last changes nothing.
        let mut reversed = CommandRegistry::build_default();
        reversed.insert_ambient_package("Tk", "8.5");
        reversed.insert_ambient_package("Tk", "8.6");
        assert_eq!(reversed.ambient_package_floor("Tk"), Some("8.6"));
    }

    // The complement of `arg_indices_for_role`: what the *next* words would
    // mean, which is the question a splice-a-trailing-argument quick fix asks.

    #[test]
    fn unfilled_trailing_roles_reports_the_optional_capture_variables() {
        let reg = crate::model::ingress::static_context_for("tcl8.6").commands();
        // `catch {body}` leaves both `VarWrite` slots open.
        assert_eq!(
            reg.unfilled_trailing_roles("catch", &["{body}"]),
            vec![(1, ArgRole::VarWrite), (2, ArgRole::VarWrite)]
        );
        // One supplied leaves one.
        assert_eq!(
            reg.unfilled_trailing_roles("catch", &["{body}", "res"]),
            vec![(2, ArgRole::VarWrite)]
        );
        // Fully supplied leaves none.
        assert!(
            reg.unfilled_trailing_roles("catch", &["{body}", "res", "opts"])
                .is_empty()
        );
    }

    #[test]
    fn unfilled_trailing_roles_stops_at_the_arity_ceiling() {
        let reg = CommandRegistry::build_default();
        // Every position past `catch`'s maximum of three is absent, however
        // many are asked for.
        let roles = reg.unfilled_trailing_roles("catch", &["{body}"]);
        assert!(roles.iter().all(|(index, _)| *index < 3), "{roles:?}");
    }

    #[test]
    fn unfilled_trailing_roles_is_empty_for_an_unknown_command() {
        let reg = CommandRegistry::build_default();
        assert!(
            reg.unfilled_trailing_roles("no_such_command", &[])
                .is_empty()
        );
    }

    #[test]
    fn unfilled_trailing_roles_stops_at_an_undeclared_position() {
        let reg = CommandRegistry::build_default();
        // `puts` declares no trailing role a caller could fill with a
        // *known* meaning, so nothing is offered rather than an unbounded
        // run of `Value` slots.
        assert!(reg.unfilled_trailing_roles("puts", &["hello"]).is_empty());
    }

    /// `SAFE_INTERP_HIDDEN` and `TRANSFERS_CONTROL` were the same bit.
    ///
    /// Both were spelled `1 << 61`, so the 65th trait silently aliased the
    /// 61st. Because `FRAME_SENSITIVE_TRAITS` unions in `TRANSFERS_CONTROL`,
    /// every safe-interp-hidden command — `file`, `source`, `encoding`,
    /// `open`, … — read as frame-sensitive and had the inline-proc code
    /// action suppressed, while `break`/`continue`/`yield`/`yieldto`/
    /// `tailcall` read as safe-interp-hidden.
    ///
    /// The two are now separate enum variants, so the aliasing is
    /// unrepresentable rather than merely fixed. This pins the *behaviour*
    /// that was wrong, which a type-level guarantee alone does not cover.
    #[test]
    fn safe_interp_hidden_is_not_control_transfer() {
        let reg = CommandRegistry::build_default();
        assert_ne!(Traits::TRANSFERS_CONTROL, Traits::SAFE_INTERP_HIDDEN);

        for name in ["break", "continue", "yield", "yieldto", "tailcall"] {
            let spec = reg.get(name).expect("control-transfer command");
            assert!(
                spec.traits.contains(Traits::TRANSFERS_CONTROL),
                "{name} must transfer control"
            );
            assert!(
                !spec.traits.contains(Traits::SAFE_INTERP_HIDDEN),
                "{name} is not hidden in a safe interpreter"
            );
            assert!(reg.is_frame_sensitive(name), "{name} is frame-sensitive");
        }

        // Safe-hidden commands carrying no *other* frame-sensitive trait.
        // These are the ones the alias was wrongly marking: each had the
        // inline-proc code action suppressed on it.
        for name in [
            "file", "encoding", "open", "socket", "exec", "cd", "pwd", "glob", "load", "unload",
        ] {
            let spec = reg.get(name).expect("safe-hidden command");
            assert!(
                spec.traits.contains(Traits::SAFE_INTERP_HIDDEN),
                "{name} is hidden in a safe interpreter"
            );
            assert!(
                !spec.traits.contains(Traits::TRANSFERS_CONTROL),
                "{name} does not transfer control"
            );
            assert!(
                !reg.is_frame_sensitive(name),
                "{name} must not be frame-sensitive — the alias suppressed the \
                 inline-proc code action on it"
            );
        }

        // The correction must not swing too far: `source` and `exit` are
        // frame-sensitive on their own merits (a barrier and a block
        // terminator respectively), and stay so.
        for name in ["source", "exit"] {
            assert!(
                reg.is_frame_sensitive(name),
                "{name} is frame-sensitive independently of the trait alias"
            );
        }
    }

    use super::*;

    #[test]
    fn a_command_added_later_is_among_the_variable_tracers() {
        const SUBCOMMANDS: &[crate::SubCommand] = &[crate::SubCommand {
            name: "watch",
            traits: Traits::ESTABLISHES_VARIABLE_TRACE,
            ..crate::SubCommand::DEFAULT
        }];
        let names = |reg: &CommandRegistry| -> Vec<&'static str> {
            reg.variable_tracers()
                .iter()
                .map(|spec| spec.name)
                .collect()
        };
        let mut reg = CommandRegistry::build_default();
        assert_eq!(names(&reg), ["trace"]);
        reg.insert(CommandSpec {
            name: "observer",
            subcommands: SUBCOMMANDS,
            ..CommandSpec::DEFAULT
        });
        let mut found = names(&reg);
        found.sort_unstable();
        assert_eq!(found, ["observer", "trace"]);
    }

    #[test]
    fn get_for_dialect_picks_the_most_specific_visible_spec() {
        // §5.3/D6 — the single selection rule. Three specs of one name,
        // registered deliberately most-specific-FIRST so the old
        // last-match rule would pick the catch-all:
        //   1. a TCL86-scoped spec (tightest),
        //   2. a wider TCL86|TCL90 spec,
        //   3. a catch-all (`surface: None`).
        let mut reg = CommandRegistry::build_default();
        reg.insert(CommandSpec {
            name: "d6_probe",
            surface: Some(SpecSurface::TCL86),
            ..CommandSpec::DEFAULT
        });
        reg.insert(CommandSpec {
            name: "d6_probe",
            surface: Some(surface![SpecSurface::core_in(
                Family::Tcl,
                &[("8.6", Some("9.1"))]
            )]),
            ..CommandSpec::DEFAULT
        });
        reg.insert(CommandSpec {
            name: "d6_probe",
            surface: None,
            ..CommandSpec::DEFAULT
        });

        // Scoped beats catch-all, tighter beats wider — even though the
        // catch-all was registered last.
        let under_86 =
            reg.get_for_surface("d6_probe", Some(SurfaceQuery::core(Family::Tcl, "8.6")));
        assert_eq!(under_86.and_then(|s| s.surface), Some(SpecSurface::TCL86));
        // Under 9.0 the tightest visible spec is the two-bit one.
        let under_90 =
            reg.get_for_surface("d6_probe", Some(SurfaceQuery::core(Family::Tcl, "9.0")));
        assert_eq!(
            under_90.and_then(|s| s.surface),
            Some(surface![SpecSurface::core_in(
                Family::Tcl,
                &[("8.6", Some("9.1"))]
            )])
        );
        // Where no scoped spec is visible, the catch-all still resolves.
        let under_84 =
            reg.get_for_surface("d6_probe", Some(SurfaceQuery::core(Family::Tcl, "8.4")));
        assert!(under_84.is_some_and(|s| s.surface.is_none()));
    }

    #[test]
    fn get_for_dialect_breaks_specificity_ties_by_last_registration() {
        // Curated pack overrides re-register a name at the same scope; the
        // later registration must keep winning (the old `.rev()` guarantee,
        // preserved as the D6 tie-break).
        let mut reg = CommandRegistry::build_default();
        reg.insert(CommandSpec {
            name: "d6_tie",
            surface: Some(SpecSurface::TCL86),
            arity: Arity::exact(1), // base data
            ..CommandSpec::DEFAULT
        });
        reg.insert(CommandSpec {
            name: "d6_tie",
            surface: Some(SpecSurface::TCL86),
            arity: Arity::exact(2), // curated override
            ..CommandSpec::DEFAULT
        });
        let won = reg
            .get_for_surface("d6_tie", Some(SurfaceQuery::core(Family::Tcl, "8.6")))
            .expect("d6_tie resolves");
        assert_eq!(won.arity, Arity::exact(2), "later registration wins ties");
    }

    fn reference_best_visible(
        registry: &CommandRegistry,
        specs: &[&'static CommandSpec],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<&'static CommandSpec> {
        specs
            .iter()
            .enumerate()
            .filter(|(_, spec)| registry.spec_visible(spec, dialect))
            .max_by_key(|&(index, spec)| {
                let nearness = std::cmp::Reverse(
                    spec.surface
                        .zip(dialect)
                        .and_then(|(rows, query)| surface_nearness(rows, &query))
                        .unwrap_or(usize::MAX),
                );
                let scope_tightness =
                    std::cmp::Reverse(spec.surface.map_or(u32::MAX, surface_breadth));
                (
                    registry.pack_origin(spec).is_some(),
                    spec.surface.is_some(),
                    nearness,
                    scope_tightness,
                    index,
                )
            })
            .map(|(_, spec)| *spec)
    }

    /// #2270: a pack spec beats a compiled-in one of the same name whatever
    /// their scopes and registration order, once it is visible; a pack spec
    /// the query cannot see never displaces the shipped one; and between two
    /// pack specs, or two compiled-in ones, scope still decides.
    #[test]
    fn a_visible_pack_spec_beats_a_compiled_in_one_whatever_its_scope() {
        let mut registry = CommandRegistry::build_default();
        let shipped = synthetic_spec("d6_pack_probe", Some(SpecSurface::TCL86), Traits::empty());
        let unscoped = synthetic_spec("d6_pack_probe", None, Traits::empty());
        let scoped = synthetic_spec("d6_pack_probe", Some(SpecSurface::TCL86), Traits::empty());
        let plain = synthetic_spec("d6_pack_probe", None, Traits::empty());
        registry.insert_pack_origin(unscoped, origin());
        registry.insert_pack_origin(scoped, origin());
        let tcl86 = Some(SurfaceQuery::core(Family::Tcl, "8.6"));
        for candidates in [[shipped, unscoped], [unscoped, shipped]] {
            let won = registry.best_visible(&candidates, tcl86);
            assert!(won.is_some_and(|won| std::ptr::eq(won, unscoped)));
            assert_best_visible_matches_reference(&registry, &candidates, tcl86);
        }
        for candidates in [[unscoped, scoped], [scoped, unscoped]] {
            let won = registry.best_visible(&candidates, tcl86);
            assert!(won.is_some_and(|won| std::ptr::eq(won, scoped)));
            assert_best_visible_matches_reference(&registry, &candidates, tcl86);
        }
        let tcl90 = Some(SurfaceQuery::core(Family::Tcl, "9.0"));
        let ninety = synthetic_spec("d6_pack_probe", Some(SpecSurface::TCL90), Traits::empty());
        let won = registry.best_visible(&[ninety, scoped], tcl90);
        assert!(won.is_some_and(|won| std::ptr::eq(won, ninety)));
        let won = registry.best_visible(&[shipped, plain], tcl86);
        assert!(won.is_some_and(|won| std::ptr::eq(won, shipped)));
        assert_best_visible_matches_reference(&registry, &[shipped, plain], tcl86);
    }

    fn synthetic_spec(
        name: &'static str,
        surface: Option<&'static [SpecSurface]>,
        traits: Traits,
    ) -> &'static CommandSpec {
        Box::leak(Box::new(CommandSpec {
            name,
            traits,
            surface,
            ..CommandSpec::DEFAULT
        }))
    }

    fn assert_best_visible_matches_reference(
        registry: &CommandRegistry,
        specs: &[&'static CommandSpec],
        dialect: Option<SurfaceQuery<'_>>,
    ) {
        let expected = reference_best_visible(registry, specs, dialect);
        let actual = registry.best_visible(specs, dialect);
        assert_eq!(
            actual.map(|spec| spec.name),
            expected.map(|spec| spec.name),
            "optimised selector changed the selected name"
        );
        assert_eq!(
            actual.map(std::ptr::from_ref),
            expected.map(std::ptr::from_ref),
            "optimised selector changed the selected spec"
        );
    }

    #[test]
    fn best_visible_matches_reference_for_surface_and_registration_cases() {
        let registry = CommandRegistry::build_default();
        let scoped = synthetic_spec(
            "d6_scoped_singleton",
            Some(SpecSurface::TCL86),
            Traits::empty(),
        );
        let catch_all = synthetic_spec("d6_catch_all_singleton", None, Traits::empty());

        // A singleton scoped row and a singleton catch-all row are both
        // visible exactly as the reference selector expects.
        assert_best_visible_matches_reference(
            &registry,
            &[scoped],
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        );
        assert_best_visible_matches_reference(&registry, &[catch_all], None);

        let narrow = synthetic_spec("d6_narrow", Some(SpecSurface::TCL86), Traits::empty());
        let wide = synthetic_spec("d6_wide", Some(SpecSurface::TCL86_PLUS), Traits::empty());
        let disjoint_old =
            synthetic_spec("d6_disjoint_old", Some(SpecSurface::TCL85), Traits::empty());
        let disjoint_new =
            synthetic_spec("d6_disjoint_new", Some(SpecSurface::TCL90), Traits::empty());

        // Overlapping rows choose the narrow window, while disjoint rows
        // produce no result when neither row admits the queried release.
        assert_best_visible_matches_reference(
            &registry,
            &[wide, narrow],
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        );
        assert_best_visible_matches_reference(
            &registry,
            &[disjoint_old, disjoint_new],
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        );

        let tie_first = synthetic_spec("d6_tie_first", Some(SpecSurface::TCL86), Traits::empty());
        let tie_last = synthetic_spec("d6_tie_last", Some(SpecSurface::TCL86), Traits::empty());
        assert_best_visible_matches_reference(
            &registry,
            &[tie_first, tie_last],
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        );
    }

    #[test]
    fn best_visible_prefers_the_nearer_core_point() {
        use tcl_dialect::model::CorePoints;

        let registry = CommandRegistry::build_default();
        let jim_rows = surface![SpecSurface::core_in(Family::Jim, &[("0.80", None)])];
        let own = synthetic_spec("near_own", Some(jim_rows), Traits::empty());
        let inherited = synthetic_spec("near_inherited", Some(SpecSurface::TCL86), Traits::empty());
        let inherited_wide = synthetic_spec(
            "near_inherited_wide",
            Some(SpecSurface::ALL_TCL),
            Traits::empty(),
        );
        let catch_all = synthetic_spec("near_catch_all", None, Traits::empty());
        let own_first = SurfaceQuery {
            core: CorePoints::two((Family::Jim, None), (Family::Tcl, Some("8.6"))),
            packages: &[],
            availability_windows: None,
        };

        // The own-family row wins over an inherited row registered after
        // it and just as narrow, and over a wider one registered before it.
        for specs in [
            [own, inherited],
            [inherited, own],
            [inherited_wide, own],
            [own, inherited_wide],
        ] {
            assert_best_visible_matches_reference(&registry, &specs, Some(own_first));
            assert_eq!(
                registry
                    .best_visible(&specs, Some(own_first))
                    .map(|spec| spec.name),
                Some("near_own")
            );
        }
        // A scoped row still beats a catch-all, and the inherited row is
        // still what a query without the own-family point selects.
        assert_best_visible_matches_reference(&registry, &[catch_all, inherited], Some(own_first));
        assert_eq!(
            registry
                .best_visible(
                    &[own, inherited],
                    Some(SurfaceQuery::core(Family::Tcl, "8.6"))
                )
                .map(|spec| spec.name),
            Some("near_inherited")
        );
    }

    #[test]
    fn best_visible_matches_reference_for_package_rows() {
        let registry = CommandRegistry::build_default();
        let package = synthetic_spec("d6_package", Some(SpecSurface::EXPECT), Traits::empty());
        let core = synthetic_spec("d6_core", Some(SpecSurface::ALL_TCL), Traits::empty());
        let packages = [PackageFloor::named("expect")];
        let with_package = SurfaceQuery::core(Family::Tcl, "8.6").with_packages(&packages);

        // Package rows are visible through the package set and are narrower
        // than the whole core row, so they win the same reference decision
        // used by the unoptimised implementation.
        assert_best_visible_matches_reference(&registry, &[core, package], Some(with_package));
        assert_eq!(
            registry
                .best_visible(&[core, package], Some(with_package))
                .map(|spec| spec.name),
            Some("d6_package")
        );
        assert_best_visible_matches_reference(
            &registry,
            &[package],
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        );
    }

    #[test]
    fn best_visible_matches_reference_for_profile_operator_visibility() {
        let operator_and_core = surface![
            SpecSurface::core(Family::Tcl),
            SpecSurface::core(Family::F5Irules),
        ];
        let ordinary = synthetic_spec(
            "d6_profile_ordinary",
            Some(operator_and_core),
            Traits::empty(),
        );
        let operator = synthetic_spec(
            "d6_profile_operator",
            Some(operator_and_core),
            Traits::OPERATOR_COMMAND,
        );
        let specs = [ordinary, operator];

        // iRules does not treat math operators as command heads, so the
        // earlier ordinary row must remain selected despite the operator row
        // being registered later. Plain Tcl permits those heads, preserving
        // the later-registration tie-break.
        let irules = crate::cache::registry_for_profile(tcl_dialect::DialectProfile::irules());
        assert_best_visible_matches_reference(irules, &specs, irules.own_surface_query());
        let plain = crate::cache::registry_for_profile(tcl_dialect::DialectProfile::plain_tcl());
        assert_best_visible_matches_reference(plain, &specs, plain.own_surface_query());
        assert_eq!(
            irules
                .best_visible(&specs, irules.own_surface_query())
                .map(|spec| spec.name),
            Some("d6_profile_ordinary")
        );
        assert_eq!(
            plain
                .best_visible(&specs, plain.own_surface_query())
                .map(|spec| spec.name),
            Some("d6_profile_operator")
        );
    }

    /// A registry whose pack declared a floor for a package its point carries
    /// asks under a query that is not `==` its profile's — and is still that
    /// profile's own point, so the profile's operator exclusion applies to it.
    #[test]
    fn a_floor_on_the_own_query_leaves_it_the_profiles_own_point() {
        let iapps = tcl_dialect::DialectProfile::find("f5-iapps").expect("catalogue profile");
        assert!(!iapps.operators_as_commands);
        let mut registry = CommandRegistry::build_default().project_for_profile(iapps);
        registry.insert_ambient_package("iapps", "1.0");
        let own = registry.own_surface_query();
        let query = own.expect("a profiled registry has a point");
        assert_eq!(
            query.package("iapps"),
            Some(&PackageFloor::at("iapps", "1.0"))
        );
        assert_ne!(query, iapps.surface_query());
        assert!(query.same_point(&iapps.surface_query()));

        let operator = synthetic_spec("floor_probe_operator", None, Traits::OPERATOR_COMMAND);
        let ordinary = synthetic_spec("floor_probe_ordinary", None, Traits::empty());
        assert!(!registry.spec_visible(operator, own));
        assert!(registry.spec_visible(ordinary, own));
        assert!(
            registry.spec_visible(operator, Some(SurfaceQuery::core(Family::Tcl, "8.6"))),
            "asked at another point, the exclusion is not this profile's to apply"
        );
    }

    /// Whether a name is a command in this registry's own dialect is asked at
    /// the point the registry's floors make, however late a floor arrives.
    #[test]
    fn a_command_is_known_here_only_where_the_floored_point_admits_it() {
        const FROM_8_6: &[tcl_dialect::model::SpecWindow] = &[("8.6", None)];
        let gated = synthetic_spec(
            "floor_probe_from_86",
            Some(surface![SpecSurface::package_in("Tk", FROM_8_6)]),
            Traits::empty(),
        );
        for (floor, known) in [(None, true), (Some("8.5"), false), (Some("8.6"), true)] {
            let mut authored = CommandRegistry::build_default();
            authored.insert_static(gated);
            let mut registry = authored.project_for_profile(tcl_dialect::DialectProfile::tk());
            assert!(
                registry.has_command_in_this_dialect("floor_probe_from_86"),
                "indexed, and admitted while no floor is stated"
            );
            if let Some(floor) = floor {
                registry.insert_ambient_package("Tk", floor);
            }
            assert_eq!(
                registry.has_command_in_this_dialect("floor_probe_from_86"),
                known,
                "under a floor of {floor:?}"
            );
        }
    }

    // Versioned codegen-axis stamps: selected at the point a call is resolved
    // at, and declined — never guessed — where that point does not settle them.

    const HOOK_FROM_9: &[crate::stamp_window::StampWindow<crate::hooks::CodegenHookId>] =
        &[crate::stamp_window::StampWindow {
            lifecycle: crate::lifecycle::Lifecycle::introduced_in("9.0"),
            value: crate::hooks::CodegenHookId::Lassign,
        }];
    const INLINE_BEFORE_9: &[crate::stamp_window::StampWindow<
        crate::hooks::InlineCodegenHookId,
    >] = &[crate::stamp_window::StampWindow {
        lifecycle: crate::lifecycle::Lifecycle::UNSPECIFIED.retired_from("9.0"),
        value: crate::hooks::InlineCodegenHookId::Expr,
    }];

    fn points() -> [(&'static str, Option<SurfaceQuery<'static>>); 5] {
        [
            ("8.6", Some(SurfaceQuery::core(Family::Tcl, "8.6"))),
            ("9.0", Some(SurfaceQuery::core(Family::Tcl, "9.0"))),
            ("9.1", Some(SurfaceQuery::core(Family::Tcl, "9.1"))),
            (
                "the whole ladder",
                Some(SurfaceQuery::any_release(Family::Tcl)),
            ),
            ("no point", None),
        ]
    }

    #[test]
    fn a_stamp_window_is_selected_at_the_primary_release_and_declines_where_it_is_not_settled() {
        use crate::hooks::{CodegenHookId, InlineCodegenHookId};

        let mut registry = CommandRegistry::build_default();
        registry.insert(CommandSpec {
            name: "stamp::probe",
            codegen_hook_windows: HOOK_FROM_9,
            inline_codegen_hook_windows: INLINE_BEFORE_9,
            ..CommandSpec::DEFAULT
        });
        for (point, query, codegen, inline) in [
            ("8.6", points()[0].1, None, Some(InlineCodegenHookId::Expr)),
            ("9.0", points()[1].1, Some(CodegenHookId::Lassign), None),
            ("9.1", points()[2].1, Some(CodegenHookId::Lassign), None),
            ("the whole ladder", points()[3].1, None, None),
            ("no point", points()[4].1, None, None),
        ] {
            let call = registry
                .resolve_call("stamp::probe", &["$l", "a"], query)
                .expect("the probe resolves");
            assert_eq!(call.codegen_hook, codegen, "codegen hook at {point}");
            assert_eq!(call.inline_codegen_hook, inline, "inline hook at {point}");
        }
    }

    #[test]
    fn the_plain_stamp_stands_where_no_window_covers_and_a_window_wins_where_one_does() {
        use crate::hooks::CodegenHookId;

        let mut registry = CommandRegistry::build_default();
        registry.insert(CommandSpec {
            name: "stamp::beside",
            codegen_hook: Some(CodegenHookId::Llength),
            codegen_hook_windows: HOOK_FROM_9,
            ..CommandSpec::DEFAULT
        });
        for (point, query, codegen) in [
            ("8.6", points()[0].1, Some(CodegenHookId::Llength)),
            ("9.0", points()[1].1, Some(CodegenHookId::Lassign)),
            ("the whole ladder", points()[3].1, None),
        ] {
            let call = registry
                .resolve_call("stamp::beside", &["$l"], query)
                .expect("the probe resolves");
            assert_eq!(call.codegen_hook, codegen, "{point}");
        }
    }

    /// A subcommand whose windows state nothing at the release is the command's
    /// own call; one whose windows the point does not settle is dispatched
    /// plain, and the command's hook is not the answer in its place.
    #[test]
    fn a_subcommand_inherits_where_its_windows_are_silent_and_does_not_where_they_decline() {
        use crate::hooks::CodegenHookId;

        let sub = SubCommand {
            name: "get",
            codegen_hook_windows: HOOK_FROM_9,
            ..SubCommand::DEFAULT
        };
        let mut registry = CommandRegistry::build_default();
        registry.insert(CommandSpec {
            name: "stamp::ensemble",
            codegen_hook: Some(CodegenHookId::Dict),
            subcommands: Box::leak(Box::new([sub])),
            ..CommandSpec::DEFAULT
        });
        for (point, query, codegen) in [
            ("8.6", points()[0].1, Some(CodegenHookId::Dict)),
            ("9.0", points()[1].1, Some(CodegenHookId::Lassign)),
            ("the whole ladder", points()[3].1, None),
            ("no point", points()[4].1, None),
        ] {
            let call = registry
                .resolve_call("stamp::ensemble", &["get", "$d", "k"], query)
                .expect("the ensemble resolves");
            assert_eq!(call.codegen_hook, codegen, "{point}");
            // The command's own call is not the subcommand's to decline.
            let own = registry
                .resolve_call("stamp::ensemble", &["$d"], query)
                .expect("the command resolves");
            assert_eq!(own.codegen_hook, Some(CodegenHookId::Dict), "{point}");
        }
    }

    #[test]
    fn a_semantic_operation_window_decides_the_operation_a_resolved_invocation_has() {
        use crate::intrinsic::IntrinsicId;
        use crate::semantic_operation::SemanticOperationId;
        use crate::stamp_window::StampWindow;

        const LENGTH_FROM_9: &[StampWindow<SemanticOperationId>] = &[StampWindow {
            lifecycle: crate::lifecycle::Lifecycle::introduced_in("9.0"),
            value: SemanticOperationId::Intrinsic(IntrinsicId::StringLength),
        }];
        let mut registry = CommandRegistry::build_default();
        registry.insert(CommandSpec {
            name: "stamp::length",
            semantic_operation_windows: LENGTH_FROM_9,
            ..CommandSpec::DEFAULT
        });
        for (point, query, operation) in [
            ("8.6", points()[0].1, SemanticOperationId::Invoke),
            (
                "9.0",
                points()[1].1,
                SemanticOperationId::Intrinsic(IntrinsicId::StringLength),
            ),
            (
                "the whole ladder",
                points()[3].1,
                SemanticOperationId::Invoke,
            ),
            ("no point", points()[4].1, SemanticOperationId::Invoke),
        ] {
            let invocation = registry
                .resolve_invocation("stamp::length", &["abc"], query)
                .expect("the probe resolves");
            assert_eq!(invocation.semantics.operation, operation, "{point}");
        }
    }

    /// A subcommand whose operation windows state nothing at the release is the
    /// command's own operation; one whose windows the point does not settle is
    /// a plain invoke, and the command's operation is not the answer instead.
    #[test]
    fn a_subcommand_operation_inherits_where_silent_and_is_plain_where_it_declines() {
        use crate::intrinsic::IntrinsicId;
        use crate::semantic_operation::SemanticOperationId;
        use crate::stamp_window::StampWindow;

        const LENGTH_FROM_9: &[StampWindow<SemanticOperationId>] = &[StampWindow {
            lifecycle: crate::lifecycle::Lifecycle::introduced_in("9.0"),
            value: SemanticOperationId::Intrinsic(IntrinsicId::StringLength),
        }];
        let concat = SemanticOperationId::Intrinsic(IntrinsicId::Concat);
        let size = SubCommand {
            name: "size",
            semantic_operation_windows: LENGTH_FROM_9,
            ..SubCommand::DEFAULT
        };
        let mut registry = CommandRegistry::build_default();
        registry.insert(CommandSpec {
            name: "stamp::inherits",
            semantic_operation: Some(concat),
            subcommands: Box::leak(Box::new([size])),
            ..CommandSpec::DEFAULT
        });
        for (point, query, operation) in [
            ("8.6", points()[0].1, concat),
            (
                "9.0",
                points()[1].1,
                SemanticOperationId::Intrinsic(IntrinsicId::StringLength),
            ),
            (
                "the whole ladder",
                points()[3].1,
                SemanticOperationId::Invoke,
            ),
            ("no point", points()[4].1, SemanticOperationId::Invoke),
        ] {
            let invocation = registry
                .resolve_invocation("stamp::inherits", &["size", "abc"], query)
                .expect("the ensemble resolves");
            assert_eq!(invocation.semantics.operation, operation, "{point}");
        }
    }

    /// The operation a codegen or inline hook names is read through the same
    /// selection: a window gives it where it covers the release, and a level
    /// that declines gives plain dispatch, not its command's operation.
    #[test]
    fn the_operation_a_windowed_hook_names_is_selected_and_declined_like_the_hook() {
        use crate::hooks::{CodegenHookId, InlineCodegenHookId};
        use crate::intrinsic::IntrinsicId;
        use crate::lifecycle::Lifecycle;
        use crate::semantic_operation::SemanticOperationId;
        use crate::stamp_window::StampWindow;

        const LLENGTH_FROM_9: &[StampWindow<CodegenHookId>] = &[StampWindow {
            lifecycle: Lifecycle::introduced_in("9.0"),
            value: CodegenHookId::Llength,
        }];
        const LINDEX_FROM_9: &[StampWindow<InlineCodegenHookId>] = &[StampWindow {
            lifecycle: Lifecycle::introduced_in("9.0"),
            value: InlineCodegenHookId::Lindex,
        }];
        let concat = SemanticOperationId::Intrinsic(IntrinsicId::Concat);
        let by_codegen = SubCommand {
            name: "count",
            codegen_hook_windows: LLENGTH_FROM_9,
            ..SubCommand::DEFAULT
        };
        let by_inline = SubCommand {
            name: "at",
            inline_codegen_hook_windows: LINDEX_FROM_9,
            ..SubCommand::DEFAULT
        };
        let mut registry = CommandRegistry::build_default();
        registry.insert(CommandSpec {
            name: "stamp::hooked",
            semantic_operation: Some(concat),
            subcommands: Box::leak(Box::new([by_codegen, by_inline])),
            ..CommandSpec::DEFAULT
        });
        let operation = |sub: &str, query| {
            registry
                .resolve_invocation("stamp::hooked", &[sub, "abc"], query)
                .expect("the ensemble resolves")
                .semantics
                .operation
        };
        for (sub, at_9) in [
            (
                "count",
                SemanticOperationId::Intrinsic(IntrinsicId::ListLength),
            ),
            ("at", SemanticOperationId::Intrinsic(IntrinsicId::ListIndex)),
        ] {
            assert_eq!(
                operation(sub, points()[0].1),
                concat,
                "{sub} at 8.6 inherits"
            );
            assert_eq!(operation(sub, points()[1].1), at_9, "{sub} at 9.0");
            for (point, query) in [
                ("the whole ladder", points()[3].1),
                ("no point", points()[4].1),
            ] {
                assert_eq!(
                    operation(sub, query),
                    SemanticOperationId::Invoke,
                    "{sub} at {point} declines"
                );
            }
        }
    }

    #[test]
    fn a_native_lowering_window_is_read_at_the_point_and_declines_across_its_edge() {
        use crate::completion::CompletionCode;
        use crate::lifecycle::Lifecycle;
        use crate::native_lowering::NativeLowering;
        use crate::stamp_window::StampWindow;

        const BREAK_FROM_9: &[StampWindow<NativeLowering>] = &[StampWindow {
            lifecycle: Lifecycle::introduced_in("9.0"),
            value: NativeLowering::Completion(CompletionCode::Break),
        }];
        let spec = CommandSpec {
            name: "stamp::native",
            native_lowering_windows: BREAK_FROM_9,
            ..CommandSpec::DEFAULT
        };
        let shapes = points().map(|(_, query)| spec.native_lowering_at(query.as_ref()));
        assert_eq!(
            shapes,
            [
                NativeLowering::Generic,
                NativeLowering::Completion(CompletionCode::Break),
                NativeLowering::Completion(CompletionCode::Break),
                NativeLowering::Generic,
                NativeLowering::Generic,
            ]
        );
        assert_eq!(
            spec.native_lowering(),
            NativeLowering::Generic,
            "the plain accessor reads the plain field alone"
        );
    }

    /// Every operation a windowed stamp could give a command counts when the
    /// question is surface-blind: which names could be this operation.
    #[test]
    fn a_windowed_operation_is_counted_by_the_questions_that_ask_no_release() {
        use crate::intrinsic::IntrinsicId;
        use crate::semantic_operation::SemanticOperationId;
        use crate::stamp_window::StampWindow;

        const LENGTH_FROM_9: &[StampWindow<SemanticOperationId>] = &[StampWindow {
            lifecycle: crate::lifecycle::Lifecycle::introduced_in("9.0"),
            value: SemanticOperationId::Intrinsic(IntrinsicId::StringLength),
        }];
        let spec = CommandSpec {
            name: "stamp::length",
            semantic_operation_windows: LENGTH_FROM_9,
            ..CommandSpec::DEFAULT
        };
        assert!(spec.intrinsic_ids().contains(&IntrinsicId::StringLength));
        let mut registry = CommandRegistry::build_default();
        registry.insert(spec);
        assert!(
            registry
                .command_names_for_semantic_operation(SemanticOperationId::Intrinsic(
                    IntrinsicId::StringLength
                ))
                .any(|name| name == "stamp::length")
        );
        assert!(
            !CommandSpec {
                name: "stamp::plain",
                ..CommandSpec::DEFAULT
            }
            .intrinsic_ids()
            .contains(&IntrinsicId::StringLength)
        );
    }

    #[test]
    fn profile_projection_keeps_surface_less_authored_override_of_core_name() {
        let mut registry = CommandRegistry::build_default();
        let mut override_spec = registry.get("set").expect("core set spec").clone();
        override_spec.surface = None;
        override_spec.arity = Arity::exact(17);
        registry.insert(override_spec);

        let profile = crate::model::ingress::resolve_environment("tcl8.4").analyser_profile();
        let projected = registry.project_for_profile(profile);
        assert_eq!(
            projected.get("set").map(|spec| spec.arity),
            Some(Arity::exact(17)),
            "the authored catch-all is the effective binding, not Tcl's scoped row"
        );
        assert!(
            projected.get("throw").is_none(),
            "preserving the overlay must not leak Tcl 8.6+ shipped commands into Tcl 8.4"
        );
    }

    #[test]
    fn instance_method_walks_superclasses_breadth_first() {
        use crate::spec::{ObjectClassSpec, SubCommand};

        // Diamond hierarchy: Diamond → {Left, Right} → Base. Both Left and
        // Right (and Base) define `m`; a breadth-first walk in declaration
        // order must find Left's `m` first, whereas a `Vec::pop` LIFO walk
        // would reverse the siblings and return Right's.
        static M_LEFT: [SubCommand; 1] = [SubCommand {
            name: "m",
            detail: "left",
            ..SubCommand::DEFAULT
        }];
        static M_RIGHT: [SubCommand; 1] = [SubCommand {
            name: "m",
            detail: "right",
            ..SubCommand::DEFAULT
        }];
        static M_BASE: [SubCommand; 1] = [SubCommand {
            name: "m",
            detail: "base",
            ..SubCommand::DEFAULT
        }];
        static DIAMOND: ObjectClassSpec = ObjectClassSpec {
            class_name: "Diamond",
            instance_methods: &[],
            superclasses: &["Left", "Right"],
            allow_unknown_methods: false,
            method_prefix_matching: PrefixMatching::Strict,
        };
        static LEFT: ObjectClassSpec = ObjectClassSpec {
            class_name: "Left",
            instance_methods: &M_LEFT,
            superclasses: &["Base"],
            allow_unknown_methods: false,
            method_prefix_matching: PrefixMatching::Strict,
        };
        static RIGHT: ObjectClassSpec = ObjectClassSpec {
            class_name: "Right",
            instance_methods: &M_RIGHT,
            superclasses: &["Base"],
            allow_unknown_methods: false,
            method_prefix_matching: PrefixMatching::Strict,
        };
        static BASE: ObjectClassSpec = ObjectClassSpec {
            class_name: "Base",
            instance_methods: &M_BASE,
            superclasses: &[],
            allow_unknown_methods: false,
            method_prefix_matching: PrefixMatching::Strict,
        };

        let mut reg = CommandRegistry::build_default();
        for oc in [&DIAMOND, &LEFT, &RIGHT, &BASE] {
            reg.insert(CommandSpec {
                name: oc.class_name,
                object_class: Some(oc),
                ..CommandSpec::DEFAULT
            });
        }

        let resolved = reg
            .instance_method("Diamond", "m")
            .expect("method resolves");
        assert_eq!(
            resolved.detail, "left",
            "breadth-first, declaration-ordered walk visits Left before Right"
        );
    }

    #[test]
    fn instance_method_at_honours_explicit_package_and_dialect_gates() {
        use crate::spec::ObjectClassSpec;

        static METHODS: [SubCommand; 1] = [SubCommand {
            name: "later",
            surface: Some(SpecSurface::TCL91),
            lifecycle: Lifecycle::introduced_in("9.1"),
            ..SubCommand::DEFAULT
        }];
        static CLASS: ObjectClassSpec = ObjectClassSpec {
            class_name: "VersionedClass",
            instance_methods: &METHODS,
            superclasses: &[],
            allow_unknown_methods: false,
            method_prefix_matching: PrefixMatching::Strict,
        };

        let mut reg = CommandRegistry::build_default();
        reg.insert(CommandSpec {
            name: CLASS.class_name,
            required_package: Some("Demo"),
            object_class: Some(&CLASS),
            ..CommandSpec::DEFAULT
        });

        assert!(
            reg.instance_method_at(
                "VersionedClass",
                "later",
                Some("9.0"),
                Some(SurfaceQuery::core(Family::Tcl, "9.1"))
            )
            .is_none(),
            "the explicit owning-package floor rejects a future method"
        );
        assert!(
            reg.instance_method_at(
                "VersionedClass",
                "later",
                Some("9.1"),
                Some(SurfaceQuery::core(Family::Tcl, "9.0"))
            )
            .is_none(),
            "the method's own dialect gate remains independent of lifecycle"
        );
        assert!(
            reg.instance_method_at(
                "VersionedClass",
                "later",
                Some("9.1"),
                Some(SurfaceQuery::core(Family::Tcl, "9.1"))
            )
            .is_some(),
            "both registry-declared availability axes admit the method"
        );
    }

    /// The two unassembled answers are the ones each release's own context
    /// gives, for every core command that has subcommands.
    #[test]
    fn a_plain_release_needs_no_context_for_its_subcommands() {
        let mut asked = 0;
        for release in tcl_dialect::TclVersion::ALL {
            let context = crate::model::static_context_for(release.dialect_profile_name());
            let profile = tcl_dialect::DialectProfile::find(release.dialect_profile_name())
                .expect("a catalogue profile");
            for spec in tcl_specs()
                .iter()
                .filter(|spec| !spec.subcommands.is_empty())
            {
                let found = core_spec(spec.name).expect("a shipped spec");
                assert!(
                    std::ptr::eq(found, context.commands().get(spec.name).expect("a command")),
                    "{} in {release:?}",
                    spec.name
                );
                let (plain, point) =
                    crate::model::runtime_context::plain_command(profile, spec.name)
                        .expect("a plain release");
                assert!(std::ptr::eq(plain, found), "{}", spec.name);
                assert_eq!(point.core, context.context().authoring_query().core);
                for sub in found.subcommands {
                    asked += 1;
                    assert_eq!(
                        release_has_subcommand(release, found, sub),
                        context.context().subcommand_available(found, sub),
                        "{} {} in {release:?}",
                        spec.name,
                        sub.name
                    );
                }
            }
        }
        assert!(asked > 1000, "{asked}");
    }

    #[test]
    fn build_default_has_commands() {
        let reg = CommandRegistry::build_default();
        assert!(!reg.is_empty());
        assert!(reg.get("for").is_some());
        assert!(reg.get("set").is_some());
        assert!(reg.get("nonexistent_command").is_none());
    }

    #[test]
    fn leading_zero_is_octal_tracks_tcl_version() {
        // Plain default registry (no Tcl release row) defaults to octal.
        assert!(CommandRegistry::build_default().leading_zero_is_octal());
        // tcl9.0 (TIP 114) reads leading zeros as decimal; everything else
        // (8.4/8.5/8.6 and the 8.x-derived F5 dialects) stays octal.
        let octal_cases = [
            SurfaceLayer::Core(Family::Tcl, "8.4"),
            SurfaceLayer::Core(Family::Tcl, "8.5"),
            SurfaceLayer::Core(Family::Tcl, "8.6"),
            SurfaceLayer::Core(Family::F5Irules, ""),
            SurfaceLayer::Package("iapps"),
        ];
        for layer in octal_cases {
            let mut reg = CommandRegistry::build_default();
            reg.load_surface(layer);
            assert!(reg.leading_zero_is_octal(), "{layer:?} should be octal");
        }
        let mut reg90 = CommandRegistry::build_default();
        reg90.load_surface(SurfaceLayer::Core(Family::Tcl, "9.0"));
        assert!(!reg90.leading_zero_is_octal(), "tcl9.0 should be decimal");
        // tcl9.1 keeps the TIP 114 decimal rule; a tcl9.1-only
        // registry (loads TCL91, not TCL90) must still read leading zeros as
        // decimal.
        let mut reg91 = CommandRegistry::build_default();
        reg91.load_surface(SurfaceLayer::Core(Family::Tcl, "9.1"));
        assert!(!reg91.leading_zero_is_octal(), "tcl9.1 should be decimal");
    }

    #[test]
    fn irules_command_legality_matrix() {
        use crate::events::EventRegistry;
        use crate::profiles::ProfileRegistry;
        let mut reg = CommandRegistry::build_default();
        reg.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
        let events = EventRegistry::build();
        let profiles = ProfileRegistry::build();
        // HTTP::respond is satisfied in HTTP_REQUEST (HTTP profile implied) but
        // not in the L4 CLIENT_ACCEPTED event.
        assert!(reg.is_irules_command_legal_in_event(
            "HTTP::respond",
            "HTTP_REQUEST",
            &events,
            &profiles
        ));
        assert!(!reg.is_irules_command_legal_in_event(
            "HTTP::respond",
            "CLIENT_ACCEPTED",
            &events,
            &profiles
        ));
        // An unknown event is illegal for every command.
        assert!(!reg.is_irules_command_legal_in_event(
            "HTTP::respond",
            "NOT_AN_EVENT",
            &events,
            &profiles
        ));
        // HA::status is explicitly excluded from RULE_INIT.
        assert!(!reg.is_irules_command_legal_in_event(
            "HA::status",
            "RULE_INIT",
            &events,
            &profiles
        ));

        // The inverse list is sorted and reflects the same matrix.
        let evs = reg.irules_events_for_command("HTTP::respond", &events, &profiles);
        assert!(evs.contains(&"HTTP_REQUEST"));
        assert!(!evs.contains(&"CLIENT_ACCEPTED"));
        assert!(
            evs.windows(2).all(|w| w[0] <= w[1]),
            "events must be sorted"
        );
    }

    #[test]
    fn get_resolves_global_qualifier_to_builtin() {
        let reg = CommandRegistry::build_default();
        assert!(reg.get("::foreach").is_some());
        assert_eq!(
            reg.get("::for").map(|s| s.name),
            reg.get("for").map(|s| s.name)
        );
        assert!(reg.get("::nonexistent_command").is_none());
    }

    #[test]
    fn switch_names_is_dialect_filtered() {
        let reg = CommandRegistry::build_default();
        let regsub = reg.get("regsub").expect("regsub spec");
        // `-command` is Tcl 9.0+ (TIP 463); the always-available
        // switches appear in every dialect.
        let in_86 = regsub.switch_names(Some(SurfaceQuery::core(Family::Tcl, "8.6")));
        assert!(in_86.contains(&"-all"), "{in_86:?}");
        assert!(in_86.contains(&"-nocase"), "{in_86:?}");
        assert!(
            !in_86.contains(&"-command"),
            "9.0-only -command leaked into 8.6: {in_86:?}",
        );
        let in_90 = regsub.switch_names(Some(SurfaceQuery::core(Family::Tcl, "9.0")));
        assert!(
            in_90.contains(&"-command"),
            "-command missing under 9.0: {in_90:?}",
        );
        // No filter → every declared option, no duplicates.
        let all = regsub.switch_names(None);
        assert!(all.contains(&"-command"));
        let mut dedup = all.clone();
        dedup.sort_unstable();
        dedup.dedup();
        assert_eq!(dedup.len(), all.len(), "switch_names returned duplicates");
    }

    #[test]
    fn tcl9_commands_from_pr_433_are_registered() {
        let reg = CommandRegistry::build_default();
        for name in [
            "foreachLine",
            "readFile",
            "writeFile",
            "lpop",
            "const",
            "tcl::idna",
            "::tcl::idna",
            "tcl::process",
            "::tcl::process",
        ] {
            assert!(
                reg.get(name).is_some(),
                "{name} not registered after SYNC-MAY19-tcl9-commands",
            );
        }
    }

    #[test]
    fn coroinject_coroprobe_registered() {
        // Verify these two commands remain registered and visible to
        // the LSP.
        let reg = CommandRegistry::build_default();
        assert!(reg.get("coroinject").is_some());
        assert!(reg.get("coroprobe").is_some());
    }

    #[test]
    fn tcl9_commands_gated_to_tcl90() {
        let reg = CommandRegistry::build_default();
        // `const` (Tcl 9.0, TIP 677) joins the list, gated `TCL90_PLUS`: it
        // does not exist in iRules' embedded Tcl 8.4.6, so it is (correctly)
        // neither pre-9.0 nor iRules-visible.
        for name in ["foreachLine", "readFile", "writeFile", "lpop", "const"] {
            let spec = reg.get(name).expect("registered");
            // A 9.0 addition is available in 9.0 *and* 9.1 (a `.1` release is
            // additive — verified against C Tcl 9.1b0 doc/*.n), so it is gated
            // `TCL90_PLUS`, not `TCL90`-only.
            assert_eq!(
                spec.surface,
                Some(SpecSurface::TCL90_PLUS),
                "{name} should be Tcl 9.0+",
            );
            assert!(spec.supports_dialect(Some(SurfaceQuery::core(Family::Tcl, "9.0"))));
            assert!(spec.supports_dialect(Some(SurfaceQuery::core(Family::Tcl, "9.1"))));
            assert!(!spec.supports_dialect(Some(SurfaceQuery::core(Family::Tcl, "8.6"))));
            assert!(!spec.supports_dialect(Some(SurfaceQuery::any_release(Family::F5Irules))));
        }
    }

    #[test]
    fn every_command_has_hover_with_manpage_source() {
        // Every registered command must carry a hover snippet with a non-empty
        // summary and a manpage/source attribution. A short allowlist covers
        // internal pseudo-commands and dialect placeholders that have no user
        // documentation.
        // The four regex-quote spellings are internal idiom-recognition
        // entries for the taint analyser (T103), not real Tcl commands --
        // no manpage exists to cite (re_quote.html/.htm 404s on every
        // tcl-lang.org tree for 8.4-9.1 alike; see re_quote.rs's own doc
        // comment for the full explanation).
        const HOVERLESS_OK: &[&str] = &[
            "disabled_in_irules",
            "re_quote",
            "regex_quote",
            "regex::quote",
            "regexp::quote",
        ];
        let reg = CommandRegistry::build_default();
        let mut missing_hover = Vec::new();
        let mut missing_source = Vec::new();
        for name in reg.command_names() {
            if HOVERLESS_OK.contains(&name) {
                continue;
            }
            let spec = reg.get(name).expect("registered");
            match &spec.hover {
                None => missing_hover.push(name.to_string()),
                Some(h) => {
                    if h.summary.trim().is_empty() || h.source.trim().is_empty() {
                        missing_source.push(name.to_string());
                    }
                }
            }
        }
        missing_hover.sort();
        missing_source.sort();
        assert!(
            missing_hover.is_empty(),
            "commands without a hover snippet: {missing_hover:?}",
        );
        assert!(
            missing_source.is_empty(),
            "commands with an empty hover summary or manpage source: {missing_source:?}",
        );
    }

    #[test]
    fn timerate_registered_with_body_and_int_hint() {
        // `timerate` measures the rate of execution of a script.
        use crate::arg_role::ArgRole;
        use crate::side_effects::SideEffectTarget;
        use crate::types::TclType;
        let reg = CommandRegistry::build_default();
        let spec = reg.get("timerate").expect("timerate registered");
        assert_eq!(spec.name, "timerate");
        // BODY role on arg 0, INT type hint (shimmers) on arg 1.
        assert_eq!(spec.arg_role_at(0), Some(ArgRole::Body));
        assert_eq!(
            spec.arg_types
                .iter()
                .find(|(i, _)| *i == 1)
                .map(|(_, h)| h.expected),
            Some(Some(TclType::Int)),
        );
        // Unbounded arity: at least the command word, no upper bound.
        assert!(!spec.arity.accepts(0));
        assert!(spec.arity.accepts(1));
        assert!(spec.arity.accepts(6));
        assert_eq!(spec.return_type, Some(TclType::String));
        // The body runs arbitrary code → an UNKNOWN-target read+write effect.
        assert!(
            spec.side_effects
                .iter()
                .any(|e| e.target == SideEffectTarget::Unknown && e.reads && e.writes),
            "timerate should declare an UNKNOWN read+write side effect",
        );
    }

    #[test]
    fn lookup_for_command() {
        let reg = CommandRegistry::build_default();
        let spec = reg.get("for").unwrap();
        assert_eq!(spec.name, "for");
        assert!(spec.traits.contains(Traits::CONTROL_FLOW));
        assert!(spec.traits.contains(Traits::HAS_LOOP_BODY));
        assert_eq!(spec.arity, crate::arity::Arity::exact(4));
    }

    #[test]
    fn arg_roles_for_static_command() {
        let reg = CommandRegistry::build_default();
        let bodies =
            reg.arg_indices_for_role("for", &["init", "cond", "next", "body"], ArgRole::Body);
        assert!(bodies.contains(&0)); // init
        assert!(bodies.contains(&2)); // next
        assert!(bodies.contains(&3)); // body
        assert!(!bodies.contains(&1)); // cond is Expr, not Body
    }

    #[test]
    fn arg_roles_for_expr() {
        let reg = CommandRegistry::build_default();
        let exprs =
            reg.arg_indices_for_role("for", &["init", "cond", "next", "body"], ArgRole::Expr);
        assert_eq!(exprs, vec![1]); // only the condition
    }

    #[test]
    fn uplevel_body_arg_role_skips_optional_level() {
        // `uplevel ?level? {body}` — the body word's index depends
        // on whether a leading `level` word is present. The registry resolver
        // is the single source of truth every body consumer (semantic tokens,
        // green-tree descent, SSA) queries.
        let reg = CommandRegistry::build_default();
        // Literal relative level → body at 1.
        assert_eq!(
            reg.arg_indices_for_role("uplevel", &["1", "{set x 1}"], ArgRole::Body),
            vec![1]
        );
        // Absolute `#0` level → body at 1.
        assert_eq!(
            reg.arg_indices_for_role("uplevel", &["#0", "{set x 1}"], ArgRole::Body),
            vec![1]
        );
        // No level → body at 0.
        assert_eq!(
            reg.arg_indices_for_role("uplevel", &["{set x 1}"], ArgRole::Body),
            vec![0]
        );
        // Dynamic level followed by a script → body at 1.
        assert_eq!(
            reg.arg_indices_for_role("uplevel", &["$lvl", "{set x 1}"], ArgRole::Body),
            vec![1]
        );
        // A lone dynamic word is the body itself (implicit level 1) → body at 0.
        assert_eq!(
            reg.arg_indices_for_role("uplevel", &["$body"], ArgRole::Body),
            vec![0]
        );
        // Bodyless `uplevel 1` (a wrong-#args error) exposes no body word — the
        // literal level must not be mis-tagged as a script.
        assert!(
            reg.arg_indices_for_role("uplevel", &["1"], ArgRole::Body)
                .is_empty()
        );
    }

    #[test]
    fn if_marks_structural_keywords() {
        let reg = CommandRegistry::build_default();
        let args = [
            "1", "then", "{a}", "elseif", "2", "then", "{b}", "else", "{c}",
        ];
        let kw = reg.arg_indices_for_role("if", &args, ArgRole::Keyword);
        // then@1, elseif@3, then@5, else@7
        assert_eq!(kw, vec![1, 3, 5, 7], "{kw:?}");
        // The bodies and exprs still resolve too.
        let bodies = reg.arg_indices_for_role("if", &args, ArgRole::Body);
        assert!(bodies.contains(&2) && bodies.contains(&6) && bodies.contains(&8));
    }

    #[test]
    fn try_marks_structural_keywords() {
        let reg = CommandRegistry::build_default();
        let args = ["{body}", "on", "error", "{e}", "{h}", "finally", "{f}"];
        let kw = reg.arg_indices_for_role("try", &args, ArgRole::Keyword);
        // on@1, finally@5
        assert_eq!(kw, vec![1, 5], "{kw:?}");
    }

    /// The format families answer from registry data alone:
    /// the *position* from the `FormatString` / `ScanFormat` roles, the
    /// *family* from `format_string_type`.
    #[test]
    fn format_string_args_cover_every_family() {
        use crate::patterns::FormatType;
        let reg = CommandRegistry::build_default();
        let found = |name: &str, args: &[&str]| -> Vec<(usize, FormatType, bool)> {
            reg.format_string_args(name, args)
                .into_iter()
                .map(|f| (f.index, f.kind, f.scan))
                .collect()
        };
        // TP — a fixed argument index.
        assert_eq!(
            found("format", &["%d", "7"]),
            vec![(0, FormatType::Sprintf, false)]
        );
        // TP — a resolver-computed index, scan direction.
        assert_eq!(
            found("scan", &["$s", "%d", "v"]),
            vec![(1, FormatType::Sprintf, true)]
        );
        // TP — subcommand-relative indices.
        assert_eq!(
            found("binary", &["format", "c3", "$l"]),
            vec![(1, FormatType::Binary, false)]
        );
        assert_eq!(
            found("binary", &["scan", "$v", "c3", "out"]),
            vec![(2, FormatType::Binary, true)]
        );
        // TP — an *option value* position, both directions.
        assert_eq!(
            found("clock", &["format", "$t", "-format", "%Y"]),
            vec![(3, FormatType::Clock, false)]
        );
        assert_eq!(
            found("clock", &["scan", "$s", "-format", "%Y"]),
            vec![(3, FormatType::Clock, true)]
        );
        // TP — `regsub`'s replacement template, shifted past its switches.
        assert_eq!(
            found("regsub", &["-all", "--", "e", "$s", "X", "out"]),
            vec![(4, FormatType::Regsub, false)]
        );
        // FN guard — the explicitly global spellings resolve identically.
        assert_eq!(
            found("::format", &["%d", "7"]),
            found("format", &["%d", "7"])
        );
        assert_eq!(
            found("::clock", &["format", "$t", "-format", "%Y"]),
            found("clock", &["format", "$t", "-format", "%Y"])
        );
        // TN — a subcommand with no format string, and an unknown command.
        assert!(found("binary", &["encode", "hex", "$d"]).is_empty());
        assert!(found("clock", &["seconds"]).is_empty());
        assert!(found("no::such::command", &["%d"]).is_empty());
        assert!(found("puts", &["%d"]).is_empty());
        // TN — `regsub -command` makes that position a callback, not a
        // template, so it declares no replacement word.
        assert!(
            !found("regsub", &["-command", "--", "e", "$s", "cb"])
                .iter()
                .any(|(i, _, _)| *i == 3)
        );
    }

    #[test]
    fn source_aware_format_layouts_abstain_only_while_option_selection_is_dynamic() {
        use crate::invocation_words::{InvocationArguments, InvocationWord};
        use crate::patterns::FormatType;

        let dynamic_prefix = [
            InvocationWord::Dynamic,
            InvocationWord::Literal("{a}"),
            InvocationWord::Dynamic,
            InvocationWord::Literal(r"{\1}"),
        ];
        let fixed_start_value = [
            InvocationWord::Literal("-start"),
            InvocationWord::Dynamic,
            InvocationWord::Literal("{a}"),
            InvocationWord::Dynamic,
            InvocationWord::Literal(r"{\1}"),
        ];
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let registry = crate::model::ingress::static_context_for(dialect).commands();
            assert!(
                registry
                    .format_string_args_words(
                        "regsub",
                        InvocationArguments::structured(&dynamic_prefix),
                    )
                    .is_empty(),
                "{dialect}: $mode could shift regsub's replacement position"
            );
            assert_eq!(
                registry.format_string_args_words(
                    "regsub",
                    InvocationArguments::structured(&fixed_start_value),
                ),
                vec![FormatStringArg {
                    index: 4,
                    kind: FormatType::Regsub,
                    scan: false,
                }],
                "{dialect}: a known -start still consumes exactly its dynamic value"
            );
        }

        let invalid_command_abbrev = [
            InvocationWord::Literal("-c"),
            InvocationWord::Literal("{a}"),
            InvocationWord::Dynamic,
            InvocationWord::Literal(r"{\1}"),
        ];
        let exact_command = [
            InvocationWord::Literal("-command"),
            InvocationWord::Literal("{a}"),
            InvocationWord::Dynamic,
            InvocationWord::Literal("callback"),
        ];
        let registry = crate::model::ingress::static_context_for("tcl9.0").commands();
        assert!(
            registry
                .format_string_args_words(
                    "regsub",
                    InvocationArguments::structured(&invalid_command_abbrev),
                )
                .is_empty(),
            "-c is not a Tcl regsub abbreviation and cannot claim a replacement template"
        );
        assert!(
            registry
                .format_string_args_words("regsub", InvocationArguments::structured(&exact_command))
                .is_empty(),
            "only exact Tcl 9 -command selects a callback rather than a replacement template"
        );

        let clock = [
            InvocationWord::Literal("format"),
            InvocationWord::Dynamic,
            InvocationWord::Literal("-format"),
            InvocationWord::Literal("%Y"),
        ];
        assert_eq!(
            crate::model::ingress::static_context_for("tcl9.0")
                .commands()
                .format_string_args_words("clock", InvocationArguments::structured(&clock),),
            vec![FormatStringArg {
                index: 3,
                kind: FormatType::Clock,
                scan: false,
            }],
            "a fixed positional time value cannot hide an after-positional option value"
        );
    }

    #[test]
    fn source_aware_pattern_layouts_abstain_for_dynamic_leading_options() {
        use crate::invocation_words::{InvocationArguments, InvocationWord};

        let dynamic_prefix = [
            InvocationWord::Dynamic,
            InvocationWord::Literal("{a+}"),
            InvocationWord::Dynamic,
        ];
        for name in ["regexp", "regsub"] {
            assert!(
                crate::model::ingress::static_context_for("tcl9.0")
                    .commands()
                    .pattern_args_words(name, InvocationArguments::structured(&dynamic_prefix))
                    .is_empty(),
                "{name}: $mode could be a leading option"
            );
        }
        let glob_dynamic_prefix = [
            InvocationWord::Dynamic,
            InvocationWord::Literal("/tmp"),
            InvocationWord::Literal("*.tcl"),
        ];
        assert!(
            crate::model::ingress::static_context_for("tcl9.0")
                .commands()
                .pattern_args_words(
                    "glob",
                    InvocationArguments::structured(&glob_dynamic_prefix)
                )
                .is_empty(),
            "glob $mode /tmp *.tcl cannot choose a pattern tail before $mode resolves"
        );
        let string_dynamic_prefix = [
            InvocationWord::Literal("match"),
            InvocationWord::Dynamic,
            InvocationWord::Literal("a*"),
            InvocationWord::Literal("abc"),
        ];
        assert!(
            crate::model::ingress::static_context_for("tcl9.0")
                .commands()
                .pattern_args_words(
                    "string",
                    InvocationArguments::structured(&string_dynamic_prefix),
                )
                .is_empty(),
            "string match $mode a* abc cannot treat $mode as the pattern"
        );
    }

    #[test]
    fn source_aware_pattern_layouts_accept_proven_options_and_terminators() {
        use crate::invocation_words::{InvocationArguments, InvocationWord};
        use crate::patterns::{PatternArg, PatternType};

        let regexp_start = [
            InvocationWord::Literal("-start"),
            InvocationWord::Dynamic,
            InvocationWord::Literal("a+"),
            InvocationWord::Dynamic,
        ];
        assert_eq!(
            crate::model::ingress::static_context_for("tcl9.0")
                .commands()
                .pattern_args_words("regexp", InvocationArguments::structured(&regexp_start)),
            vec![PatternArg {
                index: 2,
                kind: PatternType::Regex,
            }],
            "a fixed value-taking option may safely carry a dynamic value"
        );
        let non_option_template = [InvocationWord::DynamicNonOption, InvocationWord::Dynamic];
        assert_eq!(
            crate::model::ingress::static_context_for("tcl9.0")
                .commands()
                .pattern_args_words(
                    "regexp",
                    InvocationArguments::structured(&non_option_template),
                ),
            vec![PatternArg {
                index: 0,
                kind: PatternType::Regex,
            }],
            "a template with a direct non-dash prefix remains a positional pattern"
        );
        let glob_terminator = [
            InvocationWord::Literal("--"),
            InvocationWord::Literal("-literal"),
        ];
        assert_eq!(
            crate::model::ingress::static_context_for("tcl9.0")
                .commands()
                .pattern_args_words("glob", InvocationArguments::structured(&glob_terminator)),
            vec![PatternArg {
                index: 1,
                kind: PatternType::Glob,
            }],
            "-- freezes glob's option prefix before an option-shaped pattern"
        );
    }

    #[test]
    fn source_aware_pattern_layouts_respect_release_and_reserved_suffixes() {
        use crate::invocation_words::{InvocationArguments, InvocationWord};
        use crate::patterns::{PatternArg, PatternType};

        let regexp_abbreviation = [
            InvocationWord::Literal("-sta"),
            InvocationWord::Literal("2"),
            InvocationWord::Literal("a+"),
            InvocationWord::Literal("aaa"),
        ];
        assert!(
            crate::model::ingress::static_context_for("tcl9.1")
                .commands()
                .pattern_args_words(
                    "regexp",
                    InvocationArguments::structured(&regexp_abbreviation)
                )
                .is_empty(),
            "Tcl 9.1 regexp rejects a non-exact abbreviation"
        );
        assert_eq!(
            crate::model::ingress::static_context_for("tcl9.0")
                .commands()
                .pattern_args_words(
                    "regexp",
                    InvocationArguments::structured(&regexp_abbreviation)
                ),
            vec![PatternArg {
                index: 2,
                kind: PatternType::Regex,
            }],
            "Tcl 9.0.5 regexp resolves -sta and consumes its value"
        );
        let stride_abbreviation = [
            InvocationWord::Literal("-str"),
            InvocationWord::Literal("2"),
            InvocationWord::Literal("{a b}"),
            InvocationWord::Literal("a+"),
        ];
        assert!(
            crate::model::ingress::static_context_for("tcl8.6")
                .commands()
                .pattern_args_words(
                    "lsearch",
                    InvocationArguments::structured(&stride_abbreviation)
                )
                .is_empty(),
            "a Tcl 9-only option abbreviation is invalid before Tcl 9"
        );
        assert_eq!(
            crate::model::ingress::static_context_for("tcl9.0")
                .commands()
                .pattern_args_words(
                    "lsearch",
                    InvocationArguments::structured(&stride_abbreviation),
                ),
            vec![PatternArg {
                index: 3,
                kind: PatternType::Glob,
            }],
            "the same abbreviation follows Tcl 9's profile-filtered option table"
        );
        let option_shaped_suffix = [
            InvocationWord::Literal("-regexp"),
            InvocationWord::Literal("--"),
        ];
        assert_eq!(
            crate::model::ingress::static_context_for("tcl9.0")
                .commands()
                .pattern_args_words(
                    "lsearch",
                    InvocationArguments::structured(&option_shaped_suffix),
                ),
            vec![PatternArg {
                index: 1,
                kind: PatternType::Glob,
            }],
            "lsearch's reserved list/pattern suffix remains positional"
        );
    }

    /// The source proof follows descriptors installed in the registry, not a
    /// closed list of Tcl command names. A pack or a later registry mutation
    /// can introduce the same option-dependent pattern/replacement grammar
    /// and all generic consumers receive the new answer unchanged.
    #[test]
    fn source_aware_pattern_and_format_queries_follow_mutated_descriptors() {
        use crate::invocation_words::{InvocationArguments, InvocationWord};
        use crate::patterns::{FormatType, PatternArg, PatternType};

        const OPTIONS: &[crate::hover::OptionSpec] = &[crate::hover::OptionSpec {
            name: "-skip",
            value: crate::hover::OptionValue::value("count"),
            detail: "fixture value",
            surface: None,
            aliases: &[],
            lifecycle: crate::lifecycle::Lifecycle::UNSPECIFIED,
            min_abbrev: None,
            effect: None,
        }];
        fn roles(args: &[&str]) -> Vec<(u8, ArgRole)> {
            let first =
                crate::spec::leading_option_word_count_with(OPTIONS, args, PrefixMatching::Strict);
            [
                (first, ArgRole::Pattern),
                (first + 2, ArgRole::FormatString),
            ]
            .into_iter()
            .filter_map(|(index, role)| {
                (index < args.len())
                    .then(|| u8::try_from(index).ok().map(|index| (index, role)))
                    .flatten()
            })
            .collect()
        }
        const SPEC: CommandSpec = CommandSpec {
            name: "mutated-pattern-format-owner",
            options: OPTIONS,
            prefix_matching: PrefixMatching::Strict,
            arg_role_resolver: Some(roles),
            pattern_type: Some(PatternType::Regex),
            format_string_type: Some(FormatType::Regsub),
            ..CommandSpec::DEFAULT
        };

        let mut registry = CommandRegistry::build_default();
        registry.insert(SPEC);
        let dynamic = [
            InvocationWord::Dynamic,
            InvocationWord::Literal("{a}"),
            InvocationWord::Dynamic,
            InvocationWord::Literal(r"{\1}"),
        ];
        assert!(
            registry
                .pattern_args_words(
                    "mutated-pattern-format-owner",
                    InvocationArguments::structured(&dynamic),
                )
                .is_empty()
        );
        assert!(
            registry
                .format_string_args_words(
                    "mutated-pattern-format-owner",
                    InvocationArguments::structured(&dynamic),
                )
                .is_empty()
        );

        let fixed = [
            InvocationWord::Literal("-skip"),
            InvocationWord::Dynamic,
            InvocationWord::Literal("{a}"),
            InvocationWord::Dynamic,
            InvocationWord::Literal(r"{\1}"),
        ];
        assert_eq!(
            registry.pattern_args_words(
                "mutated-pattern-format-owner",
                InvocationArguments::structured(&fixed),
            ),
            vec![PatternArg {
                index: 2,
                kind: PatternType::Regex,
            }]
        );
        assert_eq!(
            registry.format_string_args_words(
                "mutated-pattern-format-owner",
                InvocationArguments::structured(&fixed),
            ),
            vec![FormatStringArg {
                index: 4,
                kind: FormatType::Regsub,
                scan: false,
            }]
        );
    }

    /// Pattern locations come from the owning specs' option descriptors, not
    /// from an LSP walk guessing where a `-start` value ends.  Exercise the
    /// three shapes prone to diverging: abbreviations, value-taking
    /// options, and glob's unbounded pattern tail.
    #[test]
    fn pattern_roles_follow_declared_option_prefixes() {
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.arg_indices_for_role("lsearch", &["-sta", "2", "{a b c}", "b*"], ArgRole::Pattern,),
            vec![3],
        );
        assert_eq!(
            reg.arg_indices_for_role("string", &["match", "-noc", "a*", "abc"], ArgRole::Pattern,),
            vec![2],
        );
        assert_eq!(
            reg.arg_indices_for_role("glob", &["-di", "tmp", "*.tcl", "*.tm"], ArgRole::Pattern,),
            vec![2, 3],
        );
        assert_eq!(
            reg.arg_indices_for_role("glob", &["--", "-literal", "*.tcl"], ArgRole::Pattern),
            vec![1, 2],
        );
        assert_eq!(
            reg.arg_indices_for_role("regexp", &["-start", "2", "a+", "aaa"], ArgRole::Pattern,),
            vec![2],
        );
        assert_eq!(
            reg.pattern_args("lsearch", &["-regexp", "{a b}", "a+"]),
            vec![crate::patterns::PatternArg {
                index: 2,
                kind: crate::patterns::PatternType::Regex,
            }],
        );
        assert!(
            reg.pattern_args("lsearch", &["-exact", "{a b}", "a+"])
                .is_empty()
        );
    }

    #[test]
    fn source_aware_lsearch_pattern_layout_respects_outer_option_boundary() {
        use crate::invocation_words::{InvocationArguments, InvocationWord};
        use crate::patterns::{PatternArg, PatternType};

        // Tcl's `Tcl_LsearchObjCmd` has used `for (i = 1; i < objc - 2;
        // i++)` since 8.4: it stops scanning exactly when list and pattern
        // remain. Keep the source-aware resolver aligned across every
        // supported core release, including the 9.0 -stride expansion.
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let reg = crate::model::ingress::static_context_for(dialect).commands();
            let proven_outer_option = [
                InvocationWord::Literal("-glob"),
                InvocationWord::Dynamic,
                InvocationWord::Literal("ba*"),
            ];
            assert_eq!(
                reg.pattern_args_words(
                    "lsearch",
                    InvocationArguments::structured(&proven_outer_option),
                ),
                vec![PatternArg {
                    index: 2,
                    kind: PatternType::Glob,
                }],
                "{dialect}: lsearch -glob $list {{ba*}} has proven operands and glob mode"
            );

            let expanded_list = [
                InvocationWord::Literal("-glob"),
                InvocationWord::Expanded,
                InvocationWord::Literal("ba*"),
            ];
            assert!(
                reg.pattern_args_words("lsearch", InvocationArguments::structured(&expanded_list))
                    .is_empty(),
                "{dialect}: lsearch -glob {{*}}$list {{ba*}} has no known argv suffix"
            );

            let ambiguous_option_prefix = [
                InvocationWord::Dynamic,
                InvocationWord::Literal("{a b}"),
                InvocationWord::Literal("a+"),
            ];
            // `$mode` remains inside the `i < objc - 2` option region and
            // may become a value-taking switch, so it cannot be reclassified
            // as the list operand to claim a glob pattern.
            assert!(
                reg.pattern_args_words(
                    "lsearch",
                    InvocationArguments::structured(&ambiguous_option_prefix),
                )
                .is_empty(),
                "{dialect}: lsearch $mode {{a b}} {{a+}} remains ambiguous"
            );
        }
    }

    #[test]
    fn lsearch_pattern_resolver_uses_profiled_options_and_the_reserved_suffix() {
        use crate::patterns::{PatternArg, PatternType};

        // These are oracle-shaped against Tcl's `i < objc - 2` scanner.  The
        // first two words of the short form are list + pattern, even though
        // both spell like lsearch switches.
        let option_shaped_operands = ["-regexp", "-glob"];
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let registry = crate::model::ingress::static_context_for(dialect).commands();
            let patterns = registry.pattern_args("lsearch", &option_shaped_operands);
            assert_eq!(
                patterns,
                vec![PatternArg {
                    index: 1,
                    kind: PatternType::Glob,
                }],
                "{dialect}: lsearch -regexp -glob keeps both mandatory operands out of option scanning"
            );
            assert_eq!(
                registry.arg_indices_for_role("lsearch", &option_shaped_operands, ArgRole::Pattern),
                patterns
                    .iter()
                    .map(|pattern| usize::from(pattern.index))
                    .collect::<Vec<_>>(),
                "{dialect}: ArgRole::Pattern must share the resolver answer"
            );
        }

        // `-str` can name only -stride in Tcl 9.  Pre-9 interpreters reject
        // it, so the resolver must abstain rather than treating an invalid
        // dash-prefixed word as the list operand and inventing a pattern.
        let stride_abbrev = ["-str", "2", "{a b}", "a+"];
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6"] {
            let registry = crate::model::ingress::static_context_for(dialect).commands();
            assert!(
                registry.pattern_args("lsearch", &stride_abbrev).is_empty(),
                "{dialect}: unavailable -stride abbreviation invalidates the invocation"
            );
            assert!(
                registry
                    .arg_indices_for_role("lsearch", &stride_abbrev, ArgRole::Pattern)
                    .is_empty(),
                "{dialect}: pattern roles abstain with the invalid invocation"
            );
        }
        for dialect in ["tcl9.0", "tcl9.1"] {
            let registry = crate::model::ingress::static_context_for(dialect).commands();
            let patterns = registry.pattern_args("lsearch", &stride_abbrev);
            assert_eq!(
                patterns,
                vec![PatternArg {
                    index: 3,
                    kind: PatternType::Glob,
                }],
                "{dialect}: -str is the available -stride abbreviation"
            );
            assert_eq!(
                registry.arg_indices_for_role("lsearch", &stride_abbrev, ArgRole::Pattern),
                vec![3],
                "{dialect}: roles, hover, and tokens share the Tcl 9 layout"
            );
        }

        // In Tcl 9 `-st` is ambiguous between -start and -stride. Unknown
        // words and unsupported `--` likewise cannot be reclassified as the
        // list operand while the mandatory suffix is still reserved.
        for args in [
            ["-st", "2", "{a b}", "a+"].as_slice(),
            ["-unknown", "{a b}", "a+"].as_slice(),
            ["--", "{a b}", "a+"].as_slice(),
        ] {
            let registry = crate::model::ingress::static_context_for("tcl9.0").commands();
            assert!(
                registry.pattern_args("lsearch", args).is_empty(),
                "Tcl 9 invalid option prefix {args:?} must abstain"
            );
            assert!(
                registry
                    .arg_indices_for_role("lsearch", args, ArgRole::Pattern)
                    .is_empty(),
                "Tcl 9 invalid option prefix {args:?} must have no pattern role"
            );
        }

        // The final two words are always the mandatory list + pattern, even
        // when their spelling would otherwise be an invalid option.
        for args in [
            ["{a b}", "-unknown"].as_slice(),
            ["-regexp", "--"].as_slice(),
            ["-regexp", "-st"].as_slice(),
        ] {
            let registry = crate::model::ingress::static_context_for("tcl9.0").commands();
            assert_eq!(
                registry.pattern_args("lsearch", args),
                vec![PatternArg {
                    index: 1,
                    kind: PatternType::Glob,
                }],
                "Tcl 9 final operands {args:?} stay positional"
            );
        }
    }

    #[test]
    fn source_aware_lsearch_dynamic_prefix_and_suffix_have_distinct_obligations() {
        use crate::invocation_words::{InvocationArguments, InvocationWord};
        use crate::patterns::{PatternArg, PatternType};

        for dialect in ["tcl8.6", "tcl9.0"] {
            let registry = crate::model::ingress::static_context_for(dialect).commands();
            let dynamic_early = [
                InvocationWord::Dynamic,
                InvocationWord::Literal("{a b}"),
                InvocationWord::Literal("a+"),
            ];
            assert!(
                registry
                    .pattern_args_words("lsearch", InvocationArguments::structured(&dynamic_early))
                    .is_empty(),
                "{dialect}: a dynamic word before the mandatory operands can still be a switch"
            );

            let dynamic_list_operand = [
                InvocationWord::Literal("-regexp"),
                InvocationWord::Dynamic,
                InvocationWord::Literal("a+"),
            ];
            assert_eq!(
                registry.pattern_args_words(
                    "lsearch",
                    InvocationArguments::structured(&dynamic_list_operand),
                ),
                vec![PatternArg {
                    index: 2,
                    kind: PatternType::Regex,
                }],
                "{dialect}: the dynamic mandatory list is beyond the option boundary"
            );
        }
    }

    /// The repeated argument tails a fixed index table cannot
    /// express answer through the ordinary role query.
    #[test]
    fn repeated_layouts_answer_through_arg_indices_for_role() {
        let reg = CommandRegistry::build_default();
        let vars =
            |name: &str, args: &[&str]| reg.arg_indices_for_role(name, args, ArgRole::VarWrite);
        // TP — every argument of `global`.
        assert_eq!(vars("global", &["a", "b", "c"]), vec![0, 1, 2]);
        // TP — every *even* argument of `variable` (names, not values).
        assert_eq!(vars("variable", &["x", "1", "y", "2"]), vec![0, 2]);
        // TP — the local of each `namespace upvar` pair, past the namespace.
        assert_eq!(
            vars("namespace", &["upvar", "::ns", "o1", "l1", "o2", "l2"]),
            vec![3, 5]
        );
        // TP — each `dict update` varName, with the trailing body excluded.
        // Index 1 is the dictionary variable itself, which the subcommand
        // already declared (it is read on entry and written back after the
        // body).  The pair locals answer as `LoopVarList` — bound once
        // before the body, and only when the key is present — NOT as
        // `VarWrite`: an unconditional SSA def both defeated the key-aware
        // read-before-set suppression and would hide the genuine
        // absent-key warning.
        assert_eq!(
            vars("dict", &["update", "d", "k1", "v1", "k2", "v2", "{body}"]),
            vec![1]
        );
        assert_eq!(
            reg.arg_indices_for_role(
                "dict",
                &["update", "d", "k1", "v1", "k2", "v2", "{body}"],
                ArgRole::LoopVarList
            ),
            vec![3, 5]
        );
        // TP — `foreach` / `lmap` variable specs, body excluded.
        for name in ["foreach", "lmap"] {
            assert_eq!(
                reg.arg_indices_for_role(
                    name,
                    &["{a b}", "$l1", "c", "$l2", "{body}"],
                    ArgRole::LoopVarList
                ),
                vec![0, 2],
                "{name}"
            );
        }
        // FN guard — the explicitly global spellings resolve identically.
        assert_eq!(vars("::global", &["a", "b"]), vars("global", &["a", "b"]));
        // TN — a command with no repeated tail is unaffected.
        assert_eq!(vars("puts", &["a", "b"]), Vec::<usize>::new());
        // FP guard — a short call names nothing it should not.
        assert_eq!(vars("global", &[]), Vec::<usize>::new());
        assert_eq!(
            reg.arg_indices_for_role("foreach", &["{body}"], ArgRole::LoopVarList),
            Vec::<usize>::new()
        );
    }

    /// Issue #2259: each `otherVar` of `upvar` and `namespace upvar` answers
    /// as `VarCell` and each `myVar` as `VarWrite`; `upvar`'s optional level
    /// word shifts both.
    #[test]
    fn upvar_other_vars_carry_the_cell_role() {
        let reg = CommandRegistry::build_default();
        let roles = |name: &str, args: &[&str]| {
            (
                reg.arg_indices_for_role(name, args, ArgRole::VarCell),
                reg.arg_indices_for_role(name, args, ArgRole::VarWrite),
            )
        };
        assert_eq!(roles("upvar", &["o", "l"]), (vec![0], vec![1]));
        assert_eq!(roles("upvar", &["1", "o", "l"]), (vec![1], vec![2]));
        assert_eq!(
            roles("upvar", &["o1", "l1", "o2", "l2"]),
            (vec![0, 2], vec![1, 3])
        );
        assert_eq!(
            roles("upvar", &["#0", "o1", "l1", "o2", "l2"]),
            (vec![1, 3], vec![2, 4])
        );
        assert_eq!(roles("upvar", &["$v", "l"]), (vec![0], vec![1]));
        // `upvar o` is a wrong-# error: no pair, so no role.
        assert_eq!(roles("upvar", &["o"]), (vec![], vec![]));
        assert_eq!(
            roles("namespace", &["upvar", "::ns", "o1", "l1", "o2", "l2"]),
            (vec![2, 4], vec![3, 5])
        );
        // A linked cell is not one of this frame's variables.
        assert!(!ArgRole::VarCell.names_variable());
    }

    #[test]
    fn option_value_arity_shifts_registry_argument_roles() {
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.arg_indices_for_role(
                "regexp",
                &["-start", "2", "pattern", "$text", "match"],
                ArgRole::VarWrite,
            ),
            vec![4]
        );
        assert_eq!(
            reg.arg_indices_for_role(
                "regsub",
                &["-start", "2", "pattern", "$text", "replacement", "result"],
                ArgRole::VarWrite,
            ),
            vec![5]
        );
        assert_eq!(
            reg.arg_indices_for_role("upvar", &["$level", "remote", "local"], ArgRole::VarWrite,),
            vec![2]
        );
    }

    /// `for`'s three script arguments share the semantic
    /// [`ArgRole::Body`], and the *presentation* fact is what separates the
    /// trailing body (block-expanded) from `start` / `next` (inline).
    #[test]
    fn for_declares_inline_presentation_for_start_and_next() {
        use crate::presentation::ArgPresentation;
        let reg = CommandRegistry::build_default();
        let args = ["{set i 0}", "{$i < 3}", "{incr i}", "{puts $i}"];
        // Semantics unchanged: all three scripts are still bodies.
        assert_eq!(
            reg.arg_indices_for_role("for", &args, ArgRole::Body),
            vec![0, 2, 3]
        );
        // Presentation splits them.
        assert_eq!(
            reg.arg_presentation("for", &args, 0),
            ArgPresentation::InlineScript
        );
        assert_eq!(
            reg.arg_presentation("for", &args, 2),
            ArgPresentation::InlineScript
        );
        assert_eq!(
            reg.arg_presentation("for", &args, 3),
            ArgPresentation::BlockScript
        );
        assert!(reg.arg_presentation("for", &args, 3).is_block());
        // The absolute global spelling resolves to the same spec.
        assert_eq!(
            reg.arg_presentation("::for", &args, 0),
            ArgPresentation::InlineScript
        );
        // A command with nothing to say answers the block default, and so
        // does one the registry does not know at all.
        assert_eq!(
            reg.arg_presentation("while", &["{$x}", "{body}"], 1),
            ArgPresentation::BlockScript
        );
        assert_eq!(
            reg.arg_presentation("no::such::command", &["{a}"], 0),
            ArgPresentation::BlockScript
        );
    }

    // Option-value roles.

    fn opt(name: &'static str, value: crate::hover::OptionValue) -> crate::hover::OptionSpec {
        crate::hover::OptionSpec {
            name,
            value,
            ..crate::hover::OptionSpec::DEFAULT
        }
    }

    fn opt_with_alias(
        name: &'static str,
        aliases: &'static [&'static str],
        value: crate::hover::OptionValue,
    ) -> crate::hover::OptionSpec {
        crate::hover::OptionSpec {
            name,
            value,
            aliases,
            ..crate::hover::OptionSpec::DEFAULT
        }
    }

    fn indices(options: &[crate::hover::OptionSpec], args: &[&str], role: ArgRole) -> Vec<usize> {
        let mut out = Vec::new();
        push_option_value_roles(&mut out, options, args, 0, &|wanted| wanted == role);
        out.into_iter().map(|(index, _)| index).collect()
    }

    #[test]
    fn a_command_prefix_position_counts_as_a_possible_role() {
        let reg = CommandRegistry::build_default();
        for (command, takes_one) in [
            ("tcltest::customMatch", true),
            ("trace", true),
            ("string", false),
        ] {
            let found = reg.may_have_arg_role(command, ArgRole::CommandPrefix);
            assert_eq!(found, takes_one, "{command}");
        }
    }

    #[test]
    fn option_value_role_emits_body_index() {
        use crate::hover::OptionValue;
        let options = [
            opt("-command", OptionValue::script()),
            opt("-flag", OptionValue::flag()),
        ];
        let args = ["-command", "{puts hi}", "-flag", "x"];
        // The `-command` value is a Body; the flag consumes nothing.
        assert_eq!(indices(&options, &args, ArgRole::Body), vec![1]);
        // It is not a generic Value role.
        assert!(indices(&options, &args, ArgRole::Value).is_empty());
    }

    #[test]
    fn script_timing_is_exact_for_mixed_immediate_and_deferred_arguments() {
        use crate::hover::{OptionSpec, OptionValue, ScriptTiming};

        static OPTIONS: &[OptionSpec] = &[OptionSpec {
            name: "-later",
            value: OptionValue::deferred_script(),
            detail: "stored callback",
            ..OptionSpec::DEFAULT
        }];
        let mut reg = CommandRegistry::build_default();
        reg.insert(CommandSpec {
            name: "mixed-script-timing",
            arity: crate::Arity::exact(3),
            arg_roles: &[(0, ArgRole::Body)],
            options: OPTIONS,
            ..CommandSpec::DEFAULT
        });

        let args = ["{error now}", "-later", "{error later}"];
        assert_eq!(
            reg.script_timing("mixed-script-timing", &args, 0, None),
            Some(ScriptTiming::SameInvocation),
        );
        assert_eq!(
            reg.script_timing("mixed-script-timing", &args, 2, None),
            Some(ScriptTiming::Deferred),
        );
        assert_eq!(
            reg.script_timing("mixed-script-timing", &args, 1, None),
            None,
        );
    }

    #[test]
    fn shipped_script_options_distinguish_tk_callbacks_from_tcltest_bodies() {
        use crate::hover::ScriptTiming;

        let reg = CommandRegistry::build_default();
        let button = [".b", "-command", "{return}"];
        assert_eq!(
            reg.script_timing("button", &button, 2, None),
            Some(ScriptTiming::Deferred),
        );

        let test = ["sample", "description", "-body", "{error failure}"];
        assert_eq!(
            reg.script_timing("tcltest::test", &test, 3, None),
            Some(ScriptTiming::SameInvocation),
        );

        let dump = ["dump", "-command", "visit", "1.0"];
        assert_eq!(
            reg.script_timing("text", &dump, 2, None),
            Some(ScriptTiming::SameInvocation),
            "text dump calls its prefix synchronously for each returned item"
        );
        let sync = ["sync", "-command", "ready"];
        assert_eq!(
            reg.script_timing("text", &sync, 2, None),
            Some(ScriptTiming::Deferred),
            "text sync schedules its prefix after metrics become current"
        );
    }

    #[test]
    fn callback_taint_inputs_are_exact_and_exclude_tk_bookkeeping() {
        use crate::CallbackTaintInput;

        let reg = CommandRegistry::build_default();
        let validation = [".entry", "-validatecommand", "{eval %P}"];
        assert_eq!(
            reg.callback_taint_inputs("entry", &validation, 2, None),
            &[
                CallbackTaintInput::TK_PROPOSED_VALUE,
                CallbackTaintInput::TK_CURRENT_VALUE,
                CallbackTaintInput::TK_EDIT_TEXT,
            ],
        );
        let bind = [".entry", "<Key>", "{eval %A}"];
        assert_eq!(
            reg.callback_taint_inputs("bind", &bind, 2, None),
            &[CallbackTaintInput::TK_EVENT_CHAR],
        );
        let plain_command = [".entry", "-command", "{eval %P}"];
        assert!(
            reg.callback_taint_inputs("button", &plain_command, 2, None)
                .is_empty(),
            "a deferred callback without user substitutions must stay clean"
        );

        let canvas_bind = ["bi", "item", "<Key>", "{eval %A}"];
        assert_eq!(
            reg.callback_taint_inputs("canvas", &canvas_bind, 3, None),
            &[CallbackTaintInput::TK_EVENT_CHAR],
            "a unique-prefix widget subcommand must select its callback table"
        );

        let abbreviated_configure = ["conf", "-validatecommand", "{eval %P}"];
        assert_eq!(
            reg.instance_callback_taint_inputs("entry", ".entry", &abbreviated_configure, 2, None,),
            &[
                CallbackTaintInput::TK_PROPOSED_VALUE,
                CallbackTaintInput::TK_CURRENT_VALUE,
                CallbackTaintInput::TK_EDIT_TEXT,
            ],
            "a unique-prefix widget method must inherit constructor callback options"
        );

        let instance_bind = ["bind", "all", "<Key>", "{eval %A}"];
        assert_eq!(
            reg.instance_callback_taint_inputs("canvas", ".canvas", &instance_bind, 3, None,),
            &[CallbackTaintInput::TK_EVENT_CHAR],
            "a positional instance-method callback must use its method table"
        );
        assert!(
            reg.instance_callback_taint_inputs(
                "entry",
                ".entry",
                &["configure", "-validatecommand"],
                1,
                None,
            )
            .is_empty(),
            "the option word itself is not callback text"
        );
    }

    /// The registry states which stored scripts are callbacks — the words a
    /// consumer must treat as run later, outside the registering frame — and
    /// which are a definition's body or run now.
    #[test]
    fn callback_scripts_are_the_deferred_words_of_a_command_that_stores_no_definition() {
        let reg = CommandRegistry::build_default();
        let callbacks: &[(&str, &[&str], &[usize])] = &[
            ("after", &["100", "{set done 1}"], &[1]),
            ("after", &["idle", "{set done 1}"], &[1]),
            (
                "trace",
                &["add", "variable", "x", "write", "{set go 0 ;#}"],
                &[4],
            ),
            ("bind", &[".", "<Key>", "{set go 0}"], &[2]),
            ("fileevent", &["stdin", "readable", "{set go 0}"], &[2]),
            ("chan", &["event", "stdin", "readable", "{set go 0}"], &[3]),
            ("interp", &["bgerror", "{}", "{set go 0 ;#}"], &[2]),
            ("button", &[".b", "-command", "{set go 0}"], &[2]),
        ];
        for (name, args, expected) in callbacks {
            assert_eq!(
                reg.callback_script_indices(name, args, None),
                *expected,
                "{name} {args:?}"
            );
        }
        // A definition's body is dormant and runs in a frame of its own, and
        // the scripts these run now or only name are no callback.
        let none: &[(&str, &[&str])] = &[
            ("proc", &["p", "{}", "{set x 1}"]),
            ("snit::method", &["T", "m", "{}", "{set x 1}"]),
            ("lambda", &["{}", "{set x 1}"]),
            ("catch", &["{set x 1}"]),
            ("if", &["1", "{set x 1}"]),
            ("uplevel", &["#0", "{set x 1}"]),
            ("trace", &["remove", "variable", "x", "write", "cb"]),
            ("set", &["x", "1"]),
        ];
        for (name, args) in none {
            assert!(
                reg.callback_script_indices(name, args, None).is_empty(),
                "{name} {args:?}"
            );
        }
    }

    #[test]
    fn stored_inline_members_are_not_callbacks() {
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.callback_script_indices("after", &["idle", "set shared 1"], None),
            [1]
        );
        for definer in [
            "oo::define",
            "oo::objdefine",
            "clay::define",
            "tool::define",
        ] {
            let args = ["Class", "method", "m", "", "set local 1"];
            let callbacks = reg.callback_script_indices(definer, &args, None);
            assert!(
                callbacks.is_empty(),
                "{definer} registered its stored method at {callbacks:?}"
            );
        }
    }

    #[test]
    fn argument_sensitive_timing_distinguishes_registration_and_send_forms() {
        use crate::hover::ScriptTiming;

        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.script_timing("canvas", &["bind", "tag", "<Button-1>", "clicked"], 3, None,),
            Some(ScriptTiming::Deferred),
        );
        assert_eq!(
            reg.script_timing("canvas", &["bi", "tag", "<Button-1>", "clicked"], 3, None,),
            Some(ScriptTiming::Deferred),
            "canvas bind's unique prefix must select the positional timing resolver",
        );
        assert_eq!(
            reg.script_timing(
                "wm",
                &["protocol", ".w", "WM_DELETE_WINDOW", "close"],
                3,
                None,
            ),
            Some(ScriptTiming::Deferred),
        );
        assert_eq!(
            reg.script_timing("wm", &["prot", ".w", "WM_DELETE_WINDOW", "close"], 3, None,),
            Some(ScriptTiming::Deferred),
            "wm protocol's unique prefix must not fall back to same-invocation timing",
        );
        assert_eq!(
            reg.script_timing("send", &["other", "work"], 1, None),
            Some(ScriptTiming::SameInvocation),
        );
        assert_eq!(
            reg.script_timing("send", &["-async", "other", "work"], 2, None,),
            Some(ScriptTiming::Deferred),
        );
        assert_eq!(
            reg.script_timing("send", &["-async", "other", "work", "argument"], 2, None,),
            None,
            "a concatenated multi-word script is not a fictional Body position",
        );
        assert_eq!(
            reg.script_timing(
                "selection",
                &["handle", "-type", "UTF8_STRING", ".w", "provide"],
                4,
                None,
            ),
            Some(ScriptTiming::Deferred),
        );
        assert_eq!(
            reg.script_timing(
                "selection",
                &["h", "-type", "UTF8_STRING", ".w", "provide"],
                4,
                None,
            ),
            Some(ScriptTiming::Deferred),
            "selection handle's unique prefix must select its positional timing resolver",
        );
        assert_eq!(
            reg.script_timing("selection", &["o", "-command", "lost", ".w"], 2, None,),
            Some(ScriptTiming::Deferred),
            "subcommand option timing must use the same unique-prefix resolution",
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn command_prefix_hosts_report_their_exact_phase() {
        use crate::hover::ScriptTiming;

        let reg = CommandRegistry::build_default();
        let cases: &[(&str, &[&str], usize, ScriptTiming)] = &[
            // Immediate consumers execute the prefix before returning.
            (
                "lsort",
                &["-command", "compare", "{b a}"],
                1,
                ScriptTiming::SameInvocation,
            ),
            (
                "coroprobe",
                &["worker", "inspect"],
                1,
                ScriptTiming::SameInvocation,
            ),
            (
                "generator",
                &["reduce", "combine", "0", "values"],
                1,
                ScriptTiming::SameInvocation,
            ),
            // Registration and asynchronous forms store the prefix.
            (
                "socket",
                &["-server", "accept", "0"],
                1,
                ScriptTiming::Deferred,
            ),
            (
                "fcopy",
                &["in", "out", "-command", "done"],
                3,
                ScriptTiming::Deferred,
            ),
            (
                "chan",
                &["copy", "in", "out", "-command", "done"],
                4,
                ScriptTiming::Deferred,
            ),
            (
                "interp",
                &["alias", "", "aliasName", "", "target"],
                4,
                ScriptTiming::Deferred,
            ),
            (
                "interp",
                &["bgerror", "", "handler"],
                2,
                ScriptTiming::Deferred,
            ),
            (
                "namespace",
                &["unknown", "handler"],
                1,
                ScriptTiming::Deferred,
            ),
            (
                "package",
                &["unknown", "handler"],
                1,
                ScriptTiming::Deferred,
            ),
            (
                "coroinject",
                &["worker", "handler"],
                1,
                ScriptTiming::Deferred,
            ),
            (
                "tcltest::customMatch",
                &["mode", "handler"],
                1,
                ScriptTiming::Deferred,
            ),
            (
                "trace",
                &["add", "variable", "v", "write", "handler"],
                4,
                ScriptTiming::Deferred,
            ),
            (
                "trace",
                &["variable", "v", "w", "handler"],
                3,
                ScriptTiming::Deferred,
            ),
            (
                "generator",
                &["map", "transform", "values"],
                1,
                ScriptTiming::Deferred,
            ),
            (
                "hook",
                &["bind", "subject", "name", "observer", "handler"],
                4,
                ScriptTiming::Deferred,
            ),
            (
                "comm::comm",
                &["send", "-command", "handler", "peer", "work"],
                2,
                ScriptTiming::Deferred,
            ),
            (
                "mime::getbody",
                &["token", "-command", "handler"],
                2,
                ScriptTiming::Deferred,
            ),
            (
                "stringprep::register",
                &["profile", "-prohibitedCommand", "handler"],
                2,
                ScriptTiming::Deferred,
            ),
            (
                "tcl::chan::halfpipe",
                &["-close-command", "handler"],
                1,
                ScriptTiming::Deferred,
            ),
            // Removal forms name executable text without running or storing it.
            (
                "trace",
                &["remove", "variable", "v", "write", "handler"],
                4,
                ScriptTiming::ReferenceOnly,
            ),
            (
                "trace",
                &["vdelete", "v", "w", "handler"],
                3,
                ScriptTiming::ReferenceOnly,
            ),
        ];

        for &(command, args, index, expected) in cases {
            assert_eq!(
                reg.script_timing(command, args, index, None),
                Some(expected),
                "wrong phase for {command} {args:?} argument {index}",
            );
        }

        assert_eq!(
            reg.script_timing("trace", &["a", "v", "v", "write", "handler"], 4, None,),
            Some(ScriptTiming::Deferred),
            "unique-prefix subcommands and trace types preserve phase metadata",
        );
    }

    #[test]
    fn option_timing_resolver_overrides_static_default_for_bibtex_input_mode() {
        use crate::hover::ScriptTiming;

        let reg = CommandRegistry::build_default();
        let in_memory = ["-recordcommand", "record", "@book{x}"];
        assert_eq!(
            reg.script_timing("bibtex::parse", &in_memory, 1, None),
            Some(ScriptTiming::SameInvocation),
        );

        let channel = ["-recordcommand", "record", "-channel", "input"];
        assert_eq!(
            reg.script_timing("bibtex::parse", &channel, 1, None),
            Some(ScriptTiming::Deferred),
        );

        let completion = ["-command", "done", "-channel", "input"];
        assert_eq!(
            reg.script_timing("bibtex::parse", &completion, 1, None),
            Some(ScriptTiming::Deferred),
        );
    }

    #[test]
    fn known_stored_tk_command_prefixes_are_deferred() {
        use crate::hover::ScriptTiming;

        let reg = CommandRegistry::build_default();
        let stored = [
            ("canvas", "-xscrollcommand"),
            ("canvas", "-yscrollcommand"),
            ("entry", "-xscrollcommand"),
            ("listbox", "-xscrollcommand"),
            ("listbox", "-yscrollcommand"),
            ("menu", "-tearoffcommand"),
            ("scale", "-command"),
            ("scrollbar", "-command"),
            ("spinbox", "-xscrollcommand"),
            ("text", "-xscrollcommand"),
            ("text", "-yscrollcommand"),
            ("ttk::combobox", "-xscrollcommand"),
            ("ttk::entry", "-xscrollcommand"),
            ("ttk::scale", "-command"),
            ("ttk::scrollbar", "-command"),
            ("ttk::spinbox", "-xscrollcommand"),
            ("ttk::treeview", "-xscrollcommand"),
            ("ttk::treeview", "-yscrollcommand"),
            ("tk_chooseDirectory", "-command"),
            ("tk_getOpenFile", "-command"),
            ("tk_getSaveFile", "-command"),
            ("tk_messageBox", "-command"),
        ];
        for (command, option) in stored {
            assert_eq!(
                reg.script_timing(command, &[".w", option, "callback"], 2, None),
                Some(ScriptTiming::Deferred),
                "{command} {option} stores its command prefix",
            );
        }

        assert_eq!(
            reg.script_timing("text", &["dump", "-command", "visit", "1.0"], 2, None,),
            Some(ScriptTiming::SameInvocation),
        );
        assert_eq!(
            reg.script_timing("ttk::treeview", &["sort", "-command", "compare"], 2, None,),
            Some(ScriptTiming::SameInvocation),
        );
    }

    #[test]
    fn option_value_fixed_arity_emits_n_indices() {
        use crate::hover::OptionValue;
        let options = [opt("-rect", OptionValue::fixed(4, ArgRole::Value, "coord"))];
        let args = ["-rect", "1", "2", "3", "4", "tail"];
        assert_eq!(indices(&options, &args, ArgRole::Value), vec![1, 2, 3, 4]);
    }

    /// `OptionArity::Hook` equivalent of the old bare `Rest` variant —
    /// consumes every remaining word, always valid.
    fn rest_value(args: &[&str], start: usize) -> crate::hover::OptionValueOutcome {
        crate::hover::OptionValueOutcome {
            words: args.len() - start,
            invalid: None,
        }
    }

    #[test]
    fn option_value_rest_arity_stops_at_terminator() {
        let rest = crate::hover::OptionSpec {
            name: "-rest",
            value: crate::hover::OptionValue::Takes(crate::hover::OptionArg {
                arity: crate::hover::OptionArity::Hook(rest_value),
                ..crate::hover::OptionArg::DEFAULT
            }),
            ..crate::hover::OptionSpec::DEFAULT
        };
        let options = [rest];
        let args = ["-rest", "a", "b", "c", "--", "d"];
        // Consumes a, b, c up to `--`, not d.
        assert_eq!(indices(&options, &args, ArgRole::Value), vec![1, 2, 3]);
    }

    #[test]
    fn option_value_terminator_stops_scan() {
        use crate::hover::OptionValue;
        let options = [opt("-command", OptionValue::script())];
        let args = ["--", "-command", "{x}"];
        assert!(indices(&options, &args, ArgRole::Body).is_empty());
    }

    #[test]
    fn option_value_two_way_var_name_emits_for_both_roles() {
        use crate::hover::OptionValue;
        let options = [opt("-textvariable", OptionValue::var_name())];
        let args = ["-textvariable", "myvar"];
        assert_eq!(indices(&options, &args, ArgRole::VarWrite), vec![1]);
        assert_eq!(indices(&options, &args, ArgRole::VarRead), vec![1]);
    }

    #[test]
    fn option_value_alias_matches_and_dynamic_flag_skipped() {
        use crate::hover::OptionValue;
        let options = [opt_with_alias("-command", &["-cmd"], OptionValue::script())];
        // Alias resolves to the same value role.
        assert_eq!(indices(&options, &["-cmd", "{x}"], ArgRole::Body), vec![1]);
        // A `$var` in flag position isn't an option name → treated as a
        // positional, so the real `-command` after it still resolves.
        assert_eq!(
            indices(&options, &["$opt", "v", "-command", "{x}"], ArgRole::Body),
            vec![3]
        );
    }

    #[test]
    fn options_do_not_leak_into_positional_role_queries() {
        // A real command with value-taking options but no role annotations
        // must not surface any option value under Body/VarWrite (inert until
        // annotated).
        let reg = CommandRegistry::build_default();
        let b = reg.arg_indices_for_role("entry", &[".e", "-width", "10"], ArgRole::Body);
        assert!(b.is_empty(), "{b:?}");
    }

    #[test]
    fn command_prefix_option_is_captured_but_never_a_body() {
        // `lsort -command cmp {a b}` — the `-command` value is a CommandPrefix,
        // so it is captured under that role but never returned for a
        // Body query, i.e. a bareword prefix is not recursed as a script.
        let reg = CommandRegistry::build_default();
        let args = ["-command", "cmp", "{a b}"];
        assert!(
            reg.arg_indices_for_role("lsort", &args, ArgRole::Body)
                .is_empty(),
            "a command prefix must not be recursed as a body",
        );
        assert_eq!(
            reg.arg_indices_for_role("lsort", &args, ArgRole::CommandPrefix),
            vec![1],
            "the -command value should carry the CommandPrefix role",
        );
    }

    #[test]
    fn command_prefixes_carry_verified_arities() {
        // Ground-truthed vs real tclsh (stable 8.6→9.0). `command_prefixes`
        // is the single source of truth for both the position and the
        // appended arity.
        let reg = CommandRegistry::build_default();
        // `lsort -command cmp {a b}` → cmp invoked as `cmp x y` (2 appended).
        assert_eq!(
            reg.command_prefixes("lsort", &["-command", "cmp", "{a b}"]),
            vec![(1, AppendedArity::Exactly(2))],
        );
        // `socket -server accept 9000` → accept invoked as `accept ch a p` (3).
        assert_eq!(
            reg.command_prefixes("socket", &["-server", "accept", "9000"]),
            vec![(1, AppendedArity::Exactly(3))],
        );
        // Positional: `tcltest::customMatch mode cmd`
        // → `cmd expected actual` (2).
        assert_eq!(
            reg.command_prefixes("tcltest::customMatch", &["exact", "cmp"]),
            vec![(1, AppendedArity::Exactly(2))],
        );
        // Dynamic resolver: `selection handle window cmd` → the
        // last arg, invoked as `cmd offset maxChars` (2).
        assert_eq!(
            reg.command_prefixes("selection", &["handle", ".w", "getData"]),
            vec![(2, AppendedArity::Exactly(2))],
        );
    }

    #[test]
    fn command_prefixes_cover_core_callback_commands() {
        // Ground-truthed vs real tclsh 8.6/9.0 (stable). Locks in the
        // coverage of trace / interp / tcllib callbacks.
        let reg = CommandRegistry::build_default();
        // `trace add variable v w cb` → cb(name1 name2 op) = 3.
        assert_eq!(
            reg.command_prefixes("trace", &["add", "variable", "v", "write", "cb"]),
            vec![(4, AppendedArity::Exactly(3))],
        );
        // `trace add command c ops cb` → cb(old new op) = 3.
        assert_eq!(
            reg.command_prefixes("trace", &["add", "command", "c", "rename", "cb"]),
            vec![(4, AppendedArity::Exactly(3))],
        );
        // Execution operations select exact callback contracts.
        assert_eq!(
            reg.command_prefixes("trace", &["add", "execution", "c", "enter", "cb"]),
            vec![(4, AppendedArity::Exactly(2))],
        );
        assert_eq!(
            reg.command_prefixes("trace", &["add", "execution", "c", "leave", "cb"]),
            vec![(4, AppendedArity::Exactly(4))],
        );
        assert_eq!(
            reg.command_prefixes("trace", &["add", "execution", "c", "enter leave", "cb"]),
            vec![(
                4,
                AppendedArity::OneOf(crate::AppendedAritySet::from_sorted_unique(&[2, 4]))
            )],
        );
        // Deprecated `trace variable v ops cb` → cb at index 3, 3 appended args.
        assert_eq!(
            reg.command_prefixes("trace", &["variable", "v", "write", "cb"]),
            vec![(3, AppendedArity::Exactly(3))],
        );
        // `interp alias {} a {} target x` (create form) → target at index 3,
        // variadic. The 2-arg query form has no target.
        assert_eq!(
            reg.command_prefixes("interp", &["alias", "{}", "a", "{}", "target"]),
            vec![(4, AppendedArity::Unknown)],
        );
        assert!(
            reg.command_prefixes("interp", &["alias", "{}", "a"])
                .is_empty(),
            "the interp-alias query form has no command prefix",
        );
        // tcllib: `struct::list filter seq cb` (1), `map seq cb` (1),
        // `fold seq init cb` (2).
        assert_eq!(
            reg.command_prefixes("struct::list", &["filter", "$s", "cb"]),
            vec![(2, AppendedArity::Exactly(1))],
        );
        assert_eq!(
            reg.command_prefixes("struct::list", &["fold", "$s", "0", "cb"]),
            vec![(3, AppendedArity::Exactly(2))],
        );
    }

    #[test]
    fn command_prefixes_cover_deferred_core_commands() {
        // Version-gated / resolver-driven callback tails wired in the deferred
        // pass. Ground-truthed vs tclsh 9.0 (all are 8.7/9.0-era surfaces).
        let reg = CommandRegistry::build_default();

        // `regsub -command re str cmdPrefix ?var?` (TIP 463, 9.0): with
        // `-command` the subSpec slot is a prefix called per match with the
        // whole match + capture groups appended (variadic ⇒ AtLeast(1)). The
        // slot index tracks the leading-switch shift.
        assert_eq!(
            reg.command_prefixes("regsub", &["-command", "re", "s", "cb"]),
            vec![(3, AppendedArity::AtLeast(1))],
        );
        assert_eq!(
            reg.command_prefixes("regsub", &["-all", "-command", "re", "s", "cb"]),
            vec![(4, AppendedArity::AtLeast(1))],
        );
        // `-c` is NOT an abbreviation of `-command`: regsub's switch table
        // resolves with Tcl_GetIndexFromObj(..., TCL_EXACT, ...), confirmed
        // live (tclsh 8.6.14: `regsub -c {a} aaa X y` -> `bad option "-c"`)
        // and against the real `Tcl_RegsubObjCmd` C source. Only the exact
        // spelling `-command` enables command-prefix mode.
        assert_eq!(
            reg.command_prefixes("regsub", &["-c", "re", "s", "cb"]),
            Vec::new(),
        );
        // Without `-command`, subSpec is a replacement template, not a prefix.
        assert!(
            reg.command_prefixes("regsub", &["re", "s", "template"])
                .is_empty(),
            "plain regsub subSpec is not a command prefix",
        );
        // `--` terminates switches, so a following `-command`-looking word is a
        // pattern, not the flag.
        assert!(
            reg.command_prefixes("regsub", &["--", "-command", "s", "template"])
                .is_empty(),
            "`--` disables -command detection",
        );

        // `namespace unknown handler` → handler(cmd ?arg...?) = AtLeast(1). The
        // zero-arg query form carries no prefix.
        assert_eq!(
            reg.command_prefixes("namespace", &["unknown", "handler"]),
            vec![(1, AppendedArity::AtLeast(1))],
        );
        assert!(
            reg.command_prefixes("namespace", &["unknown"]).is_empty(),
            "the namespace-unknown query form has no command prefix",
        );

        // `package unknown handler` → handler(name requirement ?requirement
        // ...?) = AtLeast(2): verified empirically on tclsh 8.6.14 that Tcl
        // always appends the package name *plus* at least one requirement
        // word, synthesising a "0-" placeholder when `package require` was
        // given none itself — never just the bare name, so AtLeast(2), not
        // AtLeast(1) (see the fuller note on `package_.rs`'s `unknown`
        // subcommand).
        assert_eq!(
            reg.command_prefixes("package", &["unknown", "handler"]),
            vec![(1, AppendedArity::AtLeast(2))],
        );
        assert!(
            reg.command_prefixes("package", &["unknown"]).is_empty(),
            "the package-unknown query form has no command prefix",
        );

        // `coroinject coroName command ?arg...?` — per the Tcl 9.0/9.1
        // coroutine(n) manpage, exactly two more words are appended when the
        // injected command runs: the name of the command that suspended the
        // coroutine (yield or yieldto) and its current resumption value.
        assert_eq!(
            reg.command_prefixes("coroinject", &["myCoro", "cb", "x"]),
            vec![(1, AppendedArity::Exactly(2))],
        );
        // `coroprobe coroName command ?arg...?` runs command immediately
        // inside the suspended coroutine (not deferred through a yield/
        // yieldto resumption), so no fixed extra-argument count is
        // documented -- it stays a reference-only prefix (Unknown).
        assert_eq!(
            reg.command_prefixes("coroprobe", &["myCoro", "cb"]),
            vec![(1, AppendedArity::Unknown)],
        );

        // `chan create mode cmdPrefix` / `chan push channelId cmdPrefix` — the
        // reflected-channel/transform handler is invoked as `cmdPrefix
        // subcommand handle ?args...?` ⇒ AtLeast(2).
        assert_eq!(
            reg.command_prefixes("chan", &["create", "rw", "handler"]),
            vec![(2, AppendedArity::AtLeast(2))],
        );
        assert_eq!(
            reg.command_prefixes("chan", &["push", "$ch", "xform"]),
            vec![(2, AppendedArity::AtLeast(2))],
        );
    }

    #[test]
    fn command_prefixes_cover_tcllib_callbacks() {
        // tcllib callback tails wired in the deferred pass.  Fixed arities are
        // ground-truthed against the package man pages; ambiguous/variadic tails
        // are Unknown (reference-only).
        let reg = CommandRegistry::build_default();

        // `struct::list split seq cmdprefix` — the twin of filter: cmdprefix(el).
        assert_eq!(
            reg.command_prefixes("struct::list", &["split", "$s", "cb"]),
            vec![(2, AppendedArity::Exactly(1))],
        );
        // `fileutil::find basedir filtercmd` — filtercmd(name).  Shorter forms
        // carry no prefix (idx≥argc dropped).
        assert_eq!(
            reg.command_prefixes("fileutil::find", &["/base", "flt"]),
            vec![(1, AppendedArity::Exactly(1))],
        );
        assert!(
            reg.command_prefixes("fileutil::find", &["/base"])
                .is_empty(),
            "the basedir-only fileutil::find form has no filter prefix",
        );

        // generator functional ops: reference-only (multi-value yield ⇒ Unknown).
        assert_eq!(
            reg.command_prefixes("generator", &["map", "fn", "$g"]),
            vec![(1, AppendedArity::Unknown)],
        );
        assert_eq!(
            reg.command_prefixes("generator", &["filter", "pred", "$g"]),
            vec![(1, AppendedArity::Unknown)],
        );

        // math::calculus func callbacks (man-page-pinned fixed arities).
        assert_eq!(
            reg.command_prefixes("math::calculus::integral", &["0", "1", "100", "f"]),
            vec![(3, AppendedArity::Exactly(1))],
        );
        assert_eq!(
            reg.command_prefixes("math::calculus::integral3D", &["xi", "yi", "zi", "f"]),
            vec![(3, AppendedArity::Exactly(3))],
        );
        // `newtonRaphson func deriv initval` — two prefixes, each f(x).
        assert_eq!(
            reg.command_prefixes("math::calculus::newtonRaphson", &["f", "d", "0.5"]),
            vec![
                (0, AppendedArity::Exactly(1)),
                (1, AppendedArity::Exactly(1)),
            ],
        );
        // `math::probopt::pso function bounds ?args?` — objective(coordVec).
        assert_eq!(
            reg.command_prefixes("math::probopt::pso", &["obj", "bnds", "-iter", "50"]),
            vec![(0, AppendedArity::Exactly(1))],
        );

        // log message-writer callbacks — `cmd level text` (Exactly(2)).
        assert_eq!(
            reg.command_prefixes("log::lvCmd", &["debug", "writer"]),
            vec![(1, AppendedArity::Exactly(2))],
        );
        assert_eq!(
            reg.command_prefixes("log::lvCmdForall", &["writer"]),
            vec![(0, AppendedArity::Exactly(2))],
        );
        // `uevent::bind tag event command` — command(tag event ?details?).
        assert_eq!(
            reg.command_prefixes("uevent::bind", &["tag", "ev", "cb"]),
            vec![(2, AppendedArity::AtLeast(2))],
        );

        // `hook bind subject hook observer binding` — the 4-word set form names
        // a command prefix (Unknown appended: the count is whatever the matching
        // `hook call` passes); the shorter query forms name none.
        assert_eq!(
            reg.command_prefixes("hook", &["bind", "sub", "hk", "obs", "cb"]),
            vec![(4, AppendedArity::Unknown)],
        );
        assert!(
            reg.command_prefixes("hook", &["bind", "sub", "hk", "obs"])
                .is_empty(),
            "the 3-arg `hook bind` query form has no callback prefix",
        );

        // `processman::onexit id cmd` — `cmd` is a deferred *script* (`eval $cmd`,
        // 0 appended), NOT a command prefix: it must declare none.
        assert!(
            reg.command_prefixes("processman::onexit", &["$pid", "cb"])
                .is_empty(),
            "processman::onexit cmd is a script body, not a command prefix",
        );
        assert_eq!(
            reg.get("processman::onexit")
                .and_then(|s| s.arg_roles.iter().find(|(i, _)| *i == 1))
                .map(|(_, r)| *r),
            Some(ArgRole::Body),
            "processman::onexit cmd (index 1) must carry the Body script role",
        );
    }

    #[test]
    fn command_prefixes_cover_option_value_callbacks() {
        // Option-value callbacks — the prefix is the value of a named `-flag`,
        // resolved through each command's `OptionSpec` array.  Arities are
        // ground-truthed against tcllib source (verified by re-running the exact
        // `uplevel`/`eval`/`{*}` idioms in tclsh — `uplevel`/`eval` re-split a
        // `[list …]` word, `[list {*}pfx {*}args]` keeps one word per element).
        let reg = CommandRegistry::build_default();

        // `mime::getbody token -command cb` — async body callback.  uplevel
        // re-splits `[list end]` → 1 word, `[list data $c]` → 2 ⇒ AtLeast(1).
        assert_eq!(
            reg.command_prefixes("mime::getbody", &["tok", "-command", "cb"]),
            vec![(2, AppendedArity::AtLeast(1))],
        );
        // `-decode` before `-command` is a value-less flag: the scan skips it
        // without swallowing the callback.
        assert_eq!(
            reg.command_prefixes("mime::getbody", &["tok", "-decode", "-command", "cb"]),
            vec![(3, AppendedArity::AtLeast(1))],
        );

        // `smtp::sendmessage tok -tlspolicy pol` — `eval $pol [list $code]
        // [list $diag]` ⇒ Exactly(2).  A preceding value-taking option's value
        // is skipped, not mistaken for the callback.
        assert_eq!(
            reg.command_prefixes("smtp::sendmessage", &["tok", "-tlspolicy", "pol"]),
            vec![(2, AppendedArity::Exactly(2))],
        );
        assert_eq!(
            reg.command_prefixes(
                "smtp::sendmessage",
                &["tok", "-servers", "mail.x", "-tlspolicy", "pol"],
            ),
            vec![(4, AppendedArity::Exactly(2))],
        );

        // `comm::comm send -command cb id cmd` — 7 `-key value` reply pairs ⇒
        // Exactly(14).  Subcommand-relative option scan offsets by 1.
        assert_eq!(
            reg.command_prefixes("comm::comm", &["send", "-command", "cb", "id", "cmd"]),
            vec![(2, AppendedArity::Exactly(14))],
        );

        // `bibtex::parse` — every callback prepends the parser token, then its
        // own payload words: `-command`/`-*command` ⇒ Exactly(2), except
        // `-recordcommand` ⇒ Exactly(4) (token type key recdata).
        assert_eq!(
            reg.command_prefixes("bibtex::parse", &["-recordcommand", "cb", "text"]),
            vec![(1, AppendedArity::Exactly(4))],
        );
        assert_eq!(
            reg.command_prefixes("bibtex::parse", &["-command", "cb"]),
            vec![(1, AppendedArity::Exactly(2))],
        );
        assert_eq!(
            reg.command_prefixes("bibtex::parse", &["-progresscommand", "cb"]),
            vec![(1, AppendedArity::Exactly(2))],
        );

        // `tcl::chan::halfpipe` — clean `[list {*}pfx {*}args]` idiom: write
        // appends (chan bytes) ⇒ 2, empty/close append (chan) ⇒ 1.  No
        // `-read-command` exists.
        assert_eq!(
            reg.command_prefixes("tcl::chan::halfpipe", &["-write-command", "cb"]),
            vec![(1, AppendedArity::Exactly(2))],
        );
        assert_eq!(
            reg.command_prefixes("tcl::chan::halfpipe", &["-close-command", "cb"]),
            vec![(1, AppendedArity::Exactly(1))],
        );
        assert_eq!(
            reg.command_prefixes("tcl::chan::halfpipe", &["-empty-command", "cb"]),
            vec![(1, AppendedArity::Exactly(1))],
        );
        assert!(
            reg.command_prefixes("tcl::chan::halfpipe", &["-read-command", "cb"])
                .is_empty(),
            "halfpipe has no -read-command",
        );
    }

    #[test]
    fn instance_method_command_prefixes_cover_struct_graph_and_tree() {
        // Object-instance method callbacks — the prefix is on a method of a
        // created object command (`$g walk … -command cb`, `$t walkproc … cb`),
        // resolved through the class's ObjectClassSpec.  Indices are relative to
        // the words after the method name.
        let reg = CommandRegistry::build_default();

        // struct::graph `walk node … -command cb` — option-value prefix,
        // Exactly(3) (action graphName node).
        assert_eq!(
            reg.instance_method_command_prefixes(
                "struct::graph",
                "walk",
                &["root", "-order", "pre", "-command", "cb"],
            ),
            vec![(4, AppendedArity::Exactly(3))],
        );
        assert_eq!(
            reg.instance_method_command_prefixes(
                "struct::graph",
                "walk",
                &["root", "-command", "cb"]
            ),
            vec![(2, AppendedArity::Exactly(3))],
        );

        // struct::tree `walkproc node … cmdprefix` — trailing positional prefix
        // (resolver), Exactly(3) (tree node action).  The prefix is the final
        // word regardless of intervening `-order`/`-type` options.
        assert_eq!(
            reg.instance_method_command_prefixes("struct::tree", "walkproc", &["root", "cb"]),
            vec![(1, AppendedArity::Exactly(3))],
        );
        assert_eq!(
            reg.instance_method_command_prefixes(
                "struct::tree",
                "walkproc",
                &["root", "-type", "dfs", "cb"],
            ),
            vec![(3, AppendedArity::Exactly(3))],
        );
        // `walkproc node` with no prefix word yet names none.
        assert!(
            reg.instance_method_command_prefixes("struct::tree", "walkproc", &["root"])
                .is_empty(),
            "a walkproc with only the node names no prefix",
        );
        // An unmodelled method / class resolves to nothing.
        assert!(
            reg.instance_method_command_prefixes("struct::graph", "get", &["x"])
                .is_empty(),
            "an unmodelled instance method has no command prefix",
        );
    }

    #[test]
    fn tk_command_options_classified_prefix_vs_script() {
        // The Tk `script()→command_prefix` conversion (separate commit, highest
        // risk).  Locks in the classification: appended-arg callbacks are
        // prefixes (references / call-graph / W123 / arity); verbatim scripts and
        // percent-substitution callbacks stay `script()` (Body, not recorded as a
        // reference).  Ground truth: Tk 8.6/9.0 man pages.
        let reg = CommandRegistry::build_default();

        // PREFIXES — scroll callbacks append `first last` (2).
        for widget in ["listbox", "text", "canvas", "entry", "spinbox"] {
            assert_eq!(
                reg.command_prefixes(widget, &[".w", "-xscrollcommand", "cb"]),
                vec![(2, AppendedArity::Exactly(2))],
                "{widget} -xscrollcommand must be a prefix appending 2",
            );
        }
        // scale / ttk::scale append the new value (1).
        assert_eq!(
            reg.command_prefixes("scale", &[".s", "-command", "cb"]),
            vec![(2, AppendedArity::Exactly(1))],
        );
        assert_eq!(
            reg.command_prefixes("ttk::scale", &[".s", "-command", "cb"]),
            vec![(2, AppendedArity::Exactly(1))],
        );
        // scrollbar -command: `moveto frac` (2) or `scroll n units` (3).
        assert_eq!(
            reg.command_prefixes("scrollbar", &[".sb", "-command", "cb"]),
            vec![(
                2,
                AppendedArity::OneOf(crate::AppendedAritySet::from_sorted_unique(&[2, 3]))
            )],
        );
        // menu -tearoffcommand appends the parent + torn-off menu paths (2).
        assert_eq!(
            reg.command_prefixes("menu", &[".m", "-tearoffcommand", "cb"]),
            vec![(2, AppendedArity::Exactly(2))],
        );

        // NOT prefixes — verbatim action scripts and percent-substitution
        // callbacks are `script()`, never recorded as a command reference.
        for (widget, opt) in [
            ("button", "-command"),
            ("checkbutton", "-command"),
            ("radiobutton", "-command"),
            ("menu", "-command"),
            ("menu", "-postcommand"),
            ("ttk::combobox", "-postcommand"),
            ("spinbox", "-command"), // percent-substitution (%W %s %d)
            ("spinbox", "-validatecommand"), // percent-substitution
            ("entry", "-validatecommand"), // percent-substitution
            ("entry", "-invalidcommand"), // percent-substitution
        ] {
            assert!(
                reg.command_prefixes(widget, &[".w", opt, "cb"]).is_empty(),
                "{widget} {opt} must stay a script, not a command prefix",
            );
        }
    }

    #[test]
    fn commands_naming_a_cmdprefix_declare_a_command_prefix() {
        // Drift guard: any command whose synopsis literally names a `cmdprefix`
        // argument must declare a `CommandPrefix` (static table, resolver, or
        // command-prefix option) so callbacks light up references / call-graph /
        // W123 / arity.  The allowlist holds genuinely-deferred callbacks that
        // still need modelling; it is empty now that the option-value
        // callbacks (`mime::getbody -command`, …) carry `OptionSpec` arrays.
        const DEFERRED_OPTION_PREFIX: &[&str] = &[];
        let reg = CommandRegistry::build_default();
        let mut gaps = Vec::new();
        for name in reg.command_names() {
            if DEFERRED_OPTION_PREFIX.contains(&name) {
                continue;
            }
            let spec = reg.get(name).expect("registered");
            let mut synopses: Vec<&str> = Vec::new();
            if let Some(h) = &spec.hover {
                synopses.extend(h.synopsis.iter().copied());
            }
            synopses.extend(spec.forms.iter().map(|f| f.synopsis));
            synopses.extend(spec.subcommands.iter().map(|s| s.synopsis));
            for syn in synopses {
                if !syn.to_ascii_lowercase().contains("cmdprefix") {
                    continue;
                }
                // Probe with the synopsis words after the command name; a
                // declared prefix yields a non-empty result.  Strip the `?…?`
                // optionality markers so an option-value prefix
                // (`?-command cmdprefix?`) presents its bare `-command` /
                // `cmdprefix` words to the option scanner.
                let args: Vec<&str> = syn
                    .split_whitespace()
                    .skip(1)
                    .map(|w| w.trim_matches('?'))
                    .collect();
                if reg.command_prefixes(name, &args).is_empty() {
                    gaps.push(format!("{name}: {syn}"));
                }
            }
        }
        gaps.sort();
        assert!(
            gaps.is_empty(),
            "commands whose synopsis names a cmdprefix but declare no CommandPrefix:\n{}",
            gaps.join("\n"),
        );
    }

    #[test]
    fn arg_indices_for_role_command_prefix_matches_command_prefixes() {
        // The delegation invariant: `arg_indices_for_role(CommandPrefix)` is
        // exactly the positions `command_prefixes` reports — so highlighting,
        // param-traits, and the call-reference extractor never drift.
        let reg = CommandRegistry::build_default();
        for (name, args) in [
            ("lsort", &["-command", "cmp", "{a b}"][..]),
            ("socket", &["-server", "accept", "9000"][..]),
            ("tcltest::customMatch", &["exact", "cmp"][..]),
            ("selection", &["handle", ".w", "getData"][..]),
            ("regsub", &["-command", "re", "s", "cb"][..]),
            ("namespace", &["unknown", "handler"][..]),
            ("package", &["unknown", "handler"][..]),
            ("coroinject", &["myCoro", "cb", "x"][..]),
        ] {
            let via_role = reg.arg_indices_for_role(name, args, ArgRole::CommandPrefix);
            let via_prefixes: Vec<usize> = reg
                .command_prefixes(name, args)
                .into_iter()
                .map(|(i, _)| i)
                .collect();
            assert_eq!(via_role, via_prefixes, "delegation mismatch for {name}");
        }
    }

    #[test]
    fn namespace_name_option_carries_name_role() {
        // `interp invokehidden -namespace ns cmd` — the `-namespace` value is a
        // symbolic (namespace) name: captured declaratively for a
        // Name query, never for Body/VarWrite (not recursed, not a var def).
        let reg = CommandRegistry::build_default();
        let args = ["invokehidden", "-namespace", "ns", "cmd"];
        assert_eq!(
            reg.arg_indices_for_role("interp", &args, ArgRole::Name),
            vec![2],
            "the -namespace value should carry the Name role",
        );
        assert!(
            reg.arg_indices_for_role("interp", &args, ArgRole::Body)
                .is_empty()
                && reg
                    .arg_indices_for_role("interp", &args, ArgRole::VarWrite)
                    .is_empty(),
            "a name value must not be recursed or treated as a variable",
        );
    }

    #[test]
    fn bind_script_form_recurses_only_the_trailing_script() {
        // `bind $w <KeyPress> {…}` binds a script: the third
        // argument is a deferred event-handler body and must be recursed for
        // highlighting.  The `bind tag` / `bind tag sequence` query forms carry
        // no script and must not surface a Body.
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.arg_indices_for_role("bind", &["$w", "<KeyPress>", "{…}"], ArgRole::Body),
            vec![2],
            "the trailing script of the three-argument form is a body",
        );
        // The `+script` append form is still the trailing argument.
        assert_eq!(
            reg.arg_indices_for_role("bind", &[".b", "<Enter>", "+{puts hi}"], ArgRole::Body),
            vec![2],
        );
        assert!(
            reg.arg_indices_for_role("bind", &["$w"], ArgRole::Body)
                .is_empty(),
            "the single-tag query form has no script",
        );
        assert!(
            reg.arg_indices_for_role("bind", &["$w", "<KeyPress>"], ArgRole::Body)
                .is_empty(),
            "the tag+sequence query form has no script",
        );
    }

    #[test]
    fn plus_appends_only_where_tk_appends_a_binding() {
        // Tk 8.6.18 / 9.0.5: `bind`, `canvas bind` and `text tag bind` append
        // a `+script`; `ttk::treeview tag bind` stores the `+` and replaces.
        let reg = CommandRegistry::build_default();
        assert!(reg.plus_appends_script("bind", &[".b", "<Enter>", "+x"], 2, None));
        assert!(reg.plus_appends_script("canvas", &["bind", "t", "<B>", "+x"], 3, None));
        assert!(reg.plus_appends_script("text", &["tag", "bind", "t", "<B>", "+x"], 4, None));
        assert!(!reg.plus_appends_script(
            "ttk::treeview",
            &["tag", "bind", "t", "<B>", "+x"],
            4,
            None
        ));
        assert!(!reg.plus_appends_script("bind", &[".b", "<Enter>", "+x"], 1, None));
        assert!(!reg.plus_appends_script("eval", &["+x"], 0, None));
        assert!(!reg.plus_appends_script("uplevel", &["1", "+x"], 1, None));
    }

    #[test]
    fn wm_protocol_handler_is_a_body() {
        // `wm protocol . WM_DELETE_WINDOW {script}` registers a deferred
        // handler script as its third argument; the query forms carry none.
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.arg_indices_for_role(
                "wm",
                &["protocol", ".", "WM_DELETE_WINDOW", "{exit}"],
                ArgRole::Body,
            ),
            // subcommand path offsets by +1 for the `protocol` word.
            vec![3],
            "the wm protocol handler command is a script body",
        );
        assert!(
            reg.arg_indices_for_role("wm", &["protocol", ".", "WM_DELETE_WINDOW"], ArgRole::Body)
                .is_empty(),
            "the two-argument `wm protocol window name` query form has no script",
        );
        assert!(
            reg.arg_indices_for_role("wm", &["protocol", "."], ArgRole::Body)
                .is_empty(),
            "the one-argument `wm protocol window` query form has no script",
        );
    }

    #[test]
    fn canvas_bind_subcommand_script_is_a_body() {
        // `pathName bind tagOrId sequence script` binds a deferred handler.
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.arg_indices_for_role(
                "canvas",
                &["bind", "item", "<Button>", "{p}"],
                ArgRole::Body
            ),
            vec![3],
            "the canvas bind subcommand's trailing script is a body",
        );
        assert!(
            reg.arg_indices_for_role("canvas", &["bind", "item", "<Button>"], ArgRole::Body)
                .is_empty(),
            "the canvas bind query form has no script",
        );
    }

    #[test]
    fn ttk_widgets_require_tk_8_5() {
        // ttk (themed Tk) widgets were introduced in Tk 8.5, so they must be
        // gated out when only an older Tk is guaranteed by `package require`.
        let reg = CommandRegistry::build_default();
        for name in [
            "ttk::button",
            "ttk::treeview",
            "ttk::notebook",
            "ttk::style",
        ] {
            let spec = reg.get(name).unwrap_or_else(|| panic!("{name} registered"));
            assert!(
                !spec.available_for_version(Some("8.4")),
                "{name} must not be available under Tk 8.4",
            );
            assert!(
                spec.available_for_version(Some("8.5")),
                "{name} must be available under Tk 8.5",
            );
            assert!(
                spec.available_for_version(None),
                "{name} must be permissive when no Tk version is pinned",
            );
        }
    }

    #[test]
    fn text_tag_bind_script_is_a_body() {
        // `pathName tag bind tagName sequence script` binds a deferred
        // event-handler script as its trailing word.
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.arg_indices_for_role(
                "text",
                &["tag", "bind", "sel", "<Key>", "{p}"],
                ArgRole::Body,
            ),
            // `tag` subcommand offset (+1) plus index 3 within the tag args.
            vec![4],
            "the text tag bind trailing script is a body",
        );
        assert!(
            reg.arg_indices_for_role("text", &["tag", "add", "sel", "1.0", "end"], ArgRole::Body)
                .is_empty(),
            "non-bind tag subcommands carry no script",
        );
    }

    #[test]
    fn selection_handle_command_is_a_command_prefix() {
        // `selection handle window command` — the trailing command is a
        // prefix Tk appends offset/maxChars to, not a recursed script body.
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.arg_indices_for_role(
                "selection",
                &["handle", ".w", "getData"],
                ArgRole::CommandPrefix
            ),
            vec![2],
            "the selection handle command prefix is captured",
        );
        assert!(
            reg.arg_indices_for_role("selection", &["handle", ".w", "getData"], ArgRole::Body)
                .is_empty(),
            "a command prefix is not recursed as a script body",
        );
        // With leading option/value pairs the command is still the last arg.
        assert_eq!(
            reg.arg_indices_for_role(
                "selection",
                &["handle", "-format", "STRING", ".w", "getData"],
                ArgRole::CommandPrefix,
            ),
            vec![4],
        );
    }

    #[test]
    fn writes_first_arg_variable_membership() {
        let reg = CommandRegistry::build_default();
        // TP: the five first-arg writers.
        for cmd in ["set", "append", "lappend", "incr", "lset"] {
            assert!(reg.writes_first_arg_variable(cmd), "{cmd} writes arg 0");
        }
        // FP guards: `unset` destroys (not a write); value-taking and
        // unknown commands are out.
        for cmd in ["unset", "puts", "llength", "foreach", "nosuchcmd"] {
            assert!(!reg.writes_first_arg_variable(cmd), "{cmd} must not match");
        }
    }

    #[test]
    fn rmw_first_arg_variable_membership() {
        let reg = CommandRegistry::build_default();
        // TP: read-modify-write commands fold the current value in.
        for cmd in ["append", "lappend", "incr", "lset"] {
            assert!(reg.rmw_first_arg_variable(cmd), "{cmd} is RMW");
        }
        // FP guards: a whole-value `set` is rename-safe; `unset` destroys.
        for cmd in ["set", "unset", "puts", "nosuchcmd"] {
            assert!(!reg.rmw_first_arg_variable(cmd), "{cmd} must not match");
        }
    }

    /// The memo behind `object_command_method` must not outlive the command
    /// table it was read from.
    #[test]
    fn object_command_methods_follow_an_inserted_surface() {
        let mut registry = CommandRegistry::build_default();
        assert!(registry.is_destructive_object_method("destroy"));
        let surface = registry
            .by_name
            .values()
            .filter_map(|specs| specs.last())
            .find(|spec| spec.traits.contains(Traits::OBJECT_COMMAND_SURFACE))
            .copied()
            .expect("an object-command surface");
        registry.insert(CommandSpec {
            name: "::another::surface",
            ..surface.clone()
        });
        assert!(
            registry.object_command_method("destroy").is_none(),
            "two surfaces declare it, so the word names neither"
        );
    }

    #[test]
    fn commands_with_trait_query() {
        let reg = CommandRegistry::build_default();
        let control_flow = reg.commands_with_trait(Traits::CONTROL_FLOW);
        assert!(control_flow.contains(&"for"));
        assert!(control_flow.contains(&"if"));
        assert!(control_flow.contains(&"while"));
        assert!(!control_flow.contains(&"puts"));
    }

    fn assert_effective_semantics_match_uncached_queries(registry: &CommandRegistry) {
        let index = registry.effective_semantics();
        let expected_bindings: BTreeSet<String> = registry
            .command_names()
            .map(tcl_syntax::naming::normalise_qualified_name)
            .collect();
        let expected_handlers: BTreeSet<String> = registry
            .commands_with_trait(Traits::UNRESOLVED_COMMAND_HANDLER)
            .into_iter()
            .map(tcl_syntax::naming::normalise_qualified_name)
            .collect();
        assert_eq!(index.binding_names(), &expected_bindings);
        assert_eq!(index.unresolved_command_handlers(), &expected_handlers);

        for name in registry.command_names() {
            let expected = match registry.own_surface_query() {
                Some(query) => registry.get_for_surface(name, Some(query)),
                None => registry.get(name),
            };
            let actual = index.command(name);
            assert_eq!(
                actual.map(EffectiveCommandSemantics::traits),
                expected.map(|spec| spec.traits)
            );
            assert_eq!(
                actual.and_then(EffectiveCommandSemantics::lowering_hook),
                expected.and_then(|spec| spec.lowering_hook),
                "lowering hook mismatch for {name}"
            );
        }
    }

    #[test]
    fn effective_semantics_cache_matches_default_and_exact_release_queries() {
        assert_effective_semantics_match_uncached_queries(&CommandRegistry::build_default());
        for dialect in ["tcl8.4", "tcl9.0"] {
            assert_effective_semantics_match_uncached_queries(
                crate::model::ingress::static_context_for(dialect).commands(),
            );
        }
    }

    /// A fresh interpreter holds the namespaces of the builtins it ships and
    /// their ancestors, and nothing a library procedure or analysis-only name
    /// suggests (#2424).
    #[test]
    fn interpreter_namespaces_hold_only_shipped_builtins() {
        for (dialect, present, absent) in [
            (
                "tcl8.6",
                &["::tcl", "::tcl::mathfunc", "::tcl::dict"][..],
                &["::regex", "::regexp", "::pkg", "::ip"][..],
            ),
            ("tcl8.4", &[][..], &["::tcl::mathfunc", "::regex"][..]),
        ] {
            let registry = crate::model::ingress::static_context_for(dialect).commands();
            let semantics = registry.effective_semantics();
            let namespaces = semantics.interpreter_namespaces();
            for name in present {
                assert!(
                    namespaces.contains(*name),
                    "{dialect} {name}: {namespaces:?}"
                );
            }
            for name in absent {
                assert!(
                    !namespaces.contains(*name),
                    "{dialect} {name}: {namespaces:?}"
                );
            }
        }
    }

    /// An implementation command names the ensemble that dispatches to it,
    /// for the spec-declared `::tcl::dict` and the core ensembles alike
    /// (tclsh 8.5 to 9.1 run a `proc ::tcl::string::length` for
    /// `string length`), but only on a subcommand the ensemble maps (#2423).
    #[test]
    fn an_implementation_command_names_its_ensemble() {
        let registry = crate::model::ingress::static_context_for("tcl8.6").commands();
        for (name, ensemble) in [
            ("::tcl::dict::size", Some("::dict")),
            ("tcl::dict::size", Some("::dict")),
            ("::tcl::string::length", Some("::string")),
            ("::tcl::info::exists", Some("::info")),
            // Nested ensembles map to the top-level command, but only on a
            // format the nested ensemble dispatches (#2423).
            ("::tcl::binary::encode::base64", Some("::binary")),
            ("tcl::binary::decode::hex", Some("::binary")),
            ("::tcl::binary::encode::rot13", None),
            ("::oo::InfoObject::isa", Some("::info")),
            ("::oo::InfoClass::methods", Some("::info")),
            ("::tcl::dict::mycustom", None),
            ("::tcl::chan::memchan", None),
            ("::oo::Helpers::link", None),
            ("::n::size", None),
            ("::dict", None),
            ("size", None),
        ] {
            assert_eq!(
                registry.ensemble_implemented_by(name).as_deref(),
                ensemble,
                "{name}"
            );
        }
    }

    /// Every implementation namespace an ensemble dispatches to is a
    /// namespace the fresh interpreter holds, from the same seed, and only
    /// on the releases where tclsh has it: 8.5 has `::tcl::string` and
    /// `::tcl::clock` but no `::tcl::array` and no nested ensembles, 8.4
    /// has neither, and on 8.5 `clock` is not yet an ensemble.
    #[test]
    fn ensemble_implementation_namespaces_are_interpreter_namespaces() {
        for (dialect, present, absent) in [
            (
                "tcl8.6",
                &[
                    "::tcl::string",
                    "::tcl::info",
                    "::tcl::array",
                    "::tcl::binary::encode",
                    "::oo::InfoObject",
                ][..],
                &[][..],
            ),
            (
                "tcl8.5",
                &["::tcl::string", "::tcl::dict", "::tcl::clock"][..],
                &["::tcl::array", "::tcl::binary", "::tcl::binary::encode"][..],
            ),
            (
                "tcl8.4",
                &[][..],
                &["::tcl::string", "::tcl::dict", "::tcl::clock"][..],
            ),
        ] {
            let registry = crate::model::ingress::static_context_for(dialect).commands();
            let semantics = registry.effective_semantics();
            let namespaces = semantics.interpreter_namespaces();
            for namespace in semantics.topology.ensembles_by_implementation.keys() {
                assert!(
                    namespaces.contains(namespace),
                    "{dialect} {namespace}: {namespaces:?}"
                );
            }
            for name in present {
                assert!(
                    namespaces.contains(*name),
                    "{dialect} {name}: {namespaces:?}"
                );
            }
            for name in absent {
                assert!(
                    !namespaces.contains(*name),
                    "{dialect} {name}: {namespaces:?}"
                );
            }
        }
        let tcl85 = crate::model::ingress::static_context_for("tcl8.5").commands();
        assert_eq!(
            tcl85
                .ensemble_implemented_by("::tcl::string::length")
                .as_deref(),
            Some("::string")
        );
        assert_eq!(tcl85.ensemble_implemented_by("::tcl::clock::format"), None);
        assert_eq!(
            tcl85.ensemble_implemented_by("::tcl::binary::encode::base64"),
            None
        );
        let tcl84 = crate::model::ingress::static_context_for("tcl8.4").commands();
        assert_eq!(tcl84.ensemble_implemented_by("::tcl::string::length"), None);
    }

    #[test]
    fn effective_semantics_cache_is_reused_and_invalidated_by_overlay() {
        let mut registry = CommandRegistry::build_default();
        let before = registry.effective_semantics();
        assert!(Arc::ptr_eq(&before, &registry.effective_semantics()));

        // `insert` is the same authored-overlay seam used by the SpecTcl
        // installer after it has specialised a pack command.
        let mut overlay = registry.get("puts").expect("puts spec").clone();
        overlay.traits |= Traits::UNRESOLVED_COMMAND_HANDLER | Traits::CATCHABLE_THROW;
        registry.insert(overlay);

        let after = registry.effective_semantics();
        assert!(!Arc::ptr_eq(&before, &after));
        assert!(after.unresolved_command_handlers().contains("::puts"));
        assert!(
            after
                .command("puts")
                .is_some_and(|facts| facts.has_traits(Traits::CATCHABLE_THROW))
        );
        assert_effective_semantics_match_uncached_queries(&registry);
    }

    #[test]
    fn constructor_surface_cache_tracks_shadowing_and_arity() {
        use crate::definer::{ManufacturerMethod, MemberVisibility};

        const METHODS: &[ManufacturerMethod] = &[ManufacturerMethod {
            keyword: "test-constructor",
            visibility: MemberVisibility::Exported,
            names_instance_at: Some(1),
            definition_body_at: None,
            constructor_args_from: 2,
        }];
        let mut registry = CommandRegistry::build_default();
        assert!(!registry.is_possible_class_construction_word("test-constructor"));

        let mut overlay = registry.get("puts").expect("puts spec").clone();
        overlay.manufacturer_methods = METHODS;
        registry.insert(overlay);
        assert!(registry.is_manufacturer_method("test-constructor"));
        assert_eq!(
            registry.uniform_manufacturer_constructor_args_from("test-constructor"),
            Some(2)
        );

        let mut shadow = registry.get("puts").expect("overlaid puts spec").clone();
        shadow.manufacturer_methods = &[];
        registry.insert(shadow);
        assert!(!registry.is_possible_class_construction_word("test-constructor"));
        assert_eq!(
            registry.uniform_manufacturer_constructor_args_from("test-constructor"),
            None
        );
    }

    #[test]
    fn effective_semantics_cache_is_invalidated_by_profile_stamp() {
        let mut registry = CommandRegistry::build_default();
        let before = registry.effective_semantics();
        let profile = tcl_dialect::DialectProfile::find("tcl8.4").expect("tcl8.4 profile");
        registry.set_profile(profile);

        let after = registry.effective_semantics();
        assert!(!Arc::ptr_eq(&before, &after));
        assert_eq!(after.command("throw"), None);
        assert_effective_semantics_match_uncached_queries(&registry);
    }

    #[test]
    fn byte_compiled_covers_the_core_builtins() {
        let reg = CommandRegistry::build_default();
        // Every registered command the minifier must never alias.
        // The former built-in skip list (minus the
        // non-command keywords `else` / `elseif` and the unregistered
        // `pwd`).
        let expected = [
            "set",
            "unset",
            "proc",
            "if",
            "while",
            "for",
            "foreach",
            "switch",
            "return",
            "break",
            "continue",
            "expr",
            "catch",
            "try",
            "throw",
            "package",
            "namespace",
            "upvar",
            "uplevel",
            "variable",
            "global",
            "append",
            "lappend",
            "incr",
            "info",
            "string",
            "list",
            "llength",
            "lindex",
            "lrange",
            "lsort",
            "lsearch",
            "lreplace",
            "linsert",
            "dict",
            "array",
            "regexp",
            "regsub",
            "scan",
            "format",
            "open",
            "close",
            "read",
            "gets",
            "eof",
            "flush",
            "seek",
            "tell",
            "fconfigure",
            "fcopy",
            "fileevent",
            "socket",
            "after",
            "update",
            "vwait",
            "rename",
            "source",
            "eval",
            "apply",
            "tailcall",
            "error",
            "cd",
            "file",
            "glob",
            "clock",
            "binary",
            "encoding",
            "interp",
            "load",
            "exit",
            "pid",
            "exec",
            "chan",
            "puts",
        ];
        for name in expected {
            assert!(
                reg.is_byte_compiled(name),
                "{name} should carry Traits::BYTE_COMPILED"
            );
        }
        // A user-proc-like name and a command outside the curated
        // skip set must not carry the trait.
        assert!(!reg.is_byte_compiled("my_helper_proc"));
        assert!(!reg.is_byte_compiled("split"));
    }

    #[test]
    fn not_proc_factory_covers_registered_skip_heads() {
        let reg = CommandRegistry::build_default();
        // Registered heads from the former `_FACTORY_SKIP_HEADS` list
        // (the four non-command heads method / classmethod /
        // itcl::class / ::itcl::class are handled by the scanner's
        // residual set, not the registry).
        let expected = [
            "proc",
            "namespace",
            "if",
            "switch",
            "while",
            "for",
            "foreach",
            "try",
            "catch",
            "eval",
            "apply",
            "expr",
            "uplevel",
            "upvar",
            "variable",
            "set",
            "lappend",
            "dict",
            "array",
            "string",
            "list",
            "lindex",
            "package",
            "source",
            "interp",
            "oo::class",
            "oo::define",
            "oo::objdefine",
        ];
        for name in expected {
            assert!(
                reg.is_not_proc_factory(name),
                "{name} should carry Traits::NOT_PROC_FACTORY"
            );
        }
        // A real factory-wrapper head must not be skipped.
        assert!(!reg.is_not_proc_factory("my_factory"));
    }

    #[test]
    fn frameless_runtime_covers_the_audited_allow_list() {
        let reg = CommandRegistry::build_default();
        let got: std::collections::HashSet<&str> = reg
            .commands_with_trait(Traits::FRAMELESS_RUNTIME)
            .into_iter()
            .collect();
        let expected: std::collections::HashSet<&str> = [
            "list",
            "lindex",
            "lrange",
            "linsert",
            "llength",
            "lsort",
            "lsearch",
            "lappend",
            "lreverse",
            "lreplace",
            // Tcl 9.0+: shares `lreplace`'s core (see
            // `tcl-vm/src/cmd_list.rs::cmd_ledit`); a flat single-variable
            // read-modify-write with no eval fallback and no sublist-index
            // descent (unlike `lset`, which deliberately stays off this
            // list) — see `commands/tcl/ledit.rs`.
            "ledit",
            "lrepeat",
            "lassign",
            // Tcl 9.0+: a flat native dispatch over `tcl-cmd-core::lseq`
            // (`tcl-vm/src/cmd_lseq.rs::cmd_lseq`) that evaluates nothing —
            // see `commands/tcl/lseq.rs`.
            "lseq",
            "concat",
            "split",
            "join",
            "string",
            "format",
            "expr",
            "global",
            "variable",
            "upvar",
            "namespace",
            "set",
            "incr",
            "append",
            "unset",
            "puts",
            "return",
            "error",
            "continue",
            "break",
            // `throw type message` (Tcl 8.6+) — `cmd_throw`
            // (`tcl-vm/src/cmd_try.rs`) takes its two already-substituted
            // arguments, validates `type` as a non-empty Tcl list, and
            // builds its return-options dict directly with no eval
            // fallback of any kind (it never touches `vm`), structurally
            // identical to `cmd_error` in this respect. See
            // `commands/tcl/throw_.rs`.
            "throw",
            // `::tcl::unsupported::corotype coroName` (and its
            // namespace-relative `tcl::unsupported::corotype` spelling) — a
            // flat lookup into the coroutine table
            // (`tcl-vm/src/cmd_coro.rs::cmd_corotype`): no eval fallback, no
            // `Frame` of its own. Both spellings share the same `make_spec`
            // and so the same traits. See
            // `commands/tcl/tcl_unsupported_corotype.rs`.
            "::tcl::unsupported::corotype",
            "tcl::unsupported::corotype",
            // `::tcl::unsupported::representation value` — describes the
            // value it was handed and runs nothing. See
            // `commands/tcl/tcl_unsupported_representation.rs`.
            "::tcl::unsupported::representation",
            "tcl::unsupported::representation",
        ]
        .into_iter()
        .collect();
        assert_eq!(
            got, expected,
            "FRAMELESS_RUNTIME stamps drifted from the audited allow-list"
        );
    }

    #[test]
    fn dialect_filter() {
        let reg = CommandRegistry::build_default();
        let spec = reg.get_for_surface("dict", Some(SurfaceQuery::core(Family::Tcl, "8.6")));
        assert!(spec.is_some());
        // dict is tcl8.5+ so should NOT be available in 8.4
        let spec84 = reg.get_for_surface("dict", Some(SurfaceQuery::core(Family::Tcl, "8.4")));
        assert!(spec84.is_none());
    }

    #[test]
    fn subcommand_arg_roles() {
        let reg = CommandRegistry::build_default();
        let bodies =
            reg.arg_indices_for_role("dict", &["for", "{k v}", "$d", "body"], ArgRole::Body);
        // dict for {varList} dictExpr body → body is at index 3 (subcmd=0, args 1-based +1)
        assert!(bodies.contains(&3));
    }

    #[test]
    fn variable_write_commands() {
        let reg = CommandRegistry::build_default();
        let set_vars = reg.arg_indices_for_role("set", &["x", "1"], ArgRole::VarWrite);
        assert_eq!(set_vars, vec![0]);
    }

    /// `unset x y z` names *every* argument as a variable, not
    /// just the first, so all of them highlight as variables.
    #[test]
    fn unset_marks_every_name() {
        let reg = CommandRegistry::build_default();
        let vars = reg.arg_indices_for_role("unset", &["x", "y", "z"], ArgRole::VarWrite);
        assert_eq!(vars, vec![0, 1, 2]);
    }

    /// `arg_indices_evaluated_in_frame` is the call-site half of
    /// `ArgRole::braced_word_evaluated_in_frame`: it names the positions whose
    /// brace-quoted word the callee still substitutes against the *caller's*
    /// variables. tclsh 9.0.4: `set x 5; expr {$x} + 1` → `6`, while
    /// `lindex {$x} 0` → the two characters `$x` and
    /// `apply {{} {puts $x}}` errors with `can't read "x"` (a fresh frame).
    #[test]
    fn arg_indices_evaluated_in_frame_names_only_caller_frame_code_words() {
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.arg_indices_evaluated_in_frame("expr", &["$x", "+", "1"]),
            vec![0],
        );
        assert!(
            reg.arg_indices_evaluated_in_frame("lindex", &["$x", "0"])
                .is_empty()
        );
        assert!(
            reg.arg_indices_evaluated_in_frame("apply", &["{{} {puts $x}}"])
                .is_empty()
        );
    }

    /// `unset -nocomplain -- a b` skips the leading options and names only the
    /// real variables (`a`, `b`), mirroring `lower_unset`.
    #[test]
    fn unset_skips_leading_options() {
        let reg = CommandRegistry::build_default();
        let vars =
            reg.arg_indices_for_role("unset", &["-nocomplain", "--", "a", "b"], ArgRole::VarWrite);
        assert_eq!(vars, vec![2, 3]);
    }

    /// `unset` recognises only `-nocomplain` / `--` as options — a dash-prefixed
    /// word like `-foo` is a real variable name (verified against tclsh), so it
    /// keeps its `VarWrite` role.
    #[test]
    fn unset_dash_name_is_a_variable() {
        let reg = CommandRegistry::build_default();
        // `unset -foo bar` — both are variables (no `--` needed to reach them).
        assert_eq!(
            reg.arg_indices_for_role("unset", &["-foo", "bar"], ArgRole::VarWrite),
            vec![0, 1]
        );
        // `unset -nocomplain -foo` — `-nocomplain` is skipped, `-foo` is a name.
        assert_eq!(
            reg.arg_indices_for_role("unset", &["-nocomplain", "-foo"], ArgRole::VarWrite),
            vec![1]
        );
    }

    #[test]
    fn arg_indices_for_role_trace_add_variable_var_write() {
        let reg = CommandRegistry::build_default();
        let writes = reg.arg_indices_for_role(
            "trace",
            &["add", "variable", "x", "write", "body"],
            ArgRole::VarWrite,
        );
        // +1 for subcommand offset.  arg "x" is at idx 2 in the
        // full args list (sub args[1] + 1).
        assert!(writes.contains(&2), "VarWrite writes={writes:?}");
    }

    /// `trace add execution` does NOT declare `VarWrite`
    /// (the second arg is a command name, not a variable).
    #[test]
    fn arg_indices_for_role_trace_add_execution_no_var_write() {
        let reg = CommandRegistry::build_default();
        let writes = reg.arg_indices_for_role(
            "trace",
            &["add", "execution", "foo", "enter", "body"],
            ArgRole::VarWrite,
        );
        assert!(writes.is_empty(), "VarWrite writes={writes:?}");
    }

    /// `trace add command`/`execution` trace a command *by name*, so the name
    /// argument is a `CommandName` reference (navigation follows it), while a
    /// `variable` trace's name is not.
    #[test]
    fn arg_indices_for_role_trace_add_command_name_reference() {
        let reg = CommandRegistry::build_default();
        for kind in ["command", "execution"] {
            let names = reg.arg_indices_for_role(
                "trace",
                &["add", kind, "foo", "enter", "body"],
                ArgRole::CommandName,
            );
            // +1 subcommand offset: `foo` is at full-args index 2.
            assert!(names.contains(&2), "{kind}: CommandName names={names:?}");
        }
        let var = reg.arg_indices_for_role(
            "trace",
            &["add", "variable", "x", "write", "body"],
            ArgRole::CommandName,
        );
        assert!(var.is_empty(), "a variable trace names no command: {var:?}");
    }

    /// `trace remove variable` behaves like `trace add variable`:
    /// both alias spellings flow through the same `VarWrite` query.
    #[test]
    fn arg_indices_for_role_trace_remove_variable_var_write() {
        let reg = CommandRegistry::build_default();
        let writes = reg.arg_indices_for_role(
            "trace",
            &["remove", "variable", "y", "write", "body"],
            ArgRole::VarWrite,
        );
        assert!(writes.contains(&2), "VarWrite writes={writes:?}");
    }

    /// `global` / `variable` / `upvar` carry
    /// `CREATES_DYNAMIC_BARRIER` so SSA's barrier-def walk knows the
    /// per-arg list belongs to `var_scoping`, not the role-driven
    /// `VarWrite` query.
    #[test]
    fn creates_dynamic_barrier_trait_marks_scope_aliases() {
        let reg = CommandRegistry::build_default();
        for cmd in &["global", "variable", "upvar"] {
            assert!(
                reg.get(cmd)
                    .unwrap()
                    .traits
                    .contains(Traits::CREATES_DYNAMIC_BARRIER),
                "{cmd} should carry CREATES_DYNAMIC_BARRIER",
            );
        }
        // `set` does NOT carry the trait — its VarWrite at arg 0 is
        // a single-target def, not a vararg list.
        assert!(
            !reg.get("set")
                .unwrap()
                .traits
                .contains(Traits::CREATES_DYNAMIC_BARRIER)
        );
    }

    /// `dict with` / `dict update` arg 0 (the dict variable) plays
    /// both `VarRead` and `VarWrite` roles. This is emitted via
    /// duplicate `(idx, role)` rows in the resolver (the multi-role
    /// observable behaviour is what consumers query).
    /// `DEFERS_BODY` marks the commands that **store** a body rather than
    /// run it, and it is the fail-safe direction that matters: a consumer
    /// asking "can an unreadable body word cost me the proof that this call
    /// completes?" must get `yes` for everything that has not declared
    /// otherwise.
    ///
    /// `BodyKind` cannot answer this — `proc` and `uplevel` are both
    /// `Structural`, because that descriptor answers *which frame*, not
    /// *when* — and neither can the absence of `control_arm_semantics`, which
    /// `uplevel` / `oo::define` share with `proc`. `apply`'s lambda position
    /// is a typed frame boundary; it still declares no `DEFERS_BODY`,
    /// which is what this test checks.
    #[test]
    fn defers_body_marks_only_stored_bodies() {
        use crate::body_kind::BodyKind;
        let mut reg = CommandRegistry::build_default();
        assert!(
            reg.get("proc")
                .unwrap()
                .traits
                .contains(Traits::DEFERS_BODY),
            "`proc` stores its body for a later call"
        );
        // Every command that runs its script as part of the same call — all
        // of which lack control-arm semantics exactly as `proc` does.
        for name in ["uplevel", "apply", "oo::define", "oo::objdefine", "eval"] {
            let spec = reg.get(name).unwrap_or_else(|| panic!("{name} is known"));
            assert!(
                !spec.traits.contains(Traits::DEFERS_BODY),
                "{name} executes its script argument at this call"
            );
        }
        // The trap the flag exists to close: same `BodyKind`, opposite timing.
        assert_eq!(reg.get("proc").unwrap().body_kind, BodyKind::Structural);
        assert_eq!(reg.get("uplevel").unwrap().body_kind, BodyKind::Structural);
        // An iRules handler registration stores its body the same way.
        reg.load_irules();
        assert!(
            reg.get("when")
                .unwrap()
                .traits
                .contains(Traits::DEFERS_BODY)
        );
        // The flag is opt-in, so the silent default is the abstaining one.
        assert!(
            !CommandSpec::DEFAULT.traits.contains(Traits::DEFERS_BODY),
            "an undeclared command must never read as dormant"
        );
        assert!(
            !SubCommand::DEFAULT.traits.contains(Traits::DEFERS_BODY),
            "an undeclared subcommand must never read as dormant"
        );
    }

    /// `apply`'s lambda position is a typed **frame boundary**: the script
    /// runs as part of this call, in a fresh procedure frame.
    ///
    /// The declaration is what lets a consumer walking a statement stream
    /// treat an unreadable `apply $lambda` as the missing answer it is — the
    /// role alone never reached the question, so the walk claimed past a
    /// lambda that can raise.
    ///
    /// Gated on the role, not on the argument number: only the
    /// [`ArgRole::LambdaLiteral`] word is the script. `apply`'s trailing
    /// `arg1 arg2 …` are ordinary values bound to the lambda's parameters.
    #[test]
    fn apply_types_its_lambda_position_as_a_frame_boundary() {
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.control_arm_semantics("apply", &["{{} {puts hi}}"], 0),
            Some(ControlArmSemantics::FrameBoundary),
            "`apply`'s lambda runs now, in a fresh frame"
        );
        for index in 1..4 {
            assert_eq!(
                reg.control_arm_semantics("apply", &["{{a b} {puts hi}}", "1", "2"], index),
                None,
                "argument {index} is a value bound to a parameter, not a script"
            );
        }
        // The role is what the declaration keys on, so it survives a rename of
        // the position and answers for any future command sharing the shape.
        assert_eq!(
            reg.arg_indices_for_role("apply", &["{{} {puts hi}}"], ArgRole::LambdaLiteral),
            vec![0]
        );
    }

    /// Every shipped command carrying [`ArgRole::LambdaLiteral`] types that
    /// position, so the analyser's "read the body only where the registry says
    /// what running it means" gate is never the thing deciding a shipped
    /// command's fate.
    ///
    /// Pinned rather than assumed: `apply` is the only such
    /// command today, so dropping that gate would change nothing here — but a
    /// pack, or a future built-in, can carry the role without typing it, and
    /// then the gate is what keeps an untyped script that runs *now* from
    /// being walked into and claimed. This test says out loud that the shipped
    /// set does not exercise it.
    #[test]
    fn every_shipped_lambda_position_is_typed() {
        let mut reg = CommandRegistry::build_default();
        reg.load_irules();
        let names: Vec<String> = reg.command_names().map(str::to_owned).collect();
        let mut seen = 0usize;
        for name in names {
            for argc in 1..=4 {
                let args = vec!["{{} {puts hi}}"; argc];
                for index in reg.arg_indices_for_role(&name, &args, ArgRole::LambdaLiteral) {
                    seen += 1;
                    assert!(
                        reg.control_arm_semantics(&name, &args, index).is_some(),
                        "{name}/{argc} carries a lambda at {index} without typing what running \
                         it means"
                    );
                }
            }
        }
        assert!(seen > 0, "the sweep must not be vacuous");
    }

    /// Every command that carries an untyped [`ArgRole::Body`] position and
    /// runs it *now*, pinned by name.
    ///
    /// The analyser reads the absence of `DEFERS_BODY` as "this body runs as
    /// part of this invocation" and lets such a body stop
    /// its fall-through walk. That makes a *missing* `DEFERS_BODY` a silent
    /// wrong answer rather than a missing one, so the inventory is pinned:
    /// adding a Body-role command fails this test until its author puts it on
    /// one of the two lists below, which is the moment to ask the question.
    ///
    /// Store-only forms do not appear here — they carry `DEFERS_BODY` and the
    /// sweep skips them. Commands the registry *types* do not appear either:
    /// a typed arm is answered by [`ControlArmSemantics`], not by this trait.
    ///
    /// Every entry was measured against tclsh 8.6.16 and 9.0.4, which agreed
    /// byte-for-byte, with the shape `proc p {} { FORM {error stop}; set
    /// ::reached 1 }`: `::reached` unset means the body ran here.
    const BODY_RUNS_NOW: &[&str] = &[
        // Core Tcl: script evaluators and definition scripts.
        "::tcl::dict::for",
        "::tcl::dict::map",
        "::tcl::dict::update",
        "::tcl::dict::with",
        "eval",
        "oo::define",
        "oo::objdefine",
        "time",
        "timerate",
        "uplevel",
        // Runs its body now, but *absorbs* its completion — the harness
        // catches a failing test body and reports it. That is a completion
        // boundary, which is a typed answer this trait cannot give, so it
        // sits here and the walk over-abstains on it. Tracked separately.
        "tcltest::test",
        // tcllib: iterators and definition scripts.
        "control::do",
        "fileutil::foreachLine",
        "lfilter",
        "snit::compile",
        "snit::type",
        "snit::widget",
        "snit::widgetadaptor",
        "stooop::class",
        "uri::register",
        // itcl: `class` runs its definition script; `body` and `configbody`
        // install a body against an already-declared member and look like
        // store-only forms, but no itcl is installable in this environment,
        // so they are recorded as unmeasured rather than marked on a guess.
        "itcl::body",
        "itcl::class",
        "itcl::configbody",
        // iRules: these run the script now, in a different flow context.
        "clientside",
        "peer",
        "serverside",
    ];

    /// The gate for [`BODY_RUNS_NOW`]: no command may carry an untyped
    /// `ArgRole::Body` position without an explicit stance on whether that
    /// body runs now or is stored.
    #[test]
    fn every_untyped_body_role_declares_whether_its_body_runs_now() {
        let mut reg = CommandRegistry::build_default();
        reg.load_irules();
        let names: Vec<String> = reg.command_names().map(str::to_owned).collect();
        let mut unclassified: Vec<String> = Vec::new();
        let mut seen_runs_now = 0usize;
        for name in &names {
            // Role resolution is argv-shaped, so probe the argument counts a
            // grammar could take, and the leading words that select the
            // script-bearing subforms of the ensembles in this sweep. Both
            // questions are asked per shape, exactly as the analyser asks
            // them: `DEFERS_BODY` can live on a subcommand rather than the
            // command (`package ifneeded`), so a spec-level test would miss it.
            let mut untyped_body = false;
            for argc in 1..=6usize {
                for lead in ["x", "idle", "ifneeded", "0"] {
                    let mut args = vec!["x"; argc];
                    args[0] = lead;
                    // One name can carry more than one spec, resolved by
                    // dialect — `after` has a Tcl spec and an iRules one, and
                    // a sweep that looked at only one would let the other lose
                    // its trait unnoticed. Iterating the specs (rather than a
                    // list of points) also keeps every probe at a point the
                    // command actually resolves at: an unresolvable call
                    // answers with an empty trait set, which is indistinguish-
                    // able from a spec whose only trait was `DEFERS_BODY`
                    // until it was dropped — precisely the regression this
                    // gate exists to catch.
                    for spec in reg.specs(name) {
                        // Probe at a point the spec actually resolves under:
                        // its own first row, or any Tcl release when it names
                        // no provider.
                        let point = spec.surface.and_then(|rows| rows.first()).map_or(
                            SurfaceQuery::any_release(Family::Tcl),
                            |row| match row.provider {
                                SpecProvider::Core(family) => SurfaceQuery::any_release(family),
                                SpecProvider::Package(_) => SurfaceQuery::any_release(Family::Tcl),
                            },
                        );
                        let traits = reg.invocation_traits(name, &args, Some(point));
                        if spec.traits.contains(Traits::DEFERS_BODY)
                            || traits.contains(Traits::DEFERS_BODY)
                            // A `CONTROL_FLOW` command is the registry's own
                            // business: the analyser refuses to walk one whose
                            // arm it cannot type rather than reading the body,
                            // so a malformed probe shape of `if` / `try` is
                            // not a missing stance.
                            || traits.contains(Traits::CONTROL_FLOW)
                        {
                            continue;
                        }
                        for index in reg.arg_indices_for_role(name, &args, ArgRole::Body) {
                            if reg.control_arm_semantics(name, &args, index).is_none() {
                                untyped_body = true;
                            }
                        }
                    }
                }
            }
            if !untyped_body {
                continue;
            }
            if BODY_RUNS_NOW.contains(&name.as_str()) {
                seen_runs_now += 1;
            } else {
                unclassified.push(name.clone());
            }
        }
        assert!(
            seen_runs_now > 0,
            "the sweep must not be vacuous — no runs-now command was reached"
        );
        assert!(
            unclassified.is_empty(),
            "these commands carry an untyped ArgRole::Body and declare no \
             stance: either they store the body (give the spec \
             Traits::DEFERS_BODY, with an oracle row) or they run it now (add \
             them to BODY_RUNS_NOW, with an oracle row). Leaving them out \
             makes the analyser's fall-through walk treat their body as one \
             that can stop control — see issue #1672. Unclassified: {unclassified:?}"
        );
    }

    #[test]
    fn inline_definition_member_bodies_are_stored() {
        use crate::hover::ScriptTiming::{Deferred, SameInvocation};

        let registry = CommandRegistry::build_default();
        for definer in ["oo::define", "clay::define", "tool::define"] {
            assert_eq!(
                registry.script_timing(definer, &["Class", "error stop"], 1, None),
                Some(SameInvocation)
            );
            for (words, body) in [
                (&["Class", "constructor", "", "error stop"][..], 3),
                (&["Class", "destructor", "error stop"][..], 2),
                (&["Class", "method", "m", "", "error stop"][..], 4),
                (&["Class", "self", "method", "m", "", "error stop"][..], 5),
            ] {
                assert_eq!(
                    registry.script_timing(definer, words, body, None),
                    Some(Deferred),
                    "{definer} {words:?}"
                );
            }
        }
        assert_eq!(
            registry.script_timing(
                "oo::objdefine",
                &["object", "method", "m", "", "error stop"],
                4,
                None,
            ),
            Some(Deferred)
        );
    }

    /// `DEFERS_BODY` and typed control-arm semantics are answers to different
    /// questions, and today no command gives both: everything the registry
    /// types (`if`, `switch`, `namespace eval`, `catch`, `try`, the loops,
    /// `apply`'s lambda)
    /// runs the arm it types.
    ///
    /// That is *why* a consumer cannot currently observe which of the two
    /// checks fires first — dropping either leaves every shipped command
    /// classified the same. It is a property of today's data, not of the
    /// question, so it is pinned rather than assumed: a future command that
    /// stored a body the registry also typed as an arm would make the order
    /// load-bearing, and this is the assertion that says so out loud before
    /// the analyser silently starts trusting a dormant body's arm.
    #[test]
    fn no_command_both_defers_a_body_and_types_it_as_a_control_arm() {
        let mut reg = CommandRegistry::build_default();
        reg.load_irules();
        let deferring: Vec<String> = reg
            .command_names()
            .filter(|name| {
                reg.get(name)
                    .is_some_and(|spec| spec.traits.contains(Traits::DEFERS_BODY))
            })
            .map(str::to_owned)
            .collect();
        assert!(!deferring.is_empty(), "the sweep must not be vacuous");
        // Positive control: the probe below has to be able to *see* a typed
        // arm, or the sweep proves nothing. Role resolution is argv-shaped, so
        // an empty argument list makes every command answer `None` — including
        // `if`. Probe each deferring command across the argument counts its
        // grammar could take instead.
        assert_eq!(
            reg.control_arm_semantics("if", &["{$c}", "{body}"], 1),
            Some(ControlArmSemantics::Selected),
            "the probe must detect a typed arm, else the sweep is inert"
        );
        for name in deferring {
            for argc in 1..=6 {
                let args = vec!["x"; argc];
                for index in 0..argc {
                    assert_eq!(
                        reg.control_arm_semantics(&name, &args, index),
                        None,
                        "{name}/{argc} declares DEFERS_BODY but types argument {index} as a \
                         control arm; `unreadable_body_is_material`'s check order now decides \
                         its behaviour"
                    );
                }
            }
        }
    }

    /// Every spec defaults to `BodyKind::Plain` unless it
    /// opts into `Structural`.
    #[test]
    fn body_kind_default_plain() {
        use crate::body_kind::BodyKind;
        let reg = CommandRegistry::build_default();
        assert_eq!(reg.get("set").unwrap().body_kind, BodyKind::Plain);
        assert_eq!(reg.get("if").unwrap().body_kind, BodyKind::Plain);
        assert_eq!(reg.get("while").unwrap().body_kind, BodyKind::Plain);
        assert_eq!(reg.get("foreach").unwrap().body_kind, BodyKind::Plain);
    }

    /// `proc` / `oo::class` / `oo::define` / `oo::objdefine`
    /// stamp `Structural` so SSA skips their body args from the
    /// enclosing block's data flow.
    #[test]
    fn body_kind_structural_marks() {
        use crate::body_kind::BodyKind;
        let reg = CommandRegistry::build_default();
        assert_eq!(reg.get("proc").unwrap().body_kind, BodyKind::Structural);
        assert_eq!(
            reg.get("oo::class").unwrap().body_kind,
            BodyKind::Structural
        );
        assert_eq!(
            reg.get("oo::define").unwrap().body_kind,
            BodyKind::Structural
        );
        assert_eq!(
            reg.get("oo::objdefine").unwrap().body_kind,
            BodyKind::Structural
        );
        assert_eq!(
            reg.get("snit::method").unwrap().body_kind,
            BodyKind::Structural
        );
        assert_eq!(
            reg.get("snit::typemethod").unwrap().body_kind,
            BodyKind::Structural
        );
        assert_eq!(
            reg.get("uri::register").unwrap().body_kind,
            BodyKind::Structural
        );
    }

    /// iRules `when` event handler bodies are structural.
    #[test]
    fn body_kind_irules_when_structural() {
        use crate::body_kind::BodyKind;
        let mut reg = CommandRegistry::build_default();
        reg.load_irules();
        assert_eq!(reg.get("when").unwrap().body_kind, BodyKind::Structural);
    }

    /// `plain_body_arg_indices` surfaces the same-frame control-flow /
    /// `eval` bodies a nested dispatch (e.g. `TclOO` `my method`) still
    /// executes inside — every `Plain`-kind `ArgRole::Body` argument.
    #[test]
    fn plain_body_arg_indices_covers_same_frame_bodies() {
        let reg = CommandRegistry::build_default();
        assert_eq!(reg.plain_body_arg_indices("if", &["1", "{body}"]), vec![1]);
        assert_eq!(
            reg.plain_body_arg_indices("while", &["1", "{body}"]),
            vec![1]
        );
        assert_eq!(
            reg.plain_body_arg_indices("foreach", &["v", "$list", "{body}"]),
            vec![2]
        );
        assert_eq!(reg.plain_body_arg_indices("eval", &["{body}"]), vec![0]);
        assert_eq!(
            reg.plain_body_arg_indices("catch", &["{body}", "res"]),
            vec![0]
        );
    }

    #[test]
    fn a_braced_word_is_text_or_code_by_its_place() {
        let reg = CommandRegistry::build_default();
        let is_text =
            |words: &[&str], index| reg.takes_braced_word_as_text(words[0], &words[1..], index);
        for (words, index) in [
            (&["string", "tolower", "[a]"][..], 1),
            (&["tcltest::makeFile", "[a]", "f"], 0),
            (&["lsort", "[a] b"], 0),
            (&["foreach", "v", "[a]", "b"], 1),
        ] {
            assert!(is_text(words, index), "{words:?}");
        }
        for (words, index) in [
            (&["foreach", "v", "[a]", "b"][..], 2),
            (&["expr", "[a]"], 0),
            (&["subst", "[a]"], 0),
            (&["eval", "string", "[a]"], 1),
            (&["switch", "a", "a [b]"], 1),
            (&["lsort", "-command", "[a]", "b"], 1),
            (&["coroutine", "c", "eval", "[a]"], 2),
            (&["my", "run", "[a]"], 1),
            (&["no_such_command", "[a]"], 0),
        ] {
            assert!(!is_text(words, index), "{words:?}");
        }
    }

    /// `Structural` bodies (`proc`, `oo::class create`, `uplevel`,
    /// `namespace eval`) never come back from `plain_body_arg_indices` —
    /// they run in a definition / different-frame context, so a dispatch
    /// found inside is not still the caller's scope.
    #[test]
    fn plain_body_arg_indices_excludes_structural_bodies() {
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.plain_body_arg_indices("proc", &["name", "args", "{body}"]),
            Vec::<usize>::new()
        );
        assert_eq!(
            reg.plain_body_arg_indices("uplevel", &["1", "{body}"]),
            Vec::<usize>::new()
        );
        assert_eq!(
            reg.plain_body_arg_indices("namespace", &["eval", "ns", "{body}"]),
            Vec::<usize>::new()
        );
    }

    /// An unknown command name (a user proc, a `TclOO` method body's own
    /// `unknownProc arg` call) has no registry spec at all — returns empty
    /// rather than panicking.
    #[test]
    fn plain_body_arg_indices_unknown_command_is_empty() {
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.plain_body_arg_indices("myUserProc", &["a", "b"]),
            Vec::<usize>::new()
        );
    }

    /// `body_arg_implicit_args` defaults to 0 and is set on
    /// `fileutil::updateInPlace` (which appends file contents to
    /// the body's first command at runtime).
    #[test]
    fn body_arg_implicit_args_defaults_zero_except_fileutil_updateinplace() {
        let reg = CommandRegistry::build_default();
        assert_eq!(reg.get("set").unwrap().body_arg_implicit_args, 0);
        assert_eq!(reg.get("proc").unwrap().body_arg_implicit_args, 0);
        assert_eq!(
            reg.get("fileutil::updateInPlace")
                .unwrap()
                .body_arg_implicit_args,
            1,
        );
    }

    #[test]
    fn procedure_definition_words_place_the_three_words_of_tcl_proc() {
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.procedure_definition_words("proc", &["f", "{a b}", "{ body }"]),
            Some(ProcedureWords {
                name: 0,
                params: 1,
                statics: None,
                body: 2,
            })
        );
    }

    #[test]
    fn definition_commands_come_from_the_available_definers() {
        let registry = crate::model::ingress::static_context_for("tcl9.0").commands();
        let commands = registry.definition_commands(|name| name == "oo::define");
        assert!(commands.contains("method") && commands.contains("superclass"));
        assert!(!commands.contains("puts"));
        assert!(registry.definition_commands(|_| false).is_empty());
        // snit runs a definition in an interpreter of its own.
        let snit = registry.definition_commands(|name| name.starts_with("snit::"));
        assert!(snit.is_empty());
    }

    #[test]
    fn procedure_definition_words_answers_only_for_a_procedure_definer() {
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.procedure_definition_words("set", &["x", "1", "2"]),
            None
        );
        assert_eq!(reg.procedure_definition_words("proc", &["f"]), None);
        assert_eq!(reg.procedure_definition_words("no_such_head", &[]), None);
    }

    /// The providers of a name across the compiled-in universe: Expect's
    /// `system` is offered by that package alone, `dict` by a core Tcl
    /// window, a name nothing defines by nobody.
    #[test]
    fn providers_in_any_dialect_names_who_offers_a_command() {
        let reg = CommandRegistry::build_default();
        let system = reg
            .providers_in_any_dialect("system")
            .expect("system is Expect's");
        assert!(!system.unrestricted);
        assert_eq!(system.providers, [SpecProvider::Package("expect")]);

        let dict = reg.providers_in_any_dialect("dict").expect("dict is Tcl's");
        assert!(
            dict.providers.contains(&SpecProvider::Core(Family::Tcl)),
            "{dict:?}"
        );

        assert!(
            reg.providers_in_any_dialect("no_such_command_anywhere")
                .is_none()
        );
        assert_eq!(
            reg.providers_in_any_dialect("::dict"),
            reg.providers_in_any_dialect("dict"),
            "a rooted spelling names the same providers"
        );
    }

    #[test]
    fn arg_indices_for_role_dict_with_multirole() {
        let reg = CommandRegistry::build_default();
        let reads = reg.arg_indices_for_role("dict", &["with", "$var", "body"], ArgRole::VarRead);
        let writes = reg.arg_indices_for_role("dict", &["with", "$var", "body"], ArgRole::VarWrite);
        assert!(reads.contains(&1), "VarRead reads={reads:?}");
        assert!(writes.contains(&1), "VarWrite writes={writes:?}");
    }

    #[test]
    fn arg_indices_for_role_dict_update_multirole() {
        let reg = CommandRegistry::build_default();
        let reads = reg.arg_indices_for_role(
            "dict",
            &["update", "$var", "k", "vname", "body"],
            ArgRole::VarRead,
        );
        let writes = reg.arg_indices_for_role(
            "dict",
            &["update", "$var", "k", "vname", "body"],
            ArgRole::VarWrite,
        );
        assert!(reads.contains(&1), "VarRead reads={reads:?}");
        assert!(writes.contains(&1), "VarWrite writes={writes:?}");
    }

    #[test]
    fn dynamic_arg_role_resolution() {
        let reg = CommandRegistry::build_default();
        // if expr body elseif expr body else body
        let roles = reg.arg_indices_for_role(
            "if",
            &[
                "$x", "then", "body1", "elseif", "$y", "body2", "else", "body3",
            ],
            ArgRole::Body,
        );
        // Bodies are at positions 2, 5, 7
        assert!(roles.contains(&2));
        assert!(roles.contains(&5));
        assert!(roles.contains(&7));
    }

    #[test]
    fn load_irules_dialect() {
        let mut reg = CommandRegistry::build_default();
        assert!(reg.get("HTTP::header").is_none()); // not loaded yet
        reg.load_irules();
        assert!(reg.get("HTTP::header").is_some());
        assert!(reg.len() > 200); // should have 1000+ commands now
    }

    #[test]
    fn irules_command_has_irules_dialect() {
        let mut reg = CommandRegistry::build_default();
        reg.load_irules();
        let spec = reg.get("HTTP::header").unwrap();
        assert_eq!(spec.surface, Some(SpecSurface::IRULES));
    }

    #[test]
    fn irules_idempotent_load() {
        let mut reg = CommandRegistry::build_default();
        reg.load_irules();
        let count1 = reg.len();
        reg.load_irules(); // second load should be no-op
        assert_eq!(reg.len(), count1);
    }

    #[test]
    fn default_includes_stdlib_and_tcllib() {
        let reg = CommandRegistry::build_default();
        // stdlib and tcllib are loaded by default
        assert!(reg.len() > 200);
    }

    #[test]
    fn load_tk_dialect() {
        // Tk is part of the always-known base registry now, so it is present
        // by default and a later `load_surface(Tk)` is an idempotent no-op.
        let reg = CommandRegistry::build_default();
        assert!(
            reg.get("grid").is_some(),
            "Tk commands are loaded by default"
        );
        let base_count = reg.len();
        let mut reg2 = CommandRegistry::build_default();
        reg2.load_surface(SurfaceLayer::Package("Tk"));
        assert_eq!(
            reg2.len(),
            base_count,
            "loading the Tk surface is a no-op after the default load"
        );
    }

    #[test]
    fn load_iapps_dialect() {
        let mut reg = CommandRegistry::build_default();
        reg.load_surface(SurfaceLayer::Package("iapps"));
        assert!(reg.len() > 100);
    }

    #[test]
    fn load_expect_dialect() {
        let mut reg = CommandRegistry::build_default();
        reg.load_surface(SurfaceLayer::Package("expect"));
        assert!(reg.get("expect").is_some() || reg.get("spawn").is_some());
    }

    #[test]
    fn resolve_call_unknown_command_returns_none() {
        let reg = CommandRegistry::build_default();
        assert!(reg.resolve_call("no_such_cmd", &[], None).is_none());
    }

    #[test]
    fn resolve_invocation_retains_words_and_canonicalises_the_registry_name() {
        let reg = CommandRegistry::build_default();
        let args = ["create", "key", "value"];
        let resolved = reg
            .resolve_invocation(
                "::dict",
                &args,
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            )
            .expect("global dict spelling resolves through the registry");

        assert_eq!(resolved.words.head_literal(), Some("::dict"));
        assert_eq!(
            resolved.words.arguments(),
            InvocationArguments::literals(&args)
        );
        assert_eq!(resolved.canonical_command, "dict");
        let sub = resolved
            .subcommand
            .resolved()
            .expect("dict create subcommand");
        assert_eq!(sub.spelling, "create");
        assert_eq!(sub.canonical_name, "create");
        assert_eq!(
            resolved.subcommand.kind(),
            Some(crate::SubcommandResolutionKind::Exact)
        );
        assert_eq!(resolved.semantics.argument_offset, 1);
    }

    #[test]
    fn structured_resolution_keeps_dynamic_subcommands_indeterminate() {
        let reg = CommandRegistry::build_default();
        let arguments = [
            crate::InvocationWord::Dynamic,
            crate::InvocationWord::Literal("text"),
        ];
        let resolved = reg
            .resolve_structured_invocation(
                InvocationWords::structured(crate::InvocationWord::Literal("string"), &arguments),
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            )
            .resolved()
            .expect("a literal command head is registry-known");

        assert!(matches!(
            resolved.subcommand,
            SubcommandResolution::Indeterminate {
                word_kind: crate::InvocationWordKind::Dynamic
            }
        ));
        assert!(resolved.form.is_none());
        assert_eq!(
            resolved.semantics.operation,
            crate::SemanticOperationId::Invoke,
            "a dynamic subcommand cannot select specialised subcommand metadata"
        );
    }

    #[test]
    fn expanded_argument_does_not_match_an_arity_form() {
        let reg = CommandRegistry::build_default();
        let arguments = [crate::InvocationWord::Expanded];
        let resolved = reg
            .resolve_structured_invocation(
                InvocationWords::structured(crate::InvocationWord::Literal("incr"), &arguments),
                None,
            )
            .resolved()
            .expect("a literal command head is registry-known");

        assert!(resolved.form.is_none());
        assert_eq!(
            resolved.semantics.operation,
            crate::SemanticOperationId::StructuredLowering(LoweringHookId::Incr),
            "the command-level common operation remains visible without claiming a form"
        );
    }

    #[test]
    fn variable_write_projection_keeps_repeated_literal_targets() {
        let reg = CommandRegistry::build_default();
        let arguments = [
            crate::InvocationWord::Literal("{(a)(b)}"),
            crate::InvocationWord::Literal("ab"),
            crate::InvocationWord::Literal("whole"),
            crate::InvocationWord::Literal("first"),
            crate::InvocationWord::Literal("second"),
        ];
        let projection = reg.variable_write_projection(InvocationWords::structured(
            crate::InvocationWord::Literal("regexp"),
            &arguments,
        ));

        assert_eq!(projection.literal_names, ["whole", "first", "second"]);
        assert!(!projection.opaque_variable_frame);
    }

    #[test]
    fn variable_write_projection_roots_registry_global_option_targets() {
        let reg = CommandRegistry::build_default();
        let arguments = [
            crate::InvocationWord::Literal(".e"),
            crate::InvocationWord::Literal("-textvariable"),
            crate::InvocationWord::Literal("value"),
        ];
        let projection = reg.variable_write_projection(InvocationWords::structured(
            crate::InvocationWord::Literal("entry"),
            &arguments,
        ));

        assert_eq!(projection.literal_names, ["::value"]);
        assert!(!projection.opaque_variable_frame);
    }

    #[test]
    fn variable_write_projection_respects_registry_write_arity_floor() {
        let reg = CommandRegistry::build_default();
        for (head, arguments) in [
            (
                "::regexp",
                vec![
                    crate::InvocationWord::Dynamic,
                    crate::InvocationWord::Dynamic,
                ],
            ),
            (
                "::regsub",
                vec![
                    crate::InvocationWord::Dynamic,
                    crate::InvocationWord::Dynamic,
                    crate::InvocationWord::Dynamic,
                ],
            ),
        ] {
            let projection = reg.variable_write_projection(InvocationWords::structured(
                crate::InvocationWord::Literal(head),
                &arguments,
            ));
            assert_eq!(projection, VariableWriteProjection::default(), "{head}");
        }

        let arguments = [
            crate::InvocationWord::Dynamic,
            crate::InvocationWord::Dynamic,
            crate::InvocationWord::Dynamic,
        ];
        let projection = reg.variable_write_projection(InvocationWords::structured(
            crate::InvocationWord::Literal("::regexp"),
            &arguments,
        ));
        assert!(projection.literal_names.is_empty());
        assert!(projection.opaque_variable_frame);
    }

    #[test]
    fn variable_write_projection_marks_dynamic_targets_and_argv_opaque() {
        let reg = CommandRegistry::build_default();
        for arguments in [
            vec![
                crate::InvocationWord::Dynamic,
                crate::InvocationWord::Literal("value"),
            ],
            vec![crate::InvocationWord::Expanded],
        ] {
            let projection = reg.variable_write_projection(InvocationWords::structured(
                crate::InvocationWord::Literal("set"),
                &arguments,
            ));
            assert!(projection.literal_names.is_empty());
            assert!(projection.opaque_variable_frame);
        }
    }

    #[test]
    fn variable_write_projection_marks_computed_heads_opaque() {
        let reg = CommandRegistry::build_default();
        let no_arguments = [];
        for head in [
            crate::InvocationWord::Dynamic,
            crate::InvocationWord::Expanded,
            crate::InvocationWord::Opaque,
        ] {
            let projection =
                reg.variable_write_projection(InvocationWords::structured(head, &no_arguments));
            assert!(projection.literal_names.is_empty());
            assert!(projection.opaque_variable_frame);
        }
    }

    #[test]
    fn variable_write_projection_distinguishes_aliases_from_value_writes() {
        let reg = CommandRegistry::build_default();
        for (head, arguments) in [
            ("global", vec![crate::InvocationWord::Literal("item")]),
            (
                "upvar",
                vec![
                    crate::InvocationWord::Literal("1"),
                    crate::InvocationWord::Literal("outer"),
                    crate::InvocationWord::Literal("local"),
                ],
            ),
            (
                "trace",
                vec![
                    crate::InvocationWord::Literal("add"),
                    crate::InvocationWord::Literal("variable"),
                    crate::InvocationWord::Literal("item"),
                    crate::InvocationWord::Literal("write"),
                    crate::InvocationWord::Literal("callback"),
                ],
            ),
        ] {
            let projection = reg.variable_write_projection(InvocationWords::structured(
                crate::InvocationWord::Literal(head),
                &arguments,
            ));
            assert_eq!(projection, VariableWriteProjection::default(), "{head}");
        }

        let arguments = [
            crate::InvocationWord::Literal("first"),
            crate::InvocationWord::Literal("value"),
            crate::InvocationWord::Literal("declared_only"),
        ];
        let projection = reg.variable_write_projection(InvocationWords::structured(
            crate::InvocationWord::Literal("variable"),
            &arguments,
        ));
        assert_eq!(projection.literal_names, ["first"]);
        assert!(!projection.opaque_variable_frame);
    }

    #[test]
    fn variable_write_projection_does_not_infer_roles_from_an_unrelated_resolver() {
        let reg = CommandRegistry::build_default();
        let arguments = [crate::InvocationWord::Dynamic];
        let projection = reg.variable_write_projection(InvocationWords::structured(
            crate::InvocationWord::Literal("puts"),
            &arguments,
        ));
        assert_eq!(projection, VariableWriteProjection::default());
    }

    /// An unbind reads its place's existence: the
    /// read projection names a destroyer's targets, past `-nocomplain` and
    /// `--`, where the write projection names none, and a substituted target
    /// widens the frame.
    #[test]
    fn variable_read_projection_names_a_destroyers_targets() {
        use crate::InvocationWord::{Dynamic, Literal};
        let reg = CommandRegistry::build_default();
        for (arguments, expected) in [
            (vec![Literal("x")], vec!["x"]),
            (
                vec![
                    Literal("-nocomplain"),
                    Literal("--"),
                    Literal("a"),
                    Literal("b"),
                ],
                vec!["a", "b"],
            ),
        ] {
            let words = InvocationWords::structured(Literal("unset"), &arguments);
            assert_eq!(reg.variable_read_projection(words).literal_names, expected);
            assert_eq!(
                reg.variable_write_projection(words),
                VariableWriteProjection::default()
            );
        }
        let computed = [Dynamic];
        let projection =
            reg.variable_read_projection(InvocationWords::structured(Literal("unset"), &computed));
        assert!(projection.literal_names.is_empty());
        assert!(projection.opaque_variable_frame);
        let after_options = [Literal("-nocomplain"), Literal("--"), Literal("a"), Dynamic];
        let projection = reg.variable_read_projection(InvocationWords::structured(
            Literal("unset"),
            &after_options,
        ));
        assert_eq!(projection.literal_names, ["a"]);
        assert_eq!(projection.unnamed_argument_indices, [3]);
        let computed_key = [Literal("exists"), Dynamic];
        let projection = reg
            .variable_read_projection(InvocationWords::structured(Literal("info"), &computed_key));
        assert!(projection.literal_names.is_empty());
        assert_eq!(projection.unnamed_argument_indices, [1]);
        let query = [Literal("exists"), Literal("x")];
        assert_eq!(
            reg.variable_read_projection(InvocationWords::structured(Literal("info"), &query))
                .literal_names,
            vec!["x"]
        );
    }

    #[test]
    fn literal_adapter_matches_the_structured_literal_view() {
        let reg = CommandRegistry::build_default();
        let arguments = ["counter"];
        let adapter = reg
            .resolve_invocation("incr", &arguments, None)
            .expect("literal adapter resolves");
        let structured = reg
            .resolve_structured_invocation(InvocationWords::literals("incr", &arguments), None)
            .resolved()
            .expect("structured literal input resolves");

        assert_eq!(adapter.canonical_command, structured.canonical_command);
        assert_eq!(adapter.subcommand, structured.subcommand);
        assert_eq!(
            adapter.form.map(|form| form.name),
            structured.form.map(|form| form.name)
        );
        assert_eq!(adapter.semantics.operation, structured.semantics.operation);
    }

    #[test]
    fn structured_resolution_reports_computed_and_unknown_command_heads() {
        let reg = CommandRegistry::build_default();
        let no_arguments: [crate::InvocationWord<'_>; 0] = [];

        let computed = reg.resolve_structured_invocation(
            InvocationWords::structured(crate::InvocationWord::Dynamic, &no_arguments),
            None,
        );
        assert_eq!(
            computed.unresolved(),
            Some(crate::InvocationResolutionUnresolved::ComputedHead {
                word_kind: crate::InvocationWordKind::Dynamic,
            })
        );

        let no_literal_arguments: [&str; 0] = [];
        let unknown = reg.resolve_structured_invocation(
            InvocationWords::literals("not-a-registry-command", &no_literal_arguments),
            None,
        );
        assert_eq!(
            unknown.unresolved(),
            Some(crate::InvocationResolutionUnresolved::UnknownLiteralHead {
                spelling: "not-a-registry-command",
            })
        );
    }

    #[test]
    fn irules_placement_contract_owns_declaration_and_execution_contexts() {
        use crate::events::{IrulesCommandPlacement as Placement, IrulesExecutionContext as Ctx};

        let registry = crate::model::ingress::static_context_for("f5-irules").commands();
        for declaration in ["when", "proc", "timing", "priority"] {
            assert_eq!(
                registry.irules_command_placement(declaration, Ctx::TopLevel),
                Placement::Allowed,
                "{declaration} is an iRules top-level declaration"
            );
            assert_eq!(
                registry.irules_command_placement(declaration, Ctx::EventBody),
                Placement::RequiresTopLevel,
                "{declaration} cannot be nested in an event"
            );
            assert_eq!(
                registry.irules_command_placement(declaration, Ctx::ProcedureBody),
                Placement::RequiresTopLevel,
                "{declaration} cannot be nested in a proc"
            );
        }
        for executable in ["set", "HTTP::uri", "call", "user_proc"] {
            assert_eq!(
                registry.irules_command_placement(executable, Ctx::TopLevel),
                Placement::RequiresEventOrProcedure,
                "{executable} cannot execute at iRules top level"
            );
            assert_eq!(
                registry.irules_command_placement(executable, Ctx::EventBody),
                Placement::Allowed
            );
            assert_eq!(
                registry.irules_command_placement(executable, Ctx::ProcedureBody),
                Placement::Allowed
            );
        }
    }

    #[test]
    fn irules_declaration_owner_requires_braced_source_bodies() {
        use crate::events::IrulesTopLevelDeclaration as Declaration;

        let registry = crate::model::ingress::static_context_for("f5-irules").commands();
        let events = crate::events::EventRegistry::build();
        let declaration = |name: &str, args: &[&str]| {
            let body_index = if name == "proc" {
                2
            } else {
                args.len().saturating_sub(1)
            };
            let tokens = args
                .iter()
                .enumerate()
                .map(|(index, _)| {
                    tcl_lexer::Token::new(
                        if index == body_index {
                            tcl_lexer::TokenType::Str
                        } else {
                            tcl_lexer::TokenType::Esc
                        },
                        tcl_lexer::Span::empty(0),
                    )
                })
                .collect::<Vec<_>>();
            let single = vec![true; args.len()];
            let closed = tokens
                .iter()
                .map(|token| token.kind == tcl_lexer::TokenType::Str)
                .collect::<Vec<_>>();
            registry.irules_top_level_declaration(
                name,
                crate::events::IrulesDeclarationArguments::new(args, &tokens, &single, &closed)
                    .expect("parallel source-word views"),
                &events,
            )
        };
        assert!(matches!(
            declaration("when", &["HTTP_REQUEST", "set x 1"]),
            Some(Declaration::Event { .. })
        ));
        assert!(matches!(
            declaration("::when", &["HTTP_REQUEST", "set x 1"]),
            Some(Declaration::Event { .. })
        ));
        assert!(declaration("when", &["BOGUS_EVENT", "pool x"]).is_none());
        for valid in [
            &["HTTP_REQUEST", "body"][..],
            &["HTTP_REQUEST", "priority", "100", "body"][..],
            &["HTTP_REQUEST", "timing", "on", "body"][..],
            &[
                "HTTP_REQUEST",
                "priority",
                "100",
                "timing",
                "disable",
                "body",
            ][..],
            &["HTTP_REQUEST", "priority", "0", "body"][..],
            &["HTTP_REQUEST", "priority", "1000", "body"][..],
        ] {
            assert!(declaration("when", valid).is_some());
        }
        for invalid in [
            &["HTTP_REQUEST"][..],
            &["HTTP_REQUEST", "body", "trailing"][..],
            &["HTTP_REQUEST", "priority", "bad", "body"][..],
            &["HTTP_REQUEST", "priority", "-1", "body"][..],
            &["HTTP_REQUEST", "priority", "1001", "body"][..],
            &["HTTP_REQUEST", "timing", "maybe", "body"][..],
            &["HTTP_REQUEST", "timing", "on", "priority", "100", "body"][..],
        ] {
            assert!(declaration("when", invalid).is_none());
        }
        assert!(matches!(
            declaration("proc", &["p", "", "return"]),
            Some(Declaration::Procedure { .. })
        ));
        for value in ["0", "500", "1000"] {
            assert_eq!(
                declaration("priority", &[value]),
                Some(Declaration::Priority {
                    value: value.parse().unwrap()
                })
            );
        }
        for invalid in ["-1", "1001", "bad"] {
            assert!(declaration("priority", &[invalid]).is_none());
        }
        assert_eq!(
            declaration("timing", &["enable"]),
            Some(Declaration::Timing { enabled: true })
        );
        for malformed in [&["p", ""][..], &["p", "", "return", "extra"][..]] {
            assert!(declaration("proc", malformed).is_none());
        }
    }

    #[test]
    fn irules_declaration_owner_rejects_bare_and_quoted_source_bodies() {
        let registry = crate::model::ingress::static_context_for("f5-irules").commands();
        for (name, args, body_index) in [
            ("when", &["HTTP_REQUEST", "set x 1"][..], 1),
            ("proc", &["p", "", "return"][..], 2),
        ] {
            let mut tokens =
                vec![
                    tcl_lexer::Token::new(tcl_lexer::TokenType::Esc, tcl_lexer::Span::empty(0),);
                    args.len()
                ];
            let single = vec![true; args.len()];
            let closed = vec![false; args.len()];
            for (kind, in_quote) in [
                (tcl_lexer::TokenType::Esc, false),
                (tcl_lexer::TokenType::Esc, true),
                // Lexer recovery uses Str for `{body` at EOF; the separate
                // closed-brace fact must keep it out of declarations too.
                (tcl_lexer::TokenType::Str, false),
            ] {
                tokens[body_index] = tcl_lexer::Token {
                    kind,
                    in_quote,
                    ..tokens[body_index]
                };
                let arguments =
                    crate::events::IrulesDeclarationArguments::new(args, &tokens, &single, &closed)
                        .expect("parallel source-word views");
                assert!(
                    registry
                        .irules_top_level_declaration_shape(name, arguments)
                        .is_none(),
                    "{name} must reject a non-closed-braced body"
                );
            }
        }
    }

    #[test]
    fn literal_form_selectors_choose_the_longest_static_match() {
        const FORMS: &[CommandForm] = &[
            CommandForm {
                name: "tag-one",
                arity: Arity::exact(1),
                literal_argument_prefix: Some(LiteralArgumentPrefix::unique(&["tag"])),
                ..CommandForm::DEFAULT
            },
            CommandForm {
                name: "tag-fallback",
                arity: Arity::exact(3),
                literal_argument_prefix: Some(LiteralArgumentPrefix::unique(&["tag"])),
                ..CommandForm::DEFAULT
            },
            CommandForm {
                name: "tag-bind",
                arity: Arity::exact(3),
                literal_argument_prefix: Some(LiteralArgumentPrefix::unique(&["tag", "bind"])),
                ..CommandForm::DEFAULT
            },
        ];
        const SPEC: CommandSpec = CommandSpec {
            name: "literal-form-fixture",
            arity: Arity::any(),
            command_forms: FORMS,
            ..CommandSpec::DEFAULT
        };

        let mut registry = CommandRegistry::build_default();
        registry.insert(SPEC);
        let form = |args: &[&str]| {
            registry
                .resolve_invocation("literal-form-fixture", args, None)
                .and_then(|resolved| resolved.form)
                .map(|form| form.name)
        };

        assert_eq!(form(&["tag"]), Some("tag-one"), "arity disambiguates");
        assert_eq!(
            form(&["tag", "bind", "script"]),
            Some("tag-bind"),
            "the longer selector overrides its completed prefix"
        );
        assert_eq!(
            form(&["ta", "bi", "script"]),
            Some("tag-bind"),
            "each selector word still accepts a unique abbreviation"
        );
        assert_eq!(
            form(&["tag", "other", "value"]),
            Some("tag-fallback"),
            "a static non-match proves that the shorter selector applies"
        );

        let dynamic = [
            InvocationWord::Literal("tag"),
            InvocationWord::Dynamic,
            InvocationWord::Literal("script"),
        ];
        let resolved = registry
            .resolve_structured_invocation(
                InvocationWords::structured(
                    InvocationWord::Literal("literal-form-fixture"),
                    &dynamic,
                ),
                None,
            )
            .resolved()
            .expect("fixture command resolves");
        assert!(
            resolved.form.is_none(),
            "a dynamic word that could extend a completed selector must abstain"
        );
    }

    #[test]
    fn unresolved_subcommands_never_fall_back_to_a_top_level_form() {
        const TOP_LEVEL_FORM: CommandForm = CommandForm {
            name: "top-level-form",
            arity: Arity::exact(1),
            ..CommandForm::DEFAULT
        };
        const SUBCOMMANDS: &[SubCommand] = &[
            SubCommand {
                name: "alpha",
                ..SubCommand::DEFAULT
            },
            SubCommand {
                name: "alpine",
                ..SubCommand::DEFAULT
            },
        ];
        const SPEC: CommandSpec = CommandSpec {
            name: "subcommand-form-fixture",
            arity: Arity::any(),
            subcommands: SUBCOMMANDS,
            command_forms: &[TOP_LEVEL_FORM],
            ..CommandSpec::DEFAULT
        };

        let mut reg = CommandRegistry::build_default();
        reg.insert(SPEC);
        let dynamic_arguments = [crate::InvocationWord::Dynamic];
        let dynamic = reg
            .resolve_structured_invocation(
                InvocationWords::structured(
                    crate::InvocationWord::Literal("subcommand-form-fixture"),
                    &dynamic_arguments,
                ),
                None,
            )
            .resolved()
            .expect("fixture command resolves");
        assert!(matches!(
            dynamic.subcommand,
            SubcommandResolution::Indeterminate { .. }
        ));
        assert!(dynamic.form.is_none());
        assert!(matches!(
            dynamic.facts().subcommand,
            crate::OwnedSubcommandResolution::Indeterminate {
                word_kind: crate::InvocationWordKind::Dynamic
            }
        ));

        let ambiguous = reg
            .resolve_invocation("subcommand-form-fixture", &["al"], None)
            .expect("fixture command resolves");
        assert!(matches!(
            ambiguous.subcommand,
            SubcommandResolution::Ambiguous { .. }
        ));
        assert!(ambiguous.form.is_none());
        assert!(matches!(
            ambiguous.facts().subcommand,
            crate::OwnedSubcommandResolution::Ambiguous { ref spelling } if spelling == "al"
        ));

        let unknown = reg
            .resolve_invocation("subcommand-form-fixture", &["missing"], None)
            .expect("fixture command resolves");
        assert!(matches!(
            unknown.subcommand,
            SubcommandResolution::Unknown { .. }
        ));
        assert!(unknown.form.is_none());
        assert!(matches!(
            unknown.facts().subcommand,
            crate::OwnedSubcommandResolution::Unknown { ref spelling } if spelling == "missing"
        ));
    }

    #[test]
    fn resolve_invocation_applies_registry_unique_prefix_subcommand_resolution() {
        let reg = CommandRegistry::build_default();
        let args = ["le", "hello"];
        let resolved = reg
            .resolve_invocation(
                "string",
                &args,
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            )
            .expect("string is registry-known");

        let sub = resolved
            .subcommand
            .resolved()
            .expect("string le is a valid unique prefix");
        assert_eq!(sub.spelling, "le");
        assert_eq!(sub.canonical_name, "length");
        assert_eq!(
            resolved.subcommand.kind(),
            Some(crate::SubcommandResolutionKind::UniquePrefix)
        );
        assert_eq!(
            resolved.semantics.return_type,
            Some(crate::types::TclType::Int)
        );
    }

    #[test]
    fn resolve_invocation_preserves_an_ambiguous_subcommand_outcome() {
        let reg = CommandRegistry::build_default();
        let args = ["t", "hello"];
        let resolved = reg
            .resolve_invocation(
                "string",
                &args,
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            )
            .expect("the command head remains known");

        assert!(matches!(
            resolved.subcommand,
            SubcommandResolution::Ambiguous { spelling: "t" }
        ));
        assert_eq!(
            resolved.subcommand.kind(),
            Some(crate::SubcommandResolutionKind::Ambiguous)
        );
        assert!(resolved.form.is_none());
    }

    #[test]
    fn resolve_invocation_preserves_an_unknown_subcommand_outcome() {
        let reg = CommandRegistry::build_default();
        let args = ["does-not-exist"];
        let resolved = reg
            .resolve_invocation(
                "string",
                &args,
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            )
            .expect("the command head remains known");

        assert!(matches!(
            resolved.subcommand,
            SubcommandResolution::Unknown {
                spelling: "does-not-exist"
            }
        ));
        assert_eq!(
            resolved.subcommand.kind(),
            Some(crate::SubcommandResolutionKind::Unknown)
        );
    }

    #[test]
    fn resolve_invocation_projects_forms_without_backend_hooks() {
        let reg = CommandRegistry::build_default();
        let args = ["counter"];
        let resolved = reg
            .resolve_invocation("incr", &args, None)
            .expect("incr is registry-known");

        let form = resolved.form.expect("implicit incr form");
        assert_eq!(form.name, "implicit");
        assert_eq!(form.arity, Arity::exact(1));
        assert_eq!(form.arg_roles, &[(0, ArgRole::VarWrite)]);
        assert_eq!(resolved.semantics.arg_roles, form.arg_roles);
        assert_eq!(
            resolved.semantics.return_type,
            Some(crate::types::TclType::Int)
        );
        assert_eq!(
            resolved.semantics.lowering_hook,
            Some(LoweringHookId::Incr),
            "the common lowering descriptor survives the target-neutral projection"
        );
        assert_eq!(
            resolved.semantics.operation,
            crate::SemanticOperationId::StructuredLowering(LoweringHookId::Incr)
        );
    }

    #[test]
    fn resolve_invocation_identifies_channel_write_without_selecting_a_backend() {
        let reg = CommandRegistry::build_default();
        let args = ["hello"];
        let resolved = reg
            .resolve_invocation("puts", &args, Some(SurfaceQuery::core(Family::Tcl, "8.6")))
            .expect("puts resolves");

        assert_eq!(
            resolved.semantics.operation,
            crate::SemanticOperationId::Intrinsic(crate::IntrinsicId::ChannelWrite)
        );
        assert_eq!(
            reg.command_names_for_semantic_operation(crate::SemanticOperationId::Intrinsic(
                crate::IntrinsicId::ChannelWrite,
            ))
            .collect::<Vec<_>>(),
            vec!["puts"]
        );
    }

    #[test]
    fn semantic_operation_resolution_prefers_form_then_subcommand_then_command() {
        const FORM: CommandForm = CommandForm {
            name: "form",
            arity: Arity::exact(1),
            semantic_operation: Some(crate::SemanticOperationId::StructuredLowering(
                LoweringHookId::Set,
            )),
            ..CommandForm::DEFAULT
        };
        const SUB: SubCommand = SubCommand {
            name: "sub",
            arity: Arity::at_least(0),
            subcommand_forms: &[FORM],
            semantic_operation: Some(crate::SemanticOperationId::StructuredLowering(
                LoweringHookId::Incr,
            )),
            ..SubCommand::DEFAULT
        };
        const SPEC: CommandSpec = CommandSpec {
            name: "semantic-operation-precedence",
            arity: Arity::at_least(0),
            subcommands: &[SUB],
            semantic_operation: Some(crate::SemanticOperationId::StructuredLowering(
                LoweringHookId::Return,
            )),
            ..CommandSpec::DEFAULT
        };

        let mut reg = CommandRegistry::build_default();
        reg.insert(SPEC);

        let command = reg
            .resolve_invocation("semantic-operation-precedence", &[], None)
            .expect("command form resolves");
        assert_eq!(
            command.semantics.operation,
            crate::SemanticOperationId::StructuredLowering(LoweringHookId::Return)
        );

        let sub = reg
            .resolve_invocation("semantic-operation-precedence", &["sub"], None)
            .expect("subcommand form resolves");
        assert_eq!(
            sub.semantics.operation,
            crate::SemanticOperationId::StructuredLowering(LoweringHookId::Incr)
        );

        let form = reg
            .resolve_invocation("semantic-operation-precedence", &["sub", "argument"], None)
            .expect("subcommand form resolves");
        assert_eq!(
            form.semantics.operation,
            crate::SemanticOperationId::StructuredLowering(LoweringHookId::Set)
        );
    }

    #[test]
    fn resolve_invocation_exposes_subcommand_effects_through_one_semantic_view() {
        let mut reg = CommandRegistry::build_default();
        reg.load_irules();
        let args = ["insert", "x-demo", "value"];
        let resolved = reg
            .resolve_invocation(
                "HTTP::header",
                &args,
                Some(SurfaceQuery::any_release(Family::F5Irules)),
            )
            .expect("HTTP::header insert resolves in the iRules dialect");

        assert!(resolved.semantics.traits.contains(Traits::PURE));
        assert_eq!(resolved.semantics.side_effects.len(), 1);
        let effect = resolved.semantics.side_effects[0];
        assert_eq!(
            effect.target,
            crate::side_effects::SideEffectTarget::HttpHeader
        );
        assert!(effect.reads);
        assert!(effect.writes);
    }

    #[test]
    fn resolved_call_and_resolved_invocation_share_selection() {
        let reg = CommandRegistry::build_default();
        let args = ["counter", "5"];
        let common = reg
            .resolve_invocation("incr", &args, None)
            .expect("incr resolves");
        let legacy = reg
            .resolve_call("incr", &args, None)
            .expect("legacy compatibility resolver remains available");

        assert_eq!(common.canonical_command, legacy.spec.name);
        assert_eq!(
            common.form.map(|form| form.name),
            legacy.form.map(|form| form.name)
        );
        assert_eq!(common.semantics.lowering_hook, legacy.lowering_hook);
        assert_eq!(common.semantics.arity, legacy.arity());
    }

    #[test]
    fn resolve_call_top_level_command() {
        let reg = CommandRegistry::build_default();
        let resolved = reg.resolve_call("set", &["x", "1"], None).unwrap();
        assert_eq!(resolved.spec.name, "set");
        assert!(resolved.sub.is_none());
    }

    #[test]
    fn resolve_call_subcommand() {
        let reg = CommandRegistry::build_default();
        let resolved = reg
            .resolve_call(
                "dict",
                &["create", "k", "v"],
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            )
            .unwrap();
        assert_eq!(resolved.spec.name, "dict");
        let sub = resolved.sub.expect("dict create resolves to a subcommand");
        assert_eq!(sub.name, "create");
    }

    #[test]
    fn resolve_call_dialect_filter_blocks_tcl84_dict() {
        let reg = CommandRegistry::build_default();
        // dict is tcl8.5+; resolving against tcl8.4 must fail.
        assert!(
            reg.resolve_call(
                "dict",
                &["create"],
                Some(SurfaceQuery::core(Family::Tcl, "8.4"))
            )
            .is_none()
        );
    }

    #[test]
    fn resolve_call_picks_arity_matched_command_form_for_incr() {
        let reg = CommandRegistry::build_default();
        // `incr counter` — arity 1 → matches the implicit form.
        let r1 = reg.resolve_call("incr", &["counter"], None).unwrap();
        let f1 = r1.form.expect("incr should match a CommandForm");
        assert_eq!(f1.name, "implicit");
        assert_eq!(f1.arity, crate::arity::Arity::exact(1));

        // `incr counter 5` — arity 2 → matches the explicit form.
        let r2 = reg.resolve_call("incr", &["counter", "5"], None).unwrap();
        let f2 = r2.form.expect("incr counter 5 should match a CommandForm");
        assert_eq!(f2.name, "explicit");
        assert_eq!(f2.arity, crate::arity::Arity::exact(2));
    }

    #[test]
    fn resolve_call_picks_arity_matched_command_form_for_lset() {
        let reg = CommandRegistry::build_default();
        // `lset lst value` — arity 2 → replace form.
        let replace = reg
            .resolve_call(
                "lset",
                &["lst", "value"],
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            )
            .unwrap();
        assert_eq!(replace.form.unwrap().name, "replace");

        // `lset lst 0 value` — arity 3 → single_index form.
        let single = reg
            .resolve_call(
                "lset",
                &["lst", "0", "value"],
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            )
            .unwrap();
        assert_eq!(single.form.unwrap().name, "single_index");

        // `lset lst 0 1 2 value` — arity 5 → flat_path form.
        let flat = reg
            .resolve_call(
                "lset",
                &["lst", "0", "1", "2", "value"],
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            )
            .unwrap();
        assert_eq!(flat.form.unwrap().name, "flat_path");
    }

    // -- ``resolve_option_terminator`` (W304 driver)
    //
    // Exercises option-terminator resolution for each command.
    // Each W304 fixture
    // is rooted in one of these resolver outcomes; the resolver tests
    // here pin the per-command shape, the analyser tests pin the
    // tristate-severity / two-diagnostic / code-fix behaviour.

    #[test]
    fn resolve_option_terminator_returns_none_for_unknown_command() {
        let reg = CommandRegistry::build_default();
        assert!(
            reg.resolve_option_terminator("unknownthing", &[], None)
                .is_none()
        );
    }

    #[test]
    fn resolve_option_terminator_returns_none_for_command_without_terminator() {
        let reg = CommandRegistry::build_default();
        // ``set`` does not declare a ``--`` terminator option.
        assert!(
            reg.resolve_option_terminator("set", &["x", "1"], None)
                .is_none()
        );
    }

    #[test]
    fn resolve_option_terminator_form_level_for_regexp() {
        let reg = CommandRegistry::build_default();
        let profile = reg
            .resolve_option_terminator("regexp", &[], None)
            .expect("regexp declares -- at the form level");
        assert_eq!(profile.scan_start, 0);
        assert!(profile.subcommand.is_none());
        // ``-start`` takes a value; ``-nocase`` does not.
        // ``-start`` takes a value; ``-nocase`` does not.  The
        // resolver returns the borrowed options slice; callers
        // filter via ``OptionSpec::takes_value``.
        assert!(
            profile
                .options
                .iter()
                .any(|o| o.name == "-start" && o.takes_value())
        );
        assert!(
            profile
                .options
                .iter()
                .any(|o| o.name == "-nocase" && !o.takes_value())
        );
    }

    #[test]
    fn resolve_option_terminator_subcommand_scoped_for_file_delete() {
        let reg = CommandRegistry::build_default();
        let profile = reg
            .resolve_option_terminator("file", &["delete", "$path"], None)
            .expect("file delete declares -- at the subcommand level");
        assert_eq!(profile.scan_start, 1);
        assert_eq!(profile.subcommand, Some("delete"));
    }

    #[test]
    fn resolve_option_terminator_subcommand_without_terminator_returns_none() {
        let reg = CommandRegistry::build_default();
        // ``file mtime`` has no ``--`` terminator.
        let profile = reg.resolve_option_terminator("file", &["mtime", "$p"], None);
        assert!(profile.is_none(), "got {profile:?}");
    }

    // -- ``is_canonical_list_command`` (W101 safe-idiom driver)

    #[test]
    fn is_canonical_list_command_includes_list_and_split_excludes_concat() {
        let reg = CommandRegistry::build_default();
        assert!(reg.is_canonical_list_command("list"));
        assert!(reg.is_canonical_list_command("linsert"));
        assert!(reg.is_canonical_list_command("split"));
        assert!(reg.is_canonical_list_command("lreverse"));
        // ``concat`` returns LIST but is the explicit non-canonical
        // exclusion.
        assert!(!reg.is_canonical_list_command("concat"));
        // Non-list commands (e.g. ``set``) are filtered out.
        assert!(!reg.is_canonical_list_command("set"));
        // Unknown commands return false.
        assert!(!reg.is_canonical_list_command("unknownthing"));
    }

    #[test]
    fn is_canonical_list_command_handles_compound_subcommand_keys() {
        let reg = CommandRegistry::build_default();
        // ``dict keys`` returns LIST.
        assert!(reg.is_canonical_list_command("dict keys"));
        // ``dict get`` returns String (or unspecified) — not canonical.
        assert!(!reg.is_canonical_list_command("dict froob"));
    }

    #[test]
    fn irules_sink_commands_carry_structural_options() {
        let mut reg = CommandRegistry::build_default();
        reg.load_irules();

        let respond = reg.get("HTTP::respond").expect("HTTP::respond loaded");
        let opts: Vec<&str> = respond.options.iter().map(|o| o.name).collect();
        // Option set follows the reference standard:
        // -version/-content/-ifile/
        // -noserver/-reset. (`-status` is the positional status arg.)
        assert!(
            opts.contains(&"-version")
                && opts.contains(&"-content")
                && opts.contains(&"-noserver")
                && opts.contains(&"-reset"),
            "HTTP::respond options {opts:?} should include -version / -content / -noserver / -reset",
        );
        let noserver = respond
            .options
            .iter()
            .find(|o| o.name == "-noserver")
            .unwrap();
        assert!(!noserver.takes_value());
        let version = respond
            .options
            .iter()
            .find(|o| o.name == "-version")
            .unwrap();
        assert!(version.takes_value());

        let header = reg.get("HTTP::header").expect("HTTP::header loaded");
        let header_opts: Vec<&str> = header.options.iter().map(|o| o.name).collect();
        assert!(
            header_opts.contains(&"-noupdate"),
            "HTTP::header options {header_opts:?} should include -noupdate",
        );
    }

    #[test]
    fn xc_translatability_helpers_read_spec_flags() {
        let mut reg = CommandRegistry::build_default();
        reg.load_irules();

        // `xc_translatable: Some(false)` → never translatable (consumed by the
        // `f5-xc` translator's XC300 branch).
        assert!(reg.is_xc_never_translatable("eval"));
        assert!(!reg.is_xc_translatable_override("eval"));

        // `xc_translatable: Some(true)` → translatable override despite an
        // otherwise-untranslatable namespace prefix (e.g. `IP::`, `ASM::`).
        assert!(reg.is_xc_translatable_override("IP::client_addr"));
        assert!(!reg.is_xc_never_translatable("IP::client_addr"));

        // Commands with no `xc_translatable` flag report neither.
        assert!(!reg.is_xc_never_translatable("set"));
        assert!(!reg.is_xc_translatable_override("set"));
        // An unknown command name is safely neither.
        assert!(!reg.is_xc_never_translatable("no_such_command_xyz"));
        assert!(!reg.is_xc_translatable_override("no_such_command_xyz"));
    }

    /// `unit_linkage` composes `spec.traits | sub.traits` and filters to the
    /// linkage union, so the answer is subcommand-precise: `package provide`
    /// publishes an API surface, `package require` pulls another unit in, and
    /// `package names` does neither.
    #[test]
    fn unit_linkage_is_subcommand_precise() {
        let reg = CommandRegistry::build_default();
        let empty = None;
        assert_eq!(
            reg.unit_linkage("package", &["provide", "mylib", "1.0"], empty),
            Traits::PROVIDES_PACKAGE
        );
        assert_eq!(
            reg.unit_linkage("package", &["ifneeded", "mylib", "1.0", "body"], empty),
            Traits::PROVIDES_PACKAGE
        );
        assert_eq!(
            reg.unit_linkage("package", &["require", "mylib"], empty),
            Traits::LOADS_EXTERNAL_UNIT
        );
        assert_eq!(
            reg.unit_linkage("package", &["names"], empty),
            Traits::empty()
        );
    }

    /// `invocation_traits` composes `spec.traits | sub.traits` for the
    /// concrete call, which is the only way the eval-family bits on the
    /// compound members are visible: `namespace eval` / `namespace inscope` /
    /// `interp eval` carry `EVALUATES_CODE` on the **subcommand**, so a
    /// parent-only `get(name).traits` test misses them.
    #[test]
    fn invocation_traits_compose_subcommand_traits() {
        let reg = CommandRegistry::build_default();
        let empty = None;
        // TP — the eval family, bare and compound.
        for (name, args) in [
            ("eval", &["{set x 1}"][..]),
            ("uplevel", &["1", "{set x 1}"][..]),
            ("namespace", &["eval", "ns", "{set x 1}"][..]),
            ("namespace", &["inscope", "ns", "{set x 1}"][..]),
            ("interp", &["eval", "slave", "{set x 1}"][..]),
        ] {
            let traits = reg.invocation_traits(name, args, empty);
            assert!(
                traits.contains(Traits::EVALUATES_CODE),
                "{name} {args:?} must carry EVALUATES_CODE"
            );
            assert!(
                traits.contains(Traits::SCRIPT_CONCATENATES_ARGS),
                "{name} {args:?} must carry SCRIPT_CONCATENATES_ARGS"
            );
        }
        // TN — the parent spec alone carries neither bit, which is exactly
        // why composing is required.
        let parent = reg.get("namespace").expect("namespace spec").traits;
        assert!(!parent.contains(Traits::EVALUATES_CODE));
        // TN — a sibling subcommand that evaluates nothing stays clean.
        assert!(
            !reg.invocation_traits("namespace", &["delete", "ns"], empty)
                .contains(Traits::EVALUATES_CODE)
        );
        // TN — an unknown command carries no traits at all.
        assert_eq!(
            reg.invocation_traits("no_such_command_xyz", &["a"], empty),
            Traits::empty()
        );
        // The parent's own traits still compose in — a subcommand's traits
        // are additive, not a replacement.
        assert!(
            reg.invocation_traits("namespace", &["eval", "ns", "{}"], empty)
                .contains(Traits::LANGUAGE_KEYWORD),
            "the parent `namespace` spec's own bits survive composition"
        );
    }

    #[test]
    fn typed_control_arms_are_registry_owned() {
        let reg = CommandRegistry::build_default();
        assert_eq!(
            reg.control_arm_semantics("try", &["{}", "finally", "{}"], 2),
            Some(ControlArmSemantics::Always)
        );
        assert_eq!(
            reg.control_arm_semantics("try", &["{}", "on", "error", "{m o}", "{}"], 4,),
            Some(ControlArmSemantics::Selected)
        );
        assert_eq!(
            reg.try_control_invocation("try", &["{}", "on", "error", "{m o}", "{}"], None,),
            Some(TryControlInvocation {
                body_index: 0,
                clauses: vec![TryControlClause {
                    kind: TryClauseKind::On(crate::completion::CompletionCode::Error),
                    selector_index: Some(2),
                    variable_list_index: Some(3),
                    variable_names: vec![Cow::Borrowed("m o")],
                    empty_trap_prefix: false,
                    body_index: 4,
                    fallthrough: false,
                }],
            })
        );
        assert_eq!(
            reg.control_arm_semantics("namespace", &["eval", "::ns", "{}"], 2),
            Some(ControlArmSemantics::FrameBoundary)
        );
        assert_eq!(
            reg.control_arm_semantics("try", &["{}", "finally", "{}", "orphan"], 0),
            None,
            "a malformed trailing clause invalidates even the main arm"
        );
        for args in [
            &["{}", "on", "bogus", "{}", "{}"][..],
            &["{}", "on", "ok", "a b c", "{}"][..],
            &["{}", "on", "ok", "{}", "-"][..],
        ] {
            assert_eq!(reg.control_arm_semantics("try", args, 0), None);
        }
        assert_eq!(
            reg.control_invocation_valid("try", &["{}", "on", "ok", "{}", "-"], None,),
            Some(false),
            "a terminal handler fallthrough has no following script"
        );
        assert_eq!(
            reg.control_arm_semantics("try", &["{}", "finally", "-"], 2),
            Some(ControlArmSemantics::Always),
            "a finally body is a script, so `-` has no fallthrough meaning there"
        );
        let chained_fallthrough = [
            "{}",
            "on",
            "error",
            "{}",
            "-",
            "on",
            "error",
            "{}",
            "{set r fell}",
        ];
        assert_eq!(
            reg.control_invocation_valid("try", &chained_fallthrough, None),
            Some(true)
        );
        assert_eq!(
            reg.control_arm_semantics("try", &chained_fallthrough, 8),
            Some(ControlArmSemantics::Selected)
        );
        assert_eq!(
            reg.control_invocation_valid("if", &["1", "then"], None),
            Some(false)
        );
        assert_eq!(
            reg.control_invocation_valid("if", &["1", "a", "b"], None),
            Some(true)
        );
        assert_eq!(
            reg.control_arm_semantics("if", &["1", "a", "b"], 2),
            Some(ControlArmSemantics::Selected)
        );
    }

    #[test]
    fn try_completion_selectors_use_the_profiled_tcl_number_and_completion_owners() {
        // `try_control_invocation` receives resolved word values. In source,
        // `{ 1 }` becomes the `" 1 "` value below; a literal value of `{1}`
        // would instead come from nested braces and is not a completion code.
        let selector = |registry: &CommandRegistry, selector: &str| {
            let invocation = registry.try_control_invocation(
                "try",
                &["{body}", "on", selector, "{message}", "{handler}"],
                None,
            )?;
            let [clause] = invocation.clauses.as_slice() else {
                return None;
            };
            match clause.kind {
                TryClauseKind::On(selector) => Some(selector),
                TryClauseKind::Trap | TryClauseKind::Finally => None,
            }
        };

        let tcl9 = crate::model::ingress::static_context_for("tcl9.0").commands();
        for spelling in ["+1", "01", "0x1", " 1 "] {
            assert_eq!(
                selector(tcl9, spelling),
                Some(crate::completion::CompletionCode::Error),
                "Tcl 9 completion selector {spelling:?}"
            );
        }
        assert_eq!(
            selector(tcl9, "{1}"),
            None,
            "the registry must not mistake nested literal braces for source-word delimiters"
        );

        // The number owner selects grammar from the registry's target
        // profile. A leading-zero spelling is octal through Tcl 8.6 and
        // decimal from Tcl 9.0.
        let tcl8 = crate::model::ingress::static_context_for("tcl8.6").commands();
        assert_eq!(
            selector(tcl8, "010"),
            Some(crate::completion::CompletionCode::Other(8))
        );
        assert_eq!(
            selector(tcl9, "010"),
            Some(crate::completion::CompletionCode::Other(10))
        );

        // Completion codes use Tcl's C-compatible signed-int domain: the
        // final unsigned range wraps, while values outside it are invalid.
        assert_eq!(
            selector(tcl9, "4294967295"),
            Some(crate::completion::CompletionCode::Other(-1))
        );
        for out_of_range in ["-2147483649", "4294967296", "9223372036854775808"] {
            assert_eq!(
                selector(tcl9, out_of_range),
                None,
                "out-of-range completion selector {out_of_range:?}"
            );
        }
    }

    #[test]
    fn explicit_control_surface_selects_completion_code_numeral_grammar() {
        let registry = CommandRegistry::build_default();
        let args = ["{body}", "on", "1_0", "{message}", "{handler}"];
        let tcl86 = SurfaceQuery::core(Family::Tcl, "8.6");
        let tcl90 = SurfaceQuery::core(Family::Tcl, "9.0");

        assert_eq!(
            registry.control_invocation_valid("try", &args, Some(tcl86)),
            Some(false),
            "Tcl 8.6 does not admit underscore-separated completion codes"
        );
        assert_eq!(
            registry.try_control_invocation("try", &args, Some(tcl86)),
            None
        );
        assert_eq!(
            registry.control_invocation_valid("try", &args, Some(tcl90)),
            Some(true),
            "Tcl 9 admits underscore-separated completion codes"
        );
        let invocation = registry
            .try_control_invocation("try", &args, Some(tcl90))
            .expect("Tcl 9 try invocation");
        assert!(matches!(
            invocation.clauses.as_slice(),
            [TryControlClause {
                kind: TryClauseKind::On(crate::completion::CompletionCode::Other(10)),
                ..
            }]
        ));
    }

    #[test]
    fn invocation_completion_is_registry_owned() {
        let reg = crate::model::ingress::static_context_for("tcl8.6").commands();
        assert_eq!(
            reg.invocation_completion("return", &["-code", "error", "$w"], None,),
            InvocationCompletion::Terminates
        );
        assert_eq!(
            reg.invocation_completion("return", &["$w"], None),
            InvocationCompletion::ReturnsResult(Some(0))
        );
        assert_eq!(
            reg.invocation_completion("return", &["-code"], None),
            InvocationCompletion::ReturnsResult(Some(0)),
            "a trailing option-shaped word is return's result, not a missing option value"
        );
        assert_eq!(
            reg.invocation_completion("return", &["--", "x"], None),
            InvocationCompletion::ReturnsResult(None),
            "`--` is no end of options: `return -- x` is the pair `-- x` and the empty result"
        );
        assert_eq!(
            reg.invocation_completion("return", &["-level", "0", "$w"], None,),
            InvocationCompletion::FallsThrough
        );
        for args in [
            &["-level", "0", "-code", "error", "$w"][..],
            &["-code", "error", "-level", "0", "$w"][..],
            &["-level", "2", "$w"][..],
            &["-level", "-1", "$w"][..],
        ] {
            assert_eq!(
                reg.invocation_completion("return", args, None),
                InvocationCompletion::Terminates,
                "{args:?}"
            );
        }
        for args in [&["-level", "$dynamic", "$w"][..], &["$w", "extra"][..]] {
            assert_eq!(
                reg.invocation_completion("return", args, None),
                InvocationCompletion::Unknown
            );
        }
        // A registry that names no release answers only what every release
        // reads alike: 8.4 rejects `-level`, which 8.5 reads.
        assert_eq!(
            CommandRegistry::build_default().invocation_completion(
                "return",
                &["-level", "0", "$w"],
                None
            ),
            InvocationCompletion::Unknown
        );
        assert_eq!(
            reg.invocation_completion("not-a-command", &[], None),
            InvocationCompletion::Unknown
        );
        assert_eq!(
            reg.invocation_completion("set", &[], None),
            InvocationCompletion::Unknown
        );
    }

    #[test]
    fn exact_return_options_and_process_exit_are_registry_owned() {
        use crate::completion::CompletionCode;

        let reg = crate::model::ingress::static_context_for("tcl8.6").commands();
        // Oracle (tclsh 8.6/9.0): the default -level 1 return is caught by
        // `try on return`, even when its eventual procedure result is error.
        assert_eq!(
            reg.exact_invocation_completion("return", &["-code", "error", "payload"], None,),
            Some(ExactInvocationCompletion::Tcl(CompletionCode::Return))
        );
        assert_eq!(
            reg.exact_invocation_completion(
                "return",
                &["-level", "0", "-code", "error", "payload"],
                None,
            ),
            Some(ExactInvocationCompletion::Tcl(CompletionCode::Error))
        );
        for args in [
            &["-foo", "bar", "payload"][..],
            &["-c", "error", "payload"][..],
            &["-level", "0x0", "-code", "error", "payload"][..],
        ] {
            assert_eq!(
                reg.exact_invocation_completion("return", args, None),
                Some(ExactInvocationCompletion::Tcl(if args[0] == "-level" {
                    CompletionCode::Error
                } else {
                    CompletionCode::Return
                }))
            );
        }
        for (spelling, expected) in [("2147483648", i32::MIN), ("4294967295", -1)] {
            assert_eq!(
                reg.exact_invocation_completion(
                    "return",
                    &["-level", "0", "-code", spelling, "payload"],
                    None,
                ),
                Some(ExactInvocationCompletion::Tcl(CompletionCode::Other(
                    expected
                )))
            );
        }
        for (spelling, expected) in [
            ("00", CompletionCode::Ok),
            ("+1", CompletionCode::Error),
            ("02", CompletionCode::Return),
            ("0x3", CompletionCode::Break),
            ("04", CompletionCode::Continue),
        ] {
            assert_eq!(
                reg.exact_invocation_completion(
                    "return",
                    &["-level", "0", "-code", spelling, "payload"],
                    None,
                ),
                Some(ExactInvocationCompletion::Tcl(expected)),
                "{spelling}"
            );
        }
        assert_eq!(
            reg.exact_invocation_completion("exit", &["0"], None),
            Some(ExactInvocationCompletion::ProcessExit)
        );
        assert_eq!(
            reg.exact_invocation_completion("return", &["-options", "$dynamic", "payload"], None,),
            None
        );
        assert_eq!(
            reg.exact_invocation_completion("return", &["-code", "$dynamic", "payload"], None,),
            None
        );
        assert_eq!(
            reg.exact_invocation_completion("return", &["--", "-code", "error"], None,),
            Some(ExactInvocationCompletion::Tcl(CompletionCode::Return))
        );
    }

    #[test]
    fn exit_status_completion_follows_the_release_specific_tcl_oracle() {
        use crate::completion::CompletionCode;
        use crate::invocation_words::{InvocationArguments, InvocationWord};

        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6"] {
            let reg = crate::model::ingress::static_context_for(dialect).commands();
            // Tcl 8.x's `exit` calls `Tcl_GetIntFromObj`. Despite the `int`
            // destination, its 64-bit implementation accepts the asymmetric
            // `-UINT_MAX..=UINT_MAX` range before casting to `int`.
            for args in [
                &[][..],
                &["0"][..],
                &["-7"][..],
                &["0x10"][..],
                &["-4294967295"][..],
                &["4294967295"][..],
            ] {
                assert_eq!(
                    reg.exact_invocation_completion("exit", args, None),
                    Some(ExactInvocationCompletion::ProcessExit),
                    "{dialect}: exit {args:?}"
                );
            }
            // One value beyond either Tcl 8.x conversion endpoint never gets
            // as far as process termination: it is a catchable Tcl error.
            for args in [
                &["nope"][..],
                &["1.5"][..],
                &["-4294967296"][..],
                &["4294967296"][..],
            ] {
                assert_eq!(
                    reg.exact_invocation_completion("exit", args, None),
                    Some(ExactInvocationCompletion::Tcl(CompletionCode::Error)),
                    "{dialect}: exit {args:?}"
                );
            }
        }

        for dialect in ["tcl9.0", "tcl9.1"] {
            let reg = crate::model::ingress::static_context_for(dialect).commands();
            // Tcl 9.0+ changed `exit` to `TclGetWideBitsFromObj`: every
            // integer, including a bignum beyond wide range, reaches
            // `Tcl_Exit` and has its low bits cast to `int` there.
            for args in [
                &[][..],
                &["0"][..],
                &["-4294967296"][..],
                &["4294967296"][..],
                &["18446744073709551616"][..],
            ] {
                assert_eq!(
                    reg.exact_invocation_completion("exit", args, None),
                    Some(ExactInvocationCompletion::ProcessExit),
                    "{dialect}: exit {args:?}"
                );
            }
            for args in [&["nope"][..], &["1.5"][..], &["0", "extra"][..]] {
                assert_eq!(
                    reg.exact_invocation_completion("exit", args, None),
                    Some(ExactInvocationCompletion::Tcl(CompletionCode::Error)),
                    "{dialect}: exit {args:?}"
                );
            }
        }

        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let reg = crate::model::ingress::static_context_for(dialect).commands();
            let dynamic = [InvocationWord::Dynamic];
            assert_eq!(
                reg.invocation_completion_knowledge(
                    "exit",
                    InvocationArguments::structured(&dynamic),
                    None,
                ),
                Some(InvocationCompletionKnowledge::ExitOrError),
                "{dialect}: exit $status is only process-exit or Tcl error"
            );
            let expanded = [InvocationWord::Expanded];
            assert_eq!(
                reg.invocation_completion_knowledge(
                    "exit",
                    InvocationArguments::structured(&expanded),
                    None,
                ),
                Some(InvocationCompletionKnowledge::ExitOrError),
                "{dialect}: exit {{*}}$statuses has no normal completion either"
            );
        }
    }

    #[test]
    fn exact_return_option_shapes_follow_the_tcl86_and_tcl90_oracle() {
        use crate::completion::CompletionCode;

        // Tcl parses an option only when a following argv word can supply its
        // value. A lone option-shaped word is therefore return's sole result;
        // with `-level 0`, it exposes the default TCL_OK instead.
        for dialect in ["tcl8.6", "tcl9.0"] {
            let reg = crate::model::ingress::static_context_for(dialect).commands();
            for (args, expected) in [
                (&["-code"][..], CompletionCode::Return),
                (&["-level"][..], CompletionCode::Return),
                (&["-options"][..], CompletionCode::Return),
                (&["-foo"][..], CompletionCode::Return),
                (&["-level", "0", "-code"][..], CompletionCode::Ok),
            ] {
                assert_eq!(
                    reg.exact_invocation_completion("return", args, None),
                    Some(ExactInvocationCompletion::Tcl(expected)),
                    "{dialect}: {args:?}"
                );
            }
            // Once a following word exists, the same spellings are options;
            // malformed option values remain TCL_ERROR.
            for args in [
                &["-code", "bogus", "payload"][..],
                &["-level", "-1", "payload"][..],
                &["-code", "-level"][..],
                &["-level", "-code"][..],
            ] {
                assert_eq!(
                    reg.exact_invocation_completion("return", args, None),
                    Some(ExactInvocationCompletion::Tcl(CompletionCode::Error)),
                    "{dialect}: {args:?}"
                );
            }
            // Two words are an option and its value, whatever the first
            // spells, which the options dictionary keeps: `proc p {} {return
            // payload extra}` returns the empty string (tclsh 8.6, 9.0).
            assert_eq!(
                reg.exact_invocation_completion("return", &["payload", "extra"], None),
                Some(ExactInvocationCompletion::Tcl(CompletionCode::Return)),
                "{dialect}"
            );
            // Past `INT_MIN` the conversion's range is the release's own:
            // 8.6 wraps `-2147483649` to 2147483647 and 9.0 rejects it.
            assert_eq!(
                reg.exact_invocation_completion(
                    "return",
                    &["-level", "0", "-code", "-2147483649", "payload"],
                    None,
                ),
                None,
                "{dialect}"
            );
        }
    }

    #[test]
    fn exact_invalid_arity_of_known_terminators_is_tcl_error() {
        use crate::completion::CompletionCode;

        // The descriptor of a well-formed call must never hide Tcl's prior
        // arity validation.  This table covers every fixed-arity terminating
        // core primitive, including ones whose normal effect is process exit
        // or a loop transfer rather than TCL_ERROR.
        for dialect in ["tcl8.6", "tcl9.0"] {
            let reg = crate::model::ingress::static_context_for(dialect).commands();
            for (name, args) in [
                ("error", &[][..]),
                ("error", &["message", "info", "code", "extra"][..]),
                ("throw", &[][..]),
                ("throw", &["type"][..]),
                ("throw", &["type", "message", "extra"][..]),
                ("break", &["extra"][..]),
                ("continue", &["extra"][..]),
                ("exit", &["0", "extra"][..]),
            ] {
                assert_eq!(
                    reg.exact_invocation_completion(name, args, None),
                    Some(ExactInvocationCompletion::Tcl(CompletionCode::Error)),
                    "{dialect}: {name} {args:?}"
                );
            }
        }
    }

    /// The query answers per call, and only for a command that substitutes at
    /// all — so a consumer never has to read a switch spelling itself.
    #[test]
    fn substitutions_performed_answers_per_call_and_only_for_substituting_commands() {
        let registry = crate::model::ingress::static_context_for("tcl9.0").commands();
        assert_eq!(
            registry.substitutions_performed("set", &["x", "1"]),
            None,
            "a command that substitutes nothing has no answer to give"
        );
        let all = registry
            .substitutions_performed("subst", &["hello $name"])
            .expect("subst substitutes");
        assert!(all.variables && all.commands && all.backslashes);
        let off = registry
            .substitutions_performed("subst", &["-novariables", "hello $name"])
            .expect("subst substitutes");
        assert!(
            !off.variables && off.commands,
            "only the named kind is disabled"
        );
    }

    /// The arity describes the words after the options (#3255).
    #[test]
    fn exact_completion_counts_the_words_after_the_options() {
        use crate::completion::CompletionCode;
        use crate::invocation_words::{InvocationArguments, InvocationWord};

        let error = Some(ExactInvocationCompletion::Tcl(CompletionCode::Error));
        for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
            let reg = crate::model::ingress::static_context_for(dialect).commands();
            let of = |head: &str, args: &[&str]| {
                reg.exact_invocation_completion(head, args, reg.own_surface_query())
            };
            for valid in [
                &["--", "a", "a", "x", "default", "y"][..],
                &["-exact", "--", "a", "a", "x"],
                &["-glob", "a", "a x"],
                &["a", "a", "x", "default", "y"],
            ] {
                assert_ne!(of("switch", valid), error, "{dialect}: switch {valid:?}");
            }
            for wrong in [
                &["--", "a", "a", "x", "default"][..],
                &["-exact", "a", "a", "x", "b"],
                &["a", "a", "x", "b"],
            ] {
                assert_eq!(of("switch", wrong), error, "{dialect}: switch {wrong:?}");
            }
            assert_eq!(of("regsub", &["-all", "a", "b"]), error, "{dialect}");
            assert_ne!(of("regsub", &["-all", "a", "b", "c"]), error, "{dialect}");
            // The last word is the list, whatever it looks like.
            assert_ne!(of("lsort", &["-integer"]), error, "{dialect}");
            assert_ne!(
                of("puts", &["-nonewline", "stdout", "x"]),
                error,
                "{dialect}"
            );

            // `$mode a x b` is wrong as written and right when `$mode` is an
            // option; a word that cannot start with `-` leaves no doubt.
            let rest = ["a", "x", "b"].map(InvocationWord::Literal);
            for (first, expected) in [
                (InvocationWord::Dynamic, None),
                (InvocationWord::DynamicNonOption, error),
            ] {
                let words: Vec<_> = std::iter::once(first).chain(rest).collect();
                assert_eq!(
                    reg.exact_invocation_completion_words(
                        "switch",
                        InvocationArguments::structured(&words),
                        reg.own_surface_query(),
                    ),
                    expected,
                    "{dialect}: {first:?}"
                );
            }
        }
    }

    #[test]
    fn exact_return_source_words_distinguish_literals_from_substitution() {
        use crate::completion::CompletionCode;
        use crate::invocation_words::{InvocationArguments, InvocationWord};

        // Tcl 8.6 and 9.0 oracle: braces keep `$code` and `\\x32` literal,
        // while a bare/quoted substitution remains unknown and a decoded bare
        // escape can be supplied to this API as its effective static value.
        for dialect in ["tcl8.6", "tcl9.0"] {
            let reg = crate::model::ingress::static_context_for(dialect).commands();
            let trailing_option = [InvocationWord::Literal("-code")];
            assert_eq!(
                reg.exact_invocation_completion_words(
                    "return",
                    InvocationArguments::structured(&trailing_option),
                    None
                ),
                Some(ExactInvocationCompletion::Tcl(CompletionCode::Return)),
                "{dialect}: source-aware lone -code remains the result word"
            );
            for words in [
                vec![
                    InvocationWord::Literal("-code"),
                    InvocationWord::Literal("$code"),
                ],
                vec![
                    InvocationWord::Literal("-code"),
                    InvocationWord::Literal("\\x32"),
                ],
            ] {
                assert_eq!(
                    reg.exact_invocation_completion_words(
                        "return",
                        InvocationArguments::structured(&words),
                        None
                    ),
                    Some(ExactInvocationCompletion::Tcl(CompletionCode::Error)),
                    "{dialect}: {words:?}"
                );
            }
            let decoded = [
                InvocationWord::Literal("-code"),
                InvocationWord::Literal("2"),
            ];
            assert_eq!(
                reg.exact_invocation_completion_words(
                    "return",
                    InvocationArguments::structured(&decoded),
                    None
                ),
                Some(ExactInvocationCompletion::Tcl(CompletionCode::Return)),
            );
            for dynamic in [InvocationWord::Dynamic, InvocationWord::Dynamic] {
                let words = [InvocationWord::Literal("-code"), dynamic];
                assert_eq!(
                    reg.exact_invocation_completion_words(
                        "return",
                        InvocationArguments::structured(&words),
                        None
                    ),
                    None,
                );
            }
            let dynamic_option = [InvocationWord::Dynamic, InvocationWord::Literal("error")];
            assert_eq!(
                reg.invocation_completion_knowledge(
                    "return",
                    InvocationArguments::structured(&dynamic_option),
                    None,
                ),
                Some(InvocationCompletionKnowledge::Dynamic),
            );
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)] // descriptor layout matrix
    fn case_list_invocation_layout_is_registry_owned() {
        use crate::spec::CaseMatchMode;
        let reg = crate::model::ingress::static_context_for("tcl9.0").commands();
        let Some((_, two_arg)) = reg.case_invocation(
            "switch",
            &["-glob", "default {}"],
            Some(SurfaceQuery::core(Family::Tcl, "9.0")),
        ) else {
            panic!("two-argument case form must parse");
        };
        assert_eq!(two_arg.subject_index, Some(0));
        assert_eq!(two_arg.mode, CaseMatchMode::Exact);
        assert_eq!(two_arg.clause_list_index, Some(1));

        let Some((_, options)) = reg.case_invocation(
            "switch",
            &["-glob", "-nocase", "--", "subject", "p {}"],
            Some(SurfaceQuery::core(Family::Tcl, "9.0")),
        ) else {
            panic!("option-bearing case form must parse");
        };
        assert_eq!(options.subject_index, Some(3));
        assert_eq!(options.mode, CaseMatchMode::Glob);
        assert!(options.nocase);

        let tcl91 = crate::model::ingress::static_context_for("tcl9.1").commands();
        let Some((_, integer)) = tcl91.case_invocation(
            "switch",
            &["-integer", "--", "1", "1 {set x 1}"],
            Some(SurfaceQuery::core(Family::Tcl, "9.1")),
        ) else {
            panic!("Tcl 9.1 integer switch must retain its case-list body");
        };
        assert_eq!(integer.mode, CaseMatchMode::Other);
        assert_eq!(integer.clause_list_index, Some(3));
        for args in [
            ["-integer", "-nocase", "1", "1 {set x 1}"],
            ["-nocase", "-integer", "1", "1 {set x 1}"],
        ] {
            assert!(
                tcl91
                    .case_invocation(
                        "switch",
                        &args,
                        Some(SurfaceQuery::core(Family::Tcl, "9.1"))
                    )
                    .is_none(),
                "integer and nocase must be incompatible: {args:?}"
            );
            assert!(
                tcl91
                    .arg_indices_for_role("switch", &args, ArgRole::Body)
                    .is_empty(),
                "invalid integer/nocase form must expose no body: {args:?}"
            );
        }
        for args in [
            ["-integer", "-glob", "1", "1 {set x 1}"],
            ["-glob", "-integer", "1", "1 {set x 1}"],
            ["-integer", "-integer", "1", "1 {set x 1}"],
        ] {
            assert!(
                tcl91
                    .case_invocation(
                        "switch",
                        &args,
                        Some(SurfaceQuery::core(Family::Tcl, "9.1"))
                    )
                    .is_none(),
                "multiple match modes must be rejected: {args:?}"
            );
            assert!(
                tcl91
                    .arg_indices_for_role("switch", &args, ArgRole::Body)
                    .is_empty(),
                "multiple match modes must expose no body: {args:?}"
            );
        }
        assert_eq!(
            tcl91.arg_indices_for_role(
                "switch",
                &["-integer", "--", "1", "1 {set x 1}"],
                ArgRole::Body,
            ),
            vec![3]
        );
        assert!(
            reg.case_invocation(
                "switch",
                &["subject", "pattern", "body", "orphan"],
                Some(SurfaceQuery::core(Family::Tcl, "9.0")),
            )
            .is_none()
        );
        assert!(
            reg.case_invocation(
                "switch",
                &["subject", "pattern {} orphan"],
                Some(SurfaceQuery::core(Family::Tcl, "9.0"))
            )
            .is_none()
        );

        let tcl84 = crate::model::ingress::static_context_for("tcl8.4").commands();
        for two_arg_switch in [
            ["-regexp", "default {puts hit}"],
            ["--", "default {puts hit}"],
        ] {
            assert!(
                tcl84
                    .case_invocation(
                        "switch",
                        &two_arg_switch,
                        Some(SurfaceQuery::core(Family::Tcl, "8.4"))
                    )
                    .is_none(),
                "Tcl 8.4 scans the option-like first word and rejects the missing subject: {two_arg_switch:?}"
            );
            assert!(
                tcl84
                    .arg_indices_for_role("switch", &two_arg_switch, ArgRole::Body)
                    .is_empty(),
                "Tcl 8.4 must not assign the second word a body role: {two_arg_switch:?}"
            );
            assert_eq!(
                tcl84
                    .resolve_option_terminator(
                        "switch",
                        &two_arg_switch,
                        Some(SurfaceQuery::core(Family::Tcl, "8.4"))
                    )
                    .expect("switch declares --")
                    .reserved_trailing_words,
                0,
                "Tcl 8.4 must scan both words in the option-like two-word form: {two_arg_switch:?}"
            );
        }
        for args in [
            &["subject", "default {puts hit}"][..],
            &["-regexp", "subject", "default {puts hit}"][..],
            &["--", "-subject", "default {puts hit}"][..],
        ] {
            assert!(
                tcl84
                    .case_invocation("switch", args, Some(SurfaceQuery::core(Family::Tcl, "8.4")))
                    .is_some(),
                "Tcl 8.4 accepts the unambiguous switch case-list form: {args:?}"
            );
            assert_eq!(
                tcl84.arg_indices_for_role("switch", args, ArgRole::Body),
                vec![args.len() - 1],
                "Tcl 8.4 assigns the final case-list word a body role: {args:?}"
            );
        }
        assert!(
            tcl84
                .case_invocation(
                    "switch",
                    &["-nocase", "subject", "pattern {}"],
                    Some(SurfaceQuery::core(Family::Tcl, "8.4")),
                )
                .is_none()
        );
        let tcl85 = crate::model::ingress::static_context_for("tcl8.5").commands();
        for (dialect, availability) in [
            ("tcl8.5", Some(SurfaceQuery::core(Family::Tcl, "8.5"))),
            ("tcl8.6", Some(SurfaceQuery::core(Family::Tcl, "8.6"))),
            ("tcl9.0", Some(SurfaceQuery::core(Family::Tcl, "9.0"))),
        ] {
            let registry = crate::model::ingress::static_context_for(dialect).commands();
            for two_arg_switch in [
                ["-regexp", "default {puts hit}"],
                ["--", "default {puts hit}"],
            ] {
                assert!(
                    registry
                        .case_invocation("switch", &two_arg_switch, availability)
                        .is_some(),
                    "{dialect} accepts the optionless two-word switch form: {two_arg_switch:?}"
                );
                assert_eq!(
                    registry.arg_indices_for_role("switch", &two_arg_switch, ArgRole::Body),
                    vec![1],
                    "{dialect} assigns the clause-list word a body role: {two_arg_switch:?}"
                );
                assert_eq!(
                    registry
                        .resolve_option_terminator("switch", &two_arg_switch, availability)
                        .expect("switch declares --")
                        .reserved_trailing_words,
                    2,
                    "{dialect} reserves the subject and clause-list words: {two_arg_switch:?}"
                );
            }
        }
        assert!(
            tcl85
                .case_invocation(
                    "switch",
                    &["-nocase", "subject", "pattern {}"],
                    Some(SurfaceQuery::core(Family::Tcl, "8.5")),
                )
                .is_some()
        );
        let default = CommandRegistry::build_default();
        assert!(
            default
                .case_invocation(
                    "switch",
                    &["subject", "pattern {}"],
                    Some(SurfaceQuery::core(Family::Tcl, "9.0")),
                )
                .is_some()
        );
        assert!(
            default
                .case_invocation(
                    "switch",
                    &["--", "-x", "-x {puts hit} default {puts miss}"],
                    Some(SurfaceQuery::core(Family::Tcl, "9.0")),
                )
                .is_some(),
            "the descriptor's -- terminator keeps a hyphenated switch subject positional"
        );
        assert!(
            reg.case_invocation(
                "switch",
                &["subject", "pattern -"],
                Some(SurfaceQuery::core(Family::Tcl, "9.0"))
            )
            .is_none()
        );

        let expect = crate::model::ingress::static_context_for("expect").commands();
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &["\"password:\" {send pw} -re {ye+s} {send yes} timeout {puts slow}"],
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    ),
                )
                .is_some(),
            "clause-leading flags must not break valid Expect pattern/body pairs"
        );
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &["{-re} {send literal}"],
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    ),
                )
                .is_some(),
            "a braced flag-shaped pattern is literal text, not a clause flag"
        );
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &["-re {ye+s}"],
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    )
                )
                .is_some(),
            "Expect permits a final pattern without an action"
        );
        for args in [
            ["-timeout", "5", "ready {action}"],
            ["-i", "spawn", "ready {action}"],
        ] {
            let (_, invocation) = expect
                .case_invocation(
                    "expect",
                    &args,
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")]),
                    ),
                )
                .expect("outer Expect value option followed by a final pattern");
            assert_eq!(invocation.clause_list_index, None, "{args:?}");
            assert_eq!(invocation.inline_clause_start, Some(2), "{args:?}");
            let clauses = crate::CaseListSpec::EXPECT
                .inline_clauses(&args, invocation.inline_clause_start.unwrap())
                .expect("one action-less inline clause");
            assert_eq!(clauses.len(), 1, "{args:?}");
            assert_eq!(clauses[0].pattern_index, 2, "{args:?}");
            assert_eq!(clauses[0].body_index, None, "{args:?}");
        }
        for pattern in ["#", ";"] {
            assert!(
                expect
                    .case_invocation(
                        "expect",
                        &[&format!(
                            "{pattern} {{send literal}} default {{send other}}"
                        )],
                        Some(
                            SurfaceQuery::core(Family::Tcl, "8.6")
                                .with_packages(&[PackageFloor::named("expect")])
                        ),
                    )
                    .is_some(),
                "{pattern:?} is a literal Tcl list pattern, not script syntax"
            );
        }
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &["-timeout"],
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    )
                )
                .is_none(),
            "a value-taking clause flag without a value/pattern/body is invalid"
        );
    }

    #[test]
    fn inline_expect_case_flags_and_actions_are_registry_owned() {
        let expect = crate::model::ingress::static_context_for("expect").commands();
        let args = [
            "-re",
            "{ye+s}",
            "{send yes}",
            "-timeout",
            "5",
            "timeout",
            "{send slow}",
        ];
        let (_, inline) = expect
            .case_invocation(
                "expect",
                &args,
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")]),
                ),
            )
            .expect("inline Expect flags and value flags must parse");
        let clauses = crate::CaseListSpec::EXPECT
            .inline_clauses(&args, inline.inline_clause_start.expect("inline form"))
            .expect("inline clauses");
        assert_eq!(clauses.len(), 2);
        assert_eq!(clauses[0].pattern_index, 1);
        assert_eq!(clauses[0].body_index, Some(2));
        assert_eq!(clauses[0].mode, crate::spec::CaseMatchMode::Regexp);
        assert_eq!(clauses[1].pattern_index, 5);
        assert_eq!(clauses[1].body_index, Some(6));
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &["-not", "ready", "{send ok}"],
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    )
                )
                .is_some(),
            "unique Expect flag abbreviations must retain the action body"
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)] // Expect oracle layout matrix
    fn expect_inline_flag_table_matches_the_oracle() {
        let expect = crate::model::ingress::static_context_for("expect").commands();
        for flag in [
            "-glob",
            "-regexp",
            "-exact",
            "-notransfer",
            "-nocase",
            "-i",
            "-indices",
            "-iread",
            "-timestamp",
            "-nobrace",
        ] {
            let args = if matches!(flag, "-i") {
                vec![flag, "spawn", "pattern", "{action}"]
            } else {
                vec![flag, "pattern", "{action}"]
            };
            assert!(
                expect
                    .case_invocation(
                        "expect",
                        &args,
                        Some(
                            SurfaceQuery::core(Family::Tcl, "8.6")
                                .with_packages(&[PackageFloor::named("expect")])
                        )
                    )
                    .is_some(),
                "canonical {flag} must parse"
            );
        }
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &["-timeout", "5", "pattern", "{action}"],
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    )
                )
                .is_some()
        );
        for flag in ["-gl", "-re", "-ex", "-not"] {
            assert!(
                expect
                    .case_invocation(
                        "expect",
                        &[flag, "pattern", "{action}"],
                        Some(
                            SurfaceQuery::core(Family::Tcl, "8.6")
                                .with_packages(&[PackageFloor::named("expect")])
                        )
                    )
                    .is_some(),
                "unique abbreviation {flag} must parse"
            );
        }
        for flag in ["-g", "-r", "-e", "-noc", "-nob"] {
            assert!(
                expect
                    .case_invocation(
                        "expect",
                        &[flag, "pattern", "{action}"],
                        Some(
                            SurfaceQuery::core(Family::Tcl, "8.6")
                                .with_packages(&[PackageFloor::named("expect")])
                        )
                    )
                    .is_some(),
                "unique canonical-prefix {flag} must remain an inline clause flag"
            );
        }
        for flag in ["-n", "-bogus"] {
            assert!(
                expect
                    .case_invocation(
                        "expect",
                        &[flag, "pattern", "{action}"],
                        Some(
                            SurfaceQuery::core(Family::Tcl, "8.6")
                                .with_packages(&[PackageFloor::named("expect")])
                        )
                    )
                    .is_none(),
                "ambiguous or unknown {flag} must invalidate the invocation"
            );
        }
        let args = ["--", "-re", "{action}"];
        let (_, invocation) = expect
            .case_invocation(
                "expect",
                &args,
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")]),
                ),
            )
            .expect("-- makes -re a pattern");
        let clauses = crate::CaseListSpec::EXPECT
            .inline_clauses(&args, invocation.inline_clause_start.expect("inline"))
            .expect("clause");
        assert_eq!(clauses[0].pattern_index, 1);
        assert_eq!(clauses[0].body_index, Some(2));
        let (_, omitted) = expect
            .case_invocation(
                "expect",
                &["-re", "pattern"],
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")]),
                ),
            )
            .expect("omitted final action is valid");
        assert_eq!(
            crate::CaseListSpec::EXPECT
                .inline_clauses(&["-re", "pattern"], omitted.inline_clause_start.unwrap())
                .unwrap()[0]
                .body_index,
            None
        );
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &["-nobrace", "{pattern}"],
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    )
                )
                .is_some(),
            "-nobrace makes one braced word an action-less pattern"
        );
        let (_, brace) = expect
            .case_invocation(
                "expect",
                &["-brace", "{default {return FOLDED}}"],
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")]),
                ),
            )
            .expect("exact -brace selects a clause list");
        assert_eq!(brace.clause_list_index, Some(1));
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &["-b", "{default {return FOLDED}}"],
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    ),
                )
                .is_none(),
            "-brace is exact-only, so -b is not a clause flag abbreviation"
        );
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &["-brac", "{default {return FOLDED}}"],
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    ),
                )
                .is_none(),
            "-brace must not accept a near-complete prefix either"
        );
        for args in [
            &["-timeout", "5", "-brace", "{default {return FOLDED}}"] as &[&str],
            &["-i", "spawn", "-brace", "{default {return FOLDED}}"],
            &["-brace", "{default {return FOLDED}}", "extra"],
        ] {
            assert!(
                expect
                    .case_invocation(
                        "expect",
                        args,
                        Some(
                            SurfaceQuery::core(Family::Tcl, "8.6")
                                .with_packages(&[PackageFloor::named("expect")])
                        )
                    )
                    .is_none(),
                "force-list selector must be first and have one remainder: {args:?}"
            );
        }
    }

    #[test]
    fn subjectless_case_list_defers_clause_flags_after_outer_value_options() {
        use crate::hover::{OptionSpec, OptionValue};
        use crate::spec::CaseListSpec;

        // This deliberately does not name `expect`: a future descriptor with
        // one value-taking outer option and one overlapping clause flag must
        // use the same precedence rule. The body is the observable proof that
        // `-clause` was not swallowed by the outer scan.
        let case = CaseListSpec {
            subject_args: 0,
            two_arg_optionless_surface: None,
            fallthrough_body: None,
            value_options_require_regex: &[],
            action_binding_options: &[],
            special_match_options: &[],
            clause_flags: &["-clause", "--"],
            clause_regex_flag: None,
            clause_value_flags: &[],
            clause_end_options_flag: Some("--"),
            clause_force_inline_flag: None,
            clause_force_list_flag: None,
            clause_force_list_shape: None,
            allow_omitted_final_body: true,
            keyword_patterns: &[],
            keyword_patterns_require_final: false,
            optional_subject_separator: None,
            warn_unbraced_bodies: false,
            default_mode: crate::spec::CaseMatchMode::Exact,
            pattern_words: crate::spec::PatternWords::Single,
        };
        let options = [
            OptionSpec {
                name: "-outer",
                value: OptionValue::value("value"),
                ..OptionSpec::DEFAULT
            },
            OptionSpec {
                name: "-clause",
                ..OptionSpec::DEFAULT
            },
        ];
        let option_refs: Vec<&OptionSpec> = options.iter().collect();
        let args = ["-outer", "value", "-clause", "pattern", "{body}"];
        let invocation = case
            .invocation(
                &args,
                &option_refs,
                Some(SurfaceQuery::any_release(Family::Tcl)),
            )
            .expect("the outer value must precede, not consume, the clause flag");
        assert_eq!(invocation.inline_clause_start, Some(2));
        let clauses = case
            .inline_clauses(&args, invocation.inline_clause_start.unwrap())
            .expect("the deferred flag must retain the action body");
        assert_eq!(clauses[0].pattern_index, 3);
        assert_eq!(clauses[0].body_index, Some(4));
    }

    #[test]
    fn case_list_invocation_abstains_on_empty_and_truncated_shapes() {
        let switch = crate::model::ingress::static_context_for("tcl9.0").commands();
        for args in [
            &[][..],
            &["subject"][..],
            &["subject", ""][..],
            &["-regexp"][..],
            &["-regexp", "subject"][..],
            &["--"][..],
        ] {
            assert!(
                switch
                    .case_invocation("switch", args, Some(SurfaceQuery::core(Family::Tcl, "9.0")))
                    .is_none(),
                "truncated switch invocation must abstain: {args:?}",
            );
        }

        let expect = crate::model::ingress::static_context_for("expect").commands();
        for args in [
            &[][..],
            &["-brace"][..],
            &["-nobrace"][..],
            &["-timeout"][..],
            &["-timeout", "5"][..],
            &[""][..],
        ] {
            assert!(
                expect
                    .case_invocation(
                        "expect",
                        args,
                        Some(
                            SurfaceQuery::core(Family::Tcl, "8.6")
                                .with_packages(&[PackageFloor::named("expect")])
                        )
                    )
                    .is_none(),
                "truncated Expect invocation must abstain: {args:?}",
            );
        }

        // Exercise the generic selector branch independently of either
        // built-in descriptor. The selector is intentionally outside the
        // clause-flag vocabulary, so a complete call consumes it as shape
        // syntax while a missing subject/body must simply abstain.
        let custom = crate::CaseListSpec {
            clause_force_inline_flag: Some("-inline"),
            allow_omitted_final_body: false,
            ..crate::CaseListSpec::EXPECT
        };
        for args in [
            &[][..],
            &["-inline"][..],
            &["-inline", "subject"][..],
            &[""][..],
        ] {
            assert!(
                custom
                    .invocation(args, &[], Some(SurfaceQuery::any_release(Family::Tcl)))
                    .is_none(),
                "truncated custom selector invocation must abstain: {args:?}",
            );
        }
        assert!(
            custom
                .invocation(
                    &["-inline", "pattern", "{body}"],
                    &[],
                    Some(SurfaceQuery::any_release(Family::Tcl)),
                )
                .is_some(),
            "complete custom inline-selector invocation remains valid",
        );

        // A dynamic two-word switch cannot expose a static body region, but
        // asking for roles must remain a conservative abstention rather than
        // a panic. The compiler's W304 regression separately proves Tcl's
        // optionless two-word rule is retained for diagnostics.
        assert!(
            switch
                .arg_indices_for_role("switch", &["$subject", "$cases"], ArgRole::Body)
                .is_empty(),
        );
    }

    /// The whole registry-declared boundary surface, resolved by name: every
    /// command that widens a file's caller set reports its kind, a
    /// `::`-qualified spelling resolves the same, and a command that does
    /// neither reports nothing.
    #[test]
    fn unit_linkage_covers_every_declared_boundary_command() {
        let reg = CommandRegistry::build_default();
        let empty = None;
        for (name, args, want) in [
            ("source", &["lib.tcl"][..], Traits::LOADS_EXTERNAL_UNIT),
            ("::source", &["lib.tcl"][..], Traits::LOADS_EXTERNAL_UNIT),
            ("load", &["libx.so"][..], Traits::LOADS_EXTERNAL_UNIT),
            ("auto_load", &["helper"][..], Traits::LOADS_EXTERNAL_UNIT),
            (
                "auto_import",
                &["::lib::*"][..],
                Traits::LOADS_EXTERNAL_UNIT,
            ),
            // `namespace import` is deliberately not a boundary — see its
            // own spec comment.
            (
                "namespace",
                &["import", "::lib::helper"][..],
                Traits::empty(),
            ),
            (
                "namespace",
                &["export", "helper"][..],
                Traits::EXPORTS_COMMAND,
            ),
            (
                "namespace",
                &["ensemble", "create"][..],
                Traits::EXPORTS_COMMAND,
            ),
            ("namespace", &["eval", "::ns", "{}"][..], Traits::empty()),
            ("set", &["x", "1"][..], Traits::empty()),
            ("no_such_command_xyz", &["source"][..], Traits::empty()),
        ] {
            assert_eq!(
                reg.unit_linkage(name, args, empty),
                want,
                "unit_linkage({name}, {args:?})"
            );
        }
    }

    /// `SAFE_INTERP_HIDDEN` has its own bit, distinct from `TRANSFERS_CONTROL`:
    /// every `break`/`continue`/`tailcall`/`yield` reads as safe-interp-hidden
    /// and every `cd`/`exec`/`glob`/… reads as control-transferring, which
    /// `FRAME_SENSITIVE_TRAITS` consumes directly.
    #[test]
    fn safe_interp_hidden_no_longer_aliases_transfers_control() {
        let reg = CommandRegistry::build_default();
        assert_ne!(Traits::TRANSFERS_CONTROL, Traits::SAFE_INTERP_HIDDEN);
        let cd = reg.get("cd").expect("cd is registered");
        assert!(cd.traits.contains(Traits::SAFE_INTERP_HIDDEN));
        assert!(!cd.traits.contains(Traits::TRANSFERS_CONTROL));
        assert!(!reg.is_frame_sensitive("cd"));
        let brk = reg.get("break").expect("break is registered");
        assert!(brk.traits.contains(Traits::TRANSFERS_CONTROL));
        assert!(!brk.traits.contains(Traits::SAFE_INTERP_HIDDEN));
    }

    /// `declares_command_at` answers "is this in a fresh
    /// interpreter's command table", which is strictly narrower than `get`'s
    /// "is this a spelling a call site may write".
    ///
    /// Every row is oracle-verified on tclsh 9.0.4 and 8.6.14 via
    /// `info commands <name>` in a fresh `interp create`.
    #[test]
    fn declares_command_at_is_the_fresh_interpreter_command_table() {
        let reg = crate::model::ingress::static_context_for("tcl9.0").commands();
        // `info commands ::set` -> ::set
        for name in ["set", "::set", "puts", "::puts", "if", "foreach"] {
            assert!(reg.declares_command_at(name), "{name} is a global builtin");
        }
        // `info commands ::tcl::mathop::+` -> ::tcl::mathop::+
        for name in [
            "tcl::mathop::+",
            "::tcl::mathop::+",
            "oo::define",
            "::oo::define",
        ] {
            assert!(
                reg.declares_command_at(name),
                "{name} is a namespaced builtin"
            );
        }
        // `info commands ::+` -> {} and `+ 1 2` -> invalid command name "+".
        // `get` still answers `Some` for these — that is the whole point.
        for name in ["+", "::+", "eq", "::eq", "in", "::in"] {
            assert!(
                reg.get(name).is_some(),
                "{name} must stay a resolvable *spelling*",
            );
            assert!(
                !reg.declares_command_at(name),
                "{name} is only callable after `namespace import ::tcl::mathop::*`",
            );
        }
        // A name nothing declares.
        for name in ["notACommand", "::notACommand", "define"] {
            assert!(!reg.declares_command_at(name), "{name}");
        }
    }

    /// The answer is per dialect, because the command table is: `HTTP::uri`
    /// exists for iRules and nowhere else.
    #[test]
    fn declares_command_at_is_dialect_specific() {
        assert!(
            crate::model::ingress::static_context_for("f5-irules")
                .commands()
                .declares_command_at("HTTP::uri"),
            "iRules declares HTTP::uri",
        );
        assert!(
            !crate::model::ingress::static_context_for("tcl9.0")
                .commands()
                .declares_command_at("HTTP::uri"),
            "plain Tcl does not",
        );
    }

    /// A stock tclsh lacks these names, though the registry knows them:
    /// `info commands NAME` is empty on tclsh 8.4.20 to 9.1.0, and a
    /// `rename` onto one succeeds.
    #[test]
    fn declares_command_at_omits_what_a_stock_interpreter_lacks() {
        for dialect in ["tcl8.4", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let reg = crate::model::ingress::static_context_for(dialect).commands();
            for name in [
                "memory",
                "registry",
                "re_quote",
                "regex_quote",
                "disabled_in_irules",
                "filename",
                "http",
            ] {
                assert!(!reg.declares_command_at(name), "{name} on {dialect}");
            }
        }
    }

    /// Per release: tclsh 8.4.20 has no `unload` and 8.5.19 has. Tcl 8.6.18
    /// autoloads `timerate` from `tclIndex` on first use, and 9.0.5 installs
    /// it at startup.
    #[test]
    fn declares_command_at_follows_the_release_a_command_arrived_in() {
        let declares = |dialect: &str, name: &str| {
            let context = crate::model::ingress::static_context_for(dialect);
            context.commands().declares_command_at(name)
                && context
                    .context()
                    .resolve_spec(context.commands(), name)
                    .is_some()
        };
        let autoloads = |dialect: &str, name: &str| {
            crate::model::ingress::static_context_for(dialect)
                .commands()
                .effective_semantics()
                .autoloaded_library_commands()
                .contains(name)
        };
        assert!(!declares("tcl8.4", "unload"));
        assert!(declares("tcl8.5", "unload"));
        assert!(autoloads("tcl8.6", "::timerate"));
        assert!(!autoloads("tcl9.0", "::timerate"));
        assert!(declares("tcl9.0", "timerate"));
    }

    #[test]
    fn smoke_lookup_set_command() {
        let reg = CommandRegistry::build_default();
        let spec = reg.get("set").expect("`set` must be a known command");
        assert!(
            spec.arity.min <= 1 && spec.arity.max >= 1,
            "set must accept at least a variable name: {:?}",
            spec.arity
        );
    }
}
