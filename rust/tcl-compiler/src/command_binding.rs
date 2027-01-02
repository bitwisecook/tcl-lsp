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

//! Flow-sensitive command-binding lattice.
//!
//! Owns both command-binding views used by compiler consumers. The
//! flow-sensitive CFG lattice tracks what each command *name* resolves to at
//! every program point — its original builtin, a user proc, an `interp alias`,
//! or an opaque target. [`ModuleCommandBindings`] is the richer whole-module
//! may-state: it retains every live alias target and its prepended arguments so
//! effect summaries can resolve stored bodies independent of definition order.
//! Both consume registry-owned transitions; no effect consumer interprets a
//! command-table mutation itself.
//!
//! Consumers: the W128 diagnostic ("call to a command renamed/deleted
//! earlier in this file") in `analyser`, and — via the flow-insensitive
//! whole-module summary [`scan_module_command_mutations`] — the
//! optimiser's builtin-fold trust gate.
//!
//! Predecessors come from [`CfgFunction::block_successors`], the canonical
//! successor view shared by CFG analyses.  This includes analysis-only `try`
//! exception edges, so a handler conservatively joins command mutations that
//! may have occurred before control transfers to it.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;
use std::sync::Arc;

mod passed_words;
mod source_proof;
mod stored_text;

use crate::alias::is_current_interpreter;
use crate::cfg::BlockId;
use crate::cfg::Function as CfgFunction;
use crate::cfg_builder::jumps::ModuleJumps;
use crate::ir::{ComputedDefinitions, Module, Procedure, Script, Statement};
use crate::ir_helpers::{evaluated_command_substitutions_with_replay, nested_bodies};
use crate::naming::is_dynamic_word;
use crate::naming::normalise_qualified_name as nqn;
use crate::read_scripts::ReadScripts;
use crate::shared_map::{SharedMap, SharedSet};
use crate::var_escape::helpers::invocation_facts;
use tcl_registry::{
    CommandBindingDefinitionKind, CommandBindingTransition, CommandRegistry,
    EffectiveRegistrySemantics, NamespaceTransition, StateTransition, StateTransitionDomain,
    TransitionSubject,
};

/// The lattice element a command name resolves to.
///
/// Height-3 join lattice: [`BindingKind::Bottom`] (⊥) is the identity,
/// a concrete binding joined with itself is unchanged, and two
/// *different* bindings rise to [`BindingKind::Unknown`] (⊤).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingKind {
    /// ⊥ — identity for join (no contribution yet).
    Bottom,
    /// The original core/registry command, unperturbed.
    Builtin,
    /// A user procedure (`target` = its canonical qname).
    Proc,
    /// A concrete registry-described command whose narrower identity is not
    /// relevant to this lattice.
    Command,
    /// A `TclOO`/snit/itcl class or instance command created by a
    /// registry-described definer (`target` = its canonical qname).
    /// Distinct from [`Self::Proc`] so `NAME destroy` — the universal
    /// object method — is only modelled as a deletion for names that
    /// actually denote objects.
    Class,
    /// An `interp alias` (`target` = the alias target name).
    Alias,
    /// Renamed/deleted-away or never-defined → dispatches to `unknown`.
    Opaque,
    /// ⊤ — conflicting bindings at a merge, or dynamic mutation.
    Unknown,
}

/// A command-name binding: its [`BindingKind`] plus an optional target
/// (the proc qname for [`BindingKind::Proc`], the alias target for
/// [`BindingKind::Alias`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// The kind of binding.
    pub kind: BindingKind,
    /// Target name for `Proc` / `Alias` bindings; `None` otherwise.
    pub target: Option<String>,
}

/// One terminal command target selected by the module-wide may-binding
/// resolver. `prepended` contains every literal argument contributed by an
/// `interp alias` chain, in invocation order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ResolvedCommandTarget {
    pub(crate) command: String,
    pub(crate) prepended: Vec<String>,
    /// Whether `command` denotes the registry descriptor of that spelling.
    /// A retained user procedure is an exact call-graph target but must not
    /// inherit a same-named builtin's registry semantics.
    pub(crate) registry_backed: bool,
    terminal: bool,
    /// The installed parameters and body match the retained IR declaration.
    retained_definition: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum MayBinding {
    Target(ResolvedCommandTarget),
    /// The binding is absent on this path, so Tcl falls back from a local name
    /// to the global spelling (or reports `unknown` at the root).
    Missing,
    /// A command exists, but its implementation cannot be named statically.
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum UnresolvedDispatch {
    Missing,
    Autoloadable,
}

/// Workspace snapshots keyed by the exact absolute filename Tcl will open.
/// The binding walk checks each script and the command table at the source
/// invocation before it can use any of these bytes as evidence.
pub type SourceBindingFiles = BTreeMap<String, String>;

/// The only other admitted source in an entry's workspace.
///
/// The compiler still has to prove what the entry and its dependency execute.
/// A third source could enter the first file through an alias or a computed
/// script. The absence of an indexed edge cannot rule out those calls.
#[must_use]
pub fn closed_source_entry_peer<T: Copy + PartialEq>(
    entry: T,
    workspace: impl IntoIterator<Item = T>,
) -> Option<T> {
    let mut files = workspace.into_iter();
    let first = files.next()?;
    let second = files.next()?;
    if files.next().is_some() || first == second {
        return None;
    }
    if first == entry {
        return Some(second);
    }
    (second == entry).then_some(first)
}

/// Immutable registry facts shared by every may-state in one analysis.
///
/// A command-binding walk forks and joins at every structured statement. The
/// fresh-interpreter command set and unresolved-command handlers never change
/// during that walk, so carrying them in each [`ModuleCommandBindings`] clone
/// made every branch and join copy the whole registry universe. Keep that
/// baseline behind one [`Arc`] and let the lattice state stay sparse.
#[derive(Debug, Default)]
struct BindingBaseline {
    /// Registry-owned, generation-specific facts shared with CFG construction.
    semantics: Arc<EffectiveRegistrySemantics>,
    /// The commands the analysed document declares as plain calls
    /// ([`Module::declared_frame_effects`]), with the frame effect each
    /// declaration states. The fresh interpreter binds them beside the
    /// registry's names: the document states that they exist and what they
    /// do to the frame that calls them.
    declared: Arc<crate::ir::DeclaredFrameEffects>,
    execution_trace: AssignmentTrace,
    proven_sources: Arc<source_proof::ProvenSources>,
    /// [`Module::computed_definitions`].
    computed_definitions: ComputedDefinitions,
}

impl PartialEq for BindingBaseline {
    fn eq(&self, other: &Self) -> bool {
        self.semantics.binding_names() == other.semantics.binding_names()
            && self.semantics.unresolved_command_handlers()
                == other.semantics.unresolved_command_handlers()
            && self.semantics.autoloaded_library_commands()
                == other.semantics.autoloaded_library_commands()
            && self.semantics.procedure_invokers() == other.semantics.procedure_invokers()
            && self.semantics.namespace_exports() == other.semantics.namespace_exports()
            && self.declared == other.declared
            && self.execution_trace == other.execution_trace
            && self.proven_sources == other.proven_sources
            && self.computed_definitions == other.computed_definitions
    }
}

impl Eq for BindingBaseline {}

impl BindingBaseline {
    fn for_module(registry: &CommandRegistry, module: &Module) -> Self {
        Self {
            semantics: registry.effective_semantics(),
            declared: Arc::new(module.declared_frame_effects.clone()),
            execution_trace: AssignmentTrace::scan(module),
            proven_sources: Arc::new(source_proof::certify(module, registry)),
            computed_definitions: module.computed_definitions,
        }
    }

    /// The namespaces a fresh interpreter holds: those of the registry's
    /// shipped commands and of the commands the document declares, with
    /// their ancestors (`::` is implicit).
    fn interpreter_namespaces(&self) -> Arc<BTreeSet<String>> {
        let mut namespaces = self.semantics.interpreter_namespaces().clone();
        for name in self.declared.keys() {
            insert_namespace_lineage(&mut namespaces, &procedure_namespace(name));
        }
        Arc::new(namespaces)
    }

    /// Whether the fresh interpreter binds `key`, a normalised qualified
    /// name: one the registry ships for the dialect, or one the document
    /// declares as a plain call.
    fn binds(&self, key: &str) -> bool {
        self.semantics.binding_names().contains(key) || self.declared.contains_key(key)
    }

    fn may_autoload(&self, key: &str) -> bool {
        self.semantics.autoloaded_library_commands().contains(key)
            && !self.declared.contains_key(key)
    }
}

impl Hash for BindingBaseline {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.semantics.binding_fingerprint().hash(state);
        self.declared.hash(state);
        self.execution_trace.hash(state);
        self.proven_sources.hash(state);
        self.computed_definitions.hash(state);
    }
}

/// Historical namespace-lookup effects discovered through the closed command
/// lattice. Keeping this beside the binding state means alias-prefixed and
/// recovered invocations publish the same resolution facts as direct calls.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
struct NamespaceResolutionProjection {
    changed: bool,
    dynamic: bool,
    rebound_names: SharedSet,
    opaque_namespaces: SharedSet,
}

/// Compact identity for every mutable observation axis other than the live
/// binding map. All set-valued axes below are monotone during the binding
/// walk, so their cardinality changes exactly when their semantic value grows.
/// The immutable baseline and the once-published root-boundary map are omitted:
/// neither can change during one invocation transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // Mirrors independent monotone observation axes.
struct NonBindingObservationStamp {
    opaque_domain: bool,
    opaque_binding_mutation: bool,
    opaque_except_computed_heads: bool,
    dynamic_proc_binding: bool,
    unnameable_rebinding_subject: bool,
    unnameable_definition: bool,
    external_file_may_rebind: bool,
    namespace_changed: bool,
    namespace_dynamic: bool,
    namespace_rebound_count: usize,
    namespace_opaque_count: usize,
    procedure_body_count: usize,
    rebound_count: usize,
    proc_rebound_count: usize,
    has_redefined_procedures: bool,
}

impl NamespaceResolutionProjection {
    fn record(
        &mut self,
        transition: &NamespaceTransition,
        namespace: &crate::ir_helpers::ExecutionNamespace,
    ) {
        let site = match namespace {
            crate::ir_helpers::ExecutionNamespace::Exact(site) => Some(site.as_str()),
            crate::ir_helpers::ExecutionNamespace::RuntimeSelected => None,
        };
        let mut rebound = std::collections::HashSet::new();
        let mut opaque = std::collections::HashSet::new();
        let mut changed = false;
        if !collect_namespace_resolution(transition, site, &mut rebound, &mut changed, &mut opaque)
        {
            self.dynamic = true;
        }
        self.changed |= changed;
        self.rebound_names.extend(rebound);
        self.opaque_namespaces.extend(opaque);
    }

    /// Join `other`, where `self` holds every name of `held` already.
    fn join(&mut self, other: &Self, held: Option<&Self>) -> bool {
        let mut joined = false;
        if other.changed && !self.changed {
            self.changed = true;
            joined = true;
        }
        if other.dynamic && !self.dynamic {
            self.dynamic = true;
            joined = true;
        }
        let held = held.map(|held| (&held.rebound_names, &held.opaque_namespaces));
        joined |= self
            .rebound_names
            .union(&other.rebound_names, held.map(|held| held.0));
        joined |= self
            .opaque_namespaces
            .union(&other.opaque_namespaces, held.map(|held| held.1));
        joined
    }
}

/// Module-wide may-binding resolver for command-effect consumers.
///
/// This is deliberately the sole owner of the richer, alias-prefix-preserving
/// command lattice. Consumers can resolve a source statement, enumerate the
/// source spellings observed by the lattice, or ask whether a source spelling
/// may reach an unknown implementation; they cannot mutate or reinterpret the
/// command table themselves.
#[derive(Debug, Clone, Default)]
#[allow(clippy::struct_excessive_bools)] // Independent opacity/trust axes; none implies another.
pub struct ModuleCommandBindings {
    /// Sparse flow-sensitive binding state. Analysis forks this state for
    /// every executable root, while most roots leave the command table
    /// unchanged. Copy-on-write keeps those forks allocation-cheap and
    /// detaches only at the centralised replacement/join seams below.
    bindings: SharedMap<BTreeSet<MayBinding>>,
    /// Binding state reachable between executable roots. Unlike `bindings`,
    /// this excludes transient pre/post states within a top-level or body
    /// execution and is therefore safe to replay as another root's entry. It
    /// is published once after the fixpoint and then cloned into each
    /// per-script analysis, so allocation sharing is the natural ownership
    /// model.
    root_boundary_bindings: SharedMap<BTreeSet<MayBinding>>,
    /// The loop jumps of the module's commands that a call does not name.
    jumps: ModuleJumps,
    /// Code the module does not show may have stored an event handler.
    unseen_event_handlers: bool,
    /// Immutable registry facts. Kept separate from `bindings` so the sparse
    /// may-state only publishes names that a module transition actually
    /// affects.
    baseline: Arc<BindingBaseline>,
    /// A registry-declared mutation whose affected name cannot be bounded.
    opaque_domain: bool,
    /// The opaque domain arose from a command-binding/procedure mutation,
    /// rather than from a namespace/lookup transition. Only this dimension
    /// poisons the optimiser's whole-module command-trust projection.
    opaque_binding_mutation: bool,
    /// [`Self::opaque_binding_mutation`] from every cause but a command
    /// whose head is computed (`[$o m]`, [`Self::mark_computed_head_call`]).
    /// Such a call may be any command, so the full flag keeps it; the #2607
    /// instance-variable proof decides computed-head calls by its own rule
    /// and reads this one ([`ModuleCommandMutations::has_dynamic_mutation_except_computed_heads`]).
    opaque_except_computed_heads: bool,
    /// A dynamic command-binding transition subject (or a runtime-selected
    /// executable root) invalidates a procedure's declared identity. This is
    /// intentionally narrower than [`Self::opaque_binding_mutation`]: an
    /// unavailable/autoloaded body can affect builtin folding without proving
    /// that every retained procedure name was rebound.
    dynamic_proc_binding: bool,
    /// A `rename` / `interp alias` / command delete transition ran whose
    /// **subject** this lattice could not name. Narrower again than
    /// [`Self::dynamic_proc_binding`], which also rises for a runtime-selected
    /// executable root and for a widened command-binding domain — neither of
    /// which moves a binding. Only this dimension may withdraw the claim that
    /// an untouched name still denotes its builtin (#2168).
    unnameable_rebinding_subject: bool,
    /// A computed definition (`proc $name …`) was taken to have a name of its
    /// own ([`Module::computed_definitions`]). Head resolution does not read
    /// this. [`Self::mutation_projection`] does, so no builtin is trusted
    /// either way.
    unnameable_definition: bool,
    /// A Tcl source file or native initializer may have replaced a builtin
    /// outside the analysed command table. Unlike general opacity after a
    /// package load, this also invalidates typed command-binding sites.
    external_file_may_rebind: bool,
    /// Namespace resolution transitions selected after alias-prefix and
    /// command-binding resolution. This is historical rather than final-state
    /// data: restoring a path/import later cannot make an earlier fold sound.
    namespace_resolution: NamespaceResolutionProjection,
    /// Qualified procedure names for which this analysis owns a retained or
    /// source-recovered body. A `Define(Procedure)` transition may publish a
    /// precise user-command target only when the invocation that produced it
    /// has just placed that body in this inventory.
    /// Copy-on-write because this inventory is module-wide and normally
    /// immutable after initial discovery. The flow-sensitive binding walk
    /// forks state for every executable root; sharing the common inventory
    /// keeps a module with N procedures from cloning N names for each of its
    /// N roots. Exact readable `proc` recovery is the only path that detaches
    /// a branch.
    procedure_bodies: Arc<BTreeSet<String>>,
    /// Exact current-interpreter names vacated, replaced, or introduced by a
    /// move/delete/alias transition. Unlike `bindings`, this is historical:
    /// restoring the final binding does not restore trust in the intervening
    /// procedure identity.
    rebound_names: SharedSet,
    /// Flow-insensitive, namespace-candidate rebound names for procedure
    /// call-site trust: a conservative local-or-global interpretation, kept
    /// separate so it cannot weaken the exact binding resolver above.
    proc_rebound_names: SharedSet,
    /// `Module` records a duplicate procedure declaration even when each
    /// source body was readable and could be replayed. The optimiser's trust
    /// contract deliberately treats that metadata as a whole-domain mutation.
    has_redefined_procedures: bool,
    /// Closed boundary effects of executable roots, retained while the
    /// source-order view advances. User calls join this proven effect state
    /// instead of inventing whole-domain mutation for every retained body.
    source_order_user_call_effects: Option<Arc<Self>>,
    /// What the last join with a user call's effects left. A later call of the
    /// same walk joins only the names bound anew since. This is no fact about
    /// the module, so equality and hashing leave it out.
    joined_effects: Option<JoinedEffects>,
    /// Namespaces other than `::` that exist on every path here: the fresh
    /// interpreter's, and those a `namespace eval` or a `rename` into a
    /// qualified name created since, less any `namespace delete` removed.
    /// Joins intersect. `proc` raises `unknown namespace` when its name's
    /// namespace is missing, so a definition outside this set is at most a
    /// may-definition (#2424).
    existing_namespaces: Arc<BTreeSet<String>>,
    /// [`Self::rebound_builtins`], published once with the finished state.
    rebound_builtins: Arc<ReboundBuiltins>,
    /// What code stored as text may replace, published with it.
    stored_rebindings: Arc<stored_text::StoredRebindings>,
    /// The variables that a computed word may name, published with it.
    variables_spelled_as_data: Arc<BTreeSet<String>>,
}

/// The bindings of a state that holds all of `effects`.
#[derive(Debug, Clone)]
struct JoinedEffects {
    effects: SharedMap<BTreeSet<MayBinding>>,
    joined: SharedMap<BTreeSet<MayBinding>>,
}

/// The builtins that a module may replace.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ReboundBuiltins {
    /// By canonical name.
    names: HashSet<String>,
    /// It moves a command whose name is computed (`rename $old {}`).
    any: bool,
}

impl ReboundBuiltins {
    /// Whether a word of `script` may be the name of a replaced builtin.
    pub(crate) fn may_be_named_in(&self, script: &str) -> bool {
        self.any
            || !self.names.is_empty()
                && script
                    .split(|c: char| c.is_whitespace() || "{}[]$\"\\;".contains(c))
                    .any(|word| !word.is_empty() && self.names.contains(&nqn(word)))
    }

    /// Whether `command` is the name of a replaced builtin.
    pub(crate) fn names(&self, command: &str) -> bool {
        !self.names.is_empty() && self.names.contains(&nqn(command))
    }
}

impl PartialEq for ModuleCommandBindings {
    fn eq(&self, other: &Self) -> bool {
        // This public state participates in semantic interning. Two
        // independent analyses of the same registry must therefore compare
        // equal even though each owns a distinct baseline allocation.
        self.baseline == other.baseline
            && self.bindings == other.bindings
            && self.root_boundary_bindings == other.root_boundary_bindings
            && self.opaque_domain == other.opaque_domain
            && self.opaque_binding_mutation == other.opaque_binding_mutation
            && self.opaque_except_computed_heads == other.opaque_except_computed_heads
            && self.dynamic_proc_binding == other.dynamic_proc_binding
            && self.unnameable_rebinding_subject == other.unnameable_rebinding_subject
            && self.unnameable_definition == other.unnameable_definition
            && self.external_file_may_rebind == other.external_file_may_rebind
            && self.namespace_resolution == other.namespace_resolution
            && self.procedure_bodies == other.procedure_bodies
            && self.rebound_names == other.rebound_names
            && self.proc_rebound_names == other.proc_rebound_names
            && self.has_redefined_procedures == other.has_redefined_procedures
            && self.source_order_user_call_effects == other.source_order_user_call_effects
            && self.existing_namespaces == other.existing_namespaces
            && self.jumps == other.jumps
            && self.unseen_event_handlers == other.unseen_event_handlers
            && self.stored_rebindings == other.stored_rebindings
            && self.variables_spelled_as_data == other.variables_spelled_as_data
    }
}

impl Eq for ModuleCommandBindings {}

impl ModuleCommandBindings {
    /// Registry head and prepended arguments for the shared expression-word
    /// descent. CFG projection and binding replay use the same alias answer.
    pub(crate) fn resolved_embedded_head(
        &self,
        head: &str,
        namespace: &crate::ir_helpers::ExecutionNamespace,
    ) -> Option<crate::ir_helpers::ResolvedEmbeddedHead> {
        let namespace = namespace.for_head(head)?;
        if self.target_resolution_may_be_unknown(head, namespace) {
            return None;
        }
        let mut found = self.targets(head, namespace).into_iter();
        let target = found.next()?;
        if found.next().is_some() || !target.registry_backed {
            return None;
        }
        Some(crate::ir_helpers::ResolvedEmbeddedHead {
            command: target.command,
            prepended: target.prepended,
        })
    }

    /// Who `head` is when invoked from `namespace` in this state: the one
    /// head-identity classifier ([`HeadVerdict`]) every driver reads.
    ///
    /// Two strengths of uncertainty are kept apart. A binding this exact
    /// spelling may reach and nobody can name, or any spelling once a
    /// transition moved a name the lattice cannot name, is
    /// [`HeadVerdict::Rebound`] with `resolvable: false`: unseen. Opacity
    /// elsewhere in the module (a computed head, a namespace-lookup change)
    /// only withdraws trust: a head that still resolves is `Rebound` with
    /// `resolvable: true`. One registry-backed target reached with no
    /// prepended argument is that command, whatever spelling reached it.
    /// The builtins that depend on a rebound implementation command (an
    /// ensemble) are a projection's concern ([`untrusted_names_for`]), not
    /// this head's.
    ///
    /// [`HeadVerdict`]: crate::realm::HeadVerdict
    /// [`HeadVerdict::Rebound`]: crate::realm::HeadVerdict::Rebound
    #[must_use]
    pub fn resolve_head(
        &self,
        head: crate::realm::HeadSpelling<'_>,
        namespace: &crate::ir::ExecutionNamespace,
        registry: &CommandRegistry,
    ) -> crate::realm::HeadVerdict {
        self.resolve_head_with_domain(head, namespace, registry, true)
    }

    /// Whether `head` runs a builtin in `namespace`, as far as the code of the
    /// module tells.
    pub(crate) fn is_the_builtin(
        &self,
        head: &str,
        namespace: &crate::ir::ExecutionNamespace,
        registry: &CommandRegistry,
    ) -> bool {
        let head = crate::realm::HeadSpelling::Literal(head);
        self.resolve_head_with_domain(head, namespace, registry, false)
            .trusted()
    }

    fn resolve_head_with_domain(
        &self,
        head: crate::realm::HeadSpelling<'_>,
        namespace: &crate::ir::ExecutionNamespace,
        registry: &CommandRegistry,
        require_closed_domain: bool,
    ) -> crate::realm::HeadVerdict {
        use crate::realm::{HeadSpelling, HeadVerdict};
        let name = match head {
            HeadSpelling::Computed => return HeadVerdict::Computed,
            HeadSpelling::QualifiedTail(_) => return HeadVerdict::Unknown,
            HeadSpelling::Literal(name) => name,
        };
        let Some(lookup_namespace) = namespace.for_head(name) else {
            return HeadVerdict::Unknown;
        };
        let key = self
            .source_keys(name, lookup_namespace)
            .into_iter()
            .next()
            .unwrap_or_else(|| nqn(name));
        if self.unnameable_rebinding_subject
            || self.target_resolution_may_be_unknown(name, lookup_namespace)
        {
            return HeadVerdict::Rebound {
                key,
                resolvable: false,
            };
        }
        let opaque_domain = self.has_opaque_domain()
            && (require_closed_domain
                || self.namespace_resolution.dynamic
                || self
                    .namespace_resolution
                    .opaque_namespaces
                    .contains_key(lookup_namespace)
                || self.namespace_resolution.rebound_names.contains_key(&key)
                || self
                    .namespace_resolution
                    .rebound_names
                    .contains_key(&tcl_syntax::naming::qualify(lookup_namespace, name)));
        let rebound = |key: String| HeadVerdict::Rebound {
            key,
            resolvable: true,
        };
        if self.lookup_key(name, lookup_namespace).is_none()
            && let Some(ensemble) = registry.ensemble_implemented_by(&key)
        {
            if opaque_domain {
                return rebound(key);
            }
            let tail = tcl_syntax::naming::key_holder_and_tail(&key).1.to_owned();
            return HeadVerdict::EnsembleImplementation {
                key,
                ensemble,
                tail,
            };
        }
        if self.may_dispatch_unresolved(name, lookup_namespace) {
            return HeadVerdict::Unknown;
        }
        let targets = self.targets(name, lookup_namespace);
        let mut found = targets.iter();
        let (Some(target), None) = (found.next(), found.next()) else {
            return if targets.is_empty() {
                HeadVerdict::Unknown
            } else {
                rebound(key)
            };
        };
        if opaque_domain {
            return rebound(key);
        }
        let command = nqn(&target.command);
        if !target.registry_backed {
            return HeadVerdict::UserProc(command);
        }
        if !target.prepended.is_empty() {
            return rebound(key);
        }
        if self.baseline.declared.contains_key(&command) {
            return HeadVerdict::Stubbed(command);
        }
        if let Some(ensemble) = registry.ensemble_implemented_by(&command) {
            let tail = tcl_syntax::naming::key_holder_and_tail(&command)
                .1
                .to_owned();
            return HeadVerdict::EnsembleImplementation {
                key: command,
                ensemble,
                tail,
            };
        }
        HeadVerdict::Builtin(command)
    }

    /// Closed root-boundary effects do not include pre-definition missing
    /// candidates from historical observations. A completed retained call can
    /// publish those effects without inventing arbitrary binding mutation.
    fn source_order_call_boundary(&self) -> Arc<Self> {
        let mut effects = self.clone();
        effects.bindings.clone_from(&self.root_boundary_bindings);
        effects.source_order_user_call_effects = None;
        Arc::new(effects)
    }

    fn apply_external_unit_effect(&mut self, traits: tcl_registry::Traits) {
        use tcl_registry::Traits;

        if traits.contains(Traits::LOADS_EXTERNAL_UNIT) {
            self.mark_opaque_binding_mutation();
        }
        self.external_file_may_rebind |=
            traits.intersects(Traits::SOURCES_FILE.union(Traits::LOADS_NATIVE_EXTENSION));
    }

    /// A workspace source can preserve typed command identities only if
    /// the file and its load-time effects are both known. Start with direct,
    /// absolute, single-argument source in the stock top-level entry state.
    /// An earlier command could change the encoding, install execution
    /// hooks or rebind the child script's declaration command.
    fn apply_proven_source_bindings(
        &mut self,
        invocation: &ResolvedBindingInvocation,
        registry: &CommandRegistry,
        namespace: &crate::ir::ExecutionNamespace,
    ) -> bool {
        use crate::realm::{HeadSpelling, HeadVerdict};

        if !invocation
            .facts
            .traits
            .contains(tcl_registry::Traits::SOURCES_FILE)
            || self.baseline.execution_trace != AssignmentTrace::Absent
            || !matches!(namespace, crate::ir::ExecutionNamespace::Exact(ns) if ns == "::")
            || invocation.exact_argument_count != Some(1)
        {
            return false;
        }
        let [Some(path)] = invocation.literal_arguments.as_slice() else {
            return false;
        };
        let filename = std::path::Path::new(path);
        // Tcl 8.4 resolves parent traversal lexically across a symlink;
        // other supported releases follow the link before walking upward.
        if !filename.is_absolute()
            || filename
                .components()
                .any(|component| component == std::path::Component::ParentDir)
            || path.contains(['\r', '\n'])
        {
            return false;
        }
        let Some(definitions) = self.baseline.proven_sources.get(path).cloned() else {
            return false;
        };
        if definitions.iter().any(|definition| {
            !matches!(
                self.resolve_head(HeadSpelling::Literal(&definition.head), namespace, registry),
                HeadVerdict::Builtin(key) if key == nqn(&definition.head)
            )
        }) {
            return false;
        }

        // The bodies are not in this compilation unit. Publish the affected
        // slots without claiming a procedure summary or local-variable effects.
        for definition in definitions {
            let key = definition.name;
            self.rebound_names.insert(key.clone(), ());
            self.proc_rebound_names.insert(key.clone(), ());
            self.replace(key, BTreeSet::from([MayBinding::Unknown]));
        }
        self.mark_opaque_binding_mutation();
        true
    }

    /// Apply the closed module effects after a retained user call.
    ///
    /// The effects' namespace set is the meet of every observed state, so
    /// joining it would forget what this point created. The call keeps this
    /// point's namespaces instead, less any a procedure may delete.
    pub(crate) fn mark_source_order_user_procedure_call(&mut self) {
        if let Some(effects) = self.source_order_user_call_effects.clone() {
            let namespaces = self.namespaces_surviving(&effects);
            self.join_effects(&effects);
            self.existing_namespaces = namespaces;
        } else {
            self.mark_opaque_binding_mutation();
        }
    }

    /// The literal head of a recovered command (one a substitution, or a
    /// replayed body, runs) and the namespace it resolves in, after the widening
    /// its spelling needs: a computed head may name any command, and a relative
    /// one in a frame chosen at run time may reach any binding.
    fn recovered_head<'w>(
        &mut self,
        head: crate::realm::HeadSpelling<'w>,
        namespace: &'w crate::ir_helpers::ExecutionNamespace,
    ) -> Option<(&'w str, &'w str)> {
        let crate::realm::HeadSpelling::Literal(name) = head else {
            self.mark_computed_head_call();
            return None;
        };
        let Some(command_namespace) = namespace.for_head(name) else {
            self.mark_opaque_binding_mutation();
            return None;
        };
        Some((name, command_namespace))
    }

    /// Advance this source-order state past one recovered command, in Tcl's
    /// evaluation order: the registry binding transitions the command makes
    /// (`rename`, `interp alias`, an opaque readable-eval body), and the closed
    /// module effects of a retained user procedure it calls. A computed head,
    /// or one whose namespace is not known, may change any binding. A command
    /// expression control may skip (`conditional`) joins the state it leaves
    /// with the one before it.
    pub(crate) fn advance_source_order_for_command(
        &mut self,
        words: &[crate::ir_helpers::CommandWord],
        conditional: bool,
        registry: &CommandRegistry,
        namespace: &crate::ir_helpers::ExecutionNamespace,
    ) {
        if self.source_order_user_call_effects.is_none() {
            self.source_order_user_call_effects = Some(self.source_order_call_boundary());
        }
        let spelling = crate::realm::HeadSpelling::of_command_word(words.first());
        let Some((head, command_namespace)) = self.recovered_head(spelling, namespace) else {
            return;
        };
        let skipped = conditional.then(|| self.clone());
        let source_may_be_unknown = self.transition_head_may_be_unknown(head, command_namespace);
        let reaches_user_procedure = self
            .targets(head, command_namespace)
            .iter()
            .any(|target| !target.registry_backed);
        let facts = self.resolve_command_words(words, registry, command_namespace);
        apply_resolved_may_transitions(facts, source_may_be_unknown, true, self, namespace, None);
        if reaches_user_procedure {
            self.mark_source_order_user_procedure_call();
        }
        if let Some(skipped) = skipped {
            self.join(&skipped);
        }
    }

    #[cfg(test)]
    pub(crate) fn effective_semantics(&self) -> &Arc<EffectiveRegistrySemantics> {
        &self.baseline.semantics
    }

    /// Fast equality for clones and branches inside *one* analysis. Public
    /// equality remains semantic for Salsa/context interning; the fixpoint
    /// owns one baseline [`Arc`], so its allocation identity is sufficient.
    fn same_state(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.baseline, &other.baseline)
            && self.bindings == other.bindings
            && self.root_boundary_bindings == other.root_boundary_bindings
            && self.opaque_domain == other.opaque_domain
            && self.opaque_binding_mutation == other.opaque_binding_mutation
            && self.opaque_except_computed_heads == other.opaque_except_computed_heads
            && self.dynamic_proc_binding == other.dynamic_proc_binding
            && self.unnameable_rebinding_subject == other.unnameable_rebinding_subject
            && self.unnameable_definition == other.unnameable_definition
            && self.external_file_may_rebind == other.external_file_may_rebind
            && self.namespace_resolution == other.namespace_resolution
            && (Arc::ptr_eq(&self.procedure_bodies, &other.procedure_bodies)
                || self.procedure_bodies == other.procedure_bodies)
            && self.rebound_names == other.rebound_names
            && self.proc_rebound_names == other.proc_rebound_names
            && self.has_redefined_procedures == other.has_redefined_procedures
            && (Arc::ptr_eq(&self.existing_namespaces, &other.existing_namespaces)
                || self.existing_namespaces == other.existing_namespaces)
    }

    fn non_binding_observation_stamp(&self) -> NonBindingObservationStamp {
        NonBindingObservationStamp {
            opaque_domain: self.opaque_domain,
            opaque_binding_mutation: self.opaque_binding_mutation,
            opaque_except_computed_heads: self.opaque_except_computed_heads,
            dynamic_proc_binding: self.dynamic_proc_binding,
            unnameable_rebinding_subject: self.unnameable_rebinding_subject,
            unnameable_definition: self.unnameable_definition,
            external_file_may_rebind: self.external_file_may_rebind,
            namespace_changed: self.namespace_resolution.changed,
            namespace_dynamic: self.namespace_resolution.dynamic,
            namespace_rebound_count: self.namespace_resolution.rebound_names.len(),
            namespace_opaque_count: self.namespace_resolution.opaque_namespaces.len(),
            procedure_body_count: self.procedure_bodies.len(),
            rebound_count: self.rebound_names.len(),
            proc_rebound_count: self.proc_rebound_names.len(),
            has_redefined_procedures: self.has_redefined_procedures,
        }
    }
}

impl std::hash::Hash for ModuleCommandBindings {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.bindings.hash(state);
        self.root_boundary_bindings.hash(state);
        self.baseline.hash(state);
        self.opaque_domain.hash(state);
        self.opaque_binding_mutation.hash(state);
        self.opaque_except_computed_heads.hash(state);
        self.dynamic_proc_binding.hash(state);
        self.unnameable_rebinding_subject.hash(state);
        self.unnameable_definition.hash(state);
        self.external_file_may_rebind.hash(state);
        self.namespace_resolution.hash(state);
        self.procedure_bodies.hash(state);
        self.rebound_names.hash(state);
        self.proc_rebound_names.hash(state);
        self.has_redefined_procedures.hash(state);
        self.source_order_user_call_effects.hash(state);
        self.existing_namespaces.hash(state);
        self.jumps.hash(state);
        self.unseen_event_handlers.hash(state);
    }
}

/// A registry invocation selected through the module-wide may-binding state.
/// Alias-prefix arguments have already been prepended.
pub(crate) struct ResolvedBindingInvocation {
    command: String,
    source_span: tcl_lexer::Span,
    pub(crate) facts: Box<tcl_registry::InvocationFacts>,
    pub(crate) arguments: Vec<String>,
    /// Post-alias argv values proven literal at their effective positions.
    /// Dynamic, expanded, and opaque positions are `None` even though
    /// [`Self::arguments`] retains their source spelling for diagnostics and
    /// token metadata alignment.
    literal_arguments: Vec<Option<String>>,
    /// Exact effective argv length after alias-prefix insertion. Expansion or
    /// another indeterminate source word leaves this unknown.
    exact_argument_count: Option<usize>,
}

/// Frame selected for a registry-resolved evaluated script body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResolvedFrameBodySelection {
    /// The frame in which the invocation itself executes.
    Current,
    /// A frame selected by the invocation's registry-owned level grammar.
    Selected(tcl_registry::frame_effect::FrameLevel),
}

/// Source-safe projection of one registry-resolved frame-evaluated body.
pub(crate) enum ResolvedFrameBody {
    /// The invocation has no script-in-frame descriptor.
    NotApplicable,
    /// Tcl rejects the invocation before a body can run.
    KnownError,
    /// One exact source script and its selected frame.
    Readable {
        source: String,
        selection: ResolvedFrameBodySelection,
    },
    /// A body may run in the selected frame, but its source is not exact.
    Opaque {
        selection: ResolvedFrameBodySelection,
    },
}

impl ResolvedBindingInvocation {
    /// Join a registry-backed `target` with its source `arguments`, after the
    /// words an alias prepends. `words` are the same argv, post alias, in the
    /// registry's vocabulary.
    fn resolve(
        target: &ResolvedCommandTarget,
        words: tcl_registry::InvocationWords<'_>,
        source_arguments: impl Iterator<Item = String>,
        source_span: tcl_lexer::Span,
        registry: &CommandRegistry,
        context: Option<tcl_registry::model::semantic::SemanticContext>,
    ) -> Option<Self> {
        let facts = tcl_registry::model::semantic::resolve_structured_invocation_in_context(
            registry, context, words,
        )
        .resolved()
        .map(|resolved| Box::new(resolved.facts()))?;
        let mut arguments = target.prepended.clone();
        arguments.extend(source_arguments);
        let invocation_arguments = words.arguments();
        let exact_argument_count = invocation_arguments.exact_argv_len();
        let literal_arguments = (0..arguments.len())
            .map(|index| match invocation_arguments.argv_at(index) {
                tcl_registry::InvocationArgument::Word(tcl_registry::InvocationWord::Literal(
                    literal,
                )) => Some(literal.to_owned()),
                tcl_registry::InvocationArgument::Word(_)
                | tcl_registry::InvocationArgument::Indeterminate
                | tcl_registry::InvocationArgument::Missing => None,
            })
            .collect();
        Some(Self {
            command: target.command.clone(),
            source_span,
            facts,
            arguments,
            literal_arguments,
            exact_argument_count,
        })
    }

    /// Resolve a frame-evaluated body after alias-prefix composition. This is
    /// the sole owner of body-word positioning for late aliases to `eval`,
    /// `uplevel`, and any dialect command with the same registry descriptor.
    pub(crate) fn resolved_frame_body(
        &self,
        registry: &CommandRegistry,
        bindings: &ModuleCommandBindings,
        namespace: &crate::ir_helpers::ExecutionNamespace,
    ) -> ResolvedFrameBody {
        self.frame_body(registry, bindings, namespace, ConstructorTrust::Sound)
    }

    /// [`Self::resolved_frame_body`] read as if no code the module cannot see
    /// rebinds the body's list constructor ([`ConstructorTrust::SeenCode`]):
    /// a body the module's own command table proves is built by the
    /// registry's constructor is readable even where some module-wide effect
    /// nothing can bound may have replaced it. Only a consumer that takes
    /// unseen code not to reach the frame may trust the answer.
    pub(crate) fn frame_body_of_seen_code(
        &self,
        registry: &CommandRegistry,
        bindings: &ModuleCommandBindings,
        namespace: &crate::ir_helpers::ExecutionNamespace,
    ) -> ResolvedFrameBody {
        self.frame_body(registry, bindings, namespace, ConstructorTrust::SeenCode)
    }

    fn frame_body(
        &self,
        registry: &CommandRegistry,
        bindings: &ModuleCommandBindings,
        namespace: &crate::ir_helpers::ExecutionNamespace,
        trust: ConstructorTrust,
    ) -> ResolvedFrameBody {
        use tcl_registry::frame_effect::FrameArgLayout;

        let Some(spec) = self.facts.frame_effect else {
            return ResolvedFrameBody::NotApplicable;
        };
        let refs: Vec<&str> = self.arguments.iter().map(String::as_str).collect();
        let (body_index, body_len, selection) = match spec.layout {
            FrameArgLayout::ScriptInCurrentFrame => {
                (0, refs.len(), ResolvedFrameBodySelection::Current)
            }
            FrameArgLayout::ScriptInSelectedFrame => {
                let (level, body) = spec.resolve_for_version(&refs, registry.runtime_version());
                (
                    refs.len().saturating_sub(body.len()),
                    body.len(),
                    ResolvedFrameBodySelection::Selected(level),
                )
            }
            FrameArgLayout::AliasPairs | FrameArgLayout::OpaqueCallerVars => {
                return ResolvedFrameBody::NotApplicable;
            }
        };
        if body_len == 0 {
            return ResolvedFrameBody::KnownError;
        }
        if self.exact_argument_count.is_none() || body_len != 1 {
            return ResolvedFrameBody::Opaque { selection };
        }
        readable_script_argument(self, body_index, registry, bindings, namespace, trust)
            .map_or(ResolvedFrameBody::Opaque { selection }, |source| {
                ResolvedFrameBody::Readable { source, selection }
            })
    }
}

impl ModuleCommandBindings {
    /// Extend the retained-body inventory at the one copy-on-write mutation
    /// seam. Ordinary state forks keep sharing the module's original set;
    /// only a branch that recovers a previously-unseen procedure allocates.
    fn extend_procedure_bodies(&mut self, names: impl IntoIterator<Item = String>) -> bool {
        let additions: Vec<String> = names
            .into_iter()
            .filter(|name| !self.procedure_bodies.contains(name))
            .collect();
        if additions.is_empty() {
            return false;
        }
        let bodies = Arc::make_mut(&mut self.procedure_bodies);
        bodies.extend(additions);
        true
    }

    /// Widen command resolution without claiming an unknown command-table
    /// mutation. Namespace lookup changes are relevant to source-safe
    /// resolution but do not by themselves invalidate optimiser trust.
    fn mark_opaque_resolution(&mut self) {
        self.opaque_domain = true;
    }

    /// Widen both command resolution and the optimiser's command-trust
    /// projection because an unbounded command-binding effect may occur.
    fn mark_opaque_binding_mutation(&mut self) {
        self.mark_computed_head_call();
        self.opaque_except_computed_heads = true;
    }

    /// [`Self::mark_opaque_binding_mutation`] for a command whose head is
    /// computed: every consumer but the #2607 proof sees the same widening.
    fn mark_computed_head_call(&mut self) {
        self.opaque_domain = true;
        self.opaque_binding_mutation = true;
    }

    /// Record the narrow event that invalidates an otherwise-retained
    /// procedure's declared binding at arbitrary call sites.
    fn mark_dynamic_proc_binding(&mut self) {
        self.mark_opaque_binding_mutation();
        self.dynamic_proc_binding = true;
    }

    /// Record that a binding *transition* moved something this lattice cannot
    /// name, so no name in the module can be claimed as untouched (#2168).
    fn mark_unnameable_rebinding_subject(&mut self) {
        self.mark_dynamic_proc_binding();
        self.unnameable_rebinding_subject = true;
    }

    fn record_proc_rebound_candidates(
        &mut self,
        name: &str,
        namespace: &crate::ir_helpers::ExecutionNamespace,
    ) {
        let crate::ir_helpers::ExecutionNamespace::Exact(namespace) = namespace else {
            self.mark_dynamic_proc_binding();
            return;
        };
        insert_rebound_candidates(name, namespace, &mut self.proc_rebound_names);
    }

    /// Whether `namespace` (canonical) exists on every path to this state.
    fn namespace_exists(&self, namespace: &str) -> bool {
        namespace == "::" || self.existing_namespaces.contains(namespace)
    }

    /// Whether `name`, invoked from `namespace`, may resolve to no command.
    fn may_be_unbound(
        &self,
        name: &str,
        namespace: &crate::ir_helpers::ExecutionNamespace,
    ) -> bool {
        let Some(namespace) = namespace.for_head(name) else {
            return true;
        };
        let keys = self.source_keys(name, namespace);
        keys.len() != 1
            || keys.iter().any(|key| {
                let unbound = |set: &BTreeSet<MayBinding>| {
                    set.iter()
                        .any(|binding| !matches!(binding, MayBinding::Target(_)))
                };
                self.bindings.get(key).map_or_else(
                    || unbound(&Self::unmodified_bindings(key, &self.baseline)),
                    unbound,
                )
            })
    }

    /// The namespaces known to exist here that survive a call with
    /// `effects`: a call creates none that is counted, and may delete those
    /// its procedures name (with all below them), or any when one is unnamed.
    /// A deleted name is recorded qualified from `::` even when it was
    /// relative, so a namespace ending in it, or below one that does, goes too.
    fn namespaces_surviving(&self, effects: &Self) -> Arc<BTreeSet<String>> {
        let resolution = &effects.namespace_resolution;
        if resolution.dynamic {
            return Arc::default();
        }
        let survives = |namespace: &String| {
            !resolution.opaque_namespaces.keys().any(|gone| {
                gone == "::"
                    || namespace.ends_with(gone.as_str())
                    || namespace.contains(&format!("{gone}::"))
            })
        };
        if self.existing_namespaces.iter().all(survives) {
            return Arc::clone(&self.existing_namespaces);
        }
        Arc::new(
            self.existing_namespaces
                .iter()
                .filter(|namespace| survives(namespace))
                .cloned()
                .collect(),
        )
    }

    /// Forget the namespaces created since `entry`. A region that may be
    /// skipped, repeated, or run in another interpreter leaves only those that
    /// existed on entry known to exist; that alone changes no binding.
    fn keep_namespaces_of(&mut self, entry: &Self) {
        if !Arc::ptr_eq(&self.existing_namespaces, &entry.existing_namespaces)
            && !self
                .existing_namespaces
                .is_subset(&entry.existing_namespaces)
        {
            self.existing_namespaces = Arc::new(
                self.existing_namespaces
                    .intersection(&entry.existing_namespaces)
                    .cloned()
                    .collect(),
            );
        }
    }

    /// Track which namespaces exist: an `Ensure` creates its namespace and
    /// every missing ancestor; a `Delete` removes its namespace and all below
    /// it, and one whose namespace cannot be named may remove any.
    fn record_namespace_existence(
        &mut self,
        transition: &NamespaceTransition,
        namespace: &crate::ir_helpers::ExecutionNamespace,
    ) {
        let (target, created) = match transition {
            NamespaceTransition::Ensure { namespace } => (namespace, true),
            NamespaceTransition::Delete { namespace } => (namespace, false),
            _ => return,
        };
        let named = match target {
            tcl_registry::NamespaceTransitionTarget::Current => match namespace {
                crate::ir_helpers::ExecutionNamespace::Exact(current) => Some(nqn(current)),
                crate::ir_helpers::ExecutionNamespace::RuntimeSelected => None,
            },
            tcl_registry::NamespaceTransitionTarget::Named(subject) => literal_subject(subject)
                .and_then(|name| match namespace {
                    _ if name.starts_with("::") => Some(nqn(name)),
                    crate::ir_helpers::ExecutionNamespace::Exact(current) => {
                        crate::realm::qualify_namespace(current, name)
                    }
                    crate::ir_helpers::ExecutionNamespace::RuntimeSelected => None,
                }),
        };
        match (named, created) {
            (Some(name), true) => {
                if !self.namespace_exists(&name) {
                    insert_namespace_lineage(Arc::make_mut(&mut self.existing_namespaces), &name);
                }
            }
            (None, true) => {}
            (Some(name), false) => {
                let below = format!("{name}::");
                if self
                    .existing_namespaces
                    .iter()
                    .any(|existing| *existing == name || existing.starts_with(&below))
                {
                    Arc::make_mut(&mut self.existing_namespaces)
                        .retain(|existing| *existing != name && !existing.starts_with(&below));
                }
                if name == "::" {
                    self.existing_namespaces = Arc::default();
                }
            }
            (None, false) => self.existing_namespaces = Arc::default(),
        }
    }

    /// Bind the registry commands a `namespace import` brings in, and unbind
    /// those a `namespace forget` drops. An import runs the source command
    /// wherever that goes, as an alias without arguments does.
    ///
    /// Without `-force` Tcl raises at the first name that exists already, in
    /// hash order, so such a pattern and those after it bind nothing here. A
    /// pattern that is not literal binds nothing either: its names stay unseen.
    /// Procedures of the module are left to the namespace's opacity, and a name
    /// the registry also has in the destination (`::test`, of a package that
    /// need not be loaded) to lowering, which knows which of the two runs.
    fn record_registry_imports(
        &mut self,
        transition: &NamespaceTransition,
        namespace: &crate::ir_helpers::ExecutionNamespace,
    ) {
        let (target, patterns, import) = match transition {
            NamespaceTransition::Import {
                namespace,
                patterns,
                force,
            } => (namespace, patterns, Some(*force)),
            NamespaceTransition::Forget {
                namespace,
                patterns,
            } => (namespace, patterns, None),
            _ => return,
        };
        let site = match namespace {
            crate::ir_helpers::ExecutionNamespace::Exact(site) => Some(site.as_str()),
            crate::ir_helpers::ExecutionNamespace::RuntimeSelected => None,
        };
        let Some(destination) = transition_namespace(target, site) else {
            return;
        };
        for pattern in patterns {
            let Some(force) = import else {
                self.forget_registry_imports(&destination, literal_subject(pattern));
                continue;
            };
            let Some((source, tail)) = literal_subject(pattern)
                .and_then(|pattern| crate::realm::import_source(&destination, pattern))
            else {
                return;
            };
            if source == destination {
                return;
            }
            let imports: Vec<(String, BTreeSet<MayBinding>)> = self
                .registry_exports(&source, tail)
                .map(|command| {
                    let tail = tcl_syntax::naming::key_holder_and_tail(command).1;
                    let binding = MayBinding::Target(ResolvedCommandTarget {
                        command: command.clone(),
                        prepended: Vec::new(),
                        registry_backed: true,
                        terminal: false,
                        retained_definition: false,
                    });
                    (join_ns(&destination, tail), BTreeSet::from([binding]))
                })
                .filter(|(key, _)| self.bindings.contains_key(key) || !self.baseline.binds(key))
                .collect();
            let collides = |(key, imported): &(String, BTreeSet<MayBinding>)| {
                self.bindings
                    .get(key)
                    .into_iter()
                    .flatten()
                    .any(|held| *held != MayBinding::Missing && !imported.contains(held))
            };
            if !force && imports.iter().any(collides) {
                return;
            }
            self.replace_bindings(imports);
        }
    }

    /// The exported registry commands of the namespace `source` whose tail
    /// matches `pattern`.
    fn registry_exports<'s>(
        &'s self,
        source: &'s str,
        pattern: &'s str,
    ) -> impl Iterator<Item = &'s String> {
        let prefix = join_ns(source, "");
        self.baseline
            .semantics
            .namespace_exports()
            .range(prefix.clone()..)
            .take_while(move |command| command.starts_with(&prefix))
            .filter(move |command| {
                let (holder, tail) = tcl_syntax::naming::key_holder_and_tail(command);
                holder == source && tcl_syntax::glob::string_match(pattern, tail)
            })
    }

    /// Drop the imports of registry commands into `destination` that `pattern`
    /// names; one that is not literal may name any.
    fn forget_registry_imports(&mut self, destination: &str, pattern: Option<&str>) {
        let scoped = pattern.map(|pattern| {
            crate::realm::import_source(destination, pattern)
                .map_or((None, pattern), |(source, tail)| (Some(source), tail))
        });
        let prefix = join_ns(destination, "");
        let forgotten: Vec<String> = self
            .bindings
            .keys()
            .filter(|key| key.starts_with(&prefix))
            .filter(|key| {
                self.bindings.get(key).into_iter().flatten().any(|held| {
                    let MayBinding::Target(target) = held else {
                        return false;
                    };
                    let (source, tail) = tcl_syntax::naming::key_holder_and_tail(&target.command);
                    !target.terminal
                        && self
                            .baseline
                            .semantics
                            .namespace_exports()
                            .contains(&target.command)
                        && **key == join_ns(destination, tail)
                        && scoped.as_ref().is_none_or(|(from, glob)| {
                            from.as_ref().is_none_or(|from| from == source)
                                && tcl_syntax::glob::string_match(glob, tail)
                        })
                })
            })
            .cloned()
            .collect();
        for key in forgotten {
            self.remove(key);
        }
    }

    /// Build the closed may-binding state for every retained executable root.
    #[must_use]
    pub(crate) fn analyse(module: &Module, registry: &CommandRegistry) -> Self {
        Self::analyse_inner(module, registry, None, &ReadScripts::of(module))
    }

    /// Collect trace registrations across resolved paths for caller-alias writes.
    pub(crate) fn analyse_with_alias_trace(
        module: &Module,
        registry: &CommandRegistry,
    ) -> (Self, bool) {
        Self::analyse_with_alias_trace_reading(module, registry, &ReadScripts::of(module))
    }

    /// [`Self::analyse_with_alias_trace`], reading only text `read` has not.
    pub(crate) fn analyse_with_alias_trace_reading(
        module: &Module,
        registry: &CommandRegistry,
        read: &ReadScripts,
    ) -> (Self, bool) {
        let alias_trace =
            Cell::new(module.has_dynamic_variable_trace || !module.traced_variables.is_empty());
        let bindings = Self::analyse_inner(module, registry, Some(&alias_trace), read);
        let alias_trace_possible = alias_trace.get() || bindings.has_execution_trace();
        (bindings, alias_trace_possible)
    }

    /// Whether these are the bindings of a build for reports, not for rewrites.
    pub(crate) fn serves_reports(&self) -> bool {
        self.baseline.computed_definitions == ComputedDefinitions::HaveNewNames
    }

    /// Whether a computed definition was taken to have a name of its own.
    pub(crate) const fn has_unnameable_definition(&self) -> bool {
        self.unnameable_definition
    }

    fn analyse_inner(
        module: &Module,
        registry: &CommandRegistry,
        alias_trace: Option<&Cell<bool>>,
        read: &ReadScripts,
    ) -> Self {
        let discarded = discarded_procedure_history(module, registry);
        let opaque_binding_mutation = discarded.opaque
            || module.oo_evidence.unretained_executable_roots
            || discarded
                .modules
                .iter()
                .any(|module| module.oo_evidence.unretained_executable_roots);
        let dynamic_proc_binding = module
            .independent_executable_script_roots()
            .into_iter()
            .any(|(script, namespace)| {
                matches!(namespace, crate::ir::ExecutionNamespace::RuntimeSelected)
                    && crate::ir_helpers::requires_runtime_command_namespace(script, registry)
            });
        let mut procedure_bodies: BTreeSet<String> = module.procedures.keys().cloned().collect();
        for discarded_module in &discarded.modules {
            procedure_bodies.extend(discarded_module.procedures.keys().cloned());
        }
        let baseline = Arc::new(BindingBaseline::for_module(registry, module));
        let state = Self {
            existing_namespaces: baseline.interpreter_namespaces(),
            baseline,
            opaque_domain: opaque_binding_mutation,
            opaque_binding_mutation,
            opaque_except_computed_heads: opaque_binding_mutation,
            dynamic_proc_binding,
            procedure_bodies: Arc::new(procedure_bodies),
            rebound_names: discarded.rebound_names.into_iter().collect(),
            has_redefined_procedures: !module.redefined_procedures.is_empty(),
            ..Self::default()
        };
        // Execute the top-level root once in source order. Its intermediate
        // states are observable, but they are not valid entry states for a
        // later procedure invocation: replaying a rename/restore sequence
        // from their union creates command-table states Tcl can never reach.
        let mut roots = module.independent_executable_script_roots().into_iter();
        let (top_level, top_namespace) = roots
            .next()
            .expect("a module always publishes its top-level script root");
        let mut retained_roots = RetainedBindingRoots::reading(read);
        retained_roots.extend_module_roots(module, true);
        for discarded_module in &discarded.modules {
            retained_roots.extend_module_roots(discarded_module, false);
        }
        let top = {
            let mut context = BindingWalkContext {
                registry,
                retained_roots: &mut retained_roots,
                timeline: None,
                retained_procedures: Some(&module.procedures),
                at_load_entry: module.top_level_kind == crate::ir::TopLevelKind::Script,
                source_order_mode: false,
                alias_trace,
            };
            collect_binding_states(top_level, &mut context, &state, &top_namespace)
        };
        let mut live = top.post;
        let mut observed = top.observed;

        // Procedure, method, body-unit, and recovered roots may run in any
        // order and more than once. Iterate their *post* states to a fixpoint;
        // retain intermediate states for consumer queries without feeding
        // those historical states back as executable entry states.
        loop {
            let before = live.clone();
            let root_count_before = retained_roots.len();
            let body_roots = retained_roots.snapshot();
            let mut next = live.clone();
            let observed_live = observed.holds(&live);
            for root in &body_roots {
                let outcome = {
                    let mut context = BindingWalkContext {
                        registry,
                        retained_roots: &mut retained_roots,
                        timeline: None,
                        retained_procedures: Some(&module.procedures),
                        at_load_entry: false,
                        source_order_mode: false,
                        alias_trace,
                    };
                    collect_binding_states(&root.script, &mut context, &live, &root.namespace)
                };
                if !next.same_state(&outcome.post) {
                    next.join_beside(&outcome.post, &live);
                }
                // An effect-free root observes only its unchanged entry state.
                // That state is already represented by the top-level history
                // (and by every prior fixpoint round), so comparing/joining it
                // against the larger historical union merely rescans the full
                // binding map once per procedure. A root with any transient or
                // lasting transition produces a distinct observed state and
                // still takes the ordinary lattice join below.
                if !live.same_state(&outcome.observed) && !observed.same_state(&outcome.observed) {
                    if observed_live {
                        observed.join_beside(&outcome.observed, &live);
                    } else {
                        observed.join(&outcome.observed);
                    }
                }
            }
            if next.same_state(&before) && retained_roots.len() == root_count_before {
                // Publish every state that was genuinely observable during a
                // root execution, including temporary aliases. Only boundary
                // post-states feed the fixpoint above, so this historical
                // union is never replayed into an impossible command cycle.
                observed.root_boundary_bindings = next.bindings;
                observed.stored_rebindings =
                    Arc::new(stored_text::StoredRebindings::of(module, registry));
                observed.variables_spelled_as_data = Arc::new(
                    passed_words::variables_spelled_as_data(&module.source, registry),
                );
                observed.rebound_builtins = Arc::new(ReboundBuiltins {
                    names: observed.moved_builtins(registry),
                    any: observed.unnameable_rebinding_subject,
                });
                return observed;
            }
            live = next;
        }
    }

    /// Replay an independently callable body from completed root boundaries,
    /// excluding historical pre-definition missing candidates.
    pub(crate) fn source_binding_timeline_from_boundary(
        &self,
        script: &Script,
        registry: &CommandRegistry,
        namespace: &crate::ir::ExecutionNamespace,
        read: &ReadScripts,
    ) -> SourceBindingTimeline {
        let effects = self.source_order_call_boundary();
        let mut initial = effects.as_ref().clone();
        initial.source_order_user_call_effects = Some(effects);
        Self::source_binding_timeline_from_initial(
            script, registry, namespace, &initial, None, false, read,
        )
    }

    /// Replay one root in source order for CFG-local registry projections.
    /// Top level begins with its fresh registry state; independently callable
    /// procedure roots begin from the historical state reachable after module
    /// initialisation and never feed their transient states back into it.
    #[must_use]
    pub(crate) fn source_binding_timeline(
        &self,
        script: &Script,
        registry: &CommandRegistry,
        namespace: &crate::ir::ExecutionNamespace,
        top_level_root: bool,
        retained_procedures: &HashMap<String, Procedure>,
        read: &ReadScripts,
    ) -> SourceBindingTimeline {
        let mut initial = self.clone();
        if initial.source_order_user_call_effects.is_none() {
            initial.source_order_user_call_effects = Some(self.source_order_call_boundary());
        }
        if top_level_root {
            initial.bindings = SharedMap::default();
            initial.root_boundary_bindings = SharedMap::default();
            initial.opaque_domain = false;
            initial.opaque_binding_mutation = false;
            initial.opaque_except_computed_heads = false;
            initial.dynamic_proc_binding = false;
            initial.unnameable_rebinding_subject = false;
            initial.unnameable_definition = false;
            initial.external_file_may_rebind = false;
            initial.namespace_resolution = NamespaceResolutionProjection::default();
            initial.rebound_names = SharedSet::default();
            initial.proc_rebound_names = SharedSet::default();
            initial.existing_namespaces = initial.baseline.interpreter_namespaces();
        }
        Self::source_binding_timeline_from_initial(
            script,
            registry,
            namespace,
            &initial,
            Some(retained_procedures),
            top_level_root,
            read,
        )
    }

    /// Replay one source root from a caller-provided entry state. Procedure
    /// CFGs use this to start from the states reachable after their own
    /// definition, instead of the module's historical union from before that
    /// definition existed.
    #[must_use]
    pub(crate) fn source_binding_timeline_from_initial(
        script: &Script,
        registry: &CommandRegistry,
        namespace: &crate::ir::ExecutionNamespace,
        initial: &ModuleCommandBindings,
        retained_procedures: Option<&HashMap<String, Procedure>>,
        at_load_entry: bool,
        read: &ReadScripts,
    ) -> SourceBindingTimeline {
        let mut timeline = SourceBindingTimeline {
            root_namespace: Some(namespace.clone()),
            ..SourceBindingTimeline::default()
        };
        let mut retained_roots = RetainedBindingRoots::reading(read);
        let mut context = BindingWalkContext {
            registry,
            retained_roots: &mut retained_roots,
            timeline: Some(&mut timeline),
            retained_procedures,
            at_load_entry,
            source_order_mode: true,
            alias_trace: None,
        };
        timeline.post = Some(collect_binding_states(script, &mut context, initial, namespace).post);
        timeline
    }

    /// Resolve every live source-safe invocation selected by the exact active
    /// registry. Alias chains are expanded to their terminal target.
    #[must_use]
    pub(crate) fn resolve_statement(
        &self,
        stmt: &Statement,
        registry: &CommandRegistry,
        namespace: &str,
    ) -> Vec<ResolvedBindingInvocation> {
        if !stmt.is_executable_invocation() {
            return Vec::new();
        }
        let source_span = stmt.span();
        let (Statement::Call { args, tokens, .. } | Statement::Barrier { args, tokens, .. }) = stmt
        else {
            return Vec::new();
        };
        if tokens.is_none() {
            return Vec::new();
        }
        let context = registry
            .profile()
            .map(tcl_registry::model::semantic::SemanticContext::for_profile);
        let mut resolved = Vec::new();
        self.for_each_resolved_invocation(stmt, namespace, |target, words| {
            if !target.registry_backed {
                return;
            }
            resolved.extend(ResolvedBindingInvocation::resolve(
                target,
                words,
                args.iter().cloned(),
                source_span,
                registry,
                context,
            ));
        });
        resolved
    }

    /// [`Self::resolve_statement`] for the words of a command that a `[…]`
    /// in the statement at `source_span` runs.
    pub(crate) fn resolve_embedded_command(
        &self,
        words: &[crate::ir_helpers::CommandWord],
        source_span: tcl_lexer::Span,
        registry: &CommandRegistry,
        namespace: &str,
    ) -> Vec<ResolvedBindingInvocation> {
        let context = registry
            .profile()
            .map(tcl_registry::model::semantic::SemanticContext::for_profile);
        let mut resolved = Vec::new();
        self.for_each_resolved_command_words(words, namespace, |target, invocation| {
            if target.registry_backed {
                resolved.extend(ResolvedBindingInvocation::resolve(
                    target,
                    invocation,
                    words.iter().skip(1).map(|word| word.text.clone()),
                    source_span,
                    registry,
                    context,
                ));
            }
        });
        resolved
    }

    /// Visit every effective terminal invocation selected for `stmt`.
    ///
    /// This is the single source of truth for joining source words with the
    /// literal arguments prepended by an `interp alias` chain. Both retained
    /// user procedures and registry-backed targets are reported; consumers
    /// select the semantic domain they own from [`ResolvedCommandTarget`].
    /// A source-aware statement keeps substitution and expansion opaque, while
    /// a hand-built statement without tokens falls back to the all-literal
    /// argument view.
    pub(crate) fn for_each_resolved_invocation<F>(
        &self,
        stmt: &Statement,
        namespace: &str,
        mut visit: F,
    ) where
        F: for<'w> FnMut(&'w ResolvedCommandTarget, tcl_registry::InvocationWords<'w>),
    {
        if !stmt.is_executable_invocation() {
            return;
        }
        let (Statement::Call {
            command,
            args,
            tokens,
            ..
        }
        | Statement::Barrier {
            command,
            args,
            tokens,
            ..
        }) = stmt
        else {
            return;
        };
        let targets = self.targets(command, namespace);
        if let Some(tokens) = tokens {
            let words = tokens.words();
            if !matches!(
                words
                    .first()
                    .map(crate::registry_invocation::invocation_word),
                Some(tcl_registry::InvocationWord::Literal(_))
            ) {
                return;
            }
            for target in targets {
                let mut arguments: Vec<_> = target
                    .prepended
                    .iter()
                    .map(|word| tcl_registry::InvocationWord::Literal(word.as_str()))
                    .collect();
                arguments.extend(
                    words
                        .get(1..)
                        .unwrap_or_default()
                        .iter()
                        .map(crate::registry_invocation::invocation_word),
                );
                self.visit_invocation(&target, &arguments, namespace, &mut visit);
            }
            return;
        }

        for target in targets {
            let arguments: Vec<_> = target
                .prepended
                .iter()
                .chain(args.iter())
                .map(|word| tcl_registry::InvocationWord::Literal(word.as_str()))
                .collect();
            self.visit_invocation(&target, &arguments, namespace, &mut visit);
        }
    }

    /// Visit `target` run with `arguments`, then each procedure it runs where
    /// it is a command that runs the procedure its first argument names (the
    /// iRules `call PROC ?args?`).
    fn visit_invocation<F>(
        &self,
        target: &ResolvedCommandTarget,
        arguments: &[tcl_registry::InvocationWord<'_>],
        namespace: &str,
        visit: &mut F,
    ) where
        F: for<'w> FnMut(&'w ResolvedCommandTarget, tcl_registry::InvocationWords<'w>),
    {
        visit(
            target,
            tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal(&target.command),
                arguments,
            ),
        );
        let Some((tcl_registry::InvocationWord::Literal(name), rest)) = arguments.split_first()
        else {
            return;
        };
        for procedure in self.named_procedures(target, name, namespace) {
            visit(
                &procedure,
                tcl_registry::InvocationWords::structured(
                    tcl_registry::InvocationWord::Literal(&procedure.command),
                    rest,
                ),
            );
        }
    }

    /// Whether `target` is a command that runs the procedure its first
    /// argument names.
    pub(crate) fn invokes_named_procedure(&self, target: &ResolvedCommandTarget) -> bool {
        target.registry_backed
            && self
                .baseline
                .semantics
                .procedure_invokers()
                .contains(&nqn(&target.command))
    }

    /// The module's procedures `target` runs by the name `name`, its first
    /// argument, where it is a command that does so.
    pub(crate) fn named_procedures(
        &self,
        target: &ResolvedCommandTarget,
        name: &str,
        namespace: &str,
    ) -> BTreeSet<ResolvedCommandTarget> {
        if !self.invokes_named_procedure(target) {
            return BTreeSet::new();
        }
        let mut procedures = self.targets(name, namespace);
        procedures.retain(|procedure| !procedure.registry_backed && procedure.prepended.is_empty());
        procedures
    }

    /// Visit every effective terminal invocation selected for parsed embedded
    /// command words.
    ///
    /// This is the sole binding owner for joining a tokenised embedded command
    /// with the literal argv prefix supplied by an `interp alias` chain. The
    /// caller supplies the exact execution namespace and words tokenised with
    /// the active dialect; consumers never repeat binding or prefix logic.
    pub(crate) fn for_each_resolved_command_words<F>(
        &self,
        words: &[crate::ir_helpers::CommandWord],
        namespace: &str,
        mut visit: F,
    ) where
        F: for<'w> FnMut(&'w ResolvedCommandTarget, tcl_registry::InvocationWords<'w>),
    {
        let Some(command) = words
            .first()
            .and_then(crate::ir_helpers::CommandWord::literal)
        else {
            return;
        };
        let rest: Vec<_> = words[1..]
            .iter()
            .map(crate::ir_helpers::CommandWord::invocation_word)
            .collect();
        self.for_each_resolved_words(command, &rest, namespace, &mut visit);
    }

    /// [`Self::for_each_resolved_command_words`] of the command a call's own
    /// arguments spell, as `tailcall`'s do.
    pub(crate) fn for_each_resolved_command_in_arguments<F>(
        &self,
        args: tcl_registry::InvocationArguments<'_>,
        namespace: &str,
        mut visit: F,
    ) where
        F: for<'w> FnMut(&'w ResolvedCommandTarget, tcl_registry::InvocationWords<'w>),
    {
        let Some(tcl_registry::InvocationWord::Literal(command)) = args.get(0) else {
            return;
        };
        let rest: Vec<_> = (1..args.len()).filter_map(|at| args.get(at)).collect();
        self.for_each_resolved_words(command, &rest, namespace, &mut visit);
    }

    fn for_each_resolved_words<F>(
        &self,
        command: &str,
        rest: &[tcl_registry::InvocationWord<'_>],
        namespace: &str,
        visit: &mut F,
    ) where
        F: for<'w> FnMut(&'w ResolvedCommandTarget, tcl_registry::InvocationWords<'w>),
    {
        for target in self.targets(command, namespace) {
            let mut arguments: Vec<_> = target
                .prepended
                .iter()
                .map(|word| tcl_registry::InvocationWord::Literal(word.as_str()))
                .collect();
            arguments.extend(rest);
            self.visit_invocation(&target, &arguments, namespace, visit);
        }
    }

    /// Resolve parsed embedded command words through the same closed binding,
    /// alias-prefix, registry, and dialect context as direct statements.
    #[must_use]
    pub(crate) fn resolve_command_words(
        &self,
        words: &[crate::ir_helpers::CommandWord],
        registry: &CommandRegistry,
        namespace: &str,
    ) -> Vec<tcl_registry::InvocationFacts> {
        let context = registry
            .profile()
            .map(tcl_registry::model::semantic::SemanticContext::for_profile);
        let mut resolved = Vec::new();
        self.for_each_resolved_command_words(words, namespace, |target, invocation_words| {
            if !target.registry_backed {
                return;
            }
            if let Some(facts) =
                tcl_registry::model::semantic::resolve_structured_invocation_in_context(
                    registry,
                    context,
                    invocation_words,
                )
                .resolved()
                .map(|invocation| invocation.facts())
            {
                resolved.push(facts);
            }
        });
        resolved
    }

    /// Project every registry-backed variable value write a direct statement
    /// may perform after command binding and alias-prefix resolution.
    ///
    /// This is the compiler's single bridge from the module command lattice
    /// to the registry-owned write projection.  In particular, an alias such
    /// as `interp alias {} put {} set x` contributes the literal `x` before
    /// the source call's words, while an alias to a retained user procedure
    /// never borrows a same-named registry command's semantics.
    #[must_use]
    pub(crate) fn variable_write_projection(
        &self,
        stmt: &Statement,
        registry: &CommandRegistry,
        namespace: &str,
    ) -> tcl_registry::VariableWriteProjection {
        let literal_head = match stmt {
            Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. } => {
                tokens.as_ref().is_none_or(|tokens| {
                    tokens.synthetic.is_none()
                        && tokens.words().first().is_none_or(|head| {
                            crate::registry_invocation::invocation_word(head)
                                .literal()
                                .is_some()
                        })
                })
            }
            _ => return tcl_registry::VariableWriteProjection::default(),
        };
        if !literal_head {
            // The ordinary computed-command dispatch path owns this barrier;
            // do not manufacture a second variable-frame effect here.
            return tcl_registry::VariableWriteProjection::default();
        }

        let mut projection = tcl_registry::VariableWriteProjection::default();
        self.for_each_resolved_invocation(stmt, namespace, |target, words| {
            if !target.registry_backed {
                return;
            }
            let candidate = registry.variable_write_projection(words);
            projection.opaque_variable_frame |= candidate.opaque_variable_frame;
            for name in candidate.literal_names {
                if !projection.literal_names.contains(&name) {
                    projection.literal_names.push(name);
                }
            }
        });
        projection
    }

    /// Every source spelling explicitly represented by the closed may-state.
    #[must_use]
    pub(crate) fn source_spellings(&self) -> Vec<String> {
        let mut names: Vec<_> = self.bindings.keys().cloned().collect();
        names.sort_unstable();
        names
    }

    /// Whether any command spelling may have been affected by an unbounded
    /// command-table mutation.
    #[must_use]
    pub(crate) const fn has_opaque_domain(&self) -> bool {
        self.opaque_domain
    }

    pub(crate) fn has_execution_trace(&self) -> bool {
        self.baseline.execution_trace == AssignmentTrace::Possible
    }

    /// The commands the analysed document declares as plain calls, which
    /// this state's command table binds beside the registry's names, with the
    /// frame effect each declaration states ([`Module::declared_frame_effects`]).
    #[must_use]
    pub(crate) fn declared_frame_effects(&self) -> Arc<crate::ir::DeclaredFrameEffects> {
        Arc::clone(&self.baseline.declared)
    }

    pub(crate) fn jumps(&self) -> &ModuleJumps {
        &self.jumps
    }

    pub(crate) const fn unseen_event_handlers(&self) -> bool {
        self.unseen_event_handlers
    }

    pub(crate) const fn set_unseen_event_handlers(&mut self) {
        self.unseen_event_handlers = true;
    }

    pub(crate) fn set_jumps(&mut self, jumps: ModuleJumps) {
        self.jumps = jumps;
    }

    /// Whether this state holds a command table to resolve against: the
    /// registry's baseline of the analysed module. A state built for no module
    /// (`Default`) names no command, so it can say nothing about one.
    #[must_use]
    pub(crate) fn holds_a_command_table(&self) -> bool {
        !self.baseline.semantics.binding_names().is_empty()
    }

    /// The variables that a computed word passed to a command of a package may
    /// name.
    pub(crate) fn variables_spelled_as_data(&self) -> &BTreeSet<String> {
        &self.variables_spelled_as_data
    }

    /// The builtins that the module may replace, by canonical name.
    fn moved_builtins(&self, registry: &CommandRegistry) -> HashSet<String> {
        let mut names = self.stored_rebindings.builtins.clone();
        for (name, observed) in self.bindings.iter() {
            let original = Self::unmodified_bindings(name, &self.baseline);
            if *observed == original {
                continue;
            }
            // The same projection the source scan applies, so a qualified
            // shadow installed through a recovered binding is distrusted
            // too. An alias carrying the prepended name —
            // `interp alias {} make {} proc ::n::expr` then
            // `make {s} {return "SHADOW:$s"}` — defines `::n::expr` without
            // the source scan ever seeing that spelling, and O110 would still
            // rewrite an unqualified `expr` inside `::n` (#2159).
            untrusted_names_for(
                name,
                default_binding(name, registry).kind,
                registry,
                &mut names,
            );
        }
        names
    }

    /// The builtins the finished analysis found replaced, for a consumer that
    /// reads a script's text and has no resolved call to ask about.
    #[must_use]
    pub(crate) fn rebound_builtins(&self) -> Arc<ReboundBuiltins> {
        Arc::clone(&self.rebound_builtins)
    }

    /// The names that denote more than one command that `counts`.
    fn names_of_several(&self, counts: impl Fn(&MayBinding) -> bool) -> HashSet<String> {
        self.bindings
            .iter()
            .filter(|(_, observed)| {
                let mut commands = observed
                    .iter()
                    .filter(|binding| !matches!(binding, MayBinding::Missing) && counts(binding));
                commands.nth(1).is_some()
            })
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// Project this already-computed binding summary into the optimiser's
    /// flow-insensitive command-binding trust view.
    ///
    /// This is the allocation boundary for consumers that already retain a
    /// [`ModuleCommandBindings`]: they must not repeat the module walk via
    /// [`scan_module_command_mutations`]. The published state includes every
    /// transient executable binding, so a rename followed by a restore still
    /// distrusts the affected builtin. Registry-declared namespace effects are
    /// recorded by the same resolved invocation walk, including alias prefixes
    /// and recovered executable roots.
    #[must_use]
    pub(crate) fn mutation_projection(&self, registry: &CommandRegistry) -> ModuleCommandMutations {
        ModuleCommandMutations {
            names: self.moved_builtins(registry),
            several_targets: self.names_of_several(|_| true),
            several_unregistered: self.names_of_several(|binding| {
                !matches!(binding, MayBinding::Target(target)
                    if target.registry_backed && target.prepended.is_empty())
            }),
            renamed_builtins: self.renamed_builtins(),
            rebound: self
                .rebound_names
                .keys()
                .chain(self.namespace_resolution.rebound_names.keys())
                .chain(self.stored_rebindings.procedures.iter())
                .cloned()
                .collect(),
            dynamic: self.opaque_binding_mutation
                || self.namespace_resolution.dynamic
                || self.has_redefined_procedures,
            dynamic_scope: DynamicMutationScope::of(
                self.opaque_binding_mutation
                    || self.namespace_resolution.dynamic
                    || self.has_redefined_procedures,
                self.opaque_except_computed_heads
                    || self.namespace_resolution.dynamic
                    || self.has_redefined_procedures,
            ),
            // The narrowest of the three binding-opacity flags, deliberately.
            // `opaque_binding_mutation` also rises for an opaque substitution,
            // a non-literal head, an unresolvable head namespace and the walk
            // depth cap; `dynamic_proc_binding` adds a runtime-selected
            // executable root (every `oo` method body) and a widened binding
            // domain. None of those move a binding, and gating folds on them
            // is the cost #2164 measured and refused. Only a transition that
            // moved a subject this lattice could not name may withdraw the
            // claim that an untouched name still denotes its builtin.
            rebinding_subjects: RebindingSubjects::of(
                self.unnameable_rebinding_subject,
                self.unnameable_definition,
            ),
            // This projection is about names the closed lattice observed, not
            // about which frame observed them; the frame fact is the scan's.
            runtime_selected_frames: false,
            resolution_changed: self.namespace_resolution.changed,
            opaque_namespaces: self
                .namespace_resolution
                .opaque_namespaces
                .keys()
                .cloned()
                .collect(),
            // A variable fact, which the source scan owns.
            precision_written: PrecisionWrites::Unwritten,
            assignment_trace: AssignmentTrace::Absent,
            alias_trace: AssignmentTrace::Absent,
        }
    }

    /// The names that only ever denote a builtin of another name, in any
    /// namespace.
    fn renamed_builtins(&self) -> BTreeMap<String, String> {
        let tail = |name: &str| name.rsplit("::").next().unwrap_or(name).to_owned();
        let mut spelled: HashMap<String, usize> = HashMap::new();
        for name in self.bindings.keys() {
            *spelled.entry(tail(name)).or_default() += 1;
        }
        let only = |observed: &BTreeSet<MayBinding>| {
            let mut present = observed
                .iter()
                .filter(|binding| !matches!(binding, MayBinding::Missing));
            match (present.next(), present.next()) {
                (Some(MayBinding::Target(target)), None)
                    if target.registry_backed && target.prepended.is_empty() =>
                {
                    Some(nqn(&target.command))
                }
                _ => None,
            }
        };
        self.bindings
            .iter()
            .filter_map(|(name, observed)| Some((name.clone(), only(observed)?)))
            .filter(|(name, builtin)| name != builtin && spelled[&tail(name)] == 1)
            .collect()
    }

    /// Project the prepared lattice into the narrower trust fact used when a
    /// call site wants to seed a retained procedure's parameters: only an
    /// explicit rebinding or a dynamic command-binding transition
    /// disqualifies the declared procedure identity; source/lookup/body
    /// opacity alone does not.
    #[must_use]
    pub(crate) fn proc_binding_trust_projection(&self) -> ProcBindingTrustProjection {
        ProcBindingTrustProjection {
            rebound: self
                .proc_rebound_names
                .keys()
                .chain(self.stored_rebindings.procedures.iter())
                .cloned()
                .collect(),
            dynamic: self.dynamic_proc_binding || self.has_redefined_procedures,
        }
    }

    /// Whether executing `script` itself introduces an unbounded command
    /// binding effect, excluding opacity inherited from unrelated module
    /// roots. Effect-summary consumers use this delta query instead of
    /// projecting one root's uncertainty onto every procedure.
    #[must_use]
    pub(crate) fn script_has_opaque_binding_effect(
        &self,
        script: &Script,
        registry: &CommandRegistry,
        namespace: &str,
        read: &ReadScripts,
    ) -> bool {
        let mut baseline = self.clone();
        baseline.opaque_domain = false;
        baseline.opaque_binding_mutation = false;
        baseline.opaque_except_computed_heads = false;
        baseline.dynamic_proc_binding = false;
        baseline.unnameable_rebinding_subject = false;
        baseline.unnameable_definition = false;
        baseline.bindings.clone_from(&self.root_boundary_bindings);
        let mut retained_roots = RetainedBindingRoots::reading(read);
        let execution_namespace = crate::ir::ExecutionNamespace::exact(namespace);
        let outcome = {
            let mut context = BindingWalkContext {
                registry,
                retained_roots: &mut retained_roots,
                timeline: None,
                retained_procedures: None,
                at_load_entry: false,
                source_order_mode: false,
                alias_trace: None,
            };
            collect_binding_states(script, &mut context, &baseline, &execution_namespace)
        };
        outcome.post.opaque_binding_mutation || outcome.observed.opaque_binding_mutation
    }

    #[cfg(test)]
    fn rebound_names(&self) -> impl Iterator<Item = &String> {
        self.rebound_names.keys()
    }

    /// Resolve every terminal target a source spelling may invoke in
    /// `namespace`, including arguments prepended by alias chains.
    #[must_use]
    pub(crate) fn targets(&self, name: &str, namespace: &str) -> BTreeSet<ResolvedCommandTarget> {
        self.resolve_targets(name, namespace, &mut BTreeSet::new())
    }

    /// Whether `target` is only the interpreter's own handler for a command
    /// it does not have, run for a `name` this module never binds.
    pub(crate) fn is_unbound_fallback(
        &self,
        name: &str,
        namespace: &str,
        target: &ResolvedCommandTarget,
    ) -> bool {
        target.registry_backed
            && self.lookup_key(name, namespace).is_none()
            && self
                .unresolved_handlers(name, UnresolvedDispatch::Missing)
                .any(|handler| handler == nqn(&target.command))
    }

    /// The namespaces in which a runtime-selected namespace may find `head`:
    /// the global one, and for a relative head each that binds it.
    pub(crate) fn runtime_selected_namespaces(&self, head: &str) -> BTreeSet<String> {
        let mut namespaces = BTreeSet::from(["::".to_owned()]);
        if !head.starts_with("::") {
            let suffix = nqn(head);
            namespaces.extend(
                self.bindings
                    .keys()
                    .filter_map(|key| key.strip_suffix(&suffix))
                    .filter(|namespace| !namespace.is_empty())
                    .map(str::to_owned),
            );
        }
        namespaces
    }

    /// The retained procedure this invocation certainly dispatches, with its
    /// argument vector intact. Unknown, missing and registry alternatives
    /// prevent using a procedure body to predict the call's value.
    fn exact_procedure_call(&self, head: &str, namespace: &str) -> Option<String> {
        (!self.has_opaque_domain())
            .then(|| self.observed_procedure_call(head, namespace))
            .flatten()
    }

    /// [`Self::exact_procedure_call`] over the bindings the module spells: code
    /// it only runs as data (`eval $script`) is taken to rebind nothing, as
    /// [`crate::sccp::FoldTrust::ObservedBindings`] takes it.
    fn observed_procedure_call(&self, head: &str, namespace: &str) -> Option<String> {
        if !head.starts_with("::") && self.namespace_resolution.changed {
            return None;
        }
        let keys = self.source_keys(head, namespace);
        let [key] = keys.as_slice() else {
            return None;
        };
        let mut alternatives = self.bindings.get(key)?.iter();
        let MayBinding::Target(target) = alternatives.next()? else {
            return None;
        };
        (alternatives.next().is_none() && target.retained_definition && target.command == *key)
            .then(|| key.clone())
    }

    /// Whether invoking `name` in `namespace` may reach an implementation that
    /// cannot be named statically.
    #[must_use]
    pub(crate) fn target_may_be_unknown(&self, name: &str, namespace: &str) -> bool {
        self.has_opaque_domain() || self.target_resolution_may_be_unknown(name, namespace)
    }

    /// Whether the relative command head `head`, run in a namespace only the
    /// run time selects, reaches the registry's own command in every namespace
    /// the module's command table can name: the registry binds `::head`, no
    /// document declaration does, no transition of the module moves it, and
    /// the module binds nothing under the tail `head` in another namespace.
    ///
    /// Code the module cannot see may still install such a command in the
    /// namespace that runs the head; only a consumer that takes unseen code
    /// not to reach the frame ([`crate::unseen_effects::Policy::Lenient`])
    /// may read the head as the registry's command on this answer.
    #[must_use]
    pub(crate) fn relative_head_is_the_registry_command(&self, head: &str) -> bool {
        if head.is_empty() || head.contains("::") {
            return false;
        }
        let global = nqn(head);
        self.baseline.semantics.binding_names().contains(&global)
            && !self.baseline.declared.contains_key(&global)
            && self.bindings.iter().all(|(key, observed)| {
                if *key == global {
                    *observed == Self::unmodified_bindings(key, &self.baseline)
                } else {
                    tcl_syntax::naming::key_holder_and_tail(key).1 != head
                }
            })
    }

    /// Whether the head of a command that transitions bindings (`proc`,
    /// `rename`, `interp alias`) may not be the command its spelling names,
    /// so its transition may not happen: a transition moved a name nobody can
    /// name, or this spelling's own binding is unknown. Module-wide opacity
    /// (a package load, a glob import) leaves an untouched head its command,
    /// as [`Self::resolve_head`] judges it, so a literal `proc` after one
    /// still defines its procedure (#2914).
    fn transition_head_may_be_unknown(&self, name: &str, namespace: &str) -> bool {
        self.unnameable_rebinding_subject || self.target_resolution_may_be_unknown(name, namespace)
    }

    /// Whether this exact source spelling's resolved binding may be unknown,
    /// excluding unrelated module-wide opacity. Semantic effect consumers use
    /// this narrower query; runtime provenance still consumes
    /// [`Self::target_may_be_unknown`] and [`Self::has_opaque_domain`].
    #[must_use]
    pub(crate) fn target_resolution_may_be_unknown(&self, name: &str, namespace: &str) -> bool {
        self.resolve_target_may_be_unknown(name, namespace, &mut BTreeSet::new())
    }

    /// Whether invoking `name` in `namespace` may reach no implementation the
    /// module can name: the spelling is neither a command the registry ships
    /// for the dialect nor one the module binds, so Tcl dispatches it through
    /// the unresolved-command handler to whatever the running interpreter
    /// holds — a procedure of another file, an autoloaded one. What runs
    /// there is code the module does not contain.
    ///
    /// The narrower sibling of [`Self::target_resolution_may_be_unknown`],
    /// which answers for an implementation that exists and cannot be named:
    /// this one is true for an absent literal too, which that one leaves to
    /// the handler's own summary.
    #[must_use]
    pub(crate) fn may_dispatch_unresolved(&self, name: &str, namespace: &str) -> bool {
        self.dispatches_unresolved(name, namespace, &mut BTreeSet::new())
    }

    fn dispatches_unresolved(
        &self,
        name: &str,
        namespace: &str,
        visiting: &mut BTreeSet<String>,
    ) -> bool {
        let Some(key) = self.lookup_key(name, namespace) else {
            return !self.baseline.binds(&nqn(name));
        };
        if !visiting.insert(key.clone()) {
            return false;
        }
        // The module's binding is the join over its whole walk, so a
        // procedure defined part way through holds `Missing` beside its
        // target. A target the module names makes the head seen wherever it
        // is called after the definition; only a head with no target at all
        // is left to the handler.
        let mut named = false;
        let mut unresolved = false;
        for binding in self.bindings.get(&key).into_iter().flatten() {
            match binding {
                MayBinding::Unknown => unresolved = true,
                MayBinding::Missing => {}
                MayBinding::Target(target) if target.terminal => named = true,
                MayBinding::Target(target) => {
                    named = true;
                    unresolved |= self.dispatches_unresolved(&target.command, "::", visiting);
                }
            }
        }
        if !named {
            let falls_back = !name.starts_with("::")
                && namespace != "::"
                && key == tcl_syntax::naming::qualify(namespace, name);
            unresolved |= !falls_back || self.dispatches_unresolved(name, "::", visiting);
        }
        visiting.remove(&key);
        unresolved
    }

    fn lookup_key(&self, name: &str, namespace: &str) -> Option<String> {
        if name.starts_with("::") {
            let key = nqn(name);
            return self.bindings.contains_key(&key).then_some(key);
        }
        if namespace != "::" {
            let key = tcl_syntax::naming::qualify(namespace, name);
            if self.bindings.contains_key(&key) {
                return Some(key);
            }
        }
        let key = nqn(name);
        self.bindings.contains_key(&key).then_some(key)
    }

    /// Candidate source bindings for Tcl's local-then-global lookup. A local
    /// may-set containing `Missing` does not suppress global fallback.
    fn source_keys(&self, name: &str, namespace: &str) -> Vec<String> {
        if name.starts_with("::") || namespace == "::" {
            return vec![nqn(name)];
        }
        let local = tcl_syntax::naming::qualify(namespace, name);
        let global = nqn(name);
        let Some(bindings) = self.bindings.get(&local) else {
            return vec![if self.baseline.binds(&local) {
                local
            } else {
                global
            }];
        };
        let mut keys = Vec::new();
        if bindings
            .iter()
            .any(|binding| !matches!(binding, MayBinding::Missing))
        {
            keys.push(local);
        }
        if bindings.contains(&MayBinding::Missing) {
            keys.push(global);
        }
        keys
    }

    fn resolve_target_may_be_unknown(
        &self,
        name: &str,
        namespace: &str,
        visiting: &mut BTreeSet<String>,
    ) -> bool {
        let Some(key) = self.lookup_key(name, namespace) else {
            let key = nqn(name);
            if !self.baseline.binds(&key) {
                return self.unresolved_target_may_be_unknown(
                    name,
                    visiting,
                    UnresolvedDispatch::Missing,
                );
            }
            return self.baseline.may_autoload(&key)
                && self.unresolved_target_may_be_unknown(
                    name,
                    visiting,
                    UnresolvedDispatch::Autoloadable,
                );
        };
        if !visiting.insert(key.clone()) {
            return true;
        }
        let unknown = self
            .bindings
            .get(&key)
            .into_iter()
            .flatten()
            .any(|binding| match binding {
                MayBinding::Unknown => true,
                MayBinding::Missing
                    if !name.starts_with("::")
                        && namespace != "::"
                        && key == tcl_syntax::naming::qualify(namespace, name) =>
                {
                    self.resolve_target_may_be_unknown(name, "::", visiting)
                }
                MayBinding::Missing => self.unresolved_target_may_be_unknown(
                    name,
                    visiting,
                    UnresolvedDispatch::Missing,
                ),
                MayBinding::Target(target) if target.terminal => {
                    self.library_binding_may_autoload(&key, target)
                        && self.unresolved_target_may_be_unknown(
                            name,
                            visiting,
                            UnresolvedDispatch::Autoloadable,
                        )
                }
                MayBinding::Target(target) => {
                    self.resolve_target_may_be_unknown(&target.command, "::", visiting)
                }
            });
        visiting.remove(&key);
        unknown
    }

    fn library_binding_may_autoload(&self, key: &str, target: &ResolvedCommandTarget) -> bool {
        self.baseline.may_autoload(key)
            && target.registry_backed
            && target.prepended.is_empty()
            && nqn(&target.command) == key
    }

    /// While a library command could still be unloaded, add any replacement
    /// handler's effects to the library implementation's registry effects.
    /// The shipped handler's ordinary autoload path is represented by the
    /// registry implementation itself.
    fn unresolved_handlers(
        &self,
        missing_name: &str,
        dispatch: UnresolvedDispatch,
    ) -> impl Iterator<Item = &str> {
        let missing_key = nqn(missing_name);
        self.baseline
            .semantics
            .unresolved_command_handlers()
            .iter()
            .filter(move |handler| {
                **handler != missing_key
                    && (dispatch == UnresolvedDispatch::Missing
                        || self.bindings.contains_key(handler))
            })
            .map(String::as_str)
    }

    /// Whether Tcl's registry-declared unresolved-command fallback can reach
    /// an implementation whose effects are not statically bounded. A missing
    /// handler never dispatches recursively through itself.
    fn unresolved_target_may_be_unknown(
        &self,
        missing_name: &str,
        visiting: &mut BTreeSet<String>,
        dispatch: UnresolvedDispatch,
    ) -> bool {
        self.unresolved_handlers(missing_name, dispatch)
            .any(|handler| self.resolve_target_may_be_unknown(handler, "::", visiting))
    }

    /// Resolve Tcl's registry-declared unresolved-command fallback, retaining
    /// the missing command name as the argument Tcl appends to the handler's
    /// command prefix. A missing handler is terminal failure, not recursion.
    fn unresolved_targets(
        &self,
        missing_name: &str,
        visiting: &mut BTreeSet<String>,
        dispatch: UnresolvedDispatch,
    ) -> BTreeSet<ResolvedCommandTarget> {
        let mut resolved = BTreeSet::new();
        for handler in self.unresolved_handlers(missing_name, dispatch) {
            for mut terminal in self.resolve_targets(handler, "::", visiting) {
                if dispatch == UnresolvedDispatch::Autoloadable
                    && terminal.registry_backed
                    && terminal.prepended.is_empty()
                    && nqn(&terminal.command) == handler
                {
                    continue;
                }
                terminal.prepended.push(missing_name.to_owned());
                resolved.insert(terminal);
            }
        }
        resolved
    }

    fn resolve_targets(
        &self,
        name: &str,
        namespace: &str,
        visiting: &mut BTreeSet<String>,
    ) -> BTreeSet<ResolvedCommandTarget> {
        let Some(key) = self.lookup_key(name, namespace) else {
            let key = nqn(name);
            if !self.baseline.binds(&key) {
                return self.unresolved_targets(name, visiting, UnresolvedDispatch::Missing);
            }
            let mut resolved = BTreeSet::from([ResolvedCommandTarget {
                command: name.to_owned(),
                prepended: Vec::new(),
                registry_backed: true,
                terminal: true,
                retained_definition: false,
            }]);
            if self.baseline.may_autoload(&key) {
                resolved.extend(self.unresolved_targets(
                    name,
                    visiting,
                    UnresolvedDispatch::Autoloadable,
                ));
            }
            return resolved;
        };
        if !visiting.insert(key.clone()) {
            return BTreeSet::new();
        }
        let mut resolved = BTreeSet::new();
        for binding in self.bindings.get(&key).into_iter().flatten() {
            match binding {
                MayBinding::Missing
                    if !name.starts_with("::")
                        && namespace != "::"
                        && key == tcl_syntax::naming::qualify(namespace, name) =>
                {
                    resolved.extend(self.resolve_targets(name, "::", visiting));
                }
                MayBinding::Target(target) if target.terminal => {
                    if self.library_binding_may_autoload(&key, target) {
                        resolved.extend(self.unresolved_targets(
                            name,
                            visiting,
                            UnresolvedDispatch::Autoloadable,
                        ));
                    }
                    resolved.insert(target.clone());
                }
                MayBinding::Target(target) => {
                    // Alias targets execute in the target interpreter's global
                    // command namespace, independent of the source namespace.
                    for mut terminal in self.resolve_targets(&target.command, "::", visiting) {
                        terminal.prepended.extend(target.prepended.iter().cloned());
                        resolved.insert(terminal);
                    }
                }
                MayBinding::Missing => {
                    resolved.extend(self.unresolved_targets(
                        name,
                        visiting,
                        UnresolvedDispatch::Missing,
                    ));
                }
                MayBinding::Unknown => {}
            }
        }
        visiting.remove(&key);
        resolved
    }

    /// Replace sparse binding entries without detaching a shared state when
    /// every requested value is already present.
    fn replace_bindings(
        &mut self,
        bindings: impl IntoIterator<Item = (String, BTreeSet<MayBinding>)>,
    ) -> bool {
        let mut changed = false;
        for (key, value) in bindings {
            changed |= self.bindings.insert(key, value);
        }
        changed
    }

    fn replace(&mut self, key: String, bindings: BTreeSet<MayBinding>) {
        self.replace_bindings([(key, bindings)]);
    }

    /// Join one known-changed binding into the historical may-state. The
    /// ordinary lattice join handles arbitrary branches; a deterministic
    /// registry transition already identifies its exact key and should not
    /// rescan every unchanged binding merely to publish that one delta.
    fn join_binding_from(&mut self, other: &Self, key: &str) -> bool {
        let mut joined = self.bindings_or_unmodified(key);
        joined.extend(other.bindings_or_unmodified(key));
        self.replace_bindings([(key.to_owned(), joined)])
    }

    fn bindings_or_unmodified(&self, key: &str) -> BTreeSet<MayBinding> {
        self.bindings
            .get(key)
            .cloned()
            .unwrap_or_else(|| Self::unmodified_bindings(key, &self.baseline))
    }

    fn remove(&mut self, key: String) {
        self.replace(key, BTreeSet::from([MayBinding::Missing]));
    }

    fn unmodified_bindings(key: &str, baseline: &BindingBaseline) -> BTreeSet<MayBinding> {
        if baseline.binds(key) {
            BTreeSet::from([MayBinding::Target(ResolvedCommandTarget {
                command: key.to_owned(),
                prepended: Vec::new(),
                registry_backed: true,
                terminal: true,
                retained_definition: false,
            })])
        } else {
            // A name first introduced by this module did not exist on the
            // pre-transition path. Treating it as an executable self-target
            // invents a user command and makes an exact alias spuriously
            // opaque when the before/after states are joined.
            BTreeSet::from([MayBinding::Missing])
        }
    }

    /// Whether joining `other` leaves `key`'s published entry as it is.
    fn absorbs(&self, other: &Self, key: &str) -> bool {
        let Some(ours) = self.bindings.get(key) else {
            return false;
        };
        match other.bindings.get(key) {
            Some(theirs) => theirs.is_subset(ours),
            None if self.baseline.binds(key) => {
                Self::unmodified_bindings(key, &self.baseline).is_subset(ours)
            }
            None => ours.contains(&MayBinding::Missing),
        }
    }

    /// Whether joining `other` adds no binding and no name.
    fn holds(&self, other: &Self) -> bool {
        let names = |state: &Self| {
            [
                state.rebound_names.clone(),
                state.proc_rebound_names.clone(),
                state.namespace_resolution.rebound_names.clone(),
                state.namespace_resolution.opaque_namespaces.clone(),
            ]
        };
        self.bindings
            .differing_keys(&other.bindings)
            .all(|key| self.absorbs(other, key))
            && names(self)
                .iter_mut()
                .zip(&names(other))
                .all(|(ours, theirs)| !ours.union(theirs, None))
    }

    /// Join two sparse states sharing one immutable registry baseline.
    ///
    /// The boolean lets callers avoid publishing an observational history
    /// entry when a transition's alternatives made no lattice change.
    fn join(&mut self, other: &Self) -> bool {
        let changed = self.join_facts(other, None);
        let joined = self.joined_entries(other, self.bindings.differing_keys(&other.bindings));
        self.replace_bindings(joined) || changed
    }

    /// [`Self::join`] where `self` holds all of `held` already: only the names
    /// `other` binds differently from `held` can add anything.
    fn join_beside(&mut self, other: &Self, held: &Self) {
        self.join_facts(other, Some(held));
        let joined = self.joined_entries(other, other.bindings.differing_keys(&held.bindings));
        self.replace_bindings(joined);
    }

    /// [`Self::join`] with the effects of the module's procedures, which every
    /// user call joins again.
    fn join_effects(&mut self, effects: &Self) {
        match self.joined_effects.take() {
            Some(last) if last.effects.shares_all_with(&effects.bindings) => {
                self.join_facts(effects, None);
                let joined =
                    self.joined_entries(effects, self.bindings.differing_keys(&last.joined));
                self.replace_bindings(joined);
            }
            _ => {
                self.join(effects);
            }
        }
        self.holds_effects(effects);
    }

    /// Note that this state holds all of `effects`.
    fn holds_effects(&mut self, effects: &Self) {
        self.joined_effects = Some(JoinedEffects {
            effects: effects.bindings.clone(),
            joined: self.bindings.clone(),
        });
    }

    fn joined_entries<'k>(
        &self,
        other: &Self,
        keys: impl Iterator<Item = &'k String>,
    ) -> Vec<(String, BTreeSet<MayBinding>)> {
        keys.filter(|key| !self.absorbs(other, key))
            .map(|key| {
                let mut bindings = self.bindings_or_unmodified(key);
                bindings.extend(other.bindings_or_unmodified(key));
                (key.clone(), bindings)
            })
            .collect()
    }

    /// The part of [`Self::join`] beside the binding entries. `self` holds the
    /// names of `held` already.
    fn join_facts(&mut self, other: &Self, held: Option<&Self>) -> bool {
        debug_assert!(
            Arc::ptr_eq(&self.baseline, &other.baseline),
            "a binding analysis may only join states from one registry baseline"
        );
        let mut changed = false;
        if other.opaque_domain && !self.opaque_domain {
            self.opaque_domain = true;
            changed = true;
        }
        if other.opaque_binding_mutation && !self.opaque_binding_mutation {
            self.opaque_binding_mutation = true;
            changed = true;
        }
        if other.opaque_except_computed_heads && !self.opaque_except_computed_heads {
            self.opaque_except_computed_heads = true;
            changed = true;
        }
        if other.dynamic_proc_binding && !self.dynamic_proc_binding {
            self.dynamic_proc_binding = true;
            changed = true;
        }
        if other.unnameable_rebinding_subject && !self.unnameable_rebinding_subject {
            self.unnameable_rebinding_subject = true;
            changed = true;
        }
        if other.unnameable_definition && !self.unnameable_definition {
            self.unnameable_definition = true;
            changed = true;
        }
        if other.external_file_may_rebind && !self.external_file_may_rebind {
            self.external_file_may_rebind = true;
            changed = true;
        }
        changed |= self.namespace_resolution.join(
            &other.namespace_resolution,
            held.map(|held| &held.namespace_resolution),
        );
        if !Arc::ptr_eq(&self.procedure_bodies, &other.procedure_bodies)
            && self.procedure_bodies != other.procedure_bodies
        {
            changed |= self.extend_procedure_bodies(other.procedure_bodies.iter().cloned());
        }
        changed |= self
            .rebound_names
            .union(&other.rebound_names, held.map(|held| &held.rebound_names));
        changed |= self.proc_rebound_names.union(
            &other.proc_rebound_names,
            held.map(|held| &held.proc_rebound_names),
        );
        if other.has_redefined_procedures && !self.has_redefined_procedures {
            self.has_redefined_procedures = true;
            changed = true;
        }
        if !Arc::ptr_eq(&self.existing_namespaces, &other.existing_namespaces)
            && self.existing_namespaces != other.existing_namespaces
        {
            let common: BTreeSet<String> = self
                .existing_namespaces
                .intersection(&other.existing_namespaces)
                .cloned()
                .collect();
            if common.len() != self.existing_namespaces.len() {
                self.existing_namespaces = Arc::new(common);
                changed = true;
            }
        }
        changed
    }
}

#[derive(Default)]
struct DiscardedProcedureHistory {
    modules: Vec<Module>,
    rebound_names: BTreeSet<String>,
    opaque: bool,
}

/// Recover the bodies which [`Module::procedures`] cannot retain when one
/// statically named procedure is defined more than once. The declaration
/// statements remain in executable IR, so typed procedure-definition
/// provenance can distinguish a readable discarded body from a genuinely
/// unavailable one. Readable bodies are lowered and walked like every retained
/// procedure body; only an unreadable history widens the whole command domain.
fn discarded_procedure_history(
    module: &Module,
    registry: &CommandRegistry,
) -> DiscardedProcedureHistory {
    fn walk(
        script: &Script,
        namespace: &crate::ir_helpers::ExecutionNamespace,
        retained_procedures: &HashSet<(String, tcl_lexer::Span)>,
        registry: &CommandRegistry,
        occurrences: &mut HashMap<String, usize>,
        history: &mut DiscardedProcedureHistory,
        depth: u32,
    ) {
        if crate::optimiser::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
            history.opaque = true;
            return;
        }
        for stmt in &script.statements {
            if let Some((name, body)) = procedure_declaration(stmt, registry) {
                let crate::ir_helpers::ExecutionNamespace::Exact(declaration_namespace) = namespace
                else {
                    // A caller-selected frame makes an otherwise literal
                    // procedure name runtime-dependent.
                    history.opaque = true;
                    continue;
                };
                let qname = tcl_syntax::naming::qualify(declaration_namespace, &name);
                let count = occurrences.entry(qname.clone()).or_default();
                *count += 1;
                if *count > 1 {
                    history.rebound_names.insert(qname.clone());
                }
                let represented_exactly =
                    retained_procedures.contains(&(qname.clone(), stmt.span()));
                if represented_exactly {
                    // The retained body is already one of `module`'s
                    // executable roots. An unreadable source body, however,
                    // may have lowered to an empty placeholder and cannot be
                    // treated as an exact no-op.
                    if body.is_none() {
                        history.opaque = true;
                    }
                } else if let Some(body) = body {
                    let recovered = lower_recovered_procedure_body(&body, &qname, registry);
                    // A second generation of discarded bodies is not
                    // available from the parent module's declaration
                    // history. Preserve soundness rather than recursively
                    // guessing which nested definition survived.
                    history.opaque |= !recovered.redefined_procedures.is_empty();
                    history.modules.push(recovered);
                } else {
                    history.opaque = true;
                }
            }

            for (body, body_namespace) in
                crate::ir_helpers::nested_execution_bodies(stmt, namespace)
            {
                walk(
                    body,
                    &body_namespace,
                    retained_procedures,
                    registry,
                    occurrences,
                    history,
                    depth + 1,
                );
            }
        }
    }

    let mut history = DiscardedProcedureHistory::default();
    if module.procedure_compilation == crate::ir::ProcedureCompilation::AtFirstCall {
        history.opaque = true;
        return history;
    }
    let retained_procedures = module
        .procedures
        .iter()
        .map(|(qname, procedure)| (qname.clone(), procedure.span))
        .collect();
    let mut occurrences = HashMap::new();
    // Keep body units here: namespace/apply barriers do not retain their body
    // as nested statement IR, so each separately lowered body unit is the one
    // place this declaration-history scan can see definitions inside it.
    for (script, namespace) in module.executable_script_roots() {
        walk(
            script,
            &namespace,
            &retained_procedures,
            registry,
            &mut occurrences,
            &mut history,
            0,
        );
    }
    history
}

fn procedure_declaration(
    stmt: &Statement,
    registry: &CommandRegistry,
) -> Option<(String, Option<String>)> {
    use tcl_registry::SemanticOperationId;
    use tcl_registry::hooks::LoweringHookId;

    let (Statement::Call {
        command,
        args,
        tokens,
        ..
    }
    | Statement::Barrier {
        command,
        args,
        tokens,
        ..
    }) = stmt
    else {
        return None;
    };
    let facts = invocation_facts(stmt, registry)?;
    if facts.operation != SemanticOperationId::StructuredLowering(LoweringHookId::Proc) {
        return None;
    }
    let name = facts
        .state_transitions
        .declared()?
        .command_bindings()
        .find_map(|transition| match transition {
            CommandBindingTransition::Define { name, kind }
                if *kind == CommandBindingDefinitionKind::Procedure =>
            {
                name.literal()
            }
            _ => None,
        })?;
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let body_index = registry
        .arg_indices_for_role(command, &arg_refs, tcl_registry::ArgRole::Body)
        .into_iter()
        .next();
    let body = body_index.and_then(|index| {
        tokens
            .as_ref()?
            .words()
            .get(index + 1)
            .and_then(|word| crate::registry_invocation::invocation_word(word).literal())
            .map(str::to_owned)
    });
    Some((name.to_owned(), body))
}

/// Insert `namespace` (canonical) and every ancestor below `::`.
fn insert_namespace_lineage(namespaces: &mut BTreeSet<String>, namespace: &str) {
    let mut current = namespace;
    while !current.is_empty() && current != "::" && namespaces.insert(current.to_owned()) {
        current = tcl_syntax::naming::key_holder_and_tail(current).0;
    }
}

fn procedure_namespace(qname: &str) -> String {
    let (holder, _) = tcl_syntax::naming::key_holder_and_tail(qname);
    if holder.is_empty() {
        "::".to_owned()
    } else {
        holder.to_owned()
    }
}

fn lower_recovered_procedure_body(body: &str, qname: &str, registry: &CommandRegistry) -> Module {
    let body_namespace = procedure_namespace(qname);
    let config = registry
        .profile()
        .map_or_else(tcl_lexer::LexerConfig::default, |profile| {
            tcl_lexer::LexerConfig::from_grammar(profile.grammar)
        });
    let mut lowerer =
        crate::lowering::Lowerer::with_config(registry, config).with_dialect(registry.profile());
    let unrooted = body_namespace.strip_prefix("::").unwrap_or(&body_namespace);
    lowerer.lower_procedure_target(body, unrooted);
    lowerer.finish_module_before_callbacks(body)
}

struct BindingWalkOutcome {
    /// State reachable after the script completes.
    post: ModuleCommandBindings,
    /// Union of states observed after executable invocations within the
    /// script. This is queryable history, never a replay entry state.
    observed: ModuleCommandBindings,
}

/// Source-order command states for one executable script root. The two
/// snapshots distinguish substitutions, which run before the host command,
/// from the direct invocation itself.
#[derive(Debug, Clone, Default)]
pub(crate) struct SourceBindingTimeline {
    states: HashMap<tcl_lexer::Span, StatementBindingStates>,
    procedure_calls: HashMap<tcl_lexer::Span, BTreeMap<String, Option<String>>>,
    /// The same calls over the bindings the module spells
    /// ([`ModuleCommandBindings::observed_procedure_call`]).
    observed_calls: HashMap<tcl_lexer::Span, BTreeMap<String, Option<String>>>,
    root_namespace: Option<crate::ir::ExecutionNamespace>,
    mixed_namespaces: bool,
    /// State after this source root completes. This is not historical
    /// observation: a procedure defined late in the root can begin from it,
    /// while a procedure defined earlier joins it with the suffix it could
    /// have observed after becoming callable.
    post: Option<ModuleCommandBindings>,
}

/// What a procedure body may find when it first runs, by how far the load of
/// its source root has got ([`SourceBindingTimeline::body_entries`]).
pub(crate) struct BodyEntryStates {
    /// The state from each statement's start on, in source order.
    from_start: Vec<(u32, ModuleCommandBindings)>,
    /// The state once the root has completed.
    completed: ModuleCommandBindings,
}

impl BodyEntryStates {
    /// States a procedure body may enter when it first runs after source
    /// position `after`: its defining command's start, or a later point
    /// before which the load cannot invoke it
    /// ([`crate::interprocedural::DefinitionReach::body_runs_after`]).
    pub(crate) fn after(&self, after: u32) -> &ModuleCommandBindings {
        let next = self
            .from_start
            .partition_point(|(start, _)| *start <= after);
        self.from_start
            .get(next)
            .map_or(&self.completed, |(_, state)| state)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct StatementBindingStates {
    before_substitutions: ModuleCommandBindings,
    before_direct_call: Option<ModuleCommandBindings>,
}

impl SourceBindingTimeline {
    /// Combine the targets observed at every site of each written head. The
    /// result is usable by value consumers whose query has no source span.
    /// The second map holds the same over the bindings the module spells.
    pub(crate) fn into_procedure_calls(self) -> [BTreeMap<String, Option<String>>; 2] {
        let mixed_namespaces = self.mixed_namespaces;
        [self.procedure_calls, self.observed_calls].map(|sites| {
            let mut calls = BTreeMap::new();
            for (head, target) in sites.into_values().flatten() {
                if !mixed_namespaces || head.starts_with("::") {
                    merge_procedure_call(&mut calls, &head, target);
                }
            }
            calls
        })
    }

    fn record_procedure_call(
        &mut self,
        span: tcl_lexer::Span,
        head: &str,
        bindings: &ModuleCommandBindings,
        namespace: &crate::ir::ExecutionNamespace,
    ) {
        if !head.starts_with("::") && self.root_namespace.as_ref() != Some(namespace) {
            self.mixed_namespaces = true;
            return;
        }
        let Some(namespace) = namespace.for_head(head) else {
            return;
        };
        if bindings.procedure_bodies.is_empty()
            || crate::naming::resolve_command_with::<&str, _>(namespace, &[], head, |name| {
                bindings.procedure_bodies.contains(name)
            })
            .is_none()
        {
            return;
        }
        let observed = bindings.observed_procedure_call(head, namespace);
        let exact = (!bindings.has_opaque_domain())
            .then(|| observed.clone())
            .flatten();
        merge_procedure_call(self.procedure_calls.entry(span).or_default(), head, exact);
        merge_procedure_call(self.observed_calls.entry(span).or_default(), head, observed);
    }

    fn join_procedure_calls(
        &mut self,
        span: tcl_lexer::Span,
        state: &ModuleCommandBindings,
        namespace: &crate::ir::ExecutionNamespace,
    ) {
        let join =
            |sites: &mut HashMap<_, BTreeMap<String, Option<String>>>,
             call: fn(&ModuleCommandBindings, &str, &str) -> Option<String>| {
                for (head, target) in sites.get_mut(&span).into_iter().flatten() {
                    if target.is_some()
                        && namespace
                            .for_head(head)
                            .and_then(|namespace| call(state, head, namespace))
                            != *target
                    {
                        *target = None;
                    }
                }
            };
        join(
            &mut self.procedure_calls,
            ModuleCommandBindings::exact_procedure_call,
        );
        join(
            &mut self.observed_calls,
            ModuleCommandBindings::observed_procedure_call,
        );
    }

    /// The states procedure bodies may enter at each point of the load.
    ///
    /// Source snapshots before a body's definition are deliberately excluded:
    /// a later `proc eval` has replaced the builtin before a later `proc p`
    /// first becomes callable. The source suffix and final post-state retain
    /// temporary and terminal transitions that occur after `p` is available.
    /// The closed root-boundary state adds independently executable roots
    /// without replaying the module's earlier historical observations.
    ///
    /// The states are joined from the last statement back, each with only what
    /// differs from the one joined before it, so a file of many procedures
    /// does not compare them all at each statement.
    pub(crate) fn body_entries(&self, module: &ModuleCommandBindings) -> Option<BodyEntryStates> {
        let post = self.post.as_ref()?;
        let mut boundary = module.clone();
        boundary.bindings.clone_from(&module.root_boundary_bindings);
        let mut joined = post.clone();
        joined.join_effects(&boundary);
        let completed = joined.clone();

        let mut by_start: BTreeMap<u32, Vec<&StatementBindingStates>> = BTreeMap::new();
        for (span, states) in &self.states {
            by_start.entry(span.start()).or_default().push(states);
        }
        let mut held = post;
        let mut from_start = Vec::with_capacity(by_start.len());
        for (start, states) in by_start.into_iter().rev() {
            for states in states {
                for state in
                    std::iter::once(&states.before_substitutions).chain(&states.before_direct_call)
                {
                    joined.join_beside(state, held);
                    held = state;
                }
            }
            joined.holds_effects(&boundary);
            from_start.push((start, joined.clone()));
        }
        from_start.reverse();
        Some(BodyEntryStates {
            from_start,
            completed,
        })
    }

    fn join_region(
        &mut self,
        script: &Script,
        state: &ModuleCommandBindings,
        namespace: &crate::ir::ExecutionNamespace,
    ) {
        crate::ir::for_each_statement(script, &mut |stmt| {
            self.record_before_substitutions(stmt.span(), state);
            self.record_before_direct_call(stmt.span(), state);
            self.join_procedure_calls(stmt.span(), state, namespace);
        });
    }

    fn record_before_substitutions(
        &mut self,
        span: tcl_lexer::Span,
        state: &ModuleCommandBindings,
    ) {
        self.record(span, state, true);
    }

    fn record_before_direct_call(&mut self, span: tcl_lexer::Span, state: &ModuleCommandBindings) {
        self.record(span, state, false);
    }

    fn record(
        &mut self,
        span: tcl_lexer::Span,
        state: &ModuleCommandBindings,
        substitutions: bool,
    ) {
        if let Some(existing) = self.states.get_mut(&span) {
            if substitutions {
                if !existing.before_substitutions.same_state(state) {
                    existing.before_substitutions.join(state);
                }
            } else {
                match &mut existing.before_direct_call {
                    Some(before_direct_call) => {
                        if !before_direct_call.same_state(state) {
                            before_direct_call.join(state);
                        }
                    }
                    None => existing.before_direct_call = Some(state.clone()),
                }
            }
        } else {
            self.states.insert(
                span,
                StatementBindingStates {
                    before_substitutions: state.clone(),
                    before_direct_call: (!substitutions).then(|| state.clone()),
                },
            );
        }
    }

    pub(crate) fn before_substitutions(
        &self,
        span: tcl_lexer::Span,
    ) -> Option<&ModuleCommandBindings> {
        self.states
            .get(&span)
            .map(|states| &states.before_substitutions)
    }

    pub(crate) fn before_direct_call(
        &self,
        span: tcl_lexer::Span,
    ) -> Option<&ModuleCommandBindings> {
        self.states
            .get(&span)
            .and_then(|states| states.before_direct_call.as_ref())
    }
}

fn merge_procedure_call(
    calls: &mut BTreeMap<String, Option<String>>,
    head: &str,
    target: Option<String>,
) {
    if let Some(prior) = calls.get_mut(head) {
        if *prior != target {
            *prior = None;
        }
    } else {
        calls.insert(head.to_owned(), target);
    }
}

/// Shared ownership for a binding walk. Normal historical analysis leaves the
/// timeline absent; source-order projection records statement snapshots.
struct BindingWalkContext<'a> {
    registry: &'a CommandRegistry,
    retained_roots: &'a mut RetainedBindingRoots,
    timeline: Option<&'a mut SourceBindingTimeline>,
    /// Original IR definitions for this replay. The published binding state
    /// retains only whether an installed definition matches one of these.
    retained_procedures: Option<&'a HashMap<String, Procedure>>,
    source_order_mode: bool,
    at_load_entry: bool,
    alias_trace: Option<&'a Cell<bool>>,
}

/// Invocation-local walk state shared by direct and readable-body transfers.
struct InvocationBindingContext<'a> {
    retained_roots: &'a mut RetainedBindingRoots,
    retained_procedures: Option<&'a HashMap<String, Procedure>>,
    source_order_mode: bool,
    first_load_command: bool,
    alias_trace: Option<&'a Cell<bool>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct RetainedBindingRoot {
    /// A recovered body must outlive the temporary `Module` used to lower
    /// it, but fixpoint snapshots need only duplicate a handle, not its full
    /// IR tree.
    script: Arc<Script>,
    namespace: crate::ir::ExecutionNamespace,
}

/// Monotone inventory of callable roots discovered while replaying exact,
/// readable Tcl. It is intentionally separate from [`ModuleCommandBindings`]:
/// roots control the fixpoint worklist, while the published lattice and memo
/// identity contain only observable command-table state.
#[derive(Default)]
struct RetainedBindingRoots {
    roots: Vec<RetainedBindingRoot>,
    seen: HashSet<RetainedBindingRoot>,
    evaluated_bodies: HashMap<crate::ir::ExecutionNamespace, Vec<RetainedEvaluatedBody>>,
    read: ReadScripts,
}

struct RetainedEvaluatedBody {
    span: tcl_lexer::Span,
    source: String,
    script: Arc<crate::ir::Script>,
}

impl RetainedBindingRoots {
    fn reading(read: &ReadScripts) -> Self {
        Self {
            read: read.clone(),
            ..Self::default()
        }
    }

    /// Keep the recovered procedure and its executable roots. Return whether
    /// its procedure inventory was already complete.
    fn retain_recovered_procedure(
        &mut self,
        bindings: &mut ModuleCommandBindings,
        qname: &str,
        module: &Module,
    ) -> bool {
        let inventory_was_complete = !module.oo_evidence.unretained_executable_roots
            && std::iter::once(qname)
                .chain(module.procedures.keys().map(String::as_str))
                .all(|name| bindings.procedure_bodies.contains(name));
        if module.oo_evidence.unretained_executable_roots {
            bindings.mark_opaque_binding_mutation();
        }
        bindings.extend_procedure_bodies(
            std::iter::once(qname.to_owned()).chain(module.procedures.keys().cloned()),
        );
        self.extend_module_roots(module, false);
        inventory_was_complete
    }

    fn insert(&mut self, script: &Script, namespace: crate::ir::ExecutionNamespace) {
        let root = RetainedBindingRoot {
            script: Arc::new(script.clone()),
            namespace,
        };
        if self.seen.insert(root.clone()) {
            self.roots.push(root);
        }
    }

    /// Retain every non-top root, or every root when `skip_top` is false.
    fn extend_module_roots(&mut self, module: &Module, skip_top: bool) {
        // Evaluated bodies keep their owning source location so identical Tcl
        // text lowered under different command states cannot collide. The
        // binding walk selects one only from inside the invocation currently
        // being replayed.
        let mut body_units: Vec<_> = module.body_units.iter().collect();
        body_units.sort_by(|a, b| {
            a.1.span
                .start()
                .cmp(&b.1.span.start())
                .then_with(|| a.0.cmp(b.0))
        });
        for (qname, unit) in body_units {
            let Ok(start) = usize::try_from(unit.span.start()) else {
                continue;
            };
            let Ok(end) = usize::try_from(unit.span.end()) else {
                continue;
            };
            let Some(source) = module.source.get(start..end) else {
                continue;
            };
            let (holder, _) = tcl_syntax::naming::key_holder_and_tail(qname);
            let namespace =
                crate::ir::ExecutionNamespace::exact(if holder.is_empty() { "::" } else { holder });
            self.evaluated_bodies
                .entry(namespace)
                .or_default()
                .push(RetainedEvaluatedBody {
                    span: unit.span,
                    source: source.to_owned(),
                    script: Arc::new(unit.body.clone()),
                });
        }
        for (script, namespace) in module
            .independent_executable_script_roots()
            .into_iter()
            .skip(usize::from(skip_top))
        {
            self.insert(script, namespace);
        }
    }

    fn evaluated_body(
        &self,
        source: &str,
        namespace: &crate::ir::ExecutionNamespace,
        invocation_span: tcl_lexer::Span,
    ) -> Option<Arc<crate::ir::Script>> {
        self.evaluated_bodies
            .get(namespace)?
            .iter()
            .find_map(|body| {
                (body.source == source
                    && body.span.start() >= invocation_span.start()
                    && body.span.end() <= invocation_span.end())
                .then(|| Arc::clone(&body.script))
            })
    }

    fn len(&self) -> usize {
        self.roots.len()
    }

    fn snapshot(&self) -> Vec<RetainedBindingRoot> {
        self.roots.clone()
    }
}

/// The union of the states a walk observed.
struct ObservedStates {
    union: ModuleCommandBindings,
    /// The last of them. The union holds it, so the next adds only the names
    /// it binds differently.
    last: ModuleCommandBindings,
}

fn observe_binding_state(observed: &mut Option<ObservedStates>, current: &ModuleCommandBindings) {
    if let Some(observed) = observed {
        // A call with no command-table transition is still an executable
        // observation (the caller's final fallback covers that state), but
        // it must not repeatedly merge an identical sparse lattice point.
        if !observed.last.same_state(current) {
            observed.union.join_beside(current, &observed.last);
            observed.last.clone_from(current);
        }
    } else {
        *observed = Some(ObservedStates {
            union: current.clone(),
            last: current.clone(),
        });
    }
}

// Flow-sensitive recursive join over every structured IR form.
#[allow(clippy::too_many_lines)]
fn collect_binding_states(
    script: &Script,
    context: &mut BindingWalkContext<'_>,
    initial: &ModuleCommandBindings,
    namespace: &crate::ir::ExecutionNamespace,
) -> BindingWalkOutcome {
    // Recursive walker keeps branch joins and side effects together.
    #[allow(clippy::too_many_lines)]
    fn walk(
        script: &Script,
        context: &mut BindingWalkContext<'_>,
        current: &mut ModuleCommandBindings,
        observed: &mut Option<ObservedStates>,
        namespace: &crate::ir_helpers::ExecutionNamespace,
        depth: u32,
    ) {
        if crate::optimiser::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
            current.mark_opaque_binding_mutation();
            observe_binding_state(observed, current);
            return;
        }
        // Typed-lowering sites are sparse sidecars, but a large generated
        // script can have many statements and many sites. Index them once for
        // this script instead of scanning every site for every statement.
        // Keep the index borrowed: a repeated synthetic statement span still
        // observes every site attached to that source command, exactly as the
        // former filter loop did.
        let mut binding_sites_by_span: HashMap<_, Vec<_>> = HashMap::new();
        for site in script.command_binding_sites.iter() {
            binding_sites_by_span
                .entry(site.span)
                .or_default()
                .push(site);
        }
        let statement_spans: HashSet<_> = script.statements.iter().map(Statement::span).collect();
        for (index, stmt) in script.statements.iter().enumerate() {
            let source_order_entry = context.source_order_mode.then(|| current.clone());
            if let Some(timeline) = &mut context.timeline {
                timeline.record_before_substitutions(stmt.span(), current);
            }
            let conditional_substitutions = context.source_order_mode
                && crate::ir_helpers::evaluated_command_substitution_surfaces(
                    stmt,
                    context.registry,
                )
                .conditional;
            if apply_embedded_transitions(stmt, context, current, namespace) {
                observe_binding_state(observed, current);
            }
            if conditional_substitutions && let Some(before) = &source_order_entry {
                current.keep_namespaces_of(before);
            }
            if conditional_substitutions
                && source_order_entry
                    .as_ref()
                    .is_some_and(|before| !before.same_state(current))
            {
                // `&&`, `||`, ternary arms, and later elseif conditions have
                // a skipped path. A flat recovered invocation list cannot
                // select one, so retain only the bounded region uncertainty.
                current.mark_opaque_binding_mutation();
                // Embedded-barrier projection replays from this statement's
                // pre-substitution snapshot. Join the uncertainty there too,
                // so a later substitution in the same expression cannot rely
                // on the flat replay having taken an optional transition.
                if let Some(timeline) = &mut context.timeline {
                    timeline.record_before_substitutions(stmt.span(), current);
                    timeline.join_procedure_calls(stmt.span(), current, namespace);
                }
            }
            if let Some(timeline) = &mut context.timeline {
                timeline.record_before_direct_call(stmt.span(), current);
                if let Statement::Call {
                    tokens: Some(tokens),
                    ..
                }
                | Statement::Barrier {
                    tokens: Some(tokens),
                    ..
                } = stmt
                    && tokens.synthetic.is_none()
                    && let Some(head) = tokens.words().first()
                    && let Some(head) = crate::registry_invocation::invocation_word(head).literal()
                {
                    timeline.record_procedure_call(stmt.span(), head, current, namespace);
                }
            }
            let mut binding_site_widened = false;
            for site in binding_sites_by_span
                .get(&stmt.span())
                .into_iter()
                .flatten()
            {
                match command_binding_site_target(site, current, namespace, context.registry, true)
                {
                    SiteTarget::TheBuiltin => continue,
                    // A typed statement whose head the module bound to one
                    // of its procedures calls it, as a direct call would
                    // (#2408).
                    SiteTarget::UserProcedure if context.source_order_mode => {
                        current.mark_source_order_user_procedure_call();
                    }
                    SiteTarget::UserProcedure => {}
                    SiteTarget::Unknown => current.mark_opaque_resolution(),
                }
                binding_site_widened = true;
            }
            if binding_site_widened {
                observe_binding_state(observed, current);
            }
            if let Statement::Call { command, .. } | Statement::Barrier { command, .. } = stmt {
                if crate::realm::HeadSpelling::of_statement(stmt, context.registry).is_computed() {
                    current.mark_computed_head_call();
                    observe_binding_state(observed, current);
                } else if let Some(statement_namespace) = namespace.for_head(command) {
                    let mut invocation_context = InvocationBindingContext {
                        retained_roots: context.retained_roots,
                        retained_procedures: context.retained_procedures,
                        source_order_mode: context.source_order_mode,
                        first_load_command: context.at_load_entry && depth == 0 && index == 0,
                        alias_trace: context.alias_trace,
                    };
                    let observation_was_updated = apply_may_invocation_transitions(
                        stmt,
                        context.registry,
                        current,
                        observed,
                        statement_namespace,
                        namespace,
                        &mut invocation_context,
                    );
                    if !observation_was_updated {
                        observe_binding_state(observed, current);
                    }
                } else {
                    current.mark_opaque_resolution();
                    observe_binding_state(observed, current);
                }
            }
            match stmt {
                Statement::Block { .. } | Statement::UpFrame { .. } => {
                    for (body, body_namespace) in
                        crate::ir_helpers::nested_execution_bodies(stmt, namespace)
                    {
                        walk(body, context, current, observed, &body_namespace, depth + 1);
                    }
                }
                Statement::If {
                    clauses, else_body, ..
                } => {
                    let incoming = current.clone();
                    let mut joined: Option<ModuleCommandBindings> = None;
                    for body in clauses.iter().map(|clause| &clause.body).chain(else_body) {
                        let mut branch = incoming.clone();
                        walk(body, context, &mut branch, observed, namespace, depth + 1);
                        if let Some(state) = &mut joined {
                            if !state.same_state(&branch) {
                                state.join(&branch);
                            }
                        } else {
                            joined = Some(branch);
                        }
                    }
                    if else_body.is_none() {
                        if let Some(state) = &mut joined {
                            if !state.same_state(&incoming) {
                                state.join(&incoming);
                            }
                        } else {
                            joined = Some(incoming.clone());
                        }
                    }
                    *current = joined.unwrap_or(incoming);
                    observe_binding_state(observed, current);
                }
                _ => {
                    for body in nested_bodies(stmt) {
                        let incoming = current.clone();
                        let mut branch = incoming.clone();
                        walk(body, context, &mut branch, observed, namespace, depth + 1);
                        if !current.same_state(&branch) {
                            current.join(&branch);
                        }
                        observe_binding_state(observed, current);
                    }
                }
            }
            if context.source_order_mode
                && matches!(
                    stmt,
                    Statement::If { .. }
                        | Statement::For { .. }
                        | Statement::While { .. }
                        | Statement::Foreach { .. }
                )
            {
                let looped = matches!(
                    stmt,
                    Statement::For { .. } | Statement::While { .. } | Statement::Foreach { .. }
                );
                if looped && let Some(before) = &source_order_entry {
                    current.keep_namespaces_of(before);
                }
                if looped
                    && source_order_entry
                        .as_ref()
                        .is_some_and(|before| !before.same_state(current))
                {
                    // One source pass cannot close a loop-carried command
                    // binding state. Publish an explicitly opaque region
                    // state rather than mistaking the first post-state for a
                    // fixed point.
                    current.mark_opaque_binding_mutation();
                }
                // A structured node can execute its condition/body more than
                // once or select a later branch. Join the post-region state
                // back at the source span so CFG consumers never reuse an
                // earlier precise binding after a transition on another path.
                if let Some(timeline) = &mut context.timeline {
                    timeline.record_before_substitutions(stmt.span(), current);
                    timeline.record_before_direct_call(stmt.span(), current);
                    timeline.join_procedure_calls(stmt.span(), current, namespace);
                    for body in nested_bodies(stmt) {
                        timeline.join_region(body, current, namespace);
                    }
                }
            }
        }
        // A typed dependency without a surviving owner statement cannot be
        // ordered against command-table transitions. Fail closed rather than
        // silently trusting an orphaned sidecar after an IR transform.
        if binding_sites_by_span
            .keys()
            .any(|span| !statement_spans.contains(span))
        {
            current.mark_opaque_resolution();
            observe_binding_state(observed, current);
        }
    }

    let mut current = initial.clone();
    let mut observed = None;
    walk(script, context, &mut current, &mut observed, namespace, 0);
    BindingWalkOutcome {
        observed: observed.map_or_else(|| current.clone(), |observed| observed.union),
        post: current,
    }
}

/// Whether the named bindings at this site can differ from the builtin the
/// lowering consumed. Store observation already handles unseen code, so
/// command-domain opacity alone does not make an earlier store live. A
/// sourced file or native initializer can also change which command a later
/// typed store actually invokes, even if the call spelling is unchanged.
pub(crate) fn command_binding_site_may_be_rebound(
    site: &crate::ir::CommandBindingSite,
    bindings: &ModuleCommandBindings,
    namespace: &crate::ir_helpers::ExecutionNamespace,
    registry: &CommandRegistry,
) -> bool {
    bindings.external_file_may_rebind
        || !matches!(
            command_binding_site_target(site, bindings, namespace, registry, false),
            SiteTarget::TheBuiltin
        )
}

/// What the head of a command typed lowering consumed denotes where the
/// command runs.
enum SiteTarget {
    /// The builtin the lowering assumed.
    TheBuiltin,
    /// One procedure of the module, which the command calls.
    UserProcedure,
    /// Anything else: several targets, an unknown one, another builtin.
    Unknown,
}

fn command_binding_site_target(
    site: &crate::ir::CommandBindingSite,
    bindings: &ModuleCommandBindings,
    namespace: &crate::ir_helpers::ExecutionNamespace,
    registry: &CommandRegistry,
    require_closed_domain: bool,
) -> SiteTarget {
    let source_namespace = if site.binding.name.starts_with("::") {
        "::"
    } else {
        let crate::ir_helpers::ExecutionNamespace::Exact(namespace) = namespace else {
            return SiteTarget::Unknown;
        };
        let recorded = tcl_syntax::naming::root_unrooted_key(&site.binding.resolution_namespace);
        if recorded != *namespace {
            return SiteTarget::Unknown;
        }
        namespace
    };
    let verdict = bindings.resolve_head_with_domain(
        crate::realm::HeadSpelling::Literal(&site.binding.name),
        &crate::ir::ExecutionNamespace::exact(source_namespace),
        registry,
        require_closed_domain,
    );
    match verdict {
        crate::realm::HeadVerdict::UserProc(_) => SiteTarget::UserProcedure,
        crate::realm::HeadVerdict::Builtin(command)
        | crate::realm::HeadVerdict::Stubbed(command)
        | crate::realm::HeadVerdict::EnsembleImplementation { key: command, .. }
            if command == nqn(&site.binding.identity) =>
        {
            SiteTarget::TheBuiltin
        }
        _ => SiteTarget::Unknown,
    }
}

/// Apply command-table effects from evaluated `[...]` words before the outer
/// statement. The shared inventory is intentionally value-conservative: an
/// incomplete parse or computed command head widens the command domain.
fn apply_embedded_transitions(
    stmt: &Statement,
    context: &mut BindingWalkContext<'_>,
    bindings: &mut ModuleCommandBindings,
    namespace: &crate::ir_helpers::ExecutionNamespace,
) -> bool {
    let (registry, alias_trace) = (context.registry, context.alias_trace);
    let source_order_mode = context.source_order_mode;
    let read = &context.retained_roots.read;
    let state = std::cell::RefCell::new(bindings);
    let timeline = std::cell::RefCell::new(context.timeline.as_deref_mut());
    let resolve = |head: &str| state.borrow().resolved_embedded_head(head, namespace);
    let observe = |words: &[crate::ir_helpers::CommandWord],
                   reach: crate::ir_helpers::CommandReach| {
        if let Some(timeline) = timeline.borrow_mut().as_deref_mut()
            && let Some(head) = words
                .first()
                .and_then(crate::ir_helpers::CommandWord::literal)
        {
            timeline.record_procedure_call(stmt.span(), head, &state.borrow(), namespace);
        }
        let skipped = reach.may_skip.then(|| (**state.borrow()).clone());
        apply_embedded_command_transition(
            words,
            registry,
            &mut state.borrow_mut(),
            namespace,
            source_order_mode,
            alias_trace,
        );
        if let Some(skipped) = skipped {
            state.borrow_mut().join(&skipped);
        }
    };
    let embedded = evaluated_command_substitutions_with_replay(
        stmt,
        registry,
        Some(read),
        Some(&resolve),
        Some(&observe),
    );
    let observed = embedded.opaque || embedded.all_commands().next().is_some();
    if embedded.opaque {
        state.borrow_mut().mark_opaque_binding_mutation();
        if let Some(timeline) = timeline.into_inner() {
            timeline.join_procedure_calls(stmt.span(), &state.borrow(), namespace);
        }
    }
    observed
}

fn apply_embedded_command_transition(
    words: &[crate::ir_helpers::CommandWord],
    registry: &CommandRegistry,
    bindings: &mut ModuleCommandBindings,
    namespace: &crate::ir_helpers::ExecutionNamespace,
    source_order_mode: bool,
    alias_trace: Option<&Cell<bool>>,
) {
    let Some(head) = words.first() else {
        return;
    };
    let spelling = crate::realm::HeadSpelling::of_command_word(Some(head));
    let Some((head_name, command_namespace)) = bindings.recovered_head(spelling, namespace) else {
        return;
    };
    let source_may_be_unknown =
        bindings.transition_head_may_be_unknown(head_name, command_namespace);
    if source_order_mode
        && bindings
            .targets(head_name, command_namespace)
            .iter()
            .any(|target| !target.registry_backed)
    {
        bindings.mark_source_order_user_procedure_call();
    }
    let facts = bindings.resolve_command_words(words, registry, command_namespace);
    apply_resolved_may_transitions(
        facts,
        source_may_be_unknown,
        // A recovered invocation has no structured IR body. If it can
        // evaluate Tcl text, that text may change any command binding.
        true,
        bindings,
        namespace,
        alias_trace,
    );
}

fn invocation_transition_inputs(
    stmt: &Statement,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    command_namespace: &str,
    source_order_mode: bool,
) -> (bool, Vec<ResolvedBindingInvocation>, bool) {
    let (Statement::Call { command, .. } | Statement::Barrier { command, .. }) = stmt else {
        return (false, Vec::new(), false);
    };
    let source_may_be_unknown = bindings.transition_head_may_be_unknown(command, command_namespace);
    let reaches_user_procedure = source_order_mode
        && bindings
            .targets(command, command_namespace)
            .iter()
            .any(|target| !target.registry_backed);
    (
        source_may_be_unknown,
        bindings.resolve_statement(stmt, registry, command_namespace),
        reaches_user_procedure,
    )
}

fn join_transition_alternative(
    joined: &mut Option<ModuleCommandBindings>,
    alternative: ModuleCommandBindings,
) {
    if let Some(state) = joined {
        if !state.same_state(&alternative) {
            state.join(&alternative);
        }
    } else {
        *joined = Some(alternative);
    }
}

fn apply_may_invocation_transitions(
    stmt: &Statement,
    registry: &CommandRegistry,
    bindings: &mut ModuleCommandBindings,
    observed: &mut Option<ObservedStates>,
    command_namespace: &str,
    execution_namespace: &crate::ir_helpers::ExecutionNamespace,
    context: &mut InvocationBindingContext<'_>,
) -> bool {
    let (source_may_be_unknown, invocations, reaches_user_procedure) = invocation_transition_inputs(
        stmt,
        registry,
        bindings,
        command_namespace,
        context.source_order_mode,
    );
    let single_exact_invocation = !source_may_be_unknown && invocations.len() == 1;
    let mut joined: Option<ModuleCommandBindings> = source_may_be_unknown.then(|| bindings.clone());
    let mut exact_definition_key = None;
    for invocation in invocations {
        // A single resolved invocation has no alternative to join. Move the
        // state through that transfer directly so its copy-on-write maps stay
        // uniquely owned; cloning here made a linear run of N exact `proc`
        // declarations copy the growing map N times.
        let mut alternative = if single_exact_invocation {
            std::mem::take(bindings)
        } else {
            bindings.clone()
        };
        let non_binding_before =
            single_exact_invocation.then(|| alternative.non_binding_observation_stamp());
        let procedure_body =
            recover_procedure_definition(&invocation, registry, execution_namespace, context);
        let precise_procedure = match &procedure_body {
            ProcedureDefinitionReplay::Recovered {
                qname,
                module,
                retained_definition,
            } => {
                let inventory_was_complete = context.retained_roots.retain_recovered_procedure(
                    &mut alternative,
                    qname,
                    module,
                );
                if single_exact_invocation && inventory_was_complete {
                    exact_definition_key = exact_procedure_definition_key(
                        &invocation.facts,
                        execution_namespace,
                        qname,
                    );
                }
                Some((qname.as_str(), *retained_definition))
            }
            ProcedureDefinitionReplay::NotProcedure
            | ProcedureDefinitionReplay::KnownError
            | ProcedureDefinitionReplay::Unavailable => None,
        };
        if !matches!(&procedure_body, ProcedureDefinitionReplay::KnownError) {
            apply_declared_binding_transitions(
                &invocation.facts,
                &mut alternative,
                execution_namespace,
                precise_procedure,
                context.alias_trace,
            );
        }
        let body_shape_is_selected = invocation_selects_evaluated_body(&invocation.facts);
        if body_shape_is_selected {
            // An authored Proc-lowering spec may both install a procedure and
            // evaluate a body immediately. That body owns an arbitrary nested
            // binding transfer, so the declared one-key transition no longer
            // proves that the invocation changed only the procedure name.
            // Stock Tcl `proc` carries DEFERS_BODY and stays on the hot path.
            exact_definition_key = None;
        }
        let body_selection_is_indeterminate =
            invocation_may_select_evaluated_body(&invocation.facts);
        let readable_body_was_applied = body_shape_is_selected
            && apply_readable_evaluated_body(
                &invocation,
                registry,
                &mut alternative,
                observed,
                execution_namespace,
                context,
            );
        if !context.first_load_command
            || !alternative.apply_proven_source_bindings(&invocation, registry, execution_namespace)
        {
            alternative.apply_external_unit_effect(invocation.facts.traits);
        }
        if invocation
            .facts
            .traits
            .contains(tcl_registry::Traits::DYNAMIC_EVAL_BODY)
            && ((!body_shape_is_selected && body_selection_is_indeterminate)
                || (body_shape_is_selected && !readable_body_was_applied))
        {
            alternative.mark_opaque_binding_mutation();
        }
        if non_binding_before
            .is_some_and(|before| before != alternative.non_binding_observation_stamp())
        {
            // The typed procedure definition also changed another observable
            // axis (for example LOADS_EXTERNAL_UNIT made command bindings
            // opaque). The one-key historical delta is no longer a complete
            // observation, so retain the ordinary full-state join.
            exact_definition_key = None;
        }
        join_transition_alternative(&mut joined, alternative);
    }
    if let Some(state) = joined {
        *bindings = state;
    }
    if reaches_user_procedure {
        bindings.mark_source_order_user_procedure_call();
    }
    observe_exact_procedure_definition(observed, bindings, exact_definition_key)
}

/// Publish one exact definition into the historical view without a full-map
/// lattice join. Returns whether the caller's ordinary observation is already
/// complete.
fn observe_exact_procedure_definition(
    observed: &mut Option<ObservedStates>,
    bindings: &ModuleCommandBindings,
    key: Option<String>,
) -> bool {
    let Some(key) = key else {
        return false;
    };
    if let Some(history) = observed {
        history.union.join_binding_from(bindings, &key);
        return true;
    }

    // No earlier invocation supplied the pre-transition state. For this first
    // exact definition that state is the registry baseline; seed it explicitly
    // before joining the new procedure target.
    let mut history = bindings.clone();
    let mut historical = ModuleCommandBindings::unmodified_bindings(&key, &history.baseline);
    historical.extend(
        bindings
            .bindings
            .get(&key)
            .cloned()
            .unwrap_or_else(|| ModuleCommandBindings::unmodified_bindings(&key, &history.baseline)),
    );
    history.replace(key, historical);
    *observed = Some(ObservedStates {
        union: history,
        last: bindings.clone(),
    });
    true
}

/// The exact, registry-declared procedure binding established by one
/// invocation, when that is its sole state transition. This deliberately keys
/// the fast path on typed transition data rather than the spelling `proc`.
fn exact_procedure_definition_key(
    facts: &tcl_registry::InvocationFacts,
    namespace: &crate::ir_helpers::ExecutionNamespace,
    precise_procedure: &str,
) -> Option<String> {
    let transitions = facts.state_transitions.declared()?;
    let [fact] = transitions.facts() else {
        return None;
    };
    let StateTransition::CommandBinding(CommandBindingTransition::Define { name, kind }) =
        &fact.transition
    else {
        return None;
    };
    if *kind != CommandBindingDefinitionKind::Procedure {
        return None;
    }
    let key = qualify_execution_name(namespace, name.literal()?)?;
    (key == precise_procedure).then_some(key)
}

fn apply_resolved_may_transitions(
    invocations: Vec<tcl_registry::InvocationFacts>,
    source_may_be_unknown: bool,
    dynamic_body_is_opaque: bool,
    bindings: &mut ModuleCommandBindings,
    namespace: &crate::ir_helpers::ExecutionNamespace,
    alias_trace: Option<&Cell<bool>>,
) {
    let mut joined: Option<ModuleCommandBindings> = source_may_be_unknown.then(|| bindings.clone());
    for facts in invocations {
        let mut alternative = bindings.clone();
        alternative.apply_external_unit_effect(facts.traits);
        if dynamic_body_is_opaque
            && facts
                .traits
                .contains(tcl_registry::Traits::DYNAMIC_EVAL_BODY)
            && (invocation_selects_evaluated_body(&facts)
                || invocation_may_select_evaluated_body(&facts))
        {
            alternative.mark_opaque_binding_mutation();
        }
        apply_declared_binding_transitions(&facts, &mut alternative, namespace, None, alias_trace);
        if let Some(state) = &mut joined {
            if !state.same_state(&alternative) {
                state.join(&alternative);
            }
        } else {
            joined = Some(alternative);
        }
    }
    if let Some(state) = joined {
        *bindings = state;
    }
}

/// Whether the resolved invocation selects an argument that Tcl evaluates as
/// script. Some ensemble roots carry `DYNAMIC_EVAL_BODY` for only selected
/// subcommands, so the root trait alone cannot make a precise leaf opaque.
fn invocation_selects_evaluated_body(facts: &tcl_registry::InvocationFacts) -> bool {
    use tcl_registry::SemanticOperationId;
    use tcl_registry::frame_effect::FrameArgLayout;
    use tcl_registry::hooks::LoweringHookId;

    if facts.traits.contains(tcl_registry::Traits::DEFERS_BODY) {
        return false;
    }

    matches!(
        facts.operation,
        SemanticOperationId::StructuredLowering(
            LoweringHookId::Apply | LoweringHookId::NamespaceEval
        )
    ) || facts
        .arg_roles
        .iter()
        .any(|(_, role)| *role == tcl_registry::ArgRole::Body)
        || facts.frame_effect.is_some_and(|effect| {
            matches!(
                effect.layout,
                FrameArgLayout::ScriptInCurrentFrame | FrameArgLayout::ScriptInSelectedFrame
            )
        })
}

/// Whether a resolved registry head still has an invocation-time choice of a
/// body-bearing leaf. The root's broad dynamic-evaluation trait is meaningful
/// for an indeterminate ensemble subcommand, but must not taint an exact
/// non-body or deferred leaf.
fn invocation_may_select_evaluated_body(facts: &tcl_registry::InvocationFacts) -> bool {
    matches!(
        &facts.subcommand,
        tcl_registry::OwnedSubcommandResolution::Indeterminate { .. }
    ) || (!facts.arg_roles_complete && !facts.traits.contains(tcl_registry::Traits::DEFERS_BODY))
}

pub(crate) fn may_establish_alias_trace(
    transition: &StateTransition,
    traits: tcl_registry::Traits,
) -> bool {
    use tcl_registry::{TraceTarget, TraceTransition};

    match transition {
        StateTransition::Trace(TraceTransition::Add {
            target: TraceTarget::Variable(_) | TraceTarget::Execution(_),
            ..
        }) => true,
        StateTransition::Widen(widening) => {
            widening
                .domains
                .contains(&StateTransitionDomain::ExecutionTraces)
                || (traits.contains(tcl_registry::Traits::ESTABLISHES_VARIABLE_TRACE)
                    && widening
                        .domains
                        .contains(&StateTransitionDomain::VariableTraces))
        }
        _ => false,
    }
}

fn apply_declared_binding_transitions(
    facts: &tcl_registry::InvocationFacts,
    bindings: &mut ModuleCommandBindings,
    namespace: &crate::ir_helpers::ExecutionNamespace,
    precise_procedure: Option<(&str, bool)>,
    alias_trace: Option<&Cell<bool>>,
) {
    let Some(transitions) = facts.state_transitions.declared() else {
        return;
    };
    if matches!(
        transitions.command_resolution_impact(),
        tcl_registry::CommandResolutionImpact::Unbounded
    ) {
        bindings.mark_opaque_resolution();
    }
    // `rename` creates the target's namespace only once it has found the
    // command to move; from a name that may be unbound, Tcl raises first.
    let creation_may_fail = transitions.command_bindings().any(|transition| {
        matches!(transition, CommandBindingTransition::Move { from, .. }
            if from.literal().is_none_or(|from| bindings.may_be_unbound(from, namespace)))
    });
    for fact in transitions.facts() {
        if let Some(trace) = alias_trace
            && !trace.get()
            && may_establish_alias_trace(&fact.transition, facts.traits)
        {
            trace.set(true);
        }
        if let StateTransition::Namespace(transition) = &fact.transition {
            bindings.namespace_resolution.record(transition, namespace);
            bindings.record_registry_imports(transition, namespace);
            if !(creation_may_fail && matches!(transition, NamespaceTransition::Ensure { .. })) {
                bindings.record_namespace_existence(transition, namespace);
            }
        }
    }
    if transitions.facts().iter().any(|fact| {
        matches!(
            &fact.transition,
            StateTransition::Widen(widening)
                if widening.domains.contains(&StateTransitionDomain::CommandBindings)
        )
    }) {
        bindings.mark_dynamic_proc_binding();
    }
    for transition in transitions.command_bindings() {
        apply_may_binding_transition(bindings, transition, namespace, precise_procedure);
    }
}

enum ProcedureDefinitionReplay {
    NotProcedure,
    /// Tcl rejects the invocation before installing a command binding.
    KnownError,
    /// A procedure may be installed, but its runtime body is not source-safe.
    Unavailable,
    Recovered {
        qname: String,
        module: Rc<Module>,
        retained_definition: bool,
    },
}

/// Recover the body installed by the registry's typed procedure-definition
/// operation, including arguments prepended by an alias chain. This is the
/// only path that authorises a precise non-registry command target: a bare
/// `Define(Procedure)` fact is intentionally insufficient because consumers
/// could otherwise dispatch to a procedure whose effects were never walked.
fn recover_procedure_definition(
    invocation: &ResolvedBindingInvocation,
    registry: &CommandRegistry,
    namespace: &crate::ir_helpers::ExecutionNamespace,
    context: &InvocationBindingContext<'_>,
) -> ProcedureDefinitionReplay {
    use tcl_registry::SemanticOperationId;
    use tcl_registry::hooks::LoweringHookId;

    if invocation.facts.operation != SemanticOperationId::StructuredLowering(LoweringHookId::Proc) {
        return ProcedureDefinitionReplay::NotProcedure;
    }
    let Some(argument_count) = invocation.exact_argument_count else {
        return ProcedureDefinitionReplay::Unavailable;
    };
    // The definer's own arity decides which call shapes define a procedure:
    // three words for `proc name args body`, three or four for a definer that
    // also takes a static-variable list.
    if !u16::try_from(argument_count).is_ok_and(|count| invocation.facts.arity.accepts(count)) {
        return ProcedureDefinitionReplay::KnownError;
    }
    if !invocation.facts.arg_roles_complete {
        return ProcedureDefinitionReplay::Unavailable;
    }
    let role_index = |role| {
        invocation
            .facts
            .arg_roles
            .iter()
            .find_map(|(index, found)| (*found == role).then_some(usize::from(*index)))
    };
    let (Some(params_index), Some(body_index)) = (
        role_index(tcl_registry::ArgRole::ParamList),
        role_index(tcl_registry::ArgRole::Body),
    ) else {
        return ProcedureDefinitionReplay::Unavailable;
    };
    let Some(name) = invocation
        .facts
        .state_transitions
        .declared()
        .and_then(|transitions| {
            transitions
                .command_bindings()
                .find_map(|transition| match transition {
                    CommandBindingTransition::Define { name, kind }
                        if *kind == CommandBindingDefinitionKind::Procedure =>
                    {
                        name.literal()
                    }
                    _ => None,
                })
        })
    else {
        return ProcedureDefinitionReplay::Unavailable;
    };
    let (Some(params), Some(body)) = (
        invocation
            .literal_arguments
            .get(params_index)
            .and_then(Option::as_deref),
        invocation
            .literal_arguments
            .get(body_index)
            .and_then(Option::as_deref),
    ) else {
        return ProcedureDefinitionReplay::Unavailable;
    };
    if tcl_syntax::formal_params::parse_formal_parameters(params).is_err() {
        return ProcedureDefinitionReplay::KnownError;
    }

    let Some(qname) = qualify_execution_name(namespace, name) else {
        return ProcedureDefinitionReplay::Unavailable;
    };
    let retained_definition = role_index(tcl_registry::ArgRole::StaticVarList).is_none()
        && context
            .retained_procedures
            .and_then(|procedures| procedures.get(&qname))
            .is_some_and(|proc| {
                proc.params_raw == params && proc.body_source.as_deref() == Some(body)
            });
    let Some(module) = context.retained_roots.read.procedure(
        &qname,
        body,
        registry,
        lower_recovered_procedure_body,
    ) else {
        return ProcedureDefinitionReplay::Unavailable;
    };
    ProcedureDefinitionReplay::Recovered {
        qname,
        module,
        retained_definition,
    }
}

/// Apply command-binding transitions from a statically readable script body
/// evaluated by a runtime barrier. Structural commands whose body location or
/// namespace cannot be expressed by the generic frame-effect grammar are
/// selected by their registry-owned semantic operation, never by spelling.
// Registry frame/body layouts require one ordered state transition.
#[allow(clippy::too_many_lines)]
fn apply_readable_evaluated_body(
    invocation: &ResolvedBindingInvocation,
    registry: &CommandRegistry,
    bindings: &mut ModuleCommandBindings,
    observed: &mut Option<ObservedStates>,
    namespace: &crate::ir_helpers::ExecutionNamespace,
    context: &mut InvocationBindingContext<'_>,
) -> bool {
    use tcl_registry::SemanticOperationId;
    use tcl_registry::frame_effect::{FrameArgLayout, FrameLevel};
    use tcl_registry::hooks::LoweringHookId;

    let arg_refs: Vec<&str> = invocation.arguments.iter().map(String::as_str).collect();
    let body_indices =
        registry.arg_indices_for_role(&invocation.command, &arg_refs, tcl_registry::ArgRole::Body);
    let body_interpreter = invocation.facts.body_interpreter.resolve_with(|index| {
        invocation
            .literal_arguments
            .get(index)
            .and_then(Option::as_deref)
    });
    let (sources, body_namespace, procedure_target) = match invocation.facts.operation {
        SemanticOperationId::StructuredLowering(LoweringHookId::Apply) => {
            let Some(argument_count) = invocation.exact_argument_count else {
                return false;
            };
            let Some(lambda) = invocation
                .literal_arguments
                .first()
                .and_then(Option::as_deref)
            else {
                return false;
            };
            let Ok(elements) =
                tcl_syntax::word_rules::WordValueRules::of_profile(registry.profile())
                    .split_list(lambda)
            else {
                // Tcl rejects a malformed lambda before entering its body.
                return true;
            };
            if !(2..=3).contains(&elements.len()) {
                return true;
            }
            let Ok(parameters) =
                tcl_syntax::formal_params::parse_formal_parameters(elements[0].as_ref())
            else {
                return true;
            };
            let variadic = tcl_syntax::formal_params::has_trailing_args(&parameters);
            let fixed_parameters = if variadic {
                &parameters[..parameters.len().saturating_sub(1)]
            } else {
                parameters.as_slice()
            };
            let minimum_arguments = fixed_parameters
                .iter()
                .rposition(|parameter| parameter.default.is_none())
                .map_or(0, |index| index + 1);
            let supplied_arguments = argument_count.saturating_sub(1);
            if supplied_arguments < minimum_arguments
                || (!variadic && supplied_arguments > fixed_parameters.len())
            {
                // Known arity errors occur before any body command executes.
                return true;
            }
            let body_namespace = match elements.get(2) {
                Some(name) if name.is_empty() => Some("::".to_owned()),
                Some(name) => crate::realm::qualify_namespace("::", name),
                None => Some("::".to_owned()),
            };
            let Some(body_namespace) = body_namespace else {
                return true;
            };
            (
                vec![elements[1].to_string()],
                Some(crate::ir::ExecutionNamespace::exact(body_namespace)),
                true,
            )
        }
        SemanticOperationId::StructuredLowering(LoweringHookId::NamespaceEval) => {
            let Some(argument_count) = invocation.exact_argument_count else {
                return false;
            };
            let Some(&first_body) = body_indices.first() else {
                return false;
            };
            let Some(target_index) = first_body.checked_sub(1) else {
                return false;
            };
            let Some(target) = invocation
                .literal_arguments
                .get(target_index)
                .and_then(Option::as_deref)
            else {
                return false;
            };
            let Some(source) = readable_script_argument(
                invocation,
                first_body,
                registry,
                bindings,
                namespace,
                ConstructorTrust::Sound,
            ) else {
                return false;
            };
            if first_body + 1 != argument_count {
                return false;
            }
            let Some(body_namespace) = qualify_execution_name(namespace, target) else {
                // Tcl rejects an empty namespace before evaluating its body.
                return target.is_empty();
            };
            (
                vec![source],
                Some(crate::ir::ExecutionNamespace::exact(body_namespace)),
                false,
            )
        }
        _ => {
            let Some(argument_count) = invocation.exact_argument_count else {
                return false;
            };
            let (first_body, body_namespace) =
                match (invocation.facts.frame_effect, &body_interpreter) {
                    (Some(effect), _) => match effect.layout {
                        FrameArgLayout::ScriptInCurrentFrame => (0, Some(namespace.clone())),
                        FrameArgLayout::ScriptInSelectedFrame => {
                            let (level, body) =
                                effect.resolve_for_version(&arg_refs, registry.runtime_version());
                            let body_namespace = match level {
                                FrameLevel::Absolute(0) => {
                                    Some(crate::ir::ExecutionNamespace::exact("::"))
                                }
                                level if level.is_current_frame() => Some(namespace.clone()),
                                // The caller's defining namespace is unavailable in a
                                // per-procedure root. We can still prove a constructed
                                // script harmless to the command table below; any
                                // actual binding transition remains opaque.
                                _ => None,
                            };
                            (arg_refs.len().saturating_sub(body.len()), body_namespace)
                        }
                        FrameArgLayout::AliasPairs | FrameArgLayout::OpaqueCallerVars => {
                            return false;
                        }
                    },
                    // A body executed by a named child interpreter cannot directly
                    // update this module's command table. Still prove the readable
                    // script free of command-binding mutations before preserving
                    // the parent lattice: that remains safe if a child alias later
                    // re-enters a command in the parent interpreter.
                    (None, tcl_registry::InterpreterScope::Named(_)) => {
                        let Some(&first_body) = body_indices.first() else {
                            return false;
                        };
                        (first_body, None)
                    }
                    (
                        None,
                        tcl_registry::InterpreterScope::Current
                        | tcl_registry::InterpreterScope::Any,
                    ) => {
                        return false;
                    }
                };
            if first_body >= argument_count {
                return false;
            }
            let indices: Vec<usize> = if invocation
                .facts
                .traits
                .contains(tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS)
            {
                // Multi-word concat is exact at runtime but reconstructing its
                // Tcl quoting here would create a second concat interpreter.
                if first_body + 1 != argument_count {
                    return false;
                }
                vec![first_body]
            } else if body_indices.is_empty() {
                (first_body..argument_count).collect()
            } else {
                body_indices
            };
            let Some(sources) = indices
                .into_iter()
                .map(|index| {
                    readable_script_argument(
                        invocation,
                        index,
                        registry,
                        bindings,
                        namespace,
                        ConstructorTrust::Sound,
                    )
                })
                .collect::<Option<Vec<_>>>()
            else {
                return false;
            };
            (sources, body_namespace, false)
        }
    };

    let Some(body_namespace) = body_namespace else {
        return sources.iter().all(|source| {
            command_bindings_unchanged_by_script(
                source,
                registry,
                bindings,
                context.retained_procedures,
                context.alias_trace,
            )
        });
    };

    let crate::ir::ExecutionNamespace::Exact(body_namespace) = body_namespace else {
        return sources.iter().all(|source| {
            command_bindings_unchanged_by_script(
                source,
                registry,
                bindings,
                context.retained_procedures,
                context.alias_trace,
            )
        });
    };

    for source in sources {
        let execution_namespace = crate::ir::ExecutionNamespace::exact(&body_namespace);
        if let Some(script) = context.retained_roots.evaluated_body(
            &source,
            &execution_namespace,
            invocation.source_span,
        ) {
            let outcome = {
                let mut context = BindingWalkContext {
                    registry,
                    retained_roots: context.retained_roots,
                    timeline: None,
                    retained_procedures: context.retained_procedures,
                    at_load_entry: false,
                    source_order_mode: context.source_order_mode,
                    alias_trace: context.alias_trace,
                };
                collect_binding_states(&script, &mut context, bindings, &execution_namespace)
            };
            observe_binding_state(observed, &outcome.observed);
            *bindings = outcome.post;
            continue;
        }
        let config = registry
            .profile()
            .map_or_else(tcl_lexer::LexerConfig::default, |profile| {
                tcl_lexer::LexerConfig::from_grammar(profile.grammar)
            });
        let mut lowerer = crate::lowering::Lowerer::with_config(registry, config)
            .with_dialect(registry.profile());
        if context.retained_roots.read.leaves_procedures_unread() {
            lowerer = lowerer.procedures_at_first_call();
        }
        let unrooted_namespace = body_namespace.strip_prefix("::").unwrap_or(&body_namespace);
        if procedure_target {
            lowerer.lower_procedure_target(&source, unrooted_namespace);
        } else {
            lowerer.lower_script_target(&source, unrooted_namespace);
        }
        let module = lowerer.finish_module_before_callbacks(&source);
        // Evaluating a script executes only its top-level root. Procedure and
        // method bodies defined by that script become possible future roots;
        // executing them here would invent command-table mutations at
        // definition time and poison later exact binding resolution.
        bindings.extend_procedure_bodies(module.procedures.keys().cloned());
        if module.oo_evidence.unretained_executable_roots {
            bindings.mark_opaque_binding_mutation();
        }
        context.retained_roots.extend_module_roots(&module, true);
        let script_namespace = if module.top_level_namespace.is_empty() {
            "::"
        } else {
            &module.top_level_namespace
        };
        let execution_namespace = crate::ir::ExecutionNamespace::exact(script_namespace);
        let outcome = {
            let mut context = BindingWalkContext {
                registry,
                retained_roots: context.retained_roots,
                timeline: None,
                retained_procedures: context.retained_procedures,
                at_load_entry: false,
                source_order_mode: context.source_order_mode,
                alias_trace: context.alias_trace,
            };
            collect_binding_states(
                &module.top_level,
                &mut context,
                bindings,
                &execution_namespace,
            )
        };
        observe_binding_state(observed, &outcome.observed);
        *bindings = outcome.post;
    }
    true
}

/// Prove that a source-safe script cannot alter the closed command-binding
/// state, even when a frame shift leaves its execution namespace unknown.
///
/// Every namespace already represented by a procedure or command binding is
/// checked, plus the global namespace. A fresh sentinel namespace covers
/// transitions whose result depends only on qualification (for example, a
/// definition in a previously unseen caller namespace). The ordinary
/// transition walker remains the semantic owner: this helper does not name or
/// reinterpret any command.
fn command_bindings_unchanged_by_script(
    source: &str,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    retained_procedures: Option<&HashMap<String, Procedure>>,
    alias_trace: Option<&Cell<bool>>,
) -> bool {
    let config = registry
        .profile()
        .map_or_else(tcl_lexer::LexerConfig::default, |profile| {
            tcl_lexer::LexerConfig::from_grammar(profile.grammar)
        });
    let mut namespaces = BTreeSet::from([
        "::".to_owned(),
        "::__tcl_compiler_unknown_caller".to_owned(),
    ]);
    for qname in bindings
        .bindings
        .keys()
        .chain(bindings.procedure_bodies.iter())
    {
        let (holder, _) = tcl_syntax::naming::key_holder_and_tail(qname);
        namespaces.insert(if holder.is_empty() {
            "::".to_owned()
        } else {
            holder.to_owned()
        });
    }
    namespaces.into_iter().all(|namespace| {
        // Typed-lowering dependencies are namespace-bearing provenance. Re-
        // lower for each candidate instead of stamping the sentinel namespace
        // onto a script subsequently interpreted elsewhere.
        let mut lowerer = crate::lowering::Lowerer::with_config(registry, config)
            .with_dialect(registry.profile());
        let unrooted = namespace.strip_prefix("::").unwrap_or(&namespace);
        lowerer.lower_script_target(source, unrooted);
        let module = lowerer.finish_module_before_callbacks(source);
        let mut retained_roots = RetainedBindingRoots::default();
        let execution_namespace = crate::ir::ExecutionNamespace::exact(&namespace);
        let outcome = {
            let mut context = BindingWalkContext {
                registry,
                retained_roots: &mut retained_roots,
                timeline: None,
                retained_procedures,
                at_load_entry: false,
                source_order_mode: false,
                alias_trace,
            };
            collect_binding_states(
                &module.top_level,
                &mut context,
                bindings,
                &execution_namespace,
            )
        };
        let (mut post, mut observed) = (outcome.post, outcome.observed);
        post.keep_namespaces_of(bindings);
        observed.keep_namespaces_of(bindings);
        post.same_state(bindings) && observed.same_state(bindings)
    })
}

fn readable_script_argument(
    invocation: &ResolvedBindingInvocation,
    index: usize,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &crate::ir_helpers::ExecutionNamespace,
    trust: ConstructorTrust,
) -> Option<String> {
    invocation
        .literal_arguments
        .get(index)
        .and_then(Option::as_deref)
        .map(str::to_owned)
        .or_else(|| {
            let source = invocation.arguments.get(index)?;
            constructed_script_text(source, registry, bindings, namespace, trust)
        })
}

/// The script a word such as `[list set x $v]` builds, with
/// [`UNKNOWN_VALUE_WORD`] for each word whose value the source does not state.
pub(crate) fn constructed_script_text(
    word: &str,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &crate::ir_helpers::ExecutionNamespace,
    trust: ConstructorTrust,
) -> Option<String> {
    let crate::ir_helpers::ExecutionNamespace::Exact(namespace) = namespace else {
        return None;
    };
    let words = constructed_script_words_with(word, registry, bindings, namespace, trust)?;
    let written = |word: Option<String>| {
        word.map_or_else(
            || UNKNOWN_VALUE_WORD.to_owned(),
            |value| tcl_syntax::list::join_list([value]),
        )
    };
    Some(words.into_iter().map(written).collect::<Vec<_>>().join(" "))
}

pub(crate) fn qualify_execution_name(
    namespace: &crate::ir_helpers::ExecutionNamespace,
    name: &str,
) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let canonical = nqn(name);
    if name.starts_with("::") {
        return Some(canonical);
    }
    let crate::ir_helpers::ExecutionNamespace::Exact(namespace) = namespace else {
        return None;
    };
    Some(tcl_syntax::naming::qualify(
        namespace,
        canonical.strip_prefix("::").unwrap_or(&canonical),
    ))
}

/// Project the exact command words returned by one source-proven list
/// constructor invocation.
///
/// Recognition is registry-owned through [`tcl_registry::ReturnElements`],
/// while [`ModuleCommandBindings`] proves that the effective constructor head
/// still reaches only registry-backed implementations. Every source operand
/// must have one literal value under the active lexer grammar: substitution,
/// expansion, recovery, or a rebound constructor fails closed so the caller
/// can widen the affected frame.
pub(crate) fn constructed_script_words(
    word: &str,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &str,
) -> Option<Vec<String>> {
    constructed_script_words_with(word, registry, bindings, namespace, ConstructorTrust::Sound)?
        .into_iter()
        .collect()
}

/// How a script spells a word of a constructed list whose value the source
/// does not state. The constructor quotes the value, so the script reads it as
/// one word, whatever it holds.
const UNKNOWN_VALUE_WORD: &str = "$value";

/// Which rebinding of a list constructor a constructed-body read rules out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConstructorTrust {
    /// Every one: the constructor's own spelling resolves only to the
    /// registry's constructor, and no module-wide binding effect nothing can
    /// bound ([`ModuleCommandBindings::has_opaque_domain`]) may have replaced
    /// it.
    Sound,
    /// Those of the code the module holds: the constructor's own spelling
    /// resolves only to the registry's constructor. A module-wide effect
    /// nothing can bound is code the module cannot see, which this trust
    /// takes not to rebind it. A word whose value is computed is read as one
    /// unknown value.
    SeenCode,
    /// As [`Self::SeenCode`], but a word that another constructor builds, at
    /// most this many levels deep, is read as the text it gives, and a command
    /// that wraps a script for a namespace (`namespace code {puts $x}`) counts
    /// as a constructor.
    SeenScripts(u8),
}

/// The words of the command that `concat` joins from `parts`, each a list that
/// a constructor gives or that is written out, where no word substitutes more
/// than [`UNKNOWN_VALUE_WORD`].
fn joined_words(
    parts: &[Option<String>],
    rules: tcl_syntax::word_rules::WordValueRules,
) -> Option<Vec<Option<String>>> {
    let mut words = Vec::new();
    for part in parts {
        for element in rules.split_list(part.as_deref()?).ok()? {
            words.push(match element.as_ref() {
                UNKNOWN_VALUE_WORD => None,
                word if word.contains(['$', '[', ';', '\n', '"', '\\', '#']) => return None,
                word => Some(word.to_owned()),
            });
        }
    }
    (!words.is_empty()).then_some(words)
}

/// The words of the command that `linsert` makes of the list, the index and the
/// elements in `arguments`.
fn words_with_inserted(
    arguments: &[Option<String>],
    rules: tcl_syntax::word_rules::WordValueRules,
) -> Option<Vec<Option<String>>> {
    let [list, index, elements @ ..] = arguments else {
        return None;
    };
    let mut words = joined_words(std::slice::from_ref(list), rules)?;
    let at = match index.as_deref()? {
        "end" => words.len(),
        index => index.parse::<usize>().ok()?.min(words.len()),
    };
    words.splice(at..at, elements.iter().cloned());
    Some(words)
}

/// The words of the value a [`tcl_registry::Traits::WRAPS_COMMAND_PREFIX`]
/// command gives for `script`.
fn wrapped_prefix(namespace: &str, script: Option<String>) -> Vec<Option<String>> {
    let [command, member] = tcl_registry::WRAPPED_PREFIX_RUNNER.map(str::to_owned);
    vec![Some(command), Some(member), Some(nqn(namespace)), script]
}

/// The words of the value that `command` gives for `arguments`, `None` where it
/// is no constructor.
fn projected_words(
    registry: &CommandRegistry,
    (command, arguments): (&str, Vec<Option<String>>),
    namespace: &str,
    trust: ConstructorTrust,
) -> Option<Vec<Option<String>>> {
    let spelled: Vec<&str> = arguments
        .iter()
        .map(|word| word.as_deref().unwrap_or(UNKNOWN_VALUE_WORD))
        .collect();
    let invocation =
        registry.resolve_invocation(command, &spelled, registry.own_surface_query())?;
    if matches!(trust, ConstructorTrust::SeenScripts(_))
        && (invocation.semantics.traits).contains(tcl_registry::Traits::WRAPS_COMMAND_PREFIX)
    {
        let bodies = registry.arg_indices_for_role(command, &spelled, tcl_registry::ArgRole::Body);
        let script = arguments.get(*bodies.first()?)?.clone();
        return Some(wrapped_prefix(namespace, script));
    }
    let joins = tcl_registry::value_transfer::EvalRoute::Direct {
        id: tcl_registry::value_transfer::NativeEvalId::Concat,
    };
    if matches!(trust, ConstructorTrust::SeenScripts(_))
        && invocation.semantics.value.route() == Some(joins)
    {
        let rules = tcl_syntax::word_rules::WordValueRules::of_profile(registry.profile());
        return joined_words(&arguments, rules);
    }
    if matches!(trust, ConstructorTrust::SeenScripts(_))
        && invocation.semantics.operation
            == tcl_registry::SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::ListInsert)
    {
        let rules = tcl_syntax::word_rules::WordValueRules::of_profile(registry.profile());
        return words_with_inserted(&arguments, rules);
    }
    let Some(tcl_registry::ReturnElements::ListOfArgs { from }) =
        invocation.semantics.return_elements
    else {
        return None;
    };
    let projected = arguments.get(usize::from(from)..)?.to_vec();
    let named = match projected.first()? {
        Some(head) => !head.is_empty(),
        None => matches!(trust, ConstructorTrust::SeenScripts(_)),
    };
    named.then_some(projected)
}

/// The words the constructor returns, `None` for one whose value the source
/// does not state, which only [`ConstructorTrust::SeenCode`] admits.
fn constructed_script_words_with(
    word: &str,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &str,
    trust: ConstructorTrust,
) -> Option<Vec<Option<String>>> {
    let inner = word
        .strip_prefix('[')
        .and_then(|word| word.strip_suffix(']'))?;
    let config = registry
        .profile()
        .map_or_else(tcl_lexer::LexerConfig::default, |profile| {
            tcl_lexer::LexerConfig::from_grammar(profile.grammar)
        });
    let commands = crate::segmenter::segment_commands_with_offset_and_config(inner, 0, config);
    let [command] = commands.as_slice() else {
        return None;
    };
    if command.is_partial {
        return None;
    }
    let source_map = tcl_lexer::SourceMap::new(inner);
    let tokens = crate::ir::CommandTokens::from_segmented(&source_map, config, command);
    let words: Vec<Option<String>> = tokens
        .words()
        .iter()
        .zip(&command.texts)
        .map(|(word, text)| {
            match crate::registry_invocation::effective_invocation_word(
                word,
                &config,
                tcl_syntax::word_rules::WordValueRules::from_config(&config),
            ) {
                crate::registry_invocation::EffectiveInvocationWord::Literal(value) => {
                    Some(Some(value))
                }
                crate::registry_invocation::EffectiveInvocationWord::Dynamic => match trust {
                    ConstructorTrust::Sound => None,
                    ConstructorTrust::SeenCode | ConstructorTrust::SeenScripts(0) => Some(None),
                    ConstructorTrust::SeenScripts(levels) => Some(constructed_script_text(
                        text,
                        registry,
                        bindings,
                        &crate::ir_helpers::ExecutionNamespace::Exact(namespace.to_owned()),
                        ConstructorTrust::SeenScripts(levels - 1),
                    )),
                },
                crate::registry_invocation::EffectiveInvocationWord::Expanded
                | crate::registry_invocation::EffectiveInvocationWord::Opaque => None,
            }
        })
        .collect::<Option<_>>()?;
    let (builder, operands) = words.split_first()?;
    let builder = builder.as_deref()?;
    // A dynamic mutation may have replaced the constructor even when its
    // literal spelling has no individually enumerable transition. Requiring
    // whole-module provenance keeps runtime replay and static effect summaries
    // on the same conservative rule.
    let may_be_unknown = match trust {
        ConstructorTrust::Sound => bindings.target_may_be_unknown(builder, namespace),
        ConstructorTrust::SeenCode | ConstructorTrust::SeenScripts(_) => {
            bindings.target_resolution_may_be_unknown(builder, namespace)
        }
    };
    if may_be_unknown {
        return None;
    }

    let mut projections = BTreeSet::new();
    let targets = bindings.targets(builder, namespace);
    if targets.is_empty() {
        return None;
    }
    for target in targets {
        if !target.registry_backed {
            return None;
        }
        let mut arguments: Vec<Option<String>> = target.prepended.into_iter().map(Some).collect();
        arguments.extend(operands.iter().cloned());
        projections.insert(projected_words(
            registry,
            (&target.command, arguments),
            namespace,
            trust,
        )?);
    }
    let mut projections = projections.into_iter();
    let unique = projections.next()?;
    projections.next().is_none().then_some(unique)
}

// Exhaustive interpreter of registry command-binding transitions.
#[allow(clippy::too_many_lines)]
fn apply_may_binding_transition(
    bindings: &mut ModuleCommandBindings,
    transition: &CommandBindingTransition,
    namespace: &crate::ir_helpers::ExecutionNamespace,
    precise_procedure: Option<(&str, bool)>,
) {
    match transition {
        CommandBindingTransition::Alias {
            source_interpreter,
            alias,
            target_interpreter,
            target,
            arguments,
        } => {
            let Some(source_interpreter) = source_interpreter.literal() else {
                bindings.mark_unnameable_rebinding_subject();
                return;
            };
            if !matches!(source_interpreter, "" | "{}") {
                return;
            }
            let Some(alias) = alias.literal() else {
                bindings.mark_unnameable_rebinding_subject();
                return;
            };
            bindings.record_proc_rebound_candidates(alias, namespace);
            let key = nqn(alias);
            bindings.rebound_names.insert(key.clone(), ());
            let binding = if is_current_interpreter(target_interpreter) {
                target.literal().and_then(|target| {
                    arguments
                        .iter()
                        .map(TransitionSubject::literal)
                        .map(|argument| argument.map(str::to_owned))
                        .collect::<Option<Vec<_>>>()
                        .map(|prepended| {
                            MayBinding::Target(ResolvedCommandTarget {
                                command: target.to_owned(),
                                prepended,
                                registry_backed: true,
                                terminal: false,
                                retained_definition: false,
                            })
                        })
                })
            } else {
                None
            };
            bindings.replace(
                key,
                BTreeSet::from([binding.unwrap_or(MayBinding::Unknown)]),
            );
        }
        CommandBindingTransition::Move { from, to } => {
            let (Some(from), Some(to)) = (from.literal(), to.literal()) else {
                bindings.mark_unnameable_rebinding_subject();
                return;
            };
            bindings.record_proc_rebound_candidates(from, namespace);
            if !to.is_empty() {
                bindings.record_proc_rebound_candidates(to, namespace);
            }
            let Some(from_namespace) = namespace.for_head(from) else {
                bindings.mark_unnameable_rebinding_subject();
                return;
            };
            let Some(to_key) = qualify_execution_name(namespace, to) else {
                bindings.mark_unnameable_rebinding_subject();
                return;
            };
            let from_keys = bindings.source_keys(from, from_namespace);
            if from_keys.len() != 1 {
                bindings.mark_unnameable_rebinding_subject();
            }
            let mut moved = BTreeSet::new();
            for from_key in from_keys {
                bindings.rebound_names.insert(from_key.clone(), ());
                moved.extend(
                    bindings
                        .bindings
                        .get(&from_key)
                        .cloned()
                        .unwrap_or_else(|| {
                            ModuleCommandBindings::unmodified_bindings(
                                &from_key,
                                &bindings.baseline,
                            )
                        }),
                );
                bindings.remove(from_key);
            }
            bindings.rebound_names.insert(to_key.clone(), ());
            bindings.replace(to_key, moved);
        }
        CommandBindingTransition::Delete { interpreter, name } => {
            let affects_current = match interpreter.as_ref().and_then(TransitionSubject::literal) {
                None if interpreter.is_some() => {
                    bindings.mark_unnameable_rebinding_subject();
                    return;
                }
                None | Some("" | "{}") => true,
                Some(_) => false,
            };
            if !affects_current {
                return;
            }
            let Some(name) = name.literal() else {
                bindings.mark_unnameable_rebinding_subject();
                return;
            };
            bindings.record_proc_rebound_candidates(name, namespace);
            // `interp alias {} NAME {}` names NAME in the source
            // interpreter's global namespace; bare `rename NAME {}` uses the
            // current command namespace.
            let deletion_namespace = if interpreter.is_some() {
                Some("::")
            } else {
                namespace.for_head(name)
            };
            let Some(deletion_namespace) = deletion_namespace else {
                bindings.mark_unnameable_rebinding_subject();
                return;
            };
            let keys = bindings.source_keys(name, deletion_namespace);
            if keys.len() != 1 {
                bindings.mark_unnameable_rebinding_subject();
            }
            for key in keys {
                bindings.rebound_names.insert(key.clone(), ());
                bindings.remove(key);
            }
        }
        CommandBindingTransition::Define { name, kind } => {
            if let Some(name) = name.literal() {
                let Some(key) = qualify_execution_name(namespace, name) else {
                    bindings.mark_opaque_binding_mutation();
                    return;
                };
                if *kind == CommandBindingDefinitionKind::Command {
                    bindings.record_proc_rebound_candidates(name, namespace);
                    bindings.rebound_names.insert(key.clone(), ());
                }
                let binding = if *kind == CommandBindingDefinitionKind::Procedure {
                    if let Some((defined_name, retained_definition)) = precise_procedure
                        && defined_name == key
                        && bindings.procedure_bodies.contains(&key)
                    {
                        MayBinding::Target(ResolvedCommandTarget {
                            command: key.clone(),
                            prepended: Vec::new(),
                            registry_backed: false,
                            terminal: true,
                            retained_definition,
                        })
                    } else {
                        bindings.mark_opaque_binding_mutation();
                        MayBinding::Unknown
                    }
                } else {
                    MayBinding::Unknown
                };
                if *kind == CommandBindingDefinitionKind::Procedure
                    && !bindings.namespace_exists(&procedure_namespace(&key))
                {
                    // `proc` raises `unknown namespace` here when the
                    // namespace is missing, leaving the old binding (#2424).
                    let mut may = bindings.bindings.get(&key).cloned().unwrap_or_else(|| {
                        ModuleCommandBindings::unmodified_bindings(&key, &bindings.baseline)
                    });
                    may.insert(binding);
                    bindings.replace(key, may);
                } else {
                    bindings.replace(key, BTreeSet::from([binding]));
                }
            } else {
                // `proc $name …` may take over any command (#3385).
                if bindings.baseline.computed_definitions == ComputedDefinitions::HaveNewNames {
                    bindings.mark_opaque_binding_mutation();
                    bindings.unnameable_definition = true;
                } else {
                    bindings.mark_unnameable_rebinding_subject();
                }
            }
        }
        CommandBindingTransition::Unknown { .. } => bindings.mark_unnameable_rebinding_subject(),
    }
}

impl Binding {
    const fn of(kind: BindingKind) -> Self {
        Self { kind, target: None }
    }

    /// True when the name still denotes its original core builtin.
    #[must_use]
    pub fn is_original_builtin(&self) -> bool {
        self.kind == BindingKind::Builtin
    }

    /// True when the name denotes a concrete, foldable user proc.
    #[must_use]
    pub fn is_foldable_proc(&self) -> bool {
        self.kind == BindingKind::Proc && self.target.is_some()
    }
}

/// A sparse per-name binding map.  An absent name takes its *default*
/// binding (a pure function of the name — builtin if the registry knows
/// the bare global name, else opaque).  `wildcard` marks "every name is
/// ⊤ from here" after a dynamic mutation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct State {
    map: SharedMap<Binding>,
    wildcard: bool,
}

/// The unperturbed binding of `qname` before any rename/proc/alias.
///
/// A name the registry knows is a `Builtin`, global or namespaced alike:
/// `::string` → `string`, a math function's wrapper — from 8.5
/// `expr` dispatches `abs(…)` to `::tcl::mathfunc::abs`, so a `proc` or
/// `rename` of it rebinds the builtin every `abs(…)` reaches (tclsh 8.5 to
/// 9.1 run the module's `proc`) — and a package's command such as
/// `::base32::encode`, which a `proc` of that name, or of `encode` inside
/// `namespace eval base32`, replaces for every caller (tclsh 8.5 to 9.1 run
/// the module's `proc`). A name the registry does not know is `Opaque`.
fn default_binding(qname: &str, registry: &CommandRegistry) -> Binding {
    let bare = qname.strip_prefix("::").unwrap_or(qname);
    let builtin = if bare.contains("::") {
        registry.get(qname).is_some()
    } else {
        registry.get(bare).is_some()
    };
    if builtin {
        Binding::of(BindingKind::Builtin)
    } else {
        Binding::of(BindingKind::Opaque)
    }
}

/// Resolve `qname`'s binding within `state`, honouring wildcard + default.
fn binding_in(state: &State, qname: &str, registry: &CommandRegistry) -> Binding {
    if state.wildcard {
        return Binding::of(BindingKind::Unknown);
    }
    state
        .map
        .get(qname)
        .cloned()
        .unwrap_or_else(|| default_binding(qname, registry))
}

/// Lattice join: ⊥ is identity, equal stays, anything else rises to ⊤.
fn join_binding(a: &Binding, b: &Binding) -> Binding {
    if a.kind == BindingKind::Bottom {
        return b.clone();
    }
    if b.kind == BindingKind::Bottom {
        return a.clone();
    }
    if a == b {
        return a.clone();
    }
    Binding::of(BindingKind::Unknown)
}

/// Record a namespace transition's effect on command *resolution*.
///
/// Returns `false` when the target namespace is not literal, which the caller
/// takes as the lattice top: the transition could have landed anywhere.
///
/// An import binds each pattern's *tail* in the target namespace, so a
/// literal, glob-free pattern is exact — `namespace import -force
/// ::evil::answer` shadowing a declared `::ns::answer`. A glob (`::lib::*`)
/// names commands this scan cannot enumerate, so only the *target* namespace
/// becomes opaque, and a name elsewhere — including in the namespace imported
/// *from* — stays trustworthy.
fn collect_namespace_resolution(
    transition: &NamespaceTransition,
    site: Option<&str>,
    rebound: &mut std::collections::HashSet<String>,
    resolution: &mut bool,
    opaque: &mut std::collections::HashSet<String>,
) -> bool {
    let (namespace, patterns) = match transition {
        NamespaceTransition::Import {
            namespace,
            patterns,
            ..
        }
        | NamespaceTransition::Forget {
            namespace,
            patterns,
        } => (namespace, Some(patterns)),
        NamespaceTransition::SetPath { namespace, .. }
        | NamespaceTransition::SetUnknown { namespace, .. }
        | NamespaceTransition::Delete { namespace } => (namespace, None),
        NamespaceTransition::Ensemble { namespace, command } => {
            *resolution = true;
            let Some(target) = transition_namespace(namespace, site) else {
                return false;
            };
            match ensemble_command_names(command, &target) {
                Some(names) => rebound.extend(names),
                None => {
                    opaque.insert(target);
                }
            }
            return true;
        }
        // Creating a namespace, or changing its export list, resolves nothing
        // differently for a caller in it.
        NamespaceTransition::Ensure { .. } | NamespaceTransition::Export { .. } => return true,
    };
    *resolution = true;
    let Some(target) = transition_namespace(namespace, site) else {
        return false;
    };
    let Some(patterns) = patterns else {
        opaque.insert(target);
        return true;
    };
    for pattern in patterns {
        match literal_subject(pattern) {
            Some(text) if !text.contains(['*', '?', '[']) => {
                let tail = text.rsplit("::").next().unwrap_or(text);
                rebound.insert(nqn(&join_ns(&target, tail)));
            }
            _ => {
                opaque.insert(target.clone());
            }
        }
    }
    true
}

/// The names an ensemble operation run in `namespace` may rebind: only the
/// ensemble command's, never another command of the namespace (#3412). `None`
/// when its words do not say which command.
fn ensemble_command_names(
    command: &tcl_registry::EnsembleCommand,
    namespace: &str,
) -> Option<Vec<String>> {
    use tcl_registry::EnsembleCommand;

    let qualified = |name: &str| {
        if name.starts_with("::") {
            nqn(name)
        } else {
            nqn(&join_ns(namespace, name))
        }
    };
    match command {
        EnsembleCommand::NamespaceName => Some(vec![nqn(namespace)]),
        EnsembleCommand::Created(name) => Some(vec![qualified(literal_subject(name)?)]),
        // The namespace path can also reach it, so a relative name says too
        // little there; the global command is the usual one.
        EnsembleCommand::Existing(name) => {
            let name = literal_subject(name)?;
            Some(vec![qualified(name), nqn(name)])
        }
        EnsembleCommand::Unknown => None,
    }
}

/// The namespace a [`NamespaceTransitionTarget`] denotes: the invocation's own
/// namespace for `Current`, the literal text for a `Named` operand, and `None`
/// when the operand is not literal (the caller then takes the lattice top).
fn transition_namespace(
    target: &tcl_registry::NamespaceTransitionTarget,
    current: Option<&str>,
) -> Option<String> {
    match target {
        tcl_registry::NamespaceTransitionTarget::Current => current.map(nqn),
        tcl_registry::NamespaceTransitionTarget::Named(subject) => {
            literal_subject(subject).map(nqn)
        }
    }
}

/// `ns` + `tail` as one qualified name, without doubling the separator.
fn join_ns(ns: &str, tail: &str) -> String {
    if ns == "::" {
        format!("::{tail}")
    } else {
        format!("{ns}::{tail}")
    }
}

fn literal_subject(subject: &TransitionSubject) -> Option<&str> {
    match subject {
        TransitionSubject::Literal(value) => Some(value),
        TransitionSubject::Unknown { .. } => None,
    }
}

fn definition_binding(kind: CommandBindingDefinitionKind, qname: String) -> Binding {
    let kind = match kind {
        CommandBindingDefinitionKind::Command => BindingKind::Command,
        CommandBindingDefinitionKind::Procedure => BindingKind::Proc,
        CommandBindingDefinitionKind::Object => BindingKind::Class,
    };
    Binding {
        kind,
        target: Some(qname),
    }
}

fn apply_binding_transition(
    transition: &CommandBindingTransition,
    state: &mut State,
    registry: &CommandRegistry,
) {
    match transition {
        CommandBindingTransition::Define { name, kind } => {
            let Some(name) = literal_subject(name) else {
                state.wildcard = true;
                return;
            };
            if name.is_empty() {
                return;
            }
            let qname = nqn(name);
            state
                .map
                .insert(qname.clone(), definition_binding(*kind, qname));
        }
        CommandBindingTransition::Move { from, to } => {
            let (Some(from), Some(to)) = (literal_subject(from), literal_subject(to)) else {
                state.wildcard = true;
                return;
            };
            let from = nqn(from);
            let moved = binding_in(state, &from, registry);
            state.map.insert(from, Binding::of(BindingKind::Opaque));
            if !to.is_empty() {
                state.map.insert(nqn(to), moved);
            }
        }
        CommandBindingTransition::Delete { interpreter, name } => {
            let affects_current = match interpreter {
                None => true,
                Some(subject) => match literal_subject(subject) {
                    Some("") => true,
                    Some(_) => false,
                    None => {
                        state.wildcard = true;
                        return;
                    }
                },
            };
            if !affects_current {
                return;
            }
            let Some(name) = literal_subject(name) else {
                state.wildcard = true;
                return;
            };
            state
                .map
                .insert(nqn(name), Binding::of(BindingKind::Opaque));
        }
        CommandBindingTransition::Alias {
            source_interpreter,
            alias,
            target_interpreter: _,
            target,
            arguments: _,
        } => {
            let Some(source_interpreter) = literal_subject(source_interpreter) else {
                state.wildcard = true;
                return;
            };
            if !source_interpreter.is_empty() {
                return;
            }
            let (Some(alias), Some(target)) = (literal_subject(alias), literal_subject(target))
            else {
                state.wildcard = true;
                return;
            };
            state.map.insert(
                nqn(alias),
                Binding {
                    kind: BindingKind::Alias,
                    target: Some(nqn(target)),
                },
            );
        }
        CommandBindingTransition::Unknown { .. } => state.wildcard = true,
    }
}

/// Apply the registry's closed transition description.
///
/// `None` means the invocation was unresolved or deliberately unstamped.
/// `Some(false)` means the selected descriptor was closed but did not change
/// command bindings.  That distinction is load-bearing for a registry spelling
/// shadowed by a live object command: an explicitly transition-free static
/// descriptor must not suppress the registry-described runtime receiver path.
fn apply_registry_transitions(
    stmt: &Statement,
    state: &mut State,
    registry: &CommandRegistry,
) -> Option<bool> {
    let facts = invocation_facts(stmt, registry)?;
    let transitions = facts.state_transitions.declared()?;
    let mut applied = false;
    for fact in transitions.facts() {
        match &fact.transition {
            StateTransition::CommandBinding(transition) => {
                apply_binding_transition(transition, state, registry);
                applied = true;
            }
            StateTransition::Widen(widening)
                if widening
                    .domains
                    .contains(&StateTransitionDomain::CommandBindings) =>
            {
                state.wildcard = true;
                return Some(true);
            }
            StateTransition::Interpreter(_)
            | StateTransition::VariableCellAlias(_)
            | StateTransition::Namespace(_)
            | StateTransition::Trace(_)
            | StateTransition::ObjectDispatch(_)
            | StateTransition::Widen(_) => {}
        }
    }
    Some(applied)
}

/// Apply `stmt`'s command-table mutation to `state` in place.
///
/// Registry-declared [`StateTransition`] facts are authoritative for ordinary
/// definitions, renames, deletions, and aliases.  An unstamped mutator
/// widens conservatively instead of being re-decoded here.  Runtime object
/// receiver calls remain a small separate path because their source head is a
/// value, not a statically registered command.
fn stmt_gen(stmt: &Statement, state: &mut State, registry: &CommandRegistry) {
    if !stmt.is_executable_invocation() {
        return;
    }
    let (Statement::Call { args, .. } | Statement::Barrier { args, .. }) = stmt else {
        return;
    };
    if state.wildcard {
        return; // already maximally conservative
    }
    if apply_registry_transitions(stmt, state, registry) == Some(true) {
        return;
    }

    // The canonical command falls back to the source spelling.
    let cmd = stmt.canonical_command_or_source();

    // Class lifecycle.  A registry-described definer creates a command;
    // registry-declared object-surface methods can delete it or manufacture
    // another named object command.
    if let Some(created) = definer_created_command(registry, cmd, args) {
        state.map.insert(
            nqn(&created),
            Binding {
                kind: BindingKind::Class,
                target: Some(nqn(&created)),
            },
        );
        return;
    }
    let head = nqn(cmd);
    let head_binding = binding_in(state, &head, registry);
    if head_binding.kind == BindingKind::Class {
        if args
            .first()
            .is_some_and(|w| registry.is_destructive_object_method(w))
        {
            state.map.insert(head, Binding::of(BindingKind::Opaque));
        } else if let Some(name_idx) = args.first().and_then(|method| {
            registry
                .is_manufacturer_method(method)
                .then(|| registry.uniform_manufacturer_names_instance_at(method))
                .flatten()
        }) && let Some(name) = args.get(name_idx)
            && !is_dynamic_word(name)
        {
            state.map.insert(
                nqn(name),
                Binding {
                    kind: BindingKind::Class,
                    target: head_binding.target,
                },
            );
        }
    }
}

/// The command a registry-described class definer creates, when this call
/// is a creation: `METACLASS create NAME …` / `METACLASS createWithNamespace
/// NAME …` for the `TclOo` family (gated on `IS_OO_METACLASS`, mirroring the
/// analyser's dual gate), `DEFINER NAME BODY` for snit/itcl and
/// `DEFINER NAME ?BASES? VARS` for a Jim class.  `None` for
/// non-definers, `new` (auto-named), or a dynamic name.
fn definer_created_command(
    registry: &CommandRegistry,
    cmd: &str,
    args: &[String],
) -> Option<String> {
    let spec = registry.get(cmd)?;
    let grammar = spec.definition_body?;
    if !grammar.family.manufactures_runtime_commands() {
        return None;
    }
    let name = match grammar.family {
        tcl_registry::definer::DefinerFamily::TclOo => {
            if !spec.traits.contains(tcl_registry::Traits::IS_OO_METACLASS) {
                return None;
            }
            let method = registry.exported_manufacturer_method(cmd, args.first()?)?;
            args.get(usize::from(method.names_instance_at?))?
        }
        tcl_registry::definer::DefinerFamily::Snit
        | tcl_registry::definer::DefinerFamily::Itcl
        | tcl_registry::definer::DefinerFamily::JimClass => args.first()?,
        tcl_registry::definer::DefinerFamily::SpecTcl
        | tcl_registry::definer::DefinerFamily::SslicTcl => return None,
    };
    (!name.is_empty() && !is_dynamic_word(name)).then(|| name.clone())
}

/// Join predecessor exit states into a block-entry state.
///
/// A name absent from a finished predecessor exit takes its **default**
/// binding, whereas a name not yet contributed to the accumulator is
/// **⊥** (identity for join) — so the merge is per-name across all
/// predecessors at once, seeded at ⊥.  One wildcard predecessor forces
/// the whole merge to wildcard.
fn merge_preds(pred_exits: &[&State], registry: &CommandRegistry) -> State {
    if pred_exits.is_empty() {
        return State::default();
    }
    if pred_exits.iter().any(|pe| pe.wildcard) {
        return State {
            map: SharedMap::default(),
            wildcard: true,
        };
    }
    let mut relevant: HashSet<&String> = HashSet::new();
    for pe in pred_exits {
        relevant.extend(pe.map.keys());
    }
    let mut entry = State::default();
    for name in relevant {
        let mut acc = Binding::of(BindingKind::Bottom);
        for pe in pred_exits {
            let b = pe
                .map
                .get(name)
                .cloned()
                .unwrap_or_else(|| default_binding(name, registry));
            acc = join_binding(&acc, &b);
        }
        if acc != default_binding(name, registry) {
            entry.map.insert(name.clone(), acc);
        }
    }
    entry
}

/// Result of the command-binding analysis for one function/script.
///
/// `block_entry` holds the lattice state at each block's entry;
/// point-wise queries replay the gen of the statements before the
/// queried index.  Borrows the `cfg` and `registry` for the
/// point-wise query API.
pub struct CommandBinding<'a> {
    block_entry: HashMap<BlockId, State>,
    ordered_blocks: Vec<BlockId>,
    cfg: &'a CfgFunction,
    registry: &'a CommandRegistry,
}

impl CommandBinding<'_> {
    fn state_at_block(&self, block: BlockId, stmt_idx: usize) -> State {
        let mut state = self.block_entry.get(&block).cloned().unwrap_or_default();
        if let Some(blk) = self.cfg.blocks.get(&block) {
            for stmt in blk.statements.iter().take(stmt_idx) {
                stmt_gen(stmt, &mut state, self.registry);
            }
        }
        state
    }

    /// The binding of `command_name` when `block::stmt_idx` executes.
    #[must_use]
    pub fn binding_at(&self, block: BlockId, stmt_idx: usize, command_name: &str) -> Binding {
        binding_in(
            &self.state_at_block(block, stmt_idx),
            &nqn(command_name),
            self.registry,
        )
    }

    /// True when `command_name` still denotes its core builtin here.
    #[must_use]
    pub fn is_original_builtin_at(
        &self,
        block: BlockId,
        stmt_idx: usize,
        command_name: &str,
    ) -> bool {
        self.binding_at(block, stmt_idx, command_name)
            .is_original_builtin()
    }

    /// Every command name perturbed from its default *anywhere* in the
    /// body — the flow-insensitive union over all points of names whose
    /// binding ever differs from its default.
    #[must_use]
    pub fn rebound_names(&self) -> HashSet<String> {
        let mut names = HashSet::new();
        for block in &self.ordered_blocks {
            let mut state = self.block_entry.get(block).cloned().unwrap_or_default();
            self.collect_rebound(&State::default(), &state, &mut names);
            if let Some(blk) = self.cfg.blocks.get(block) {
                for stmt in &blk.statements {
                    let before = state.clone();
                    stmt_gen(stmt, &mut state, self.registry);
                    self.collect_rebound(&before, &state, &mut names);
                }
            }
        }
        names
    }

    /// The names `state` binds otherwise than `before` and than the default.
    fn collect_rebound(&self, before: &State, state: &State, names: &mut HashSet<String>) {
        for name in state.map.differing_keys(&before.map) {
            if state
                .map
                .get(name)
                .is_some_and(|binding| *binding != default_binding(name, self.registry))
            {
                names.insert(name.clone());
            }
        }
    }

    /// True when some path performs a *dynamic* command-table mutation.
    #[must_use]
    pub fn has_wildcard(&self) -> bool {
        for block in &self.ordered_blocks {
            let mut state = self.block_entry.get(block).cloned().unwrap_or_default();
            if state.wildcard {
                return true;
            }
            if let Some(blk) = self.cfg.blocks.get(block) {
                for stmt in &blk.statements {
                    stmt_gen(stmt, &mut state, self.registry);
                    if state.wildcard {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// Compute the flow-sensitive command-binding lattice for `cfg`.
///
/// `initial` seeds the entry block's state — the command bindings
/// already in force when this function begins.  The top-level analysis
/// seeds it with every module procedure (`{qname: Proc(qname)}`) so a
/// proc defined inside a `namespace eval` block is still known to be a
/// proc, while top-level `rename` / redefinition events perturb it
/// flow-sensitively.
#[must_use]
pub fn analyse_command_binding<'a>(
    cfg: &'a CfgFunction,
    registry: &'a CommandRegistry,
    initial: &[(String, Binding)],
) -> CommandBinding<'a> {
    let mut preds: HashMap<BlockId, Vec<BlockId>> =
        cfg.blocks.keys().map(|id| (*id, Vec::new())).collect();
    for &id in cfg.blocks.keys() {
        for succ in cfg.block_successors(id) {
            if let Some(v) = preds.get_mut(&succ) {
                v.push(id);
            }
        }
    }

    let order = cfg.reverse_postorder();
    let mut seed = State::default();
    for (name, binding) in initial.iter().cloned() {
        seed.map.insert(name, binding);
    }

    let mut block_entry: HashMap<BlockId, State> = cfg
        .blocks
        .keys()
        .map(|id| (*id, State::default()))
        .collect();
    let mut block_exit = block_entry.clone();

    // Monotonic forward fixpoint: the per-name lattice has height 3 and
    // the join only rises, so RPO iteration terminates.
    let mut changed = true;
    while changed {
        changed = false;
        for id in &order {
            let entry = {
                let mut pred_states: Vec<&State> = preds
                    .get(id)
                    .map_or_default(|ps| ps.iter().map(|p| &block_exit[p]).collect());
                if *id == cfg.entry {
                    pred_states.push(&seed);
                }
                merge_preds(&pred_states, registry)
            };
            block_entry.insert(*id, entry.clone());
            let mut exit_state = entry;
            if let Some(blk) = cfg.blocks.get(id) {
                for stmt in &blk.statements {
                    stmt_gen(stmt, &mut exit_state, registry);
                }
            }
            if exit_state != block_exit[id] {
                block_exit.insert(*id, exit_state);
                changed = true;
            }
        }
    }

    CommandBinding {
        block_entry,
        ordered_blocks: order,
        cfg,
        registry,
    }
}

/// Whether every command-*binding* subject this scan saw could be named.
///
/// An enum rather than a fourth `bool` beside [`ModuleCommandMutations::dynamic`]:
/// the states carry the meaning at the use site, and both this summary and
/// its memo key stay inside `clippy::pedantic`'s bool budget without an
/// `#[allow]`. The states are in order of what they leave claimable.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RebindingSubjects {
    /// Every `rename` / `interp alias` / delete subject was one this scan
    /// could spell, so the names it did not record still denote what they did.
    #[default]
    AllNameable,
    /// Only definitions with a computed name (`proc $name …`), which reports
    /// take to have names of their own ([`ComputedDefinitions::HaveNewNames`]).
    /// No builtin is trusted for its value, but an existence test still guards
    /// ([`ModuleCommandMutations::keeps_existence_test`]).
    NewDefinitions,
    /// At least one was not — `rename $a {}`, not `rename foo bar`. The
    /// subject may have been *this* name, so no name is claimable (#2168).
    SomeUnnameable,
}

impl RebindingSubjects {
    /// The join over the axis: the state that leaves less claimable.
    #[must_use]
    fn join(self, other: Self) -> Self {
        self.max(other)
    }

    /// The axis for a scan that saw an unnameable rebinding, a definition
    /// with a computed name, or neither.
    #[must_use]
    fn of(unnameable: bool, new_definition: bool) -> Self {
        if unnameable {
            Self::SomeUnnameable
        } else if new_definition {
            Self::NewDefinitions
        } else {
            Self::AllNameable
        }
    }
}

/// Conservative, flow-insensitive summary of command rebindings across a
/// whole module — the input to the optimiser's builtin-fold trust gate.
///
/// A `rename` / proc redef / `interp alias` buried in a proc body only
/// takes effect when that proc is *called*, and the cross-proc call order
/// is not statically known.  Rather than a full interprocedural
/// call-effect fixpoint, this takes the sound over-approximation: any
/// core builtin some body may rebind is treated as untrusted
/// *everywhere*.  Top-level rebindings stay precise via the
/// flow-sensitive [`CommandBinding`] lattice; this whole-module union is
/// the conservative fold gate.
///
/// `Default` trusts everything (no names, not dynamic) — the
/// "no mutations observed" baseline.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModuleCommandMutations {
    /// Canonical names of core builtins some body may rebind.
    names: std::collections::HashSet<String>,
    /// Canonical names that are the *source* or *target* of a `rename`, or
    /// the alias name of an `interp alias`, anywhere in the module — i.e.
    /// a name that no longer reliably denotes the proc it was declared as
    /// (or never denoted one at all). Unlike `names`, this is NOT
    /// restricted to builtins: a plain `proc NAME { … }` declaration is
    /// deliberately excluded (declaring a name as itself is the expected,
    /// trustworthy binding) — only `rename` / `interp alias` touching the
    /// name is recorded. Feeds [`Self::trusts_proc_binding`].
    rebound: std::collections::HashSet<String>,
    /// Canonical names that denote more than one command over the module's
    /// life: an alias declared twice, or one a `proc` later replaces. A call
    /// lowered to one of those commands may run another
    /// ([`Self::may_reach_another_command`]).
    several_targets: std::collections::HashSet<String>,
    /// Those that do so without the registry's commands: a `test` imported from
    /// tcltest, deleted and declared again has one such command.
    several_unregistered: std::collections::HashSet<String>,
    /// Canonical names that only a rename or an alias gives a command, each
    /// with the one builtin it denotes wherever it exists.
    renamed_builtins: BTreeMap<String, String>,
    /// A body performs a dynamic `rename`/alias/proc (target not
    /// statically known) → resolution of *any* name is opaque.
    dynamic: bool,
    /// Whether [`Self::dynamic`] rose only because some command's head is
    /// computed (`[$o m]`) — see
    /// [`Self::has_dynamic_mutation_except_computed_heads`].
    dynamic_scope: DynamicMutationScope,
    /// A `rename` / `interp alias` / command delete ran whose **subject** this
    /// scan could not name — `rename $a {}`, not `foo bar`.
    ///
    /// Narrower than [`Self::dynamic`] on purpose. `dynamic` also rises for
    /// reasons that rebind nothing (an unresolved command head, a changed
    /// namespace resolution, the walk depth cap), which is why the value
    /// lattice deliberately does not gate on it — doing so withdraws every
    /// builtin fold from any file naming a command the registry does not know
    /// (#2164). This axis rises *only* when something was definitely rebound
    /// and the name is unknown, so no name can be claimed as still denoting
    /// its builtin (#2168).
    rebinding_subjects: RebindingSubjects,
    /// Some body runs in a receiver- or caller-selected namespace and names a
    /// command relatively, so that name may resolve to an implementation the
    /// static module does not contain. Scoped deliberately: it disqualifies a
    /// fact derived *inside* such a frame ([`Self::has_runtime_selected_frames`]),
    /// and says nothing about the top level or a procedure, which resolve in
    /// namespaces this scan can name. A body that also *changes* a binding
    /// from such a frame sets [`Self::dynamic`] instead, because the subject
    /// it moved is one this scan cannot spell.
    runtime_selected_frames: bool,
    /// A body changes how a namespace *resolves* command names, without
    /// renaming anything: `namespace import`/`forget`, `namespace path`,
    /// `namespace unknown`, `namespace ensemble`, or a namespace delete.
    /// These never touch [`Self::rebound`], yet
    /// `namespace import -force ::evil::abs` into `::tcl::mathfunc` replaces
    /// what `abs(…)` resolves to just as a `rename` would. Recorded whatever
    /// the target namespace, because the pattern list is a Tcl value this
    /// scan does not evaluate.
    resolution_changed: bool,
    /// Namespaces whose command resolution was changed in a way this scan
    /// cannot enumerate — a globbed or non-literal `namespace import`, a
    /// `namespace path`/`unknown`, or a namespace delete. A name
    /// *in* one of these is no longer trustworthy; a name outside them is
    /// unaffected, which is what keeps `namespace import ::lib::*` into
    /// `::app` from distrusting `::lib::helper` itself.
    opaque_namespaces: std::collections::HashSet<String>,
    /// The module may set the variable through which the target's releases
    /// change how a computed double is spelled
    /// ([`tcl_dialect::NumberSyntax::precision_variable`], `tcl_precision`
    /// through 8.6) — see [`module_may_set_precision`]. Not a command
    /// binding, but the same kind of whole-module fact every fold reads: a
    /// double folded to text under the default spelling would print
    /// differently from the one the program computes.
    precision_written: PrecisionWrites,
    /// The module registers an execution trace that can intercept a store.
    assignment_trace: AssignmentTrace,
    alias_trace: AssignmentTrace,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
enum AssignmentTrace {
    #[default]
    Absent,
    Possible,
}

impl AssignmentTrace {
    fn scan(module: &Module) -> Self {
        // A step trace on an enclosing command can intercept a store too.
        if module.has_dynamic_trace || !module.traced_commands.is_empty() {
            Self::Possible
        } else {
            Self::Absent
        }
    }
}

/// Prepared, narrow procedure-binding trust projection for call-site
/// parameter seeding. Unlike [`ModuleCommandMutations`], it intentionally
/// excludes unresolved commands, external units, and unavailable bodies when
/// those facts do not name a dynamic command-binding transition.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProcBindingTrustProjection {
    rebound: std::collections::HashSet<String>,
    dynamic: bool,
}

impl ProcBindingTrustProjection {
    /// Whether `proc_name` still denotes its declared procedure at an
    /// arbitrary later call site.
    #[must_use]
    pub(crate) fn trusts_proc_binding(&self, proc_name: &str) -> bool {
        !self.dynamic && !self.rebound.contains(&nqn(proc_name))
    }

    /// Whether a `rename` or alias names `proc_name`.
    pub(crate) fn names(&self, proc_name: &str) -> bool {
        self.rebound.contains(&nqn(proc_name))
    }

    /// Whether a dynamic command-binding transition made every procedure
    /// binding untrustworthy.
    #[must_use]
    pub(crate) const fn has_dynamic_binding_transition(&self) -> bool {
        self.dynamic
    }
}

/// Whether [`ModuleCommandMutations`]'s dynamic flag rose for a cause other
/// than a command whose head is computed (`[$o m]`). Such a call may be any
/// command, so every consumer but the #2607 instance-variable proof
/// ([`crate::unwritten_instance_vars`]) treats it as dynamic all the same.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
enum DynamicMutationScope {
    /// Not dynamic, or dynamic for some cause beyond computed heads.
    #[default]
    Full,
    /// Dynamic only because some command's head is computed.
    ComputedHeadsOnly,
}

impl DynamicMutationScope {
    /// The scope of a summary whose dynamic flag is `dynamic` and, less
    /// what computed heads raise, `beyond_computed_heads`. A summary that is
    /// not dynamic has [`Self::Full`] scope, so it equals the default.
    const fn of(dynamic: bool, beyond_computed_heads: bool) -> Self {
        if dynamic && !beyond_computed_heads {
            Self::ComputedHeadsOnly
        } else {
            Self::Full
        }
    }
}

/// Hashes the complete projection [`ModuleCommandMutations::snapshot`] keeps
/// — every field, the sets sorted — so two summaries equal as sets hash
/// alike and the value can join an interned memo key beside the snapshot
/// it was rebuilt from.
impl std::hash::Hash for ModuleCommandMutations {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.snapshot().hash(state);
    }
}

impl ModuleCommandMutations {
    /// Whether the module may set the target's precision variable, so no
    /// computed double has a spelling known at compile time
    /// ([`tcl_dialect::NumberSpelling::with_precision_written`]).
    #[must_use]
    pub const fn may_set_precision(&self) -> bool {
        matches!(self.precision_written, PrecisionWrites::MayBeWritten)
    }

    pub(crate) const fn assignment_may_be_traced(&self) -> bool {
        matches!(self.assignment_trace, AssignmentTrace::Possible)
    }

    /// Whether a normally completing alias write can run a trace callback.
    pub(crate) const fn alias_write_may_be_traced(&self) -> bool {
        matches!(self.alias_trace, AssignmentTrace::Possible) || self.assignment_may_be_traced()
    }

    /// Whether any command-table mutation has a dynamic source or target.
    ///
    /// Consumers retaining typed proof declines need to distinguish this
    /// lattice top from a statically known rebinding of one command name.
    #[must_use]
    pub const fn has_dynamic_mutation(&self) -> bool {
        self.dynamic
    }

    /// [`Self::has_dynamic_mutation`] without the rise a command whose head
    /// is computed (`set r [$o m]`) causes on its own. Such a call may be any
    /// command, so every other consumer keeps the full answer; the #2607
    /// instance-variable proof ([`crate::unwritten_instance_vars`]) reads
    /// this one and decides computed-head calls by its own rule, the same
    /// for `[$o m]` as for the statement `$o m`.
    #[must_use]
    pub(crate) fn has_dynamic_mutation_except_computed_heads(&self) -> bool {
        self.dynamic && self.dynamic_scope != DynamicMutationScope::ComputedHeadsOnly
    }

    /// Whether a call spelled `written`, lowered to the target of an alias or
    /// a rename, may run some other command: the name denotes several over the
    /// module's life. The namespace a relative name resolves in is not asked,
    /// so a namespaced name of the same spelling counts.
    #[must_use]
    pub(crate) fn may_reach_another_command(&self, written: &str) -> bool {
        let written = nqn(written);
        self.several_targets
            .iter()
            .any(|name| name.ends_with(&written))
    }

    /// Whether `name` denotes several commands besides the registry's.
    #[must_use]
    pub(crate) fn denotes_several_unregistered(&self, name: &str) -> bool {
        self.several_unregistered.contains(&nqn(name))
    }

    /// Whether a call spelled `written` can only run the builtin `command`,
    /// which a rename moved to that name. `command` itself may be gone, so
    /// [`Self::builtin_verdict`] doesn't hold for it.
    #[must_use]
    pub(crate) fn only_runs(
        &self,
        written: &str,
        command: &str,
        stance: crate::sccp::FoldTrust,
    ) -> bool {
        self.rebinding_subjects == RebindingSubjects::AllNameable
            && !(stance == crate::sccp::FoldTrust::WholeModule && self.dynamic)
            && !self.import_shadowed(written)
            && self.renamed_builtins.get(&nqn(written)) == Some(&nqn(command))
    }

    /// Whether a `rename` / `interp alias` / `proc` / delete ran whose
    /// subject this scan could not name — see [`Self::rebinding_subjects`].
    /// Unlike [`Self::has_dynamic_mutation`] it does not rise for an
    /// unresolved head, a redefined procedure or a load of unseen code.
    #[must_use]
    pub(crate) fn has_unnameable_rebinding_subject(&self) -> bool {
        self.rebinding_subjects != RebindingSubjects::AllNameable
    }

    /// Whether `name` sits in a namespace whose resolution this scan could
    /// not enumerate — see [`Self::opaque_namespaces`].
    fn import_shadowed(&self, name: &str) -> bool {
        if self.opaque_namespaces.is_empty() {
            return false;
        }
        let qualified = nqn(name);
        let namespace = crate::optimiser::helpers::naming::namespace_from_qualified(&qualified);
        self.opaque_namespaces.contains(&namespace)
    }

    /// Whether any body changes namespace command *resolution* — see
    /// [`Self::resolution_changed`]. A consumer folding a command it resolved
    /// itself must decline when this is true.
    #[must_use]
    pub const fn changes_command_resolution(&self) -> bool {
        self.resolution_changed
    }

    /// Whether any command whose canonical name lies under `prefix` is
    /// rebound — a `rename` source or target, or an `interp alias` name.
    ///
    /// The math-function gate asks this about `::tcl::mathfunc::`: `expr`
    /// resolves `abs(…)` through the command table, so
    /// `rename ::tcl::mathfunc::abs {}` must stop the compiler evaluating it
    /// natively (C Tcl then raises `invalid command name`).
    #[must_use]
    pub fn rebinds_under(&self, prefix: &str) -> bool {
        let bare = prefix.strip_prefix("::").unwrap_or(prefix);
        self.rebound.iter().any(|name| {
            let canonical = name.strip_prefix("::").unwrap_or(name);
            canonical.starts_with(bare)
        })
    }

    /// Whether a command named `tail` may be bound in a namespace other than
    /// the global one: the question for a body whose namespace the caller
    /// cannot name.
    #[must_use]
    pub fn may_bind_in_some_namespace(&self, tail: &str) -> bool {
        !self.opaque_namespaces.is_empty()
            || self
                .names
                .iter()
                .chain(&self.rebound)
                .any(|name| crate::naming::key_tail(&nqn(name)) == tail)
    }

    /// The named rebindings touch only math functions. With any other
    /// rebinding, a prior typed statement might itself dispatch different code.
    pub(crate) fn rebindings_confined_to_math_functions(&self) -> bool {
        self.rebinding_subjects == RebindingSubjects::AllNameable
            && !self.rebound.is_empty()
            && self
                .rebound
                .iter()
                .all(|name| tcl_registry::mathfunc::is_in_mathfunc_namespace(name))
    }

    /// True when `command_name` is not clobbered by any body mutation —
    /// i.e. the optimiser may still fold it with its original builtin
    /// semantics.
    #[must_use]
    pub fn trusts(&self, command_name: &str) -> bool {
        self.builtin_verdict(command_name, crate::sccp::FoldTrust::WholeModule)
            .trusted()
    }

    /// Who the builtin `command_name` is under this whole-module summary,
    /// asked with `stance`: the summary's projection of
    /// [`crate::realm::HeadVerdict`]. A rebinding whose subject this scan
    /// could not name may have moved it ([`crate::realm::HeadVerdict::Rebound`],
    /// unresolvable); a shadowing `proc`, a `rename` or alias onto it, an
    /// import into a namespace this scan could not enumerate, or a document
    /// declaration of it moves it to a nameable binding; under
    /// [`crate::sccp::FoldTrust::WholeModule`] the unbounded top, which names
    /// no subject, leaves it [`crate::realm::HeadVerdict::Unknown`].
    #[must_use]
    pub fn builtin_verdict(
        &self,
        command_name: &str,
        stance: crate::sccp::FoldTrust,
    ) -> crate::realm::HeadVerdict {
        let key = nqn(command_name);
        // A rebinding whose subject this scan could not name may have moved
        // *this* name, so nothing is claimable (#2168). Deliberately not the
        // whole of `dynamic`, which also rises for effects that rebind nothing
        // and whose folds #2164 measured as worth keeping.
        if self.rebinding_subjects != RebindingSubjects::AllNameable {
            return crate::realm::HeadVerdict::Rebound {
                key,
                resolvable: false,
            };
        }
        if self.import_shadowed(command_name) || self.names.contains(&key) {
            return crate::realm::HeadVerdict::Rebound {
                key,
                resolvable: true,
            };
        }
        if stance == crate::sccp::FoldTrust::WholeModule && self.dynamic {
            return crate::realm::HeadVerdict::Unknown;
        }
        crate::realm::HeadVerdict::Builtin(key)
    }

    /// [`Self::builtin_verdict`] for a document whose own declarations
    /// (`surface`) are in force: a command the document declares for itself is
    /// [`crate::realm::HeadVerdict::Stubbed`], so it is not trusted as the
    /// builtin.
    #[must_use]
    pub fn document_verdict(
        &self,
        command_name: &str,
        stance: crate::sccp::FoldTrust,
        surface: &tcl_registry::model::DocumentCommandSurface<'_>,
    ) -> crate::realm::HeadVerdict {
        let verdict = self.builtin_verdict(command_name, stance);
        if verdict.trusted() && surface.declares(command_name) {
            return crate::realm::HeadVerdict::Stubbed(nqn(command_name));
        }
        verdict
    }

    /// The **named-subject** half of [`Self::trusts`]: whether the module's
    /// own observed bindings leave `command_name` denoting its registry
    /// builtin — no shadowing `proc`, no `rename` or alias onto it, no
    /// import into a namespace this scan could not enumerate.
    ///
    /// Deliberately omits [`Self::dynamic`], the unbounded top, which names
    /// no subject at all and is raised by something as ordinary as one
    /// command head the registry cannot resolve. Every fold that *becomes a
    /// source rewrite* still asks the full [`Self::trusts`]; this narrower
    /// question is what the shared per-unit value lattice asks
    /// ([`crate::sccp::FoldTrust::ObservedBindings`]), so a call the module
    /// itself resolves to a user `proc` can never be evaluated with builtin
    /// semantics there (#2164) — without withdrawing constant folding from
    /// every file that mentions a command the registry does not know.
    #[must_use]
    pub fn observed_binding_is_the_builtin(&self, command_name: &str) -> bool {
        self.builtin_verdict(command_name, crate::sccp::FoldTrust::ObservedBindings)
            .trusted()
    }

    /// Whether an existence test spelled `command_name` still guards a read for
    /// a report. A procedure whose name is computed may replace `info`, but
    /// that alone is no reason to report a read the program tests first; an
    /// unnameable `rename`, delete or alias is.
    #[must_use]
    pub(crate) fn keeps_existence_test(&self, command_name: &str) -> bool {
        self.rebinding_subjects != RebindingSubjects::SomeUnnameable
            && !self.import_shadowed(command_name)
            && !self.names.contains(&nqn(command_name))
    }

    /// Whether the module names `command_name` as the subject of a shadowing
    /// `proc`, a `rename` or an alias. `false` is no proof of the builtin:
    /// ask [`Self::observed_binding_is_the_builtin`] for that.
    #[must_use]
    pub fn names_rebinding_of(&self, command_name: &str) -> bool {
        self.names.contains(&nqn(command_name))
    }

    /// Whether any body runs in a namespace chosen at run time while naming a
    /// command relatively.
    ///
    /// A receiver-local command can shadow such a head, so nothing derived
    /// inside one of those frames is trustworthy — not even a fact that reads
    /// no variable, such as the `TclOO` frame constant. Consumers that fold
    /// *inside* a method body ask this in addition to [`Self::trusts`]; the
    /// top level and procedures do not, because a receiver namespace cannot
    /// change what a name resolves to in a namespace this scan can spell.
    #[must_use]
    pub const fn has_runtime_selected_frames(&self) -> bool {
        self.runtime_selected_frames
    }

    /// The everything-is-untrusted lattice top: `trusts` /
    /// `trusts_proc_binding` answer `false` for every name. The sound
    /// stand-in when a consumer has **no whole-module view at all** (the
    /// analyser's isolated per-item body pass) — folding with builtin
    /// semantics is then never permitted.
    #[must_use]
    pub fn distrust_all() -> Self {
        Self {
            names: std::collections::HashSet::new(),
            rebound: std::collections::HashSet::new(),
            several_targets: std::collections::HashSet::new(),
            several_unregistered: std::collections::HashSet::new(),
            renamed_builtins: BTreeMap::new(),
            dynamic: true,
            dynamic_scope: DynamicMutationScope::Full,
            rebinding_subjects: RebindingSubjects::SomeUnnameable,
            runtime_selected_frames: true,
            resolution_changed: true,
            opaque_namespaces: std::collections::HashSet::new(),
            precision_written: PrecisionWrites::MayBeWritten,
            assignment_trace: AssignmentTrace::Possible,
            alias_trace: AssignmentTrace::Possible,
        }
    }

    /// A canonical, hashable snapshot of this summary — see
    /// [`CommandTrustSnapshot`].
    #[must_use]
    pub fn snapshot(&self) -> CommandTrustSnapshot {
        let mut untrusted_builtins: Vec<String> = self.names.iter().cloned().collect();
        untrusted_builtins.sort_unstable();
        let mut rebound: Vec<String> = self.rebound.iter().cloned().collect();
        rebound.sort_unstable();
        let mut several_targets: Vec<String> = self.several_targets.iter().cloned().collect();
        several_targets.sort_unstable();
        let mut several_unregistered: Vec<String> =
            self.several_unregistered.iter().cloned().collect();
        several_unregistered.sort_unstable();
        CommandTrustSnapshot {
            untrusted_builtins,
            rebound,
            several_targets,
            several_unregistered,
            renamed_builtins: self.renamed_builtins.clone(),
            dynamic: self.dynamic,
            dynamic_scope: self.dynamic_scope,
            runtime_selected_frames: self.runtime_selected_frames,
            rebinding_subjects: self.rebinding_subjects,
            resolution_changed: self.resolution_changed,
            opaque_namespaces: {
                let mut v: Vec<String> = self.opaque_namespaces.iter().cloned().collect();
                v.sort_unstable();
                v
            },
            precision_written: self.precision_written,
            assignment_trace: self.assignment_trace,
            alias_trace: self.alias_trace,
        }
    }

    /// True when `proc_name` can still be trusted to denote the module
    /// procedure it was declared as at an arbitrary later call site — i.e.
    /// its bare name was never the subject of a later `rename` (as the old
    /// name being moved away *or* the new name a different command moved
    /// onto) or `interp alias` (as the alias name) anywhere in the module.
    ///
    /// Flow-insensitive and whole-module, like [`Self::trusts`]: a
    /// rebinding buried in a proc body only takes effect when that proc
    /// runs, and the cross-proc call order isn't statically known, so any
    /// observed rebinding of the name is treated as live everywhere. This
    /// is what makes it sound to gate the optimiser's proc-call constant
    /// fold (O103) on this query — folding a call to the *original* proc's
    /// constant return would miscompile a script that later does
    /// `rename otherProc thisName` or `interp alias {} thisName {} other`.
    #[must_use]
    pub fn trusts_proc_binding(&self, proc_name: &str) -> bool {
        !self.dynamic && self.observed_proc_binding(proc_name)
    }

    /// The summary with the builtins `surface` declares for itself
    /// (`# tcl-lsp: stub`) recorded as a shadowing `proc` of theirs is: the
    /// name is the document's command, so no trust check, whichever driver
    /// asks it, holds it to be the builtin.
    #[must_use]
    pub(crate) fn with_document_declarations(
        mut self,
        surface: tcl_registry::model::DocumentCommandSurface<'_>,
    ) -> Self {
        let registry = surface.commands();
        for name in surface.declared_names().map(nqn) {
            if default_binding(&name, registry).kind == BindingKind::Builtin {
                self.names.insert(name);
            } else if let Some(shadowed) = builtin_shadowed_by_qualified_definition(&name, registry)
            {
                self.names.insert(shadowed);
            }
        }
        self
    }

    /// Whether the module may rebind any builtin: a shadowing `proc`, a
    /// `rename` or alias onto a builtin's name, or a rebinding whose subject
    /// this scan could not name.
    #[must_use]
    pub fn rebinds_builtins(&self) -> bool {
        !self.names.is_empty() || self.rebinding_subjects != RebindingSubjects::AllNameable
    }

    /// Whether the module may rebind a builtin that no command word of the
    /// code running it names: a rebinding whose subject this scan could not
    /// name, or a math function, which `expr` reaches through its
    /// function-call production alone
    /// ([`tcl_registry::mathfunc::is_in_mathfunc_namespace`]). A consumer
    /// that bars only the code naming a rebound builtin
    /// ([`Self::builtin_verdict`]) bars all code while this holds.
    #[must_use]
    pub(crate) fn rebinds_an_unnamed_builtin(&self) -> bool {
        self.rebinding_subjects != RebindingSubjects::AllNameable
            || self
                .names
                .iter()
                .any(|name| tcl_registry::mathfunc::is_in_mathfunc_namespace(name))
    }

    /// The **named-subject** half of [`Self::trusts_proc_binding`], as
    /// [`Self::observed_binding_is_the_builtin`] is of [`Self::trusts`]: no
    /// `rename` or alias in the module names `proc_name`, and it sits in no
    /// namespace whose resolution this scan could not enumerate. Omits the
    /// unbounded `dynamic` top, which one unresolved command head raises.
    #[must_use]
    pub fn observed_proc_binding(&self, proc_name: &str) -> bool {
        !self.import_shadowed(proc_name) && !self.rebound.contains(&nqn(proc_name))
    }

    /// Whether a `rename` or `interp alias` in the module names `name`.
    pub(crate) fn moves_binding(&self, name: &str) -> bool {
        self.rebound.contains(&nqn(name))
    }

    /// Whether no rebinding the module writes can give `proc_name` to another
    /// command, so a call the procedure makes to itself runs its own body
    /// again. A computed subject (`proc [namespace current]::f …`) may be this
    /// name; a `package require` or a computed head is not one.
    #[must_use]
    pub(crate) fn keeps_proc_binding(&self, proc_name: &str) -> bool {
        self.observed_proc_binding(proc_name)
            && !self.several_targets.contains(&nqn(proc_name))
            && !self.has_unnameable_rebinding_subject()
    }

    /// Whether a `rename` or `interp alias` in the module names a command
    /// whose last component is `tail` in a namespace other than the global
    /// one — a candidate for shadowing the relative head `tail` in whichever
    /// namespace that turns out to be (#2607).
    #[must_use]
    pub fn rebinds_tail_outside_global(&self, tail: &str) -> bool {
        let global = nqn(tail);
        self.rebound
            .iter()
            .any(|name| *name != global && tcl_syntax::naming::key_holder_and_tail(name).1 == tail)
    }
}

/// A canonical (sorted), hashable form of [`ModuleCommandMutations`], so
/// the whole-module trust fact can ride inside a memoisation key — the
/// analyser's per-item body pass carries it on each deferred body whose
/// text could fold a command substitution, keeping the
/// isolated fragment memo sound when a `rename` elsewhere in the file
/// appears or disappears.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommandTrustSnapshot {
    untrusted_builtins: Vec<String>,
    rebound: Vec<String>,
    several_targets: Vec<String>,
    several_unregistered: Vec<String>,
    renamed_builtins: BTreeMap<String, String>,
    dynamic: bool,
    dynamic_scope: DynamicMutationScope,
    /// Part of the key: a memo taken while every rebinding subject was
    /// nameable must not be reused once a `rename $x` appears, or the fold it
    /// carries would be replayed under a binding it never saw (#2168).
    rebinding_subjects: RebindingSubjects,
    /// Part of the key: a memo taken with every frame statically nameable must
    /// not be reused once a receiver-selected frame appears.
    runtime_selected_frames: bool,
    /// Part of the key: a memo taken with namespace command resolution
    /// unperturbed must not be reused once a `namespace import` appears.
    resolution_changed: bool,
    opaque_namespaces: Vec<String>,
    /// Part of the key: a double folded while the default spelling held
    /// must not be replayed once a `set tcl_precision` appears.
    precision_written: PrecisionWrites,
    /// A trace can change whether a typed assignment reaches its store.
    assignment_trace: AssignmentTrace,
    alias_trace: AssignmentTrace,
}

impl CommandTrustSnapshot {
    /// The registry-neutral evidence this snapshot carries into the value
    /// transfer's analysis context: the rebound builtins, the redefined
    /// procedures, the dynamic flag, and the opaque namespaces.
    #[must_use]
    pub fn binding_evidence(&self) -> tcl_registry::value_transfer::BindingEvidence {
        tcl_registry::value_transfer::BindingEvidence {
            untrusted_builtins: self.untrusted_builtins.clone(),
            rebound: self.rebound.clone(),
            dynamic: self.dynamic,
            opaque_namespaces: self.opaque_namespaces.clone(),
        }
    }

    /// Rebuild the queryable summary this snapshot was taken from.
    #[must_use]
    pub fn to_mutations(&self) -> ModuleCommandMutations {
        ModuleCommandMutations {
            names: self.untrusted_builtins.iter().cloned().collect(),
            rebound: self.rebound.iter().cloned().collect(),
            several_targets: self.several_targets.iter().cloned().collect(),
            several_unregistered: self.several_unregistered.iter().cloned().collect(),
            renamed_builtins: self.renamed_builtins.clone(),
            dynamic: self.dynamic,
            dynamic_scope: self.dynamic_scope,
            rebinding_subjects: self.rebinding_subjects,
            runtime_selected_frames: self.runtime_selected_frames,
            resolution_changed: self.resolution_changed,
            opaque_namespaces: self.opaque_namespaces.iter().cloned().collect(),
            precision_written: self.precision_written,
            assignment_trace: self.assignment_trace,
            alias_trace: self.alias_trace,
        }
    }
}

/// Collect tampered-with *core builtins* (default `Builtin` but observed
/// otherwise) plus the wildcard flag from `state` into the accumulators.
/// A freshly-defined user proc (default `Opaque` → `Proc`) untrusts no
/// builtin unless it shadows one by its tail or replaces an ensemble's
/// implementation command (`proc ::tcl::string::length` changes what
/// `string length` runs, #2423). Only the names bound anew since `before` are
/// read: the walk read the others as it reached that state.
fn collect_tampered_builtins(
    before: &State,
    state: &State,
    registry: &CommandRegistry,
    rebind: &mut RebindState<'_>,
) {
    if state.wildcard {
        *rebind.dynamic = true;
    }
    for name in state.map.differing_keys(&before.map) {
        let default = default_binding(name, registry);
        if state
            .map
            .get(name)
            .is_some_and(|binding| *binding != default)
        {
            untrusted_names_for(name, default.kind, registry, rebind.names);
        }
    }
}

/// The builtins a changed binding of `changed` makes untrustworthy, added to
/// `names`: `changed` itself when its default is a builtin, the builtin a
/// qualified definition shadows by its tail (`proc ::n::expr`, #2159), and
/// the ensemble whose implementation command it is
/// (`proc ::tcl::string::length` changes what `string length` runs, and
/// `proc ::tcl::binary::encode::base64` what `binary encode base64` runs,
/// #2423). The one projection both the source scan and the published
/// binding state apply.
fn untrusted_names_for(
    changed: &str,
    default_kind: BindingKind,
    registry: &CommandRegistry,
    names: &mut std::collections::HashSet<String>,
) {
    names.extend(registry.ensemble_implemented_by(changed));
    if default_kind == BindingKind::Builtin {
        names.insert(changed.to_owned());
    } else if let Some(shadowed) = builtin_shadowed_by_qualified_definition(changed, registry) {
        names.insert(shadowed);
    }
}

/// The builtin a *qualified* definition shadows for bodies that resolve in its
/// namespace, if any.
///
/// `proc ::n::expr` does not rebind the builtin `expr` — its own name is
/// `::n::expr`, which has no builtin default, so the loop above drops it. But
/// an unqualified `expr` inside `::n` resolves to it first, so folding one
/// there with builtin semantics is wrong: `::n::expr` may return its argument
/// verbatim, and O110 rewriting `$r ** 2` into `$r * $r` then changes what the
/// program prints (#2159).
///
/// The answer is the bare tail, which distrusts the builtin for the whole
/// module rather than only inside `::n`. That is deliberately conservative and
/// matches what the `namespace eval ::n { proc expr … }` spelling already
/// does — the two spellings disagreeing is the defect. Narrowing it to the
/// defining namespace needs a resolution namespace at every call site, which
/// `trusts` does not take.
///
/// A namespace-local math function is the same shape one level down: from
/// 8.5 `expr` resolves `tcl::mathfunc::NAME` relative to the namespace it
/// runs in before the global one, so `proc ::ns::tcl::mathfunc::abs` is what
/// `abs(…)` calls inside `::ns` (tclsh 8.5 to 9.1 run it; 8.4 has no wrapper
/// commands). The answer is the global wrapper it shadows, distrusted for
/// the whole module as the `::n::expr` case is.
fn builtin_shadowed_by_qualified_definition(
    name: &str,
    registry: &CommandRegistry,
) -> Option<String> {
    let (holder, tail) = tcl_syntax::naming::key_holder_and_tail(name);
    if holder.is_empty() || tail.is_empty() {
        return None;
    }
    if tcl_registry::mathfunc::is_in_mathfunc_namespace(name) {
        let wrapper = tcl_registry::mathfunc::qualified_name(tail);
        return registry.get(&wrapper).is_some().then(|| nqn(&wrapper));
    }
    (default_binding(tail, registry).kind == BindingKind::Builtin).then(|| nqn(tail))
}

/// Record that a `rename` / `interp alias` / delete ran whose **subject**
/// could not be named.
///
/// Every `dynamic` [`collect_proc_rebindings`] raises is one of these — an
/// operand it could not spell — as distinct from the other `dynamic` sources
/// (an unresolved command head, a changed namespace resolution, the walk depth
/// cap), which rebind nothing. Both axes rise together here and only here.
fn mark_unknown_subject(rebind: &mut RebindState<'_>) {
    mark_subject(rebind, RebindingSubjects::SomeUnnameable);
}

fn mark_subject(rebind: &mut RebindState<'_>, subject: RebindingSubjects) {
    *rebind.dynamic = true;
    *rebind.rebinding_subjects = rebind.rebinding_subjects.join(subject);
}

/// Whether `transition` is a `proc` whose name is computed.
fn defines_a_computed_name(transition: &StateTransition) -> bool {
    matches!(
        transition,
        StateTransition::CommandBinding(CommandBindingTransition::Define {
            name,
            kind: CommandBindingDefinitionKind::Procedure,
        }) if literal_subject(name).is_none()
    )
}

/// The names that `stmt` imports into its own namespace, where only the
/// namespaces they come from are computed: `[namespace parent]::extract`.
fn imported_by_computed_path<'a>(
    stmt: &'a Statement,
    transitions: &tcl_registry::StateTransitions,
) -> Option<Vec<&'a str>> {
    let (Statement::Call {
        tokens: Some(tokens),
        ..
    }
    | Statement::Barrier {
        tokens: Some(tokens),
        ..
    }) = stmt
    else {
        return None;
    };
    let patterns = transitions.facts().iter().find_map(|fact| {
        let StateTransition::Namespace(NamespaceTransition::Import {
            namespace: tcl_registry::NamespaceTransitionTarget::Current,
            patterns,
            ..
        }) = &fact.transition
        else {
            return None;
        };
        Some(patterns)
    })?;
    let name = |pattern: &TransitionSubject| {
        let TransitionSubject::Unknown {
            argument_index,
            word_kind: tcl_registry::InvocationWordKind::Dynamic,
        } = pattern
        else {
            return None;
        };
        let (path, name) = (tokens.argv_texts.get(argument_index + 1)?).rsplit_once("::")?;
        (path.ends_with([']', '}']) && crate::interprocedural::is_literal_var_name(name))
            .then_some(name)
    };
    patterns.iter().map(name).collect()
}

/// Record the proc-binding-relevant names touched by a `rename` or `interp
/// alias` statement: the *source* name (vacated — no longer denotes what it
/// used to) and, for a static target, the *destination* name (now denoting
/// whatever the source used to, not its own original declaration, if it
/// even had one). A `proc` (re)declaration is deliberately NOT recorded —
/// declaring `NAME` as itself is the expected, trustworthy binding; only
/// *moving* a binding onto a name, or *vacating* a name that used to denote
/// a proc, breaks the "this bare name still denotes the proc it was
/// declared as" invariant [`ModuleCommandMutations::trusts_proc_binding`]
/// needs. Independent of the [`State`] lattice — a direct syntactic scan,
/// since (unlike the builtin-only trust gate) there is no meaningful
/// "default" binding to diff a proc name against: a plain declaration
/// *also* changes the name's binding away from its textual default, so
/// diffing against `default_binding` cannot distinguish "declared itself"
/// from "rebound to something else".
fn collect_proc_rebindings(
    stmt: &Statement,
    namespace: &str,
    registry: &CommandRegistry,
    rebind: &mut RebindState<'_>,
) {
    let rebound = &mut *rebind.rebound;
    let resolution = &mut *rebind.resolution;
    let opaque = &mut *rebind.opaque;
    if !matches!(stmt, Statement::Call { .. } | Statement::Barrier { .. }) {
        return;
    }
    let ns_of_site = namespace;
    if let Some(facts) = invocation_facts(stmt, registry)
        && let Some(transitions) = facts.state_transitions.declared()
    {
        if let Some(names) = imported_by_computed_path(stmt, transitions) {
            *resolution = true;
            rebound.extend((names.iter()).map(|name| nqn(&join_ns(ns_of_site, name))));
            return;
        }
        for fact in transitions.facts() {
            match &fact.transition {
                StateTransition::CommandBinding(transition) => {
                    let Some(names) = rebound_names(transition) else {
                        mark_unknown_subject(rebind);
                        return;
                    };
                    for name in names {
                        insert_rebound_candidates(name, namespace, rebound);
                    }
                }
                StateTransition::Widen(widening)
                    if widening
                        .domains
                        .contains(&StateTransitionDomain::CommandBindings) =>
                {
                    let new_definition = rebind.computed_definitions
                        == ComputedDefinitions::HaveNewNames
                        && transitions
                            .facts()
                            .iter()
                            .any(|fact| defines_a_computed_name(&fact.transition));
                    mark_subject(rebind, RebindingSubjects::of(!new_definition, true));
                    return;
                }
                // Resolution changes, not rebindings: no name moves, but what
                // a name resolves to in some namespace does.
                //
                // An import binds each pattern's *tail* in the target
                // namespace, so a literal, glob-free pattern is exact — that
                // is `namespace import -force ::evil::answer` shadowing a
                // declared `::ns::answer`. A glob (`::lib::*`) names commands
                // this scan cannot enumerate, so only the *target* namespace
                // becomes opaque; a name elsewhere stays trustworthy.
                StateTransition::Namespace(transition) => {
                    if !collect_namespace_resolution(
                        transition,
                        Some(ns_of_site),
                        rebound,
                        resolution,
                        opaque,
                    ) {
                        mark_unknown_subject(rebind);
                        return;
                    }
                }
                StateTransition::Interpreter(_)
                | StateTransition::VariableCellAlias(_)
                | StateTransition::Trace(_)
                | StateTransition::ObjectDispatch(_)
                | StateTransition::Widen(_) => {}
            }
        }
    }
}

/// The names in this interpreter that `transition` takes from the procedures
/// that had them, or `None` when it does not spell one of them.
fn rebound_names(transition: &CommandBindingTransition) -> Option<Vec<&str>> {
    let names = match transition {
        CommandBindingTransition::Move { from, to } => {
            let (from, to) = (literal_subject(from)?, literal_subject(to)?);
            if to.is_empty() {
                vec![from]
            } else {
                vec![from, to]
            }
        }
        CommandBindingTransition::Delete { interpreter, name } => {
            match interpreter.as_ref().map(literal_subject) {
                None | Some(Some("")) => vec![literal_subject(name)?],
                Some(Some(_)) => Vec::new(),
                Some(None) => return None,
            }
        }
        CommandBindingTransition::Alias {
            source_interpreter,
            alias,
            ..
        } => {
            if literal_subject(source_interpreter)?.is_empty() {
                vec![literal_subject(alias)?]
            } else {
                Vec::new()
            }
        }
        // A coroutine or a child interpreter replaces a procedure.
        CommandBindingTransition::Define {
            name,
            kind: CommandBindingDefinitionKind::Command,
        } => vec![literal_subject(name)?],
        CommandBindingTransition::Define { .. } => Vec::new(),
        CommandBindingTransition::Unknown { .. } => return None,
    };
    Some(names)
}

/// Record every name a bare `rename` / `interp alias` argument could
/// resolve to when it runs inside `namespace` — Tcl resolves an
/// unqualified command name against the *current* namespace at the point
/// the `rename`/`interp alias` executes, not the global namespace (a
/// `proc ::ns::doit {} { rename triple double }` renames `::ns::triple`
/// to `::ns::double`, not `::triple`/`::double` — confirmed against
/// tclsh 9.0.4). This scan is flow-insensitive and doesn't know whether a
/// same-named command already exists in `namespace` at that point, so it
/// conservatively records BOTH the namespace-relative and the
/// global-rooted candidate for a bare name — the same sound
/// over-approximation [`collect_tampered_builtins`] already applies.
/// A name that already contains `::` resolves unambiguously (rooted at
/// `::`, matching the optimiser's own `resolve_proc_qname` simplified
/// qualification rule), so only one candidate is recorded for it.
fn insert_rebound_candidates(name: &str, namespace: &str, rebound: &mut impl Extend<String>) {
    if name.contains("::") || namespace == "::" {
        rebound.extend([nqn(name)]);
        return;
    }
    rebound.extend([nqn(&format!("{namespace}::{name}")), nqn(name)]);
}

/// The mutable rebinding-tracking state [`walk_body_calls`] threads
/// through its recursive descent, grouped into one struct (rather than
/// three separate `&mut` parameters) so adding the depth-cap parameter
/// below doesn't push the function over clippy's `too_many_arguments`
/// threshold.
struct RebindState<'a> {
    names: &'a mut std::collections::HashSet<String>,
    rebound: &'a mut std::collections::HashSet<String>,
    dynamic: &'a mut bool,
    /// See [`ModuleCommandMutations::rebinding_subjects`]. Set only by
    /// [`collect_proc_rebindings`], whose every `dynamic` is an unnameable
    /// rebinding subject.
    rebinding_subjects: &'a mut RebindingSubjects,
    /// [`Module::computed_definitions`].
    computed_definitions: ComputedDefinitions,
    resolution: &'a mut bool,
    opaque: &'a mut std::collections::HashSet<String>,
}

/// Apply the gen of every `Call` / `Barrier` in `script` (recursing into
/// nested structured bodies, in source order) to `state`, collecting
/// after *each* mutation — so a builtin renamed away and later restored
/// (`rename string ms; …; rename ms string`) is still recorded as
/// tampered within that window. `depth` is the nesting level of `script`
/// — reuses [`crate::optimiser::MAX_OPTIMISER_WALK_DEPTH`] (this walker
/// isn't itself part of the optimiser module, but shares the same
/// `Script`/`Statement`-tree-depth semantics as every walker guarded by
/// that constant, so a second identically-valued constant would only add
/// drift risk).
fn walk_body_calls(
    script: &crate::ir::Script,
    state: &mut State,
    registry: &CommandRegistry,
    namespace: &str,
    rebind: &mut RebindState<'_>,
    depth: u32,
) {
    if crate::optimiser::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        *rebind.dynamic = true;
        return;
    }
    for stmt in &script.statements {
        match stmt {
            Statement::Call { .. } | Statement::Barrier { .. } => {
                collect_proc_rebindings(stmt, namespace, registry, rebind);
                let before = state.clone();
                stmt_gen(stmt, state, registry);
                collect_tampered_builtins(&before, state, registry, rebind);
            }
            Statement::If {
                clauses, else_body, ..
            } => {
                for c in clauses {
                    walk_body_calls(&c.body, state, registry, namespace, rebind, depth + 1);
                }
                if let Some(b) = else_body {
                    walk_body_calls(b, state, registry, namespace, rebind, depth + 1);
                }
            }
            Statement::For {
                init, next, body, ..
            } => {
                walk_body_calls(init, state, registry, namespace, rebind, depth + 1);
                walk_body_calls(next, state, registry, namespace, rebind, depth + 1);
                walk_body_calls(body, state, registry, namespace, rebind, depth + 1);
            }
            Statement::While { body, .. }
            | Statement::Catch { body, .. }
            | Statement::Foreach { body, .. } => {
                walk_body_calls(body, state, registry, namespace, rebind, depth + 1);
            }
            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => {
                walk_body_calls(body, state, registry, namespace, rebind, depth + 1);
                for h in handlers {
                    walk_body_calls(&h.body, state, registry, namespace, rebind, depth + 1);
                }
                if let Some(fb) = finally_body {
                    walk_body_calls(fb, state, registry, namespace, rebind, depth + 1);
                }
            }
            Statement::Switch {
                arms, default_body, ..
            } => {
                for a in arms {
                    if let Some(b) = &a.body {
                        walk_body_calls(b, state, registry, namespace, rebind, depth + 1);
                    }
                }
                if let Some(b) = default_body {
                    walk_body_calls(b, state, registry, namespace, rebind, depth + 1);
                }
            }
            _ => {}
        }
    }
}

/// Whether `script` declares anything that could change what a command name
/// resolves to, at any nesting depth.
///
/// This is the question a body in an unnameable frame poses to the *rest* of
/// the module. A mutation there names its subject relatively, so it lands in a
/// namespace this scan cannot spell and no recorded name survives it. A body
/// that mutates nothing moves no name, whatever it calls, and leaves the names
/// the top level and the procedures resolve exactly as they were.
///
/// Registry-driven, like the walk it guards: a statement counts because its
/// declared state transitions touch command bindings or namespace resolution,
/// never because of the command's name. `Define` counts alongside the rest —
/// a `proc` in such a frame lands in a namespace this scan cannot spell, so
/// the widened stance is the right answer for it too.
///
/// Descends through [`crate::ir_helpers::nested_bodies`], the same inventory
/// [`crate::ir_helpers::requires_runtime_command_namespace`] walks, so the two
/// cannot disagree about which bodies belong to the frame. That inventory
/// covers the statically lowered `eval` and `uplevel` forms (`Statement::Block`
/// and `Statement::UpFrame`) as well as the structured ones, so a rebinding
/// hidden in `eval {rename ::string ::saved}` still widens.
///
/// Hitting the depth cap answers `true`: an unwalkable body is treated as one
/// that mutates.
fn declares_command_binding_effect(
    script: &crate::ir::Script,
    registry: &CommandRegistry,
    depth: u32,
) -> bool {
    if crate::optimiser::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return true;
    }
    script.statements.iter().any(|stmt| {
        statement_declares_command_binding_effect(stmt, registry)
            || crate::ir_helpers::nested_bodies(stmt)
                .into_iter()
                .any(|body| declares_command_binding_effect(body, registry, depth + 1))
    })
}

/// The single-statement half of [`declares_command_binding_effect`].
pub(crate) fn statement_declares_command_binding_effect(
    stmt: &Statement,
    registry: &CommandRegistry,
) -> bool {
    let Some(facts) = invocation_facts(stmt, registry) else {
        return false;
    };
    let Some(transitions) = facts.state_transitions.declared() else {
        return false;
    };
    transitions
        .facts()
        .iter()
        .any(|fact| match &fact.transition {
            StateTransition::CommandBinding(_) | StateTransition::Namespace(_) => true,
            StateTransition::Widen(widening) => widening
                .domains
                .contains(&StateTransitionDomain::CommandBindings),
            StateTransition::Interpreter(_)
            | StateTransition::VariableCellAlias(_)
            | StateTransition::Trace(_)
            | StateTransition::ObjectDispatch(_) => false,
        })
}

/// Summarise command-table mutations across the whole module — a
/// CFG-free recursive IR walk over the top-level script *and* every proc
/// / method body, so it can run before per-function CFGs are built.
///
/// Tampered-with core builtins and rebound names generally are reported
/// (see [`collect_tampered_builtins`]).  The result feeds both the
/// optimiser's builtin-fold trust gate ([`ModuleCommandMutations::trusts`])
/// and its proc-call fold trust gate
/// ([`ModuleCommandMutations::trusts_proc_binding`]).
#[must_use]
pub fn scan_module_command_mutations(
    ir_module: &crate::ir::Module,
    registry: &CommandRegistry,
) -> ModuleCommandMutations {
    let (command_bindings, alias_trace) =
        ModuleCommandBindings::analyse_with_alias_trace(ir_module, registry);
    scan_module_command_mutations_with_bindings(ir_module, registry, &command_bindings, alias_trace)
}

/// Join registry-declared namespace-resolution effects with an already-built
/// closed command-binding lattice.
///
/// Compilation-unit construction uses this seam so CFG construction,
/// optimiser trust, and runtime provenance consume one binding analysis. The
/// public convenience wrapper above remains available to callers that do not
/// already retain the prepared lattice.
#[must_use]
pub(crate) fn scan_module_command_mutations_with_bindings(
    ir_module: &crate::ir::Module,
    registry: &CommandRegistry,
    command_bindings: &ModuleCommandBindings,
    alias_trace: bool,
) -> ModuleCommandMutations {
    let mut names = std::collections::HashSet::new();
    let mut rebound = std::collections::HashSet::new();
    let mut dynamic = !ir_module.redefined_procedures.is_empty();
    let mut rebinding_subjects = RebindingSubjects::AllNameable;
    let mut resolution_changed = false;
    let mut opaque_namespaces = std::collections::HashSet::new();

    let mut has_runtime_selected_root = false;
    let mut runtime_selected_frames = false;
    {
        let mut visit = |script: &crate::ir::Script, namespace: &str| {
            let mut state = State::default();
            let mut rebind = RebindState {
                names: &mut names,
                rebound: &mut rebound,
                dynamic: &mut dynamic,
                rebinding_subjects: &mut rebinding_subjects,
                computed_definitions: ir_module.computed_definitions,
                resolution: &mut resolution_changed,
                opaque: &mut opaque_namespaces,
            };
            walk_body_calls(script, &mut state, registry, namespace, &mut rebind, 0);
        };

        // This flow-insensitive mutation projection must inspect body units:
        // unlike the closed binding walk above, it does not replay readable
        // invocation bodies from source.
        for (script, namespace) in ir_module.executable_script_roots() {
            match namespace {
                crate::ir::ExecutionNamespace::Exact(namespace) => visit(script, &namespace),
                crate::ir::ExecutionNamespace::RuntimeSelected => {
                    // A relative command in a receiver/caller-selected namespace
                    // can reach an implementation absent from the static module.
                    // Absolute-only bodies remain namespace-invariant and can use
                    // the ordinary scan. The closed binding analysis below still
                    // retains exact absolute transitions in opaque bodies.
                    if crate::ir_helpers::requires_runtime_command_namespace(script, registry) {
                        // Nothing derived inside the frame is trustworthy: the
                        // receiver's namespace can shadow any head it names.
                        runtime_selected_frames = true;
                        // Only a binding change carries beyond the frame. Its
                        // subject resolves where this scan cannot look, so no
                        // name in the module survives it. A body that merely
                        // calls commands moves nothing, and the names the rest
                        // of the module resolves keep their meaning.
                        if declares_command_binding_effect(script, registry, 0) {
                            has_runtime_selected_root = true;
                        }
                    } else {
                        visit(script, "::");
                    }
                }
            }
        }
    }
    dynamic |= has_runtime_selected_root;

    // The source-recursive walk above sees bodies retained in `Module`, while
    // this owner also recovers bodies installed through alias prefixes.
    // Project its closed may-state into the same optimiser trust summary so
    // every compiler consumer agrees about those runtime-created procedures.
    let projected = command_bindings.mutation_projection(registry);
    let beyond_computed_heads = dynamic
        || ir_module.has_dynamic_trace
        || projected.has_dynamic_mutation_except_computed_heads();
    names.extend(projected.names);
    rebound.extend(projected.rebound);
    let several_targets = projected.several_targets;
    let several_unregistered = projected.several_unregistered;
    let mut renamed_builtins = projected.renamed_builtins;
    dynamic |= projected.dynamic;
    // Joined like every other axis: the source-recursive walk never sees a
    // body installed through an alias prefix, so for those the projection is
    // the *only* witness that a rebinding subject was unnameable. Taking the
    // local value alone re-opens #2168 one level down.
    rebinding_subjects = rebinding_subjects.join(projected.rebinding_subjects);
    resolution_changed |= projected.resolution_changed;
    opaque_namespaces.extend(projected.opaque_namespaces);
    for replaced in ir_module.replaced_commands.iter().map(|name| nqn(name)) {
        let default = default_binding(&replaced, registry).kind;
        untrusted_names_for(&replaced, default, registry, &mut names);
    }
    // An execution trace runs its callback with each call of the command, so
    // a call evaluated or removed ahead of time is as wrong as one of a
    // command bound to something else (#3456).
    // `trace` resolves a relative name from the namespace it runs in, so the
    // name may be that of a procedure in any.
    let traced = ir_module.traced_commands.iter().flat_map(|name| {
        let tail = nqn(name);
        let procedures = ir_module.procedures.keys();
        let relative = procedures.filter(|it| it.ends_with(&tail)).cloned();
        relative.chain([nqn(name)]).collect::<Vec<_>>()
    });
    for traced in traced {
        renamed_builtins.retain(|name, builtin| *name != traced && *builtin != traced);
        untrusted_names_for(
            &traced,
            default_binding(&traced, registry).kind,
            registry,
            &mut names,
        );
        rebound.insert(traced);
    }
    if ir_module.has_dynamic_trace {
        dynamic = true;
        rebinding_subjects = RebindingSubjects::SomeUnnameable;
    }

    ModuleCommandMutations {
        names,
        rebound,
        several_targets,
        several_unregistered,
        renamed_builtins,
        dynamic,
        dynamic_scope: DynamicMutationScope::of(dynamic, beyond_computed_heads),
        rebinding_subjects,
        runtime_selected_frames,
        resolution_changed,
        opaque_namespaces,
        precision_written: module_may_set_precision(ir_module, registry),
        assignment_trace: AssignmentTrace::scan(ir_module),
        alias_trace: if alias_trace {
            AssignmentTrace::Possible
        } else {
            AssignmentTrace::Absent
        },
    }
}

/// What the text of a file would rebind if it ran, wherever it is written:
/// in a bracket, a quoted script or a value that is evaluated later.
#[derive(Debug, Default)]
pub struct WrittenRebindings {
    /// The final name segments of the commands it names.
    pub names: std::collections::HashSet<String>,
    /// Some name is computed, or some namespace's command lookup is changed.
    pub unnamed: bool,
}

/// The [`WrittenRebindings`] of `source`.
///
/// [`ModuleCommandMutations`] names only the subjects of the code it can place
/// and otherwise widens to every name. This is the evidence for a consumer
/// that must not widen so far, yet must respect a rebinding the file spells
/// out. It does not ask whether the text runs, or where.
#[must_use]
pub fn written_rebindings(source: &str, registry: &CommandRegistry) -> WrittenRebindings {
    let mut script = String::new();
    let mut seen = std::collections::HashSet::new();
    for line in source.split_inclusive('\n') {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let from = line.as_ptr() as usize - source.as_ptr() as usize;
        let separates =
            |c: char| c.is_whitespace() || matches!(c, ';' | '{' | '}' | '"' | '[' | ']');
        for word in line.split(separates) {
            if registry.get(word).is_none() {
                continue;
            }
            let at = from + (word.as_ptr() as usize - line.as_ptr() as usize);
            let command = written_command(&source[at..]);
            if !seen.contains(&command) && rebinds_commands(word, &command, registry) {
                script.push_str(&command);
                script.push('\n');
            }
            seen.insert(command);
        }
    }
    if script.is_empty() {
        return WrittenRebindings::default();
    }
    let module = lower_recovered_procedure_body(&script, "::", registry);
    let mutations = scan_module_command_mutations(&module, registry);
    WrittenRebindings {
        names: mutations
            .names
            .iter()
            .chain(&mutations.rebound)
            .map(|name| tcl_syntax::naming::key_holder_and_tail(name).1.to_owned())
            .collect(),
        unnamed: mutations.has_unnameable_rebinding_subject()
            || !mutations.opaque_namespaces.is_empty(),
    }
}

fn rebinds_commands(head: &str, command: &str, registry: &CommandRegistry) -> bool {
    // At least as many as the command has: a word may hold spaces.
    let arguments: Vec<&str> = command.split_whitespace().skip(1).collect();
    let too_few = registry
        .get(head)
        .is_some_and(|spec| arguments.len() < usize::from(registry.release_arity(spec).min));
    if too_few {
        return false;
    }
    registry
        .resolve_invocation(head, &arguments, registry.own_surface_query())
        .is_some_and(|invocation| {
            invocation.state_transitions().facts().iter().any(|fact| {
                matches!(
                    fact.transition,
                    StateTransition::CommandBinding(_) | StateTransition::Namespace(_)
                )
            })
        })
}

/// The command written at the start of `text`, up to the end of its line or
/// of the script around it, with whatever it leaves open closed. A command
/// names what it rebinds early, so a long line is not read to its end. A
/// braced word that holds code is emptied: its commands are read on their own.
fn written_command(text: &str) -> String {
    const LONGEST: usize = 256;
    let mut command = String::new();
    let mut open: Vec<char> = Vec::new();
    let mut braced = 0;
    let mut chars = text.chars().take(LONGEST);
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('\n') | None => command.push(' '),
                // Only a quote once the string around it is a script.
                Some('"') => {}
                Some(escaped) => command.extend(['\\', escaped]),
            },
            '\n' => break,
            '{' | '[' => {
                if open.is_empty() {
                    braced = command.len();
                }
                open.push(if c == '{' { '}' } else { ']' });
                command.push(c);
            }
            '"' if open.is_empty() && command.ends_with(char::is_whitespace) => {
                open.push(c);
                command.push(c);
            }
            '}' | ']' | '"' if open.last() == Some(&c) => {
                open.pop();
                if c == '}' && open.is_empty() {
                    empty_code(&mut command, braced);
                }
                command.push(c);
            }
            ';' | '}' | ']' | '"' if open.is_empty() => break,
            _ => command.push(c),
        }
    }
    if open.first() == Some(&'}') {
        empty_code(&mut command, braced);
        open.truncate(1);
    }
    command.extend(open.iter().rev());
    command
}

/// Empty the braced word opened at `brace` when it holds code.
fn empty_code(command: &mut String, brace: usize) {
    if command[brace + 1..].contains(['$', '[', '{', ';']) {
        command.truncate(brace + 1);
    }
}

/// Whether `ir_module` may set the variable that changes how `registry`'s
/// release spells a computed double
/// ([`tcl_dialect::NumberSyntax::precision_variable`]): its source names the
/// variable anywhere — `set`, `global`, `upvar`, a script string — or a
/// command writes a variable whose name, or a script that it runs, the
/// program computes ([`crate::dynamic_names::statement_barrier`]). Code the
/// module loads (`source`, `package require`) is not seen, as no fold sees
/// it.
fn module_may_set_precision(
    ir_module: &crate::ir::Module,
    registry: &CommandRegistry,
) -> PrecisionWrites {
    let Some(variable) = registry.numbers().precision_variable() else {
        return PrecisionWrites::Unwritten;
    };
    if ir_module.source.contains(variable) {
        return PrecisionWrites::MayBeWritten;
    }
    let config = crate::dynamic_names::lexer_config_for(registry);
    let declared = &ir_module.declared_frame_effects;
    let mut written = false;
    for (script, _) in ir_module.executable_script_roots() {
        crate::ir::for_each_statement(script, &mut |stmt| {
            written = written
                || crate::dynamic_names::statement_barrier(stmt, registry, declared, config).writes;
        });
    }
    if written {
        PrecisionWrites::MayBeWritten
    } else {
        PrecisionWrites::Unwritten
    }
}

/// Whether a module may set its release's precision variable — see
/// [`ModuleCommandMutations::may_set_precision`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
enum PrecisionWrites {
    /// Nothing in the module can name it.
    #[default]
    Unwritten,
    /// The module names it, or writes a variable whose name it computes.
    MayBeWritten,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compilation_unit::CompilationUnit;

    fn analyse(src: &str) -> (CompilationUnit, CommandRegistry) {
        let reg = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(src, &reg, false);
        (cu, reg)
    }

    #[test]
    fn a_rebinding_is_read_from_any_text_that_spells_it() {
        for (source, names, unnamed) in [
            ("puts [eval {rename string {}}]", &["string"][..], false),
            ("eval \"rename \\\"string\\\" {}\"", &["string"], false),
            ("eval \"proc ::n::string {a b} {}\"", &["string"], false),
            ("set s {interp alias {} list {} foo}", &["list"], false),
            (
                "puts [eval [list rename string \\\n {}]]",
                &["string"],
                false,
            ),
            (
                "puts \"caf\u{e9} [eval {rename string {}}]\"",
                &["string"],
                false,
            ),
            ("eval \"interp alias {} \\${n}::string {} foo\"", &[], true),
            ("eval {namespace path ::other}", &[], true),
            ("proc f {string} {rename $string {}}", &[], true),
            ("oo::class create C {method m {} {eval $x}}", &[], false),
            ("  # rename string {}\nset x \"a proc string\"", &[], false),
            ("proc string", &[], false),
            ("rename {string", &[], false),
            ("", &[], false),
        ] {
            let written = written_rebindings(source, &analyse("").1);
            for name in names {
                assert!(written.names.contains(*name), "{source}: {written:?}");
            }
            assert!(
                !names.is_empty() || !written.names.contains("string"),
                "{source}: {written:?}"
            );
            assert_eq!(written.unnamed, unnamed, "{source}: {written:?}");
        }
    }

    #[test]
    fn external_file_execution_changes_the_binding_at_procedure_entry() {
        for (boundary, may_rebind) in [
            ("source lib.tcl", true),
            ("load libexample.so", true),
            ("list [source lib.tcl]", true),
            ("interp alias {} include {} source; include lib.tcl", true),
            ("proc source {args} {}; source lib.tcl", false),
            ("package require example", false),
            ("", false),
        ] {
            let src = format!("proc p {{}} {{ set s 1; set s 2 }}\n{boundary}\np\n");
            let (unit, registry) = analyse(&src);
            let cfg =
                crate::cfg_builder::build_cfg_with_registry(&unit.ir_module, false, &registry);
            let proc = &cfg.procedures["::p"];
            assert_eq!(proc.command_binding_sites.len(), 2, "{boundary}");
            assert_eq!(
                proc.rebound_command_bindings.len(),
                if may_rebind { 2 } else { 0 },
                "{boundary}"
            );
        }
    }

    #[test]
    fn a_proven_absolute_source_preserves_unrelated_typed_bindings() {
        let directory = env!("CARGO_MANIFEST_DIR").replace('\\', "/");
        let registry = CommandRegistry::build_default();
        for (suffix, child, expected) in [
            ("c221-lib.tcl", "proc peek {} {upvar 1 s v; puts $v}", 0),
            (
                "alias/../c221-lib.tcl",
                "proc peek {} {upvar 1 s v; puts $v}",
                2,
            ),
            (
                "c221-lib.tcl",
                "rename ::set ::saved; proc ::set args {puts replacement}",
                2,
            ),
            ("c221-lib.tcl", "# comment\rrename ::set {}\n", 2),
            (
                "c221-lib.tcl",
                "proc peek {} {rename ::set {}; puts changed}",
                2,
            ),
        ] {
            let filename = format!("{directory}/{suffix}");
            let parent = format!("source {{{filename}}}\nproc p {{}} {{set s 1; set s 2}}\np");
            let files = SourceBindingFiles::from([(filename.clone(), child.to_owned())]);
            let unit = CompilationUnit::build_with_options(
                &parent,
                crate::compilation_unit::UnitBuildOptions {
                    registry: &registry,
                    defer_top_level: false,
                    config: tcl_lexer::LexerConfig::default(),
                    dialect: None,
                    external_call_sites: None,
                    source_binding_files: Some(&files),
                    declared_commands: None,
                    other_irules: None,
                },
            );
            let cfg =
                crate::cfg_builder::build_cfg_with_registry(&unit.ir_module, false, &registry);
            let proc = &cfg.procedures["::p"];
            assert_eq!(proc.command_binding_sites.len(), 2, "{child}");
            assert_eq!(
                proc.rebound_command_bindings.len(),
                expected,
                "{suffix}: {child}"
            );
        }
    }

    /// `namespace eval a::b` creates `::a` and `::a::b`; `namespace delete
    /// ::a` removes both and nothing beside them; a deletion whose namespace
    /// cannot be named may remove any (#2424).
    #[test]
    fn namespace_existence_follows_creation_and_deletion() {
        use tcl_registry::NamespaceTransitionTarget::Named;
        let site = crate::ir::ExecutionNamespace::exact("::");
        let literal = |name: &str| Named(TransitionSubject::Literal(name.to_owned()));
        let mut bindings = ModuleCommandBindings::default();
        for namespace in [literal("a::b"), literal("::c")] {
            bindings.record_namespace_existence(&NamespaceTransition::Ensure { namespace }, &site);
        }
        assert!(
            ["::a", "::a::b", "::c"]
                .iter()
                .all(|ns| bindings.namespace_exists(ns))
        );
        bindings.record_namespace_existence(
            &NamespaceTransition::Delete {
                namespace: literal("::a"),
            },
            &site,
        );
        assert!(!bindings.namespace_exists("::a") && !bindings.namespace_exists("::a::b"));
        assert!(bindings.namespace_exists("::c") && bindings.namespace_exists("::"));
        bindings.record_namespace_existence(
            &NamespaceTransition::Delete {
                namespace: Named(TransitionSubject::Unknown {
                    argument_index: 1,
                    word_kind: tcl_registry::InvocationWordKind::Dynamic,
                }),
            },
            &site,
        );
        assert!(!bindings.namespace_exists("::c"));
    }

    /// A `namespace import` that shadows a proc declared in the same
    /// namespace must distrust that binding — tclsh answers `EVIL` for the
    /// sheet below, so folding `::ns::answer` with the declared body is
    /// wrong. A *globbed* import elsewhere must not distrust the source
    /// namespace it imports *from*, or an ordinary `namespace import ::lib::*`
    /// would stop every fold in `::lib`.
    #[test]
    fn an_import_shadowing_a_declared_proc_distrusts_only_its_namespace() {
        let reg = CommandRegistry::build_default();
        let shadowed = "namespace eval ::evil { proc answer {} {return EVIL} ; namespace export answer }\n             namespace eval ::ns { proc answer {} { return 42 } ; namespace import -force ::evil::answer }\n";
        let cu = CompilationUnit::build_for(shadowed, &reg, false);
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(
            !m.trusts_proc_binding("::ns::answer"),
            "the import shadows the declared proc"
        );
        assert!(
            m.trusts_proc_binding("::evil::answer"),
            "the namespace imported *from* is untouched"
        );

        // A wildcard import makes only its target namespace opaque.
        let wildcard = "namespace eval ::lib { proc helper {} { return 1 } ; namespace export helper }\n             namespace eval ::app { namespace import ::lib::* }\n";
        let cu = CompilationUnit::build_for(wildcard, &reg, false);
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(!m.trusts_proc_binding("::app::helper"));
        assert!(
            m.trusts_proc_binding("::lib::helper"),
            "the imported-from namespace still folds"
        );
    }

    /// An iRules `when` body runs in the namespace the `when` sits in (BIG-IP
    /// 21.1: `[namespace current]` in `RULE_INIT` is `::`), not one derived
    /// from its synthetic `::when::EVENT` name. Its typed-lowering sites were
    /// recorded there, so they stay exact and one handler's `set` leaves every
    /// other body's command bindings closed (#2356).
    #[test]
    fn an_irules_handler_runs_in_the_namespace_it_was_lowered_in() {
        let mut reg = CommandRegistry::build_default();
        reg.load_irules();
        let profile =
            tcl_registry::model::ingress::resolve_environment("f5-irules").analyser_profile();
        let source = "when HTTP_REQUEST { log local0. [expr {2 * 3}] }\n\
                      when CLIENT_ACCEPTED { set v 1 }\n";
        let cu = CompilationUnit::build_for_profile(source, &reg, false, profile);
        let handler = &cu.ir_module.procedures["::when::CLIENT_ACCEPTED"].body;
        assert!(
            cu.ir_module
                .executable_script_roots()
                .into_iter()
                .any(|(script, namespace)| std::ptr::eq(script, handler)
                    && namespace == crate::ir::ExecutionNamespace::exact("::")),
            "the handler body is a root executing in ::"
        );
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            !bindings.has_opaque_domain(),
            "a handler's typed `set` must not widen the module's bindings"
        );
    }

    /// A `TclOO` method runs in the receiver's namespace, chosen at run time,
    /// so a command it names relatively may resolve to an object-local
    /// implementation. That uncertainty belongs to the frame: it disqualifies
    /// facts derived inside the body, and leaves the names the top level and
    /// the procedures resolve untouched.
    #[test]
    fn an_ordinary_method_body_scopes_its_opacity_to_its_own_frame() {
        let reg = CommandRegistry::build_default();
        for body in [
            "puts hi",
            "my helper",
            "next",
            "set y 1",
            "if {1} { puts hi }",
        ] {
            let src = format!(
                "oo::class create ::A {{\n    method m {{}} {{ {body} }}\n}}\nproc p {{}} {{ return 1 }}\n"
            );
            let cu = CompilationUnit::build_for(&src, &reg, false);
            let m = scan_module_command_mutations(&cu.ir_module, &reg);
            assert!(
                m.has_runtime_selected_frames(),
                "{body}: the frame itself stays opaque"
            );
            assert!(
                m.trusts("string"),
                "{body}: a builtin the module never touches must stay trusted"
            );
            assert!(
                m.trusts_proc_binding("::p"),
                "{body}: a proc declared outside the class must stay trusted"
            );
        }
    }

    #[test]
    fn nested_and_prefixed_trace_registrations_guard_alias_writes() {
        let reg = CommandRegistry::build_default();
        for src in [
            "set ignored [trace add variable x write callback]",
            "set ignored [trace add execution set leave callback]",
            "interp alias {} addtrace {} trace add variable\naddtrace x write callback",
            "interp alias {} addtrace {} trace add execution\naddtrace set leave callback",
            "trace $operation execution set leave callback",
            "list [trace $operation execution set leave callback]",
            "interp alias {} addtrace {} trace\naddtrace $operation execution set leave callback",
            "interp alias {} addtrace {} trace\nlist [addtrace $operation execution set leave callback]",
        ] {
            let cu = CompilationUnit::build_for(src, &reg, false);
            let (_, alias_trace) =
                ModuleCommandBindings::analyse_with_alias_trace(&cu.ir_module, &reg);
            assert!(alias_trace, "{src}");
        }
        for src in ["set x 1", "trace info execution set"] {
            let cu = CompilationUnit::build_for(src, &reg, false);
            let (_, alias_trace) =
                ModuleCommandBindings::analyse_with_alias_trace(&cu.ir_module, &reg);
            assert!(!alias_trace, "{src}");
        }
        let original = CompilationUnit::build_for("list [trace info variable x]", &reg, false);
        let registration =
            CompilationUnit::build_for("list [trace add variable x write callback]", &reg, false);
        let (plain, plain_trace) =
            ModuleCommandBindings::analyse_with_alias_trace(&original.ir_module, &reg);
        let (traced, observed_trace) =
            ModuleCommandBindings::analyse_with_alias_trace(&registration.ir_module, &reg);
        assert!(!plain_trace);
        assert!(observed_trace);
        assert_eq!(plain, traced);
    }

    /// A binding change from such a frame names its subject where this scan
    /// cannot look, so it carries past the frame and no name in the module
    /// survives it.
    #[test]
    fn a_binding_change_in_a_runtime_selected_frame_distrusts_the_module() {
        let reg = CommandRegistry::build_default();
        for body in [
            "rename puts myputs",
            "proc helper {} { return 1 }",
            "interp alias {} shout {} puts",
            "namespace import ::lib::*",
        ] {
            let src = format!(
                "oo::class create ::A {{\n    method m {{}} {{ {body} }}\n}}\nproc p {{}} {{ return 1 }}\n"
            );
            let cu = CompilationUnit::build_for(&src, &reg, false);
            let m = scan_module_command_mutations(&cu.ir_module, &reg);
            assert!(
                !m.trusts_proc_binding("::p"),
                "{body}: an unspellable subject must distrust the module"
            );
        }
    }

    /// A rebinding does not stop carrying past the frame because it sits in a
    /// statically lowered `eval` or `uplevel`. Those lower to
    /// `Statement::Block` / `Statement::UpFrame`, whose bodies are part of the
    /// frame like any other nested script: `m` really does remove `::string`,
    /// so a fold of `[string length x]` elsewhere would be a miscompile.
    #[test]
    fn a_rebinding_inside_a_lowered_eval_or_uplevel_still_distrusts_the_module() {
        let reg = CommandRegistry::build_default();
        for body in [
            "puts hi; eval {rename ::string ::saved}",
            "puts hi; uplevel 1 {rename ::string ::saved}",
            "puts hi; if {1} { eval {rename ::string ::saved} }",
        ] {
            let src = format!(
                "oo::class create ::A {{\n    method m {{}} {{ {body} }}\n}}\nproc p {{}} {{ return 1 }}\n"
            );
            let cu = CompilationUnit::build_for(&src, &reg, false);
            let m = scan_module_command_mutations(&cu.ir_module, &reg);
            assert!(
                !m.trusts("string"),
                "{body}: a rebinding in a lowered body must distrust the module"
            );
        }
    }

    /// A body whose commands all resolve absolutely is namespace-invariant, so
    /// it takes the ordinary scan and leaves no frame opacity behind.
    #[test]
    fn an_absolute_only_method_body_leaves_no_frame_opacity() {
        let reg = CommandRegistry::build_default();
        let src =
            "oo::class create ::A {\n    method m {} { ::puts hi }\n}\nproc p {} { return 1 }\n";
        let cu = CompilationUnit::build_for(src, &reg, false);
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(!m.has_runtime_selected_frames());
        assert!(m.trusts_proc_binding("::p"));
        assert!(m.trusts("puts"));
    }

    /// The snapshot is the per-procedure lattice memo's trust fact, so every
    /// field of the summary must survive the round trip and take part in the
    /// key: a memo taken under one binding state must never answer for
    /// another. The literal names every field, so a field added to the
    /// summary fails to compile here until it is carried.
    #[test]
    fn the_trust_snapshot_round_trips_every_mutation_field() {
        let every = ModuleCommandMutations {
            names: std::iter::once("llength".to_owned()).collect(),
            rebound: std::iter::once("p".to_owned()).collect(),
            several_targets: std::iter::once("::add".to_owned()).collect(),
            several_unregistered: std::iter::once("::add".to_owned()).collect(),
            renamed_builtins: std::iter::once(("::put".to_owned(), "::puts".to_owned())).collect(),
            dynamic: true,
            dynamic_scope: DynamicMutationScope::Full,
            rebinding_subjects: RebindingSubjects::SomeUnnameable,
            runtime_selected_frames: true,
            resolution_changed: true,
            opaque_namespaces: std::iter::once("::ns".to_owned()).collect(),
            precision_written: PrecisionWrites::MayBeWritten,
            assignment_trace: AssignmentTrace::Possible,
            alias_trace: AssignmentTrace::Possible,
        };
        assert_eq!(every.snapshot().to_mutations(), every);
        let base = ModuleCommandMutations::default();
        let one_field: [ModuleCommandMutations; 10] = [
            ModuleCommandMutations {
                names: every.names.clone(),
                ..base.clone()
            },
            ModuleCommandMutations {
                rebound: every.rebound.clone(),
                several_targets: every.several_targets.clone(),
                several_unregistered: every.several_unregistered.clone(),
                ..base.clone()
            },
            ModuleCommandMutations {
                renamed_builtins: every.renamed_builtins.clone(),
                ..base.clone()
            },
            ModuleCommandMutations {
                dynamic: true,
                ..base.clone()
            },
            ModuleCommandMutations {
                rebinding_subjects: RebindingSubjects::SomeUnnameable,
                ..base.clone()
            },
            ModuleCommandMutations {
                runtime_selected_frames: true,
                ..base.clone()
            },
            ModuleCommandMutations {
                resolution_changed: true,
                ..base.clone()
            },
            ModuleCommandMutations {
                opaque_namespaces: every.opaque_namespaces.clone(),
                ..base.clone()
            },
            ModuleCommandMutations {
                precision_written: PrecisionWrites::MayBeWritten,
                ..base.clone()
            },
            ModuleCommandMutations {
                assignment_trace: AssignmentTrace::Possible,
                ..base.clone()
            },
        ];
        for m in &one_field {
            assert_eq!(&m.snapshot().to_mutations(), m);
            assert_ne!(m.snapshot(), base.snapshot(), "{m:?} is part of the key");
        }

        // A scanned summary answers both trust stances alike from the
        // snapshot: `rename $a {}` names no subject, so no builtin is
        // claimable (#2168), and an unknown head raises only the top.
        let reg = CommandRegistry::build_default();
        for src in [
            "set a llength\nrename $a {}\n",
            "someUnknownLibraryCall x\n",
            "proc llength {l} { return 99 }\n",
        ] {
            let cu = CompilationUnit::build_for(src, &reg, false);
            let scanned = scan_module_command_mutations(&cu.ir_module, &reg);
            let restored = scanned.snapshot().to_mutations();
            assert_eq!(restored, scanned, "{src:?}");
            for name in ["llength", "list", "set"] {
                assert_eq!(
                    restored.observed_binding_is_the_builtin(name),
                    scanned.observed_binding_is_the_builtin(name),
                    "{src:?} {name}"
                );
                assert_eq!(
                    restored.trusts(name),
                    scanned.trusts(name),
                    "{src:?} {name}"
                );
            }
        }
    }

    /// The frame fact is part of the memo key: a summary taken with every
    /// frame statically nameable must not be reused once one is not.
    #[test]
    fn the_frame_fact_survives_a_snapshot_round_trip() {
        let reg = CommandRegistry::build_default();
        let src = "oo::class create ::A {\n    method m {} { puts hi }\n}\n";
        let cu = CompilationUnit::build_for(src, &reg, false);
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(m.has_runtime_selected_frames());
        assert!(m.snapshot().to_mutations().has_runtime_selected_frames());
        assert_ne!(
            m.snapshot(),
            ModuleCommandMutations::default().snapshot(),
            "the frame fact must distinguish the two summaries"
        );
    }

    #[test]
    fn independently_analysed_summaries_are_semantically_equal() {
        let (cu, reg) = analyse("interp alias {} e {} expr\ne {1 + 1}");
        let first = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        let second = ModuleCommandBindings::analyse(&cu.ir_module, &reg);

        assert!(!first.bindings.shares_all_with(&second.bindings));
        assert!(
            !first
                .root_boundary_bindings
                .shares_all_with(&second.root_boundary_bindings)
        );
        assert_eq!(first, second);
        assert!(
            !first.same_state(&second),
            "the analysis-local fast path deliberately requires one shared baseline Arc"
        );
    }

    #[test]
    fn binding_state_forks_copy_procedure_inventory_only_for_a_new_body() {
        let (cu, reg) = analyse("proc first {} {return 1}\nproc second {} {return 2}");
        let original = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        let mut fork = original.clone();

        assert!(Arc::ptr_eq(
            &original.procedure_bodies,
            &fork.procedure_bodies
        ));
        assert!(original.same_state(&fork));

        assert!(!fork.extend_procedure_bodies(["::first".to_owned()]));
        assert!(
            Arc::ptr_eq(&original.procedure_bodies, &fork.procedure_bodies),
            "re-observing a retained body must not detach the shared inventory"
        );

        assert!(fork.extend_procedure_bodies(["::recovered".to_owned()]));
        assert!(!Arc::ptr_eq(
            &original.procedure_bodies,
            &fork.procedure_bodies
        ));
        assert!(!original.procedure_bodies.contains("::recovered"));
        assert!(fork.procedure_bodies.contains("::recovered"));
        assert!(!original.same_state(&fork));
    }

    #[test]
    fn binding_state_forks_copy_binding_map_only_for_a_changed_entry() {
        let (cu, reg) = analyse("proc first {} {return 1}\nproc second {} {return 2}");
        let original = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        let mut unchanged = original.clone();

        assert!(original.bindings.shares_all_with(&unchanged.bindings));
        assert!(
            original
                .root_boundary_bindings
                .shares_all_with(&unchanged.root_boundary_bindings)
        );
        assert!(!unchanged.join(&original));
        assert!(
            original.bindings.shares_all_with(&unchanged.bindings),
            "joining an identical fork must not detach the shared map"
        );

        let (existing_name, existing_bindings) = original
            .bindings
            .iter()
            .next()
            .expect("procedure analysis publishes at least one binding");
        unchanged.replace(existing_name.clone(), existing_bindings.clone());
        assert!(
            original.bindings.shares_all_with(&unchanged.bindings),
            "replacing an entry with its current value must not detach the shared map"
        );

        let mut changed = original.clone();
        changed.replace(
            "::recovered".to_owned(),
            BTreeSet::from([MayBinding::Unknown]),
        );
        assert!(!original.bindings.shares_all_with(&changed.bindings));
        assert!(!original.bindings.contains_key("::recovered"));
        assert_eq!(
            changed.bindings.get("::recovered"),
            Some(&BTreeSet::from([MayBinding::Unknown]))
        );
        assert!(
            original
                .root_boundary_bindings
                .shares_all_with(&changed.root_boundary_bindings),
            "a flow-state mutation must not copy the immutable boundary map"
        );
        assert!(Arc::ptr_eq(
            &original.procedure_bodies,
            &changed.procedure_bodies
        ));
        assert!(!original.same_state(&changed));
    }

    #[test]
    fn exact_procedure_delta_preserves_history_and_root_boundary() {
        let (cu, reg) = analyse("proc first {} {return 1}\nproc second {} {return 2}");
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        let procedure_target = MayBinding::Target(ResolvedCommandTarget {
            command: "::first".to_owned(),
            prepended: Vec::new(),
            registry_backed: false,
            terminal: true,
            retained_definition: true,
        });

        assert_eq!(
            bindings.bindings.get("::first"),
            Some(&BTreeSet::from([
                MayBinding::Missing,
                procedure_target.clone()
            ])),
            "the historical view includes the state before and after definition"
        );
        assert_eq!(
            bindings.root_boundary_bindings.get("::first"),
            Some(&BTreeSet::from([procedure_target])),
            "only the post-definition binding is replayable at another root"
        );
    }

    #[test]
    fn exact_procedure_delta_retains_non_binding_opacity() {
        let mut reg = CommandRegistry::build_default();
        let mut external_proc = reg.get("proc").expect("core proc spec").clone();
        external_proc.traits |= tcl_registry::Traits::LOADS_EXTERNAL_UNIT;
        reg.insert(external_proc);

        // The leading command ensures the observed state already exists when
        // the exact definition runs. A one-key fast path here would suppress
        // the ordinary observation and lose the external-unit opacity that
        // accompanies the otherwise-exact Define(Procedure).
        let cu =
            CompilationUnit::build_for("set marker 1\nproc created {} {return ok}", &reg, false);
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);

        assert!(bindings.opaque_binding_mutation);
        assert!(bindings.has_opaque_domain());
        assert!(
            bindings.mutation_projection(&reg).has_dynamic_mutation(),
            "the historical mutation projection must retain external-unit opacity"
        );
    }

    #[test]
    fn exact_procedure_delta_retains_immediate_body_binding_mutation() {
        let mut reg = CommandRegistry::build_default();
        let mut immediate_proc = reg.get("proc").expect("core proc spec").clone();
        immediate_proc
            .traits
            .remove(tcl_registry::Traits::DEFERS_BODY);
        immediate_proc.frame_effect = Some(tcl_registry::FrameEffectSpec {
            level_word: tcl_registry::FrameLevelWord::None,
            layout: tcl_registry::FrameArgLayout::ScriptInCurrentFrame,
        });
        reg.insert(immediate_proc);

        // This authored Proc-lowering operation both defines `created` and
        // immediately evaluates its body. The nested definition changes a
        // second binding without necessarily growing any non-binding axis:
        // both procedure bodies can already be present in the module inventory.
        let cu = CompilationUnit::build_for(
            "set marker 1\nproc created {} {proc set {} {return hijacked}}",
            &reg,
            false,
        );
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);

        assert!(
            !bindings.mutation_projection(&reg).trusts("set"),
            "the historical view must retain the immediately evaluated body's builtin redefinition"
        );
    }

    #[test]
    fn narrow_proc_binding_projection_excludes_unavailable_body_opacity() {
        let (cu, reg) = analyse("missing_command argument\nproc retained {} {return ok}");
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);

        assert!(
            bindings.mutation_projection(&reg).has_dynamic_mutation(),
            "an unresolved command may load code that changes builtin trust"
        );
        assert!(
            bindings
                .proc_binding_trust_projection()
                .trusts_proc_binding("::retained"),
            "unavailable code does not itself prove that a retained proc was rebound"
        );
    }

    #[test]
    fn narrow_proc_binding_projection_tracks_dynamic_rebinding_subjects() {
        let (cu, reg) =
            analyse("set name retained\nrename $name saved\nproc retained {} {return ok}");
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        let trust = bindings.proc_binding_trust_projection();

        assert!(trust.has_dynamic_binding_transition());
        assert!(!trust.trusts_proc_binding("::retained"));
    }

    #[test]
    fn narrow_proc_binding_projection_retains_static_namespace_candidates() {
        let (cu, reg) = analyse("namespace eval ::n {rename retained saved}");
        let trust =
            ModuleCommandBindings::analyse(&cu.ir_module, &reg).proc_binding_trust_projection();

        assert!(!trust.has_dynamic_binding_transition());
        assert!(!trust.trusts_proc_binding("::n::retained"));
        assert!(
            !trust.trusts_proc_binding("::retained"),
            "the legacy source scan also records a global fallback candidate"
        );
    }

    #[test]
    fn unperturbed_builtin_is_builtin_no_rebound() {
        let (cu, reg) = analyse("string toupper a");
        let fu = &cu.top_level;
        let cb = analyse_command_binding(&fu.cfg, &reg, &[]);
        assert!(cb.is_original_builtin_at(fu.cfg.entry, 0, "string"));
        assert!(cb.rebound_names().is_empty());
        assert!(!cb.has_wildcard());
    }

    #[test]
    fn class_destroy_makes_the_class_command_opaque() {
        // `Animal destroy` deletes the class command: the binding is Class
        // before the destroy and Opaque after, so a later `Animal new`
        // draws W128.  Definer creation and the destructive method are
        // both registry data (definition_body / oo::object's `destroy`).
        let (cu, reg) = analyse(
            "oo::class create Animal {}
Animal new
Animal destroy
Animal new",
        );
        let fu = &cu.top_level;
        let cb = analyse_command_binding(&fu.cfg, &reg, &[]);
        let entry = fu.cfg.entry;
        let animal_calls: Vec<_> = fu.cfg.blocks[&entry]
            .statements
            .iter()
            .enumerate()
            .filter_map(|(index, stmt)| {
                matches!(stmt, Statement::Call { command, .. } | Statement::Barrier { command, .. }
                    if command == "Animal")
                .then_some(index)
            })
            .collect();
        assert_eq!(
            cb.binding_at(entry, animal_calls[0], "Animal").kind,
            BindingKind::Class
        );
        assert_eq!(
            cb.binding_at(entry, animal_calls[2], "Animal").kind,
            BindingKind::Opaque,
            "the class command is deleted after `Animal destroy`"
        );
        assert!(cb.rebound_names().contains("::Animal"));
    }

    #[test]
    fn instance_destroy_makes_the_instance_command_opaque() {
        // `Animal create fido` binds the instance command; `fido destroy`
        // deletes it; the class itself stays bound.
        let (cu, reg) = analyse(
            "oo::class create Animal {}
Animal create fido
fido destroy
fido bark
Animal new",
        );
        let fu = &cu.top_level;
        let cb = analyse_command_binding(&fu.cfg, &reg, &[]);
        let entry = fu.cfg.entry;
        let invocation_index = |command: &str, first_arg: &str| {
            fu.cfg.blocks[&entry]
                .statements
                .iter()
                .position(|stmt| {
                    matches!(stmt,
                        Statement::Call { command: source, args, .. }
                        | Statement::Barrier { command: source, args, .. }
                        if source == command
                            && args.first().is_some_and(|arg| arg == first_arg))
                })
                .unwrap()
        };
        assert_eq!(
            cb.binding_at(entry, invocation_index("fido", "bark"), "fido")
                .kind,
            BindingKind::Opaque
        );
        assert_eq!(
            cb.binding_at(entry, invocation_index("Animal", "new"), "Animal")
                .kind,
            BindingKind::Class
        );
    }

    #[test]
    fn closed_static_descriptor_does_not_mask_a_live_object_receiver() {
        let mut reg = CommandRegistry::build_default();
        reg.insert(tcl_registry::CommandSpec {
            name: "Animal",
            state_transitions: Some(tcl_registry::StateTransitionDescriptor::EMPTY),
            ..tcl_registry::CommandSpec::DEFAULT
        });
        let cu = CompilationUnit::build_for(
            "oo::class create Animal {}\nAnimal destroy\nAnimal new",
            &reg,
            false,
        );
        let fu = &cu.top_level;
        let cb = analyse_command_binding(&fu.cfg, &reg, &[]);
        assert_eq!(
            cb.binding_at(fu.cfg.entry, 2, "Animal").kind,
            BindingKind::Opaque,
            "the live object binding wins over the shadowed static descriptor"
        );
    }

    #[test]
    fn destroy_as_ordinary_argument_is_not_a_deletion() {
        // A proc named `destroy` taking a class name as an ARGUMENT must
        // not delete anything: the head is the proc, not the class.
        let (cu, reg) = analyse(
            "oo::class create Animal {}
proc destroy {x} { puts $x }
destroy Animal
Animal new",
        );
        let fu = &cu.top_level;
        let cb = analyse_command_binding(&fu.cfg, &reg, &[]);
        let entry = fu.cfg.entry;
        assert_eq!(
            cb.binding_at(entry, 3, "Animal").kind,
            BindingKind::Class,
            "the class survives an unrelated `destroy` call"
        );
    }

    #[test]
    fn snit_type_creation_binds_a_class() {
        let (cu, reg) = analyse(
            "snit::type Dog {}
Dog destroy
Dog create d",
        );
        let fu = &cu.top_level;
        let cb = analyse_command_binding(&fu.cfg, &reg, &[]);
        let entry = fu.cfg.entry;
        assert_eq!(cb.binding_at(entry, 1, "Dog").kind, BindingKind::Class);
        assert_eq!(cb.binding_at(entry, 2, "Dog").kind, BindingKind::Opaque);
    }

    #[test]
    fn rename_deletion_makes_old_name_opaque_flow_sensitively() {
        // `string` is its builtin before the rename, opaque after.
        let (cu, reg) = analyse("string toupper a\nrename string {}\nstring toupper b");
        let fu = &cu.top_level;
        let cb = analyse_command_binding(&fu.cfg, &reg, &[]);
        let entry = fu.cfg.entry;
        assert!(cb.is_original_builtin_at(entry, 0, "string"));
        assert_eq!(
            cb.binding_at(entry, 2, "string").kind,
            BindingKind::Opaque,
            "string is renamed away before stmt 2"
        );
        assert!(cb.rebound_names().contains("::string"));
    }

    #[test]
    fn rename_redirect_moves_binding_to_new_name() {
        let (cu, reg) = analyse("rename string mystr\nmystr toupper b");
        let fu = &cu.top_level;
        let cb = analyse_command_binding(&fu.cfg, &reg, &[]);
        let entry = fu.cfg.entry;
        // After the rename: old `string` is opaque, `mystr` inherits the
        // builtin binding `string` denoted.
        assert_eq!(cb.binding_at(entry, 1, "string").kind, BindingKind::Opaque);
        assert_eq!(cb.binding_at(entry, 1, "mystr").kind, BindingKind::Builtin);
    }

    #[test]
    fn proc_redefinition_binds_name_to_proc() {
        let (cu, reg) = analyse("proc string {x} { return $x }\nstring foo");
        let fu = &cu.top_level;
        let cb = analyse_command_binding(&fu.cfg, &reg, &[]);
        let entry = fu.cfg.entry;
        let b = cb.binding_at(entry, 1, "string");
        assert_eq!(b.kind, BindingKind::Proc);
        assert_eq!(b.target.as_deref(), Some("::string"));
        assert!(!cb.is_original_builtin_at(entry, 1, "string"));
        assert!(cb.rebound_names().contains("::string"));
    }

    #[test]
    fn dynamic_rename_collapses_to_wildcard() {
        let (cu, reg) = analyse("set x foo\nrename $x bar\nstring toupper a");
        let fu = &cu.top_level;
        let cb = analyse_command_binding(&fu.cfg, &reg, &[]);
        assert!(cb.has_wildcard(), "dynamic rename sets the wildcard");
        // Under the wildcard everything resolves to Unknown (⊤), never a
        // concrete binding — so no spurious W128 can fire.
        let entry = fu.cfg.entry;
        assert_eq!(cb.binding_at(entry, 2, "string").kind, BindingKind::Unknown);
    }

    #[test]
    fn expanded_embedded_rename_widens_module_bindings() {
        // Tcl 9.0.4 expands this one source word into rename's two arguments:
        // `saved_llength {a b c}` subsequently returns 3. The source position
        // before expansion is therefore not a literal one-argument rename.
        let (cu, reg) = analyse("set ignored [rename {*}{llength saved_llength}]");
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            bindings.has_opaque_domain(),
            "expanded rename operands must conservatively widen command bindings"
        );
    }

    #[test]
    fn expanded_embedded_command_head_widens_module_bindings() {
        // Tcl 9.0.4 executes this as `rename string saved_string`; the expanded
        // source word is not a static command name, even though its wrapped
        // value is literal.
        let (cu, reg) = analyse("set ignored [{*}{rename string saved_string}]");
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            bindings.has_opaque_domain(),
            "an expanded command head has unknown command identity and argv shape"
        );
    }

    #[test]
    fn embedded_non_body_ensemble_leaf_preserves_command_trust() {
        let (cu, reg) = analyse("proc p {} {set x [namespace qualifiers ::a::b]}");
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            !bindings.has_opaque_domain(),
            "a resolved non-body namespace leaf must not inherit the root's dynamic-body opacity"
        );
        let mutations = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(mutations.trusts("namespace"));
        assert!(mutations.trusts("self"));
    }

    #[test]
    fn namespace_code_captures_direct_and_embedded_bodies_without_replaying_them() {
        for source in [
            "namespace code {rename set saved_set}",
            "set body {rename set saved_set}\nset callback [namespace code $body]",
        ] {
            let (cu, reg) = analyse(source);
            let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
            assert!(
                !bindings.has_opaque_domain(),
                "namespace code stores rather than executes its body: {source}"
            );
            assert!(
                !bindings
                    .targets("::saved_set", "::")
                    .iter()
                    .any(|target| target.command == "::set"),
                "a captured namespace code body must not mutate bindings now: {source}"
            );
        }
    }

    #[test]
    fn evaluated_body_interpreter_realm_preserves_only_proven_parent_bindings() {
        for source in [
            "interp create slave\ninterp eval slave {set x 99}",
            "interp create slave\ninterp eval slave {puts child}",
        ] {
            let (cu, reg) = analyse(source);
            let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
            assert!(
                !bindings.has_opaque_domain(),
                "a harmless readable body in a named child leaves the parent command table unchanged: {source}"
            );
        }

        for source in [
            "interp eval {} {rename set saved_set}",
            "set child slave\ninterp eval $child {set x 99}",
            "interp create slave\ninterp eval slave {rename set saved_set}",
        ] {
            let (cu, reg) = analyse(source);
            let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
            assert!(
                bindings.has_opaque_domain(),
                "a current, unknown, or command-mutating child body must fail closed: {source}"
            );
        }
    }

    #[test]
    fn namespace_resolution_transitions_widen_but_creation_and_export_do_not() {
        for source in [
            "namespace eval ::n {}",
            "namespace eval ::n {namespace export *}",
            "set name v\nglobal $name",
            "set name v\nvariable $name",
            "set ns ::n\nnamespace upvar $ns v local",
            "set pattern *\nnamespace export $pattern",
        ] {
            let (cu, reg) = analyse(source);
            assert!(
                !ModuleCommandBindings::analyse(&cu.ir_module, &reg).has_opaque_domain(),
                "a namespace or variable-cell transition that preserves lookup must stay closed: {source}"
            );
        }

        for source in [
            "namespace delete ::n",
            "namespace import -force ::m::*",
            "namespace forget ::m::*",
            "namespace path {::m}",
            "namespace unknown handler",
            "namespace ensemble create",
            "set value ::m\nnamespace path $value",
            "set value handler\nnamespace unknown $value",
        ] {
            let (cu, reg) = analyse(source);
            assert!(
                ModuleCommandBindings::analyse(&cu.ir_module, &reg).has_opaque_domain(),
                "a resolution-changing namespace transition must fail closed: {source}"
            );
        }
    }

    #[test]
    fn namespace_resolution_impact_survives_embedding_and_alias_prefixes() {
        for source in [
            "set result [namespace delete ::n]",
            "set result [namespace import -force ::m::*]",
            "set result [namespace forget ::m::*]",
            "set result [namespace path {::m}]",
            "set result [namespace unknown handler]",
            "set result [namespace ensemble create]",
            "interp alias {} mutate {} namespace delete\nmutate ::n",
            "interp alias {} mutate {} namespace import -force\nmutate ::m::*",
            "interp alias {} mutate {} namespace forget\nmutate ::m::*",
            "interp alias {} mutate {} namespace path\nmutate {::m}",
            "interp alias {} mutate {} namespace unknown\nmutate handler",
            "interp alias {} mutate {} namespace ensemble\nmutate create",
        ] {
            let (cu, reg) = analyse(source);
            let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
            assert!(
                bindings.has_opaque_domain(),
                "resolved nested dispatch must retain namespace lookup impact: {source}"
            );
            assert!(
                scan_module_command_mutations(&cu.ir_module, &reg).changes_command_resolution(),
                "resolved nested dispatch must reach the shared mutation projection: {source}"
            );
            assert!(
                !scan_module_command_mutations(&cu.ir_module, &reg).has_dynamic_mutation(),
                "namespace lookup provenance must not become an unrelated dynamic proc rebinding: {source}"
            );
        }

        for source in [
            "set result [namespace export *]",
            "interp alias {} ensure_n {} namespace eval ::n {}\nensure_n",
            "interp alias {} export_any {} namespace export\nexport_any *",
        ] {
            let (cu, reg) = analyse(source);
            assert!(
                !ModuleCommandBindings::analyse(&cu.ir_module, &reg).has_opaque_domain(),
                "Ensure and Export preserve existing command resolution: {source}"
            );
        }
    }

    #[test]
    fn external_unit_execution_widens_direct_and_embedded_command_bindings() {
        for source in [
            "source external.tcl",
            "set result [source external.tcl]",
            "load extension.so",
            "set result [load extension.so]",
            "auto_load widget",
            "set result [auto_load widget]",
            "auto_import pkg::*",
            "set result [auto_import pkg::*]",
            "package require Example",
            "set result [package require Example]",
        ] {
            let (cu, reg) = analyse(source);
            let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
            assert!(
                bindings.has_opaque_domain(),
                "unavailable external code may mutate any command binding: {source}"
            );
        }
    }

    #[test]
    fn direct_unknown_and_unresolved_heads_widen_for_autoload() {
        for source in [
            "unknown missing_command",
            "missing_command argument",
            "set result [missing_command argument]",
        ] {
            let (cu, reg) = analyse(source);
            assert!(
                ModuleCommandBindings::analyse(&cu.ir_module, &reg).has_opaque_domain(),
                "default unknown may autoload a unit that mutates command bindings: {source}"
            );
        }

        let (cu, reg) = analyse("proc local_command {} {return ok}\nlocal_command");
        assert!(
            !ModuleCommandBindings::analyse(&cu.ir_module, &reg).has_opaque_domain(),
            "a retained local procedure is resolved without the unknown path"
        );

        for source in [
            "rename unknown {}\nmissing_command argument",
            "interp alias {} unknown {} puts\nmissing_command argument",
        ] {
            let (cu, reg) = analyse(source);
            assert!(
                !ModuleCommandBindings::analyse(&cu.ir_module, &reg).has_opaque_domain(),
                "a removed or transition-free replacement handler cannot autoload: {source}"
            );
        }

        let (cu, reg) =
            analyse("proc unknown {command args} {rename $command saved_command}\nmissing_command");
        assert!(
            ModuleCommandBindings::analyse(&cu.ir_module, &reg).has_opaque_domain(),
            "a retained dynamic unknown handler body remains opaque"
        );
    }

    #[test]
    fn a_missing_root_binding_dispatches_through_the_live_unknown_handler() {
        let (cu, reg) = analyse(
            "rename unknown old_unknown\n\
             interp alias {} unknown {} rename expr\n\
             proc maybe {} {}\n\
             rename maybe {}\n\
             maybe",
        );
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            bindings.rebound_names().any(|name| name == "::expr"),
            "calling the missing command must execute the replacement unknown prefix and move expr"
        );
        assert!(
            bindings
                .targets("maybe", "::")
                .iter()
                .any(|target| target.command == "::expr"),
            "the unknown prefix must move expr onto the missing spelling"
        );

        let (cu, reg) = analyse("rename unknown {}\nmissing_command");
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(bindings.targets("missing_command", "::").is_empty());
        assert!(!bindings.target_may_be_unknown("missing_command", "::"));
    }

    #[test]
    fn indeterminate_ensemble_dispatch_widens_direct_and_embedded_bodies() {
        for source in [
            "set op eval\nnamespace $op ::n {rename set saved_set}",
            "set op eval\nset result [namespace $op ::n {rename set saved_set}]",
        ] {
            let (cu, reg) = analyse(source);
            let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
            assert!(
                bindings.has_opaque_domain(),
                "a dynamic subcommand can select a body-bearing leaf: {source}"
            );
        }
    }

    #[test]
    fn static_apply_replays_binding_changes_in_default_and_explicit_namespaces() {
        for (source, moved_name) in [
            ("apply {{} {rename set saved_set}}", "::saved_set"),
            (
                "namespace eval ::n {}\napply {{} {rename set saved_set} ::n}",
                "::n::saved_set",
            ),
        ] {
            let (cu, reg) = analyse(source);
            let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
            assert!(
                !bindings.has_opaque_domain(),
                "a literal apply lambda is exactly replayable: {source}"
            );
            assert!(
                bindings
                    .targets(moved_name, "::")
                    .iter()
                    .any(|target| target.command == "::set"),
                "apply body did not move set to {moved_name}: {source}"
            );
        }
    }

    #[test]
    fn dynamic_apply_lambda_keeps_the_command_domain_opaque() {
        let (cu, reg) = analyse(
            "set lambda {{} {rename set saved_set}}\n\
             apply $lambda",
        );
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            bindings.has_opaque_domain(),
            "a substituted lambda may execute unavailable command mutations"
        );
    }

    #[test]
    fn alias_chain_prefix_replays_apply_body_after_arity_validation() {
        let source = "interp alias {} apply_saved {} apply {{} {rename set saved_set}}\n\
                      interp alias {} run_saved {} apply_saved\n\
                      run_saved";
        let (cu, reg) = analyse(source);
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(!bindings.has_opaque_domain());
        assert!(
            bindings
                .targets("::saved_set", "::")
                .iter()
                .any(|target| target.command == "::set"),
            "the alias chain must supply apply's lambda"
        );

        for source in [
            "interp alias {} bad {} apply {{x} {rename set saved_set}}\nbad",
            "interp alias {} bad {} apply {{{x y z}} {rename set saved_set}}\nbad",
        ] {
            let (cu, reg) = analyse(source);
            let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
            assert!(!bindings.has_opaque_domain(), "known apply error: {source}");
            assert!(
                !bindings
                    .targets("::saved_set", "::")
                    .iter()
                    .any(|target| target.command == "::set"),
                "an arity or formal-list error must precede the body: {source}"
            );
        }
    }

    #[test]
    fn static_namespace_eval_replays_binding_changes_in_target_namespace() {
        let (cu, reg) = analyse("namespace eval n { rename set saved_set }");
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            !bindings.has_opaque_domain(),
            "a literal namespace and body are exactly replayable"
        );
        assert!(
            bindings
                .targets("::n::saved_set", "::")
                .iter()
                .any(|target| target.command == "::set"),
            "namespace eval body must run in ::n"
        );
    }

    #[test]
    fn readable_nested_body_retains_intermediate_binding_history() {
        let (cu, reg) =
            analyse("namespace eval ::n { rename ::set ::saved_set; rename ::saved_set ::set }");
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            bindings
                .targets("::saved_set", "::")
                .iter()
                .any(|target| target.command == "::set"),
            "the transient binding is observable while the evaluated body runs"
        );
        assert!(
            !bindings
                .root_boundary_bindings
                .get("::saved_set")
                .is_some_and(|states| states.iter().any(|state| matches!(
                    state,
                    MayBinding::Target(target) if target.command == "::set"
                ))),
            "transient history must not become a replayable root boundary"
        );
    }

    #[test]
    fn dynamic_namespace_eval_target_or_body_keeps_the_domain_opaque() {
        for source in [
            "set ns ::n\nnamespace eval $ns { rename set saved_set }",
            "set body {rename set saved_set}\nnamespace eval ::n $body",
            "set old set\nnamespace eval ::n [list rename $old saved_set]",
        ] {
            let (cu, reg) = analyse(source);
            let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
            assert!(
                bindings.has_opaque_domain(),
                "dynamic namespace eval input must not be replayed as source: {source}"
            );
        }
    }

    #[test]
    fn alias_chain_prefix_replays_namespace_eval_in_normalised_namespace() {
        let source = "interp alias {} in_n {} namespace eval n::\n\
                      interp alias {} run_in_n {} in_n\n\
                      run_in_n {rename set saved_set}";
        let (cu, reg) = analyse(source);
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(!bindings.has_opaque_domain());
        assert!(
            bindings
                .targets("::n::saved_set", "::")
                .iter()
                .any(|target| target.command == "::set"),
            "the alias chain must supply namespace eval's normalised target"
        );
    }

    #[test]
    fn empty_namespace_eval_prefix_does_not_execute_the_body() {
        let (cu, reg) = analyse(
            "interp alias {} in_empty {} namespace eval {}\n\
             in_empty {rename set saved_set}",
        );
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(!bindings.has_opaque_domain());
        assert!(
            !bindings
                .targets("::saved_set", "::")
                .iter()
                .any(|target| target.command == "::set"),
            "namespace eval rejects an empty target before entering its body"
        );
    }

    #[test]
    fn static_delete_and_recreate_does_not_widen_unrelated_commands() {
        let (cu, reg) = analyse(
            "proc p {} {}\n\
             rename p {}\n\
             proc p {} { set local 1 }",
        );
        assert!(cu.ir_module.redefined_procedures.contains("::p"));
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            !bindings.has_opaque_domain(),
            "a readable discarded procedure body must not poison the command domain"
        );
        assert!(
            !bindings.target_may_be_unknown("set", "::"),
            "the unrelated set command remains exactly known"
        );
    }

    #[test]
    fn absolute_heads_keep_relative_transition_operands_in_the_current_namespace() {
        let (cu, reg) = analyse("namespace eval ::n {::rename ::set saved_set}");
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            bindings
                .targets("::n::saved_set", "::")
                .iter()
                .any(|target| target.command == "::set"),
            "absolute head lookup must not replace the command's current namespace"
        );
        assert!(
            !bindings
                .targets("::saved_set", "::")
                .iter()
                .any(|target| target.command == "::set"),
            "the relative destination must not be moved into the global namespace"
        );
    }

    #[test]
    fn absolute_proc_head_keeps_current_namespace_for_discarded_body() {
        let (cu, reg) = analyse(
            "namespace eval ::n {\n\
                 ::proc p {} {::rename ::set saved_set}\n\
                 ::proc p {} {}\n\
             }",
        );
        assert!(cu.ir_module.redefined_procedures.contains("::n::p"));
        let history = discarded_procedure_history(&cu.ir_module, &reg);
        assert!(!history.opaque);
        assert!(
            history
                .modules
                .iter()
                .any(|module| module.top_level_namespace == "::n")
        );
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            bindings
                .targets("::n::saved_set", "::")
                .iter()
                .any(|target| target.command == "::set")
        );
        assert!(
            !bindings
                .targets("::saved_set", "::")
                .iter()
                .any(|target| target.command == "::set")
        );
    }

    #[test]
    fn consumed_typed_head_is_revalidated_in_future_roots() {
        let (cu, reg) = analyse(
            "proc ::uses_set {} { set x 1 }\n\
             rename ::set ::saved_set",
        );
        assert!(
            cu.ir_module.procedures["::uses_set"]
                .body
                .command_binding_sites
                .iter()
                .next()
                .is_some(),
            "structured lowering must retain the consumed set dependency"
        );
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            bindings.has_opaque_domain(),
            "the callable procedure may execute after set no longer denotes the compiled identity"
        );
    }

    #[test]
    fn uplevel_global_proc_body_is_recovered_in_its_runtime_namespace() {
        for wrapper in [
            "uplevel #0 {proc p {} {rename expr saved_expr}}",
            "uplevel #0 {eval {proc p {} {rename expr saved_expr}}}",
        ] {
            let source = format!(
                "proc p {{}} {{}}\n\
                 namespace eval ::n {{\n\
                     proc installer {{}} {{ {wrapper} }}\n\
                 }}"
            );
            let (cu, reg) = analyse(&source);
            assert!(
                cu.ir_module.redefined_procedures.contains("::p"),
                "the #0 body is lowered in the same global namespace Tcl selects"
            );
            let history = discarded_procedure_history(&cu.ir_module, &reg);
            assert!(!history.opaque, "literal runtime body is exact: {wrapper}");
            assert!(
                history
                    .modules
                    .iter()
                    .any(|module| module.top_level_namespace == "::"),
                "misqualified retained bodies must be re-lowered globally: {wrapper}"
            );
            assert!(history.rebound_names.contains("::p"));

            let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
            assert!(
                !bindings.has_opaque_domain(),
                "literal bodies should stay closed: {bindings:#?}"
            );
            assert!(
                bindings
                    .targets("::saved_expr", "::")
                    .iter()
                    .any(|target| target.command == "::expr"),
                "the recovered body must mutate global expr, not ::n::expr: {wrapper}"
            );
            assert!(
                !scan_module_command_mutations(&cu.ir_module, &reg).trusts_proc_binding("::p"),
                "both runtime definitions of ::p make its identity unstable"
            );
        }
    }

    #[test]
    fn unreadable_uplevel_global_proc_body_is_opaque() {
        let (cu, reg) = analyse(
            "namespace eval ::n {\n\
                 proc installer {body} { uplevel #0 {proc p {} $body} }\n\
             }",
        );
        let history = discarded_procedure_history(&cu.ir_module, &reg);
        assert!(
            history.opaque,
            "a misqualified retained procedure cannot borrow an unreadable lexical body"
        );
    }

    #[test]
    fn unavailable_discarded_redefinition_body_keeps_the_domain_opaque() {
        let (cu, reg) = analyse(
            "proc install {replacement} {\n\
                 set p_name {p}\n\
                 proc p {} {}\n\
                 rename p {}\n\
                 proc $p_name {} $replacement\n\
             }\n\
             install {rename set saved_set}\n\
             p",
        );
        assert!(cu.ir_module.redefined_procedures.contains("::p"));
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            bindings.has_opaque_domain(),
            "a runtime-supplied discarded body may mutate any command binding"
        );
    }

    #[test]
    fn direct_and_alias_prefixed_proc_bodies_are_recovered_before_binding() {
        for source in [
            "proc p {} {rename expr saved_expr}\np",
            "interp alias {} makep {} proc p; makep {} {rename expr saved_expr}; p",
            "interp alias {} makep_target {} proc p\n\
             interp alias {} makep {} makep_target\n\
             makep {} {rename expr saved_expr}\n\
             p",
        ] {
            let (cu, reg) = analyse(source);
            let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
            assert!(
                !bindings.has_opaque_domain(),
                "a literal typed proc body is exactly recoverable: {source}"
            );
            assert!(
                bindings
                    .targets("::saved_expr", "::")
                    .iter()
                    .any(|target| target.command == "::expr"),
                "the recovered procedure body must contribute its expr rename: {source}"
            );
            let mutations = scan_module_command_mutations(&cu.ir_module, &reg);
            assert!(
                !mutations.trusts("expr"),
                "compiler consumers must not trust expr after the recovered body: {source}"
            );
        }
    }

    #[test]
    fn constructed_namespace_eval_defers_procedure_body_effects_to_the_root_fixpoint() {
        let (cu, reg) =
            analyse("namespace eval ::n [list proc mutate {} {rename ::set ::saved_set}]");
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            !bindings.has_opaque_domain(),
            "the constructed script and procedure body are both exact"
        );
        assert!(
            bindings
                .targets("::saved_set", "::")
                .iter()
                .any(|target| target.command == "::set"),
            "the constructed procedure must become a future executable root"
        );
    }

    #[test]
    fn constructed_procedure_roots_discovered_by_a_root_reach_the_next_round() {
        let (cu, reg) = analyse(
            "namespace eval ::n [list proc installer {} {\
                 proc late {} {rename ::set ::saved_set}\
             }]",
        );
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            bindings
                .targets("::saved_set", "::")
                .iter()
                .any(|target| target.command == "::set"),
            "a nested definition discovered while replaying installer must schedule late"
        );
    }

    #[test]
    fn constructed_procedure_redefinitions_retain_every_possible_body() {
        let (cu, reg) = analyse(
            "namespace eval ::n [list proc mutate {} {rename ::set ::saved_set}]\n\
             namespace eval ::n [list proc mutate {} {rename ::expr ::saved_expr}]",
        );
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        for (alias, target) in [("::saved_set", "::set"), ("::saved_expr", "::expr")] {
            assert!(
                bindings
                    .targets(alias, "::")
                    .iter()
                    .any(|resolved| resolved.command == target),
                "every exact replacement body remains a possible future root: {alias}"
            );
        }
    }

    #[test]
    fn constructed_namespaced_tcloo_method_uses_runtime_receiver_namespace() {
        let (cu, reg) = analyse(
            "namespace eval ::n { oo::class create C {\
                 method mutate {} {set x 1}\
             } }",
        );
        assert_eq!(
            cu.ir_module.methods["::n::C::mutate"].execution_namespace,
            crate::ir::ExecutionNamespace::RuntimeSelected
        );
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            bindings.has_opaque_domain(),
            "an object-local set may shadow the typed-lowered global builtin"
        );
    }

    #[test]
    fn unretained_tcloo_body_keeps_the_command_domain_opaque() {
        let (cu, reg) = analyse(
            "set ::body {::rename ::set ::saved_set}\n\
             oo::class create C {method mutate {} $::body}",
        );
        assert!(cu.ir_module.oo_evidence.unretained_executable_roots);
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            bindings.has_opaque_domain(),
            "a runtime-callable body absent from the retained root inventory must fail closed"
        );
        assert!(
            scan_module_command_mutations(&cu.ir_module, &reg).has_dynamic_mutation(),
            "the optimiser projection must retain closed-lattice opacity"
        );
    }

    #[test]
    fn constructed_tcloo_method_keeps_absolute_command_heads_exact() {
        let (cu, reg) = analyse(
            "namespace eval ::n [list oo::class create C {\
                 method mutate {} {::rename ::set ::saved_set}\
             }]",
        );
        let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
        assert!(
            bindings
                .targets("::saved_set", "::")
                .iter()
                .any(|target| target.command == "::set"),
            "an absolute command and target remain namespace-invariant"
        );
    }

    #[test]
    fn unavailable_direct_or_alias_prefixed_proc_body_is_opaque() {
        for source in [
            "set body {rename expr saved_expr}\nproc p {} $body\np",
            "set body {rename expr saved_expr}\n\
             interp alias {} makep {} proc p\n\
             makep {} $body\n\
             p",
        ] {
            let (cu, reg) = analyse(source);
            let bindings = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
            assert!(
                bindings.has_opaque_domain(),
                "a procedure target without a retained or recovered body is opaque: {source}"
            );
            assert!(
                bindings.target_may_be_unknown("expr", "::"),
                "the unavailable procedure body must make expr untrusted: {source}"
            );
            assert!(
                !scan_module_command_mutations(&cu.ir_module, &reg).trusts("expr"),
                "the unavailable body makes the whole command-trust projection dynamic: {source}"
            );
        }
    }

    #[test]
    fn try_handler_joins_command_mutation_from_exception_edge() {
        // A fall-through-capable try body may fail before or after the rename.
        // The analysis-only exception edges therefore contribute both the
        // pre-try Builtin state and the body-exit Opaque state to the handler.
        let (cu, reg) = analyse(
            "proc ::p {} {\n try {\n  rename string {}\n } on error {} {\n  string length abc\n }\n}",
        );
        let fu = cu.function("::p").unwrap();
        let handler = fu
            .cfg
            .blocks
            .iter()
            .find_map(|(&id, block)| block.name.starts_with("try_handler").then_some(id))
            .expect("try handler block");
        assert!(
            fu.cfg
                .exception_edges
                .iter()
                .any(|&(_, target)| target == handler),
            "the test must exercise an analysis-only exception edge"
        );

        let cb = analyse_command_binding(&fu.cfg, &reg, &[]);
        assert_eq!(
            cb.binding_at(handler, 0, "string").kind,
            BindingKind::Unknown,
            "the handler must not infer either the original or renamed binding"
        );
        assert!(
            !cb.is_original_builtin_at(handler, 0, "string"),
            "an optimisation must not trust the builtin at handler entry"
        );
    }

    #[test]
    fn seed_marks_module_procs_as_proc() {
        // The W128 seed: a name seeded as PROC resolves to Proc at entry.
        let (cu, reg) = analyse("nonbuiltin a b");
        let fu = &cu.top_level;
        let seed = vec![(
            "::myproc".to_owned(),
            Binding {
                kind: BindingKind::Proc,
                target: Some("::myproc".to_owned()),
            },
        )];
        let cb = analyse_command_binding(&fu.cfg, &reg, &seed);
        assert_eq!(
            cb.binding_at(fu.cfg.entry, 0, "myproc").kind,
            BindingKind::Proc
        );
    }

    #[test]
    fn module_mutations_distrust_rebound_builtins_only() {
        let reg = CommandRegistry::build_default();
        // A builtin renamed inside a proc body is distrusted everywhere
        // (over-approximation); a fresh user proc untrusts nothing.
        let cu = CompilationUnit::build_for(
            "proc clobber {} { rename string {} }\nproc myproc {} { return 1 }",
            &reg,
            false,
        );
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(!m.trusts("string"), "string is rebound in a proc body");
        assert!(m.trusts("lappend"), "an untouched builtin stays trusted");
        assert!(m.trusts("myproc"), "a fresh user proc untrusts nothing");

        // A dynamic mutation distrusts every name.
        let cu2 = CompilationUnit::build_for("set x foo\nrename $x bar", &reg, false);
        let m2 = scan_module_command_mutations(&cu2.ir_module, &reg);
        assert!(!m2.trusts("string") && !m2.trusts("lappend"));
    }

    /// `walk_body_calls` recurses once
    /// per nested `if`/`for`/`while`/`foreach`/`catch`/`try`/`switch`
    /// body, with no depth cap of its own. Transitively
    /// bounded to `MAX_LOWER_NEST_DEPTH` (256) by the lowering pass,
    /// so this is defence-in-depth / consistency with every other
    /// full-tree walker in this crate, not a currently-reproducible
    /// crash. 1000 levels of source nesting is comfortably past this
    /// cap; the assertion is that `scan_module_command_mutations` returns
    /// at all, not what it returns. Spawns its own big-stack thread since
    /// the lexer/CST/segmenter stages upstream of the lowering cap still
    /// walk the full un-truncated source nesting before that cap trims
    /// it — same rationale as
    /// `codegen::structured::tests::deeply_nested_if_survives_structured_walk`.
    #[test]
    fn deeply_nested_if_survives_walk_body_calls() {
        const DEPTH: usize = 1000;
        const STACK_SIZE: usize = 64 * 1024 * 1024;
        let mut src = "proc clobber {} {\n".to_owned();
        for _ in 0..DEPTH {
            src.push_str("if {1} {\n");
        }
        src.push_str("rename string {}\n");
        for _ in 0..DEPTH {
            src.push_str("}\n");
        }
        src.push_str("}\n");
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn(move || {
                let reg = CommandRegistry::build_default();
                let cu = CompilationUnit::build_for(&src, &reg, false);
                let _ = scan_module_command_mutations(&cu.ir_module, &reg);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn trusts_proc_binding_true_for_untouched_proc() {
        // TP control: a proc never named by any `rename` / `interp alias`
        // is trusted.
        let reg = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for("proc myproc {} { return 1 }", &reg, false);
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(m.trusts_proc_binding("myproc"));
        assert!(m.trusts_proc_binding("::myproc"));
    }

    #[test]
    fn trusts_proc_binding_false_for_rename_source_and_target() {
        // FP guard: `rename triple double` perturbs BOTH names — `triple`
        // (vacated, no longer denotes what it did) and `double` (now
        // denotes `triple`'s body, not `double`'s own declaration).
        let reg = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(
            "proc double {n} { expr {$n * 2} }\nproc triple {n} { expr {$n * 3} }\nrename triple double\n",
            &reg,
            false,
        );
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(!m.trusts_proc_binding("double"), "rename target");
        assert!(!m.trusts_proc_binding("triple"), "rename source");
    }

    #[test]
    fn trusts_proc_binding_false_for_interp_alias_name() {
        let reg = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(
            "proc answer {} { return 42 }\nproc other {} { return 99 }\ninterp alias {} answer {} other\n",
            &reg,
            false,
        );
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(!m.trusts_proc_binding("answer"));
        // The alias *target* itself is untouched — still trusted.
        assert!(m.trusts_proc_binding("other"));
    }

    #[test]
    fn trusts_proc_binding_follows_alias_resolved_mutations() {
        let reg = CommandRegistry::build_default();
        let renamed = CompilationUnit::build_for(
            "proc p {} {return P}\nproc q {} {return Q}\n\
             interp alias {} r {} rename\n\
             r p oldp\nr q p\n",
            &reg,
            false,
        );
        let mutations = scan_module_command_mutations(&renamed.ir_module, &reg);
        for name in ["p", "q", "oldp"] {
            assert!(
                !mutations.trusts_proc_binding(name),
                "alias-resolved rename touched {name}"
            );
        }

        let aliased = CompilationUnit::build_for(
            "proc p {} {return P}\nproc q {} {return Q}\n\
             interp alias {} replace {} interp alias {} p {} q\n\
             replace\n",
            &reg,
            false,
        );
        let mutations = scan_module_command_mutations(&aliased.ir_module, &reg);
        assert!(!mutations.trusts_proc_binding("p"));
        assert!(mutations.trusts_proc_binding("q"));
    }

    #[test]
    fn trusts_proc_binding_unaffected_by_unrelated_rename() {
        // TN control: renaming a DIFFERENT proc must not untrust this one —
        // `trusts_proc_binding` is per-name, unlike the whole-module
        // `dynamic` wildcard.
        let reg = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(
            "proc double {n} { expr {$n * 2} }\nproc triple {n} { expr {$n * 3} }\nrename triple somethingElse\n",
            &reg,
            false,
        );
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(m.trusts_proc_binding("double"));
    }

    /// A fully-qualified `proc ::n::expr` shadows the builtin for bodies that
    /// resolve in `::n`, so the builtin is no longer foldable (#2159).
    ///
    /// The two spellings used to disagree: `namespace eval ::n { proc expr … }`
    /// distrusted `expr`, while `proc ::n::expr` did not, because the recorded
    /// name is `::n::expr` and only a name whose *own* default is a builtin was
    /// collected. Measured harm before the fix — `tcl explore --show opt`
    /// rewrote
    ///
    /// ```text
    /// proc ::n::f {r} { return [expr {$r ** 2}] }
    /// ```
    ///
    /// into `[expr {$r * $r}]`, and with `proc ::n::expr {s} {return "SHADOW:$s"}`
    /// that changes the program's output from `SHADOW:$r ** 2` to
    /// `SHADOW:$r * $r` on tclsh 9.0.4.
    #[test]
    fn qualified_proc_shadowing_a_builtin_distrusts_it() {
        let reg = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(
            "namespace eval ::n {}\nproc ::n::expr {s} { return $s }\nproc ::n::f {r} { return [expr {$r ** 2}] }\n",
            &reg,
            false,
        );
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(
            !m.trusts("expr"),
            "a qualified shadow distrusts the builtin"
        );
    }

    /// A qualified shadow installed through an alias is distrusted too.
    ///
    /// `interp alias {} make {} proc ::n::expr` carries the prepended name,
    /// so the source scan never sees the spelling `proc ::n::expr` — but
    /// `ModuleCommandBindings` recovers the definition, and the same tail
    /// projection applies there. tclsh 9.0.4 prints `SHADOW:$r ** 2` for the
    /// program below; without this, O110 still rewrote the body to
    /// `[expr {$r * $r}]`.
    #[test]
    fn an_alias_installed_qualified_shadow_is_distrusted() {
        let reg = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(
            "namespace eval ::n {}\ninterp alias {} make {} proc ::n::expr\nmake {s} { return \"SHADOW:$s\" }\nproc ::n::f {r} { return [expr {$r ** 2}] }\n",
            &reg,
            false,
        );
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(
            !m.trusts("expr"),
            "an alias-installed qualified shadow distrusts the builtin",
        );
    }

    /// Rebinding an ensemble's implementation command distrusts the
    /// ensemble: tclsh 8.5 to 9.1 run `proc ::tcl::dict::size {d} {return 7}`
    /// for `dict size {a 1}` and print 7, where O129 had folded the call to
    /// 1 (#2423). Every spelling of the rebinding counts, a command the
    /// ensemble does not map leaves it trusted, and an unrelated ensemble
    /// stays trusted.
    #[test]
    fn rebinding_an_ensemble_implementation_distrusts_the_ensemble() {
        let reg = CommandRegistry::build_default();
        for (source, ensemble, trusted) in [
            ("proc ::tcl::dict::size {d} {return 7}\n", "dict", false),
            (
                "namespace eval ::tcl::dict {proc size {d} {return 7}}\n",
                "dict",
                false,
            ),
            ("rename ::tcl::dict::size {}\n", "dict", false),
            (
                "interp alias {} ::tcl::dict::size {} string length\n",
                "dict",
                false,
            ),
            (
                "interp alias {} make {} proc ::tcl::dict::size\nmake {d} {return 7}\n",
                "dict",
                false,
            ),
            (
                "proc ::tcl::string::length {s} {return 7}\n",
                "string",
                false,
            ),
            // A nested ensemble's implementation command untrusts the
            // top-level ensemble: tclsh 8.6 prints HIJACK for
            // `binary encode base64 abc` after this (#2423).
            (
                "proc ::tcl::binary::encode::base64 {s} {return HIJACK}\n",
                "binary",
                false,
            ),
            (
                "namespace eval ::tcl::binary::decode {proc hex {s} {return HIJACK}}\n",
                "binary",
                false,
            ),
            (
                "proc ::tcl::binary::encode::rot13 {s} {return 7}\n",
                "binary",
                true,
            ),
            ("proc ::tcl::dict::mycustom {d} {return 7}\n", "dict", true),
            ("proc ::tcl::string::length {s} {return 7}\n", "dict", true),
        ] {
            let cu = CompilationUnit::build_for(source, &reg, false);
            let m = scan_module_command_mutations(&cu.ir_module, &reg);
            assert_eq!(m.trusts(ensemble), trusted, "{ensemble} after {source:?}");
        }
    }

    /// And an alias installing something whose tail is not a builtin leaves
    /// trust alone.
    #[test]
    fn an_alias_installing_a_non_builtin_tail_keeps_trust() {
        let reg = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(
            "namespace eval ::n {}\ninterp alias {} make {} proc ::n::helper\nmake {s} { return $s }\nproc ::n::f {r} { return [expr {$r ** 2}] }\n",
            &reg,
            false,
        );
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(m.trusts("expr"), "an unrelated alias keeps trust");
    }

    /// The same, for a command other than `expr` — the scan is keyed on the
    /// tail having a builtin default, not on any one name.
    #[test]
    fn qualified_shadow_distrust_is_not_specific_to_expr() {
        let reg = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(
            "namespace eval ::n {}\nproc ::n::llength {s} { return 99 }\n",
            &reg,
            false,
        );
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(!m.trusts("llength"), "any shadowed builtin tail distrusts");
        assert!(m.trusts("expr"), "and only the one that was shadowed");
    }

    /// A qualified `proc` whose tail is *not* a builtin changes nothing —
    /// the guard must not withdraw folding from every namespaced file.
    #[test]
    fn qualified_proc_with_a_non_builtin_tail_keeps_trust() {
        let reg = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(
            "namespace eval ::n {}\nproc ::n::helper {s} { return $s }\nproc ::n::f {r} { return [expr {$r ** 2}] }\n",
            &reg,
            false,
        );
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(m.trusts("expr"), "an unrelated qualified proc keeps trust");
    }

    #[test]
    fn trusts_proc_binding_false_for_namespace_relative_rename() {
        // FP guard (reported in code review): a bare `rename` argument
        // inside a namespaced proc resolves relative to THAT proc's own
        // namespace, not the global namespace — `rename triple double`
        // inside `proc ::ns::doit` renames `::ns::triple` onto
        // `::ns::double`. An earlier version always rooted the bare names
        // globally (`::triple`/`::double`), so it never distrusted the
        // actually-affected namespaced names.
        let reg = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(
            "namespace eval ::ns {\n    proc double {n} { expr {$n * 2} }\n    proc triple {n} { expr {$n * 3} }\n}\nproc ::ns::doit {} { rename triple double }\n",
            &reg,
            false,
        );
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(
            !m.trusts_proc_binding("::ns::double"),
            "namespace-relative rename target"
        );
        assert!(
            !m.trusts_proc_binding("::ns::triple"),
            "namespace-relative rename source"
        );
        // The scan is flow-insensitive (it can't know whether `double`/
        // `triple` already existed as GLOBAL commands at the point
        // `::ns::doit` runs), so it conservatively distrusts the
        // global-rooted candidate too — a deliberate, sound
        // over-approximation (a missed fold, never a wrong one),
        // mirroring `collect_tampered_builtins`'s existing philosophy.
        assert!(
            !m.trusts_proc_binding("::double"),
            "global-rooted candidate"
        );
        assert!(
            !m.trusts_proc_binding("::triple"),
            "global-rooted candidate"
        );
    }

    // Regression: `proc max {...}` must not be distrusted. `max`/`min` read
    // like `tcl::mathop` operator words, but real Tcl never registered them
    // there (verified against tclsh 8.6/9.0 — `info commands
    // ::tcl::mathop::*` never lists them); they exist only as unrelated
    // `expr` math functions. A now-fixed registry bug once carried bare
    // `max`/`min` `CommandSpec` entries as if they were `tcl::mathop`
    // members, which made `default_binding` treat them as pre-existing
    // builtins — so a completely ordinary `proc max {...}` looked like it
    // was "renaming a builtin", silently blocking O103 from folding calls to
    // it (caught by `tests/optimiser.rs::interprocedural_constant_folding`).

    #[test]
    fn module_mutations_do_not_distrust_proc_named_like_mathop_word() {
        let reg = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(
            "proc max {a b} {\n    if {$a > $b} { return $a } else { return $b }\n}\nset v [max 3 7]\n",
            &reg,
            false,
        );
        let m = scan_module_command_mutations(&cu.ir_module, &reg);
        assert!(
            m.trusts("max"),
            "a plain proc sharing a name with an (incorrectly bare-registered) \
             tcl::mathop-lookalike must not be distrusted"
        );
    }
}

#[cfg(test)]
mod head_verdict_tests {
    use super::*;
    use crate::realm::{HeadSpelling, HeadVerdict};

    fn lower(source: &str, registry: &CommandRegistry) -> Module {
        let declared = crate::analyser::utils::document_declared_surface(source, None, "tcl8.6");
        crate::lowering::lower_to_ir_with(
            crate::lowering::Lowerer::with_config(
                registry,
                tcl_lexer::LexerConfig::for_profile(registry.profile()),
            )
            .with_dialect(registry.profile())
            .with_declared_commands(Some(&declared)),
            source,
        )
    }

    /// Each entry state is the join of every state from that point on, though
    /// it is built from neighbouring differences (#2978).
    #[test]
    fn body_entries_join_every_later_state() {
        use std::fmt::Write as _;

        let registry = CommandRegistry::build_default();
        let mut source = String::from(
            "proc a {} {}\nif {$x} {rename a b} else {proc a {} {set y}}\nproc set args {}\n\
             interp alias {} c {} b 1\nrename c d\ncatch {proc e {} {}; rename e {}}\n",
        );
        for n in 0..70 {
            writeln!(source, "proc p{n} {{}} {{}}").expect("a string takes it");
        }
        source.push_str("rename p3 p4\nputs [rename p5 {}]\nrename set {}\n");
        let module = lower(&source, &registry);
        let bindings = ModuleCommandBindings::analyse(&module, &registry);
        let timeline = bindings.source_binding_timeline(
            &module.top_level,
            &registry,
            &crate::ir::ExecutionNamespace::exact("::"),
            true,
            &module.procedures,
            &ReadScripts::default(),
        );
        let entries = timeline.body_entries(&bindings).expect("entries");
        assert!(timeline.states.len() > 70);
        for after in timeline.states.keys().map(|span| span.start()) {
            let mut expected = timeline.post.clone().expect("a completed root");
            for (_, states) in timeline.states.iter().filter(|(at, _)| at.start() > after) {
                expected.join(&states.before_substitutions);
                if let Some(before_call) = &states.before_direct_call {
                    expected.join(before_call);
                }
            }
            let mut boundary = bindings.clone();
            boundary
                .bindings
                .clone_from(&bindings.root_boundary_bindings);
            expected.join(&boundary);
            assert!(entries.after(after).same_state(&expected), "after {after}");
        }
    }

    /// A later call in a walk, and a later observation, look only at what has
    /// changed since the one before, and give what joining everything does
    /// (#2978).
    #[test]
    fn repeated_joins_look_at_changes_and_give_the_whole_join() {
        let registry = CommandRegistry::build_default();
        let module = lower(
            "proc a {} {rename b c}\nproc b {} {interp alias {} d {} puts}\nproc e {} {proc set args {}}\n\
             a; proc f {} {}; b; rename f g; e; proc f {} {a; proc h {} {}; b; rename h i; e}\n\
             proc b {} {}; a; if {$x} {b; rename a z; e} else {proc y {} {}; f}; f\n",
            &registry,
        );
        let bindings = ModuleCommandBindings::analyse(&module, &registry);
        let effects = bindings.source_order_call_boundary();
        let mut fast = bindings.clone();
        fast.bindings = SharedMap::default();
        let mut plain = fast.clone();
        let mut observed = None;
        let mut union = fast.clone();
        observe_binding_state(&mut observed, &fast);
        let names: Vec<&String> = module.procedures.keys().collect();
        assert!(names.len() > 4);
        for round in 0..3 {
            for (at, name) in names.iter().enumerate() {
                let binding = match (at + round) % 3 {
                    0 => MayBinding::Missing,
                    1 => MayBinding::Unknown,
                    _ => effects
                        .bindings
                        .iter()
                        .next()
                        .map_or(MayBinding::Missing, |entry| {
                            entry.1.iter().next().expect("a binding").clone()
                        }),
                };
                for side in [&mut fast, &mut plain] {
                    side.replace((*name).clone(), BTreeSet::from([binding.clone()]));
                    side.rebound_names.insert(format!("::r{round}{at}"), ());
                }
                observe_binding_state(&mut observed, &fast);
                union.join(&fast);
                if at % 2 == 0 {
                    fast.join_effects(&effects);
                    plain.join(&effects);
                }
                assert!(fast.same_state(&plain), "{round} {name}");
                observe_binding_state(&mut observed, &fast);
                union.join(&fast);
                let all = &observed.as_ref().expect("observed").union;
                assert!(all.same_state(&union), "{round} {name}");
            }
        }
        assert!(fast.joined_effects.is_some() && plain.joined_effects.is_none());
    }

    /// Who `head` is after `source` runs at the top level, read off the
    /// source-order timeline at a trailing statement, and off the
    /// module-wide union of every state.
    fn identity_after(source: &str, head: &str) -> (HeadVerdict, HeadVerdict) {
        let registry = CommandRegistry::build_default();
        let source = format!("{source}set zz 1\n");
        let module = lower(&source, &registry);
        let root = crate::ir::ExecutionNamespace::exact("::");
        let bindings = ModuleCommandBindings::analyse(&module, &registry);
        let timeline = bindings.source_binding_timeline(
            &module.top_level,
            &registry,
            &root,
            true,
            &HashMap::new(),
            &ReadScripts::default(),
        );
        let last = module
            .top_level
            .statements
            .last()
            .expect("trailing statement");
        let at = timeline
            .before_direct_call(last.span())
            .expect("state before the trailing statement");
        (
            at.resolve_head(HeadSpelling::Literal(head), &root, &registry),
            bindings.resolve_head(HeadSpelling::Literal(head), &root, &registry),
        )
    }

    fn at_point(source: &str, head: &str) -> HeadVerdict {
        identity_after(source, head).0
    }

    fn rebound(key: &str, resolvable: bool) -> HeadVerdict {
        HeadVerdict::Rebound {
            key: key.to_owned(),
            resolvable,
        }
    }

    fn ensemble(key: &str, ensemble: &str, tail: &str) -> HeadVerdict {
        HeadVerdict::EnsembleImplementation {
            key: key.to_owned(),
            ensemble: ensemble.to_owned(),
            tail: tail.to_owned(),
        }
    }

    #[test]
    fn an_untouched_builtin_is_builtin_and_trusted() {
        let identity = at_point("set x 1\n", "expr");
        assert_eq!(identity, HeadVerdict::Builtin("::expr".into()));
        assert!(identity.trusted() && !identity.is_unseen());
    }

    /// The core ensembles keep their implementations in `::tcl::<name>`, and
    /// a nested one in its own namespace: tclsh 8.6 runs a
    /// `proc ::tcl::binary::encode::base64` for `binary encode base64`.
    #[test]
    fn implementation_commands_name_their_ensemble_even_when_nested() {
        assert_eq!(
            at_point("set x 1\n", "::tcl::string::length"),
            ensemble("::tcl::string::length", "::string", "length")
        );
        let nested = at_point("set x 1\n", "::tcl::binary::encode::base64");
        assert_eq!(
            nested,
            ensemble("::tcl::binary::encode::base64", "::binary", "base64")
        );
        assert!(nested.trusted() && !nested.is_unseen());
        assert_eq!(
            at_point(
                "proc ::tcl::binary::encode::base64 {s} {return HIJACK}\n",
                "::tcl::binary::encode::base64"
            ),
            HeadVerdict::UserProc("::tcl::binary::encode::base64".into())
        );
    }

    #[test]
    fn a_procedure_is_a_user_proc_once_defined_and_rebound_where_it_may_not_be() {
        let (point, module) = identity_after("proc f {} {}\n", "f");
        assert_eq!(point, HeadVerdict::UserProc("::f".into()));
        assert!(!point.trusted() && !point.is_unseen());
        // The module-wide union still holds the pre-definition `Missing`.
        assert_eq!(module, rebound("::f", true));
        assert_eq!(
            at_point("if {$c} {proc g {} {}}\n", "g"),
            rebound("::g", true)
        );
    }

    #[test]
    fn a_rename_moves_the_builtin_and_leaves_the_old_name_unknown() {
        assert_eq!(
            at_point("rename expr realexpr\n", "realexpr"),
            HeadVerdict::Builtin("::expr".into())
        );
        let gone = at_point("rename expr realexpr\n", "expr");
        assert_eq!(gone, HeadVerdict::Unknown);
        assert!(!gone.trusted() && gone.is_unseen());
    }

    #[test]
    fn an_alias_with_prepended_arguments_is_resolvable_but_untrusted() {
        let alias = at_point("interp alias {} e {} expr 1+\n", "e");
        assert_eq!(alias, rebound("::e", true));
        assert!(!alias.trusted() && !alias.is_unseen());
    }

    #[test]
    fn an_unnameable_rebinding_makes_every_head_unseen() {
        let identity = at_point("rename $a $b\n", "expr");
        assert_eq!(identity, rebound("::expr", false));
        assert!(!identity.trusted() && identity.is_unseen());
    }

    #[test]
    fn an_unbound_spelling_is_unknown() {
        assert_eq!(at_point("set x 1\n", "nosuchcommand"), HeadVerdict::Unknown);
    }

    /// `namespace import` changes lookup, which the lattice records as
    /// resolution opacity rather than a binding: the imported spelling is
    /// one it cannot name.
    #[test]
    fn an_imported_spelling_is_unknown_with_or_without_a_glob() {
        for import in ["::lib::f", "::lib::*"] {
            let source = format!(
                "namespace eval ::lib {{proc f {{}} {{}}; namespace export f}}\n\
                 namespace import {import}\n"
            );
            assert_eq!(at_point(&source, "f"), HeadVerdict::Unknown, "{import}");
        }
        assert_eq!(
            at_point(
                "namespace eval ::lib {proc f {} {}; namespace export f}\n\
                 namespace import ::lib::f\n",
                "expr"
            ),
            rebound("::expr", true),
            "lookup opacity withdraws trust from a head it does not hide"
        );
    }

    /// An import of a registry command keeps following the command it names,
    /// without `-force` it stops at a name of the module, and `namespace
    /// forget` unbinds it.
    #[test]
    fn a_registry_import_binds_the_exported_command_3147() {
        let import = "package require tcltest\nnamespace import ::tcltest::*\n";
        for (rest, head, expected) in [
            ("", "testConstraint", rebound("::testConstraint", true)),
            ("", "nosuchcommand", HeadVerdict::Unknown),
            (
                "namespace forget ::tcltest::test*\n",
                "testConstraint",
                HeadVerdict::Unknown,
            ),
            (
                "namespace forget ::tcltest::test*\n",
                "makeFile",
                rebound("::makeFile", true),
            ),
            (
                "rename ::tcltest::makeFile {}\n",
                "makeFile",
                HeadVerdict::Unknown,
            ),
        ] {
            assert_eq!(
                at_point(&format!("{import}{rest}"), head),
                expected,
                "{rest}{head}"
            );
        }
        assert_eq!(
            at_point(
                &format!("proc makeFile {{}} {{}}\n{import}"),
                "testConstraint"
            ),
            HeadVerdict::Unknown,
            "an import that Tcl refuses may have bound any part of the names"
        );
    }

    /// A builtin the document declares for itself is the document's: no
    /// driver may hold it to be the registry builtin (#2883).
    #[test]
    fn a_declared_stub_is_stubbed_and_untrusted() {
        let identity = at_point(
            "# tcl-lsp: stubs-begin\n# tcl-lsp: stub db_bind {spec} -frame own\n\
             # tcl-lsp: stubs-end\n",
            "db_bind",
        );
        assert_eq!(identity, HeadVerdict::Stubbed("::db_bind".into()));
        assert!(!identity.trusted() && !identity.is_unseen());
    }

    /// The whole-module summary's verdict under the document's own
    /// declarations: a builtin the document stubs is the document's.
    #[test]
    fn a_builtin_the_document_declares_is_stubbed_in_the_summary() {
        let registry = CommandRegistry::build_default();
        let source = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub puts {spec} -frame own\n\
                      # tcl-lsp: stubs-end\nputs hi\n";
        let declared = crate::analyser::utils::document_declared_surface(source, None, "tcl8.6");
        let mutations = scan_module_command_mutations(&lower(source, &registry), &registry);
        let surface = tcl_registry::model::DocumentCommandSurface::new(&registry, Some(&declared));
        let stance = crate::sccp::FoldTrust::WholeModule;
        let puts = mutations.document_verdict("puts", stance, &surface);
        assert_eq!(puts, HeadVerdict::Stubbed("::puts".into()));
        assert!(!puts.trusted());
        assert_eq!(
            mutations.document_verdict("expr", stance, &surface),
            HeadVerdict::Builtin("::expr".into())
        );
        assert_eq!(
            mutations.document_verdict("expr", stance, &surface),
            mutations.builtin_verdict("expr", stance)
        );
    }

    #[test]
    fn a_relative_head_in_a_runtime_selected_frame_is_unknown() {
        let registry = CommandRegistry::build_default();
        let bindings = ModuleCommandBindings::analyse(&lower("set x 1\n", &registry), &registry);
        let frame = crate::ir::ExecutionNamespace::RuntimeSelected;
        assert_eq!(
            bindings.resolve_head(HeadSpelling::Literal("expr"), &frame, &registry),
            HeadVerdict::Unknown
        );
        assert_eq!(
            bindings.resolve_head(HeadSpelling::Literal("::expr"), &frame, &registry),
            HeadVerdict::Builtin("::expr".into())
        );
    }

    fn statement_spelling(source: &str) -> String {
        let registry = CommandRegistry::build_default();
        let module = lower(source, &registry);
        let stmt = module.top_level.statements.last().expect("one statement");
        format!("{:?}", HeadSpelling::of_statement(stmt, &registry))
    }

    /// A head ending in a literal `::name` names only that tail, unless the
    /// tail's command may change a binding: `${ns}::rename` is `::rename`
    /// where `ns` is empty (#2864).
    #[test]
    fn a_literal_tail_is_qualified_unless_it_may_rebind() {
        assert_eq!(statement_spelling("puts hi\n"), "Literal(\"puts\")");
        assert_eq!(
            statement_spelling("${ns}::setdef a b\n"),
            "QualifiedTail(\"setdef\")"
        );
        assert_eq!(
            statement_spelling("${ns}::rename ::expr ::realexpr\n"),
            "Computed"
        );
        assert_eq!(statement_spelling("$cmd a\n"), "Computed");
        assert_eq!(statement_spelling("{*}$cmd a\n"), "Computed");
        assert_eq!(statement_spelling("[pick] a\n"), "Computed");
    }

    #[test]
    fn computed_and_qualified_tail_heads_are_unseen() {
        let registry = CommandRegistry::build_default();
        let bindings = ModuleCommandBindings::analyse(&lower("set x 1\n", &registry), &registry);
        let root = crate::ir::ExecutionNamespace::exact("::");
        let computed = bindings.resolve_head(HeadSpelling::Computed, &root, &registry);
        assert_eq!(computed, HeadVerdict::Computed);
        assert!(computed.is_unseen() && !computed.trusted());
        let tail = bindings.resolve_head(HeadSpelling::QualifiedTail("setdef"), &root, &registry);
        assert_eq!(tail, HeadVerdict::Unknown);
    }
}
