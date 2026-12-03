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

//! Side-effect classification for compiler analysis passes.
//!
//! Resolves registry metadata and runtime arguments into the side-effect
//! records of `tcl_model::side_effects`: what a command reads and writes,
//! in what scope and on which connection side. Consumers include the
//! optimiser (kill safety, CSE), the iRules flow checker (response-commit
//! tracking), the taint engine, and data-flow analyses that need to know
//! *what* a command touches rather than just *whether* it is pure.

use tcl_registry::facts::FactView;

use tcl_model::side_effects::{
    CalleeSummary, CommandSideEffects, ConnectionSide, EffectRegion, SideEffect, StorageScope,
    StorageType, target_to_region,
};
use tcl_registry::Traits;
use tcl_registry::prelude::StorageType as RegistryStorageType;
use tcl_registry::side_effects::{
    ConnectionSide as RegistryConnectionSide, SideEffect as RegistrySideEffect, SideEffectTarget,
};

// Scope / storage-type inference helpers

/// A compatibility query for Tcl names in a root procedure context.
///
/// Host storage policy is applied only by the contextual classifier. A name
/// `static::x` is an ordinary Tcl namespace reference in this query.
#[must_use]
pub fn scope_from_varname(name: &str) -> (StorageScope, Option<String>) {
    if crate::naming::is_qualified(name.as_bytes()) {
        let rooted = crate::naming::qualify("::", name);
        let (namespace, _) = crate::naming::key_holder_and_tail(&rooted);
        let scope = if namespace == "::" {
            StorageScope::Global
        } else {
            StorageScope::Namespace
        };
        (scope, Some(namespace.to_owned()))
    } else {
        (StorageScope::ProcLocal, None)
    }
}

fn variable_effect_context<'a>(
    context: &'a crate::var_resolve::ResolveContext,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> std::borrow::Cow<'a, crate::var_resolve::ResolveContext> {
    // An explicit metadata profile supplies lookup policy only when the
    // retained point has not already selected its execution dialect.
    if context.invocation_dialect.is_none()
        && let Some(profile) = dialect
    {
        let mut supplied = context.clone();
        supplied.invocation_dialect =
            Some(tcl_native_model::InvocationDialect::of_profile(profile));
        std::borrow::Cow::Owned(supplied)
    } else {
        std::borrow::Cow::Borrowed(context)
    }
}

fn resolved_variable_scope(
    name: &str,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    context: &crate::var_resolve::ResolveContext,
) -> (StorageScope, Option<String>, String) {
    let context = variable_effect_context(context, dialect);
    let context = context.as_ref();
    let Some((place, canonical)) = crate::var_resolve::canonical_namespace_variable_place(
        name, context, registry,
    )
    .and_then(|place| crate::var_resolve::canonical_place_key(&place).map(|key| (place, key))) else {
        let place = crate::var_resolve::resolve_place(name, context, false, registry);
        let scope = if place.dynamic {
            StorageScope::Unknown
        } else if place.ns == tcl_names::place::LOCAL_NS {
            StorageScope::ProcLocal
        } else {
            StorageScope::Unknown
        };
        return (scope, None, name.to_owned());
    };
    let (scope, namespace) = canonical_namespace_storage_scope(&place, &canonical, dialect);
    (scope, namespace, canonical.compatibility_name())
}

/// Classify a resolved namespace place; display supplies neither cell nor worker ownership.
#[must_use]
pub(crate) fn namespace_storage_scope_for_place(
    place: &tcl_names::place::Place,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> StorageScope {
    let Some(canonical) = crate::var_resolve::canonical_place_key(place) else {
        return StorageScope::Unknown;
    };
    canonical_namespace_storage_scope(place, &canonical, dialect).0
}

fn canonical_namespace_storage_scope(
    place: &tcl_names::place::Place,
    canonical: &tcl_names::variable::VariableCellKey,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> (StorageScope, Option<String>) {
    // Authored source keeps the descriptive iRules policy: it names the
    // namespace a hosted rule writes, and supplies no native TMM owner.
    let authored = |namespace: &str| {
        let worker = crate::taint::is_irules_dialect(dialect)
            && tcl_registry::f5::namespace_storage_domain(
                tcl_registry::f5::BigIpExecutionContext::TmmIRule,
                namespace,
            ) == tcl_registry::f5::VariableStorageDomain::WorkerNamespace;
        Some((namespace == "::", Some(namespace.to_owned()), worker))
    };
    let namespace = if let Some(identity) = canonical.namespace_identity() {
        if let tcl_names::namespace::SourceNamespaceKey::Authored(namespace) = identity {
            authored(namespace)
        } else {
            let root = identity
                .exact_native_path()
                .is_some_and(tcl_core_types::ByteNamespacePath::is_root);
            let worker = place.cell.as_ref().is_some_and(|cell| {
                cell.storage_domain
                    == Some(tcl_registry::f5::VariableStorageDomain::WorkerNamespace)
            });
            Some((root, identity.display(), worker))
        }
    } else {
        match canonical.root() {
            tcl_names::variable::VariableCellKey::Authored(_) => {
                match place.cell.as_ref().map(|cell| &cell.owner) {
                    Some(tcl_names::place::CellOwner::Namespace(namespace)) => authored(namespace),
                    // A resolved legacy symbolic place has no native cell.
                    None => authored(&place.ns),
                    _ => None,
                }
            }
            _ => None,
        }
    };
    let Some((root, namespace, worker)) = namespace else {
        return (StorageScope::Unknown, None);
    };
    let scope = if worker {
        StorageScope::Static
    } else if root {
        StorageScope::Global
    } else {
        StorageScope::Namespace
    };
    (scope, namespace)
}

/// Lift a registry `StorageType` value into the richer
/// compiler-side [`StorageType`].
fn lift_registry_storage_type(rt: RegistryStorageType) -> StorageType {
    match rt {
        RegistryStorageType::Dict => StorageType::Dict,
        RegistryStorageType::List => StorageType::List,
        RegistryStorageType::Array => StorageType::Array,
    }
}

/// Infer the storage type for a command invocation by querying the
/// registry's `inferred_storage_type` metadata. Falls back to
/// [`StorageType::Scalar`] for commands without a declared shape, so
/// `set`, `incr`, `append`, and similar scalar commands default to
/// the scalar shape.
///
/// `args` is accepted for API symmetry but currently ignored;
/// argument-dependent shape inference is not implemented.
#[must_use]
pub fn storage_type_for_command(
    registry: FactView<'_>,
    command: &str,
    _args: &[String],
) -> StorageType {
    if let Some(spec) = registry.get(command)
        && let Some(rt) = spec.inferred_storage_type
    {
        return lift_registry_storage_type(rt);
    }
    StorageType::Scalar
}

/// Classify the side effects of a command invocation.
///
/// Combines registry metadata with argument inspection to produce a
/// structured [`CommandSideEffects`] describing what the command
/// reads and writes, in what scope, and on which connection side.
///
/// When `callee_summary` is `Some`, registry-based classification is
/// skipped and the summary's effect regions are translated directly
/// into effects — see [`classify_from_callee_summary`].
///
/// The registry
/// facts consulted today are derived purity, `PURE_EVALUATION`,
/// `EVALUATES_CODE`, `CREATES_BARRIER`, `DEFINES_PROCEDURE`, and
/// `DESTROYS_VARIABLE`, plus the spec-level `assigns_variable_at`
/// field, and the spec's structured `side_effects`. A pure command
/// with a mutator subcommand
/// (`HTTP::header insert …`) is downgraded to impure and a still-pure
/// command surfaces its hint read-only. Full arity-based form
/// resolution and the per-subcommand protocol-namespace write modelling
/// are not implemented.
#[must_use]
pub fn classify_side_effects(
    registry: FactView<'_>,
    command: &str,
    args: &[String],
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    callee_summary: Option<&CalleeSummary>,
) -> CommandSideEffects {
    let mut context = crate::var_resolve::ResolveContext::default();
    if crate::taint::is_irules_dialect(dialect) {
        context.known_namespaces.extend(
            tcl_registry::f5::runtime_namespaces(tcl_registry::f5::BigIpExecutionContext::TmmIRule)
                .iter()
                .map(|namespace| (*namespace).to_owned()),
        );
    }
    classify_side_effects_with_context(registry, command, args, dialect, callee_summary, &context)
}

/// Classify effects using the variable bindings in force at this invocation.
#[must_use]
#[allow(
    clippy::too_many_lines,
    reason = "sequential registry-trait dispatch; splitting hurts readability"
)]
pub fn classify_side_effects_with_context(
    registry: FactView<'_>,
    command: &str,
    args: &[String],
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    callee_summary: Option<&CalleeSummary>,
    context: &crate::var_resolve::ResolveContext,
) -> CommandSideEffects {
    if let Some(summary) = callee_summary {
        return classify_from_callee_summary(summary, dialect);
    }

    let Some(spec) = registry.get(command) else {
        return fallback_unknown_write(dialect);
    };

    // Dynamic-dispatch commands are barriers.
    if spec
        .traits
        .intersects(Traits::EVALUATES_CODE | Traits::CREATES_BARRIER)
    {
        return CommandSideEffects {
            effects: vec![SideEffect::new(SideEffectTarget::Unknown, true, true)],
            dynamic_barrier: true,
            dialect: dialect.map(|profile| profile.name.to_owned()),
            ..CommandSideEffects::default()
        };
    }

    // Pure evaluation (`expr` when braced) is always pure — checked first
    // and unconditionally, mirroring `is_pure_evaluation` short-
    // circuit (no subcommand / hint handling applies).
    if spec.traits.contains(Traits::PURE_EVALUATION) {
        return CommandSideEffects {
            pure: true,
            deterministic: true,
            dialect: dialect.map(|profile| profile.name.to_owned()),
            ..CommandSideEffects::default()
        };
    }

    // Commands pure at the command level. Two refinements on the pure
    // branch:
    //   1. A *mutator* subcommand downgrades purity — e.g. `HTTP::header`
    //      is pure but `HTTP::header insert …` mutates header state, so
    //      it must fall through to the structured-hints classification
    //      below (which yields the read+write effect). Without this a
    //      header mutation reads as pure with no effects.
    //   2. A still-pure command may carry a *read-only* hint — `HTTP::header`
    //      (getter) reads header state. Return the structured hint
    //      with `reads=true, writes=false` by forcing the
    //      spec's hints read-only.
    // With no dialect, the registry's own release answers.
    let query = dialect
        .or_else(|| registry.profile())
        .map(tcl_dialect::DialectProfile::surface_query);
    if spec.is_pure_at(query.as_ref()) {
        let effective_sub = args.first().map(String::as_str);
        let sub_is_mutator = effective_sub
            .and_then(|s| spec.resolve_subcommand(s))
            .is_some_and(|sc| sc.mutator);
        if !sub_is_mutator {
            let effects = dialect_side_effect_hints(registry, command, effective_sub, dialect)
                .map_or_default(|hints| {
                    hints
                        .into_iter()
                        .map(|mut e| {
                            e.reads = true;
                            e.writes = false;
                            e
                        })
                        .collect::<Vec<_>>()
                });
            return CommandSideEffects {
                pure: true,
                effects,
                deterministic: true,
                dialect: dialect.map(|profile| profile.name.to_owned()),
                ..CommandSideEffects::default()
            };
        }
        // Mutator subcommand → not pure; fall through to the hints block.
    }

    // Subcommand-level purity: ensemble commands (`string`, `dict`, `array`,
    // …) are not pure at the command level but most of their subcommands are
    // (`string length`, `dict get`, `array names`). A command that is not
    // pure inherits purity from a pure subcommand spec, with a `mutator`
    // subcommand overriding back to impure.
    // Without this the side-effect classifier treats every ensemble call as a
    // conservative unknown-write, which (e.g.) hides redundant `string length`
    // computations from GVN.
    if let Some(sub) = args.first().and_then(|a| spec.resolve_subcommand(a))
        && sub.is_pure_at(spec, query.as_ref())
        && !sub.mutator
    {
        return CommandSideEffects {
            pure: true,
            deterministic: true,
            dialect: dialect.map(|profile| profile.name.to_owned()),
            ..CommandSideEffects::default()
        };
    }

    // Variable-assigning commands (`set`, `incr`, `append`, `lappend`, …).
    if let Some(idx) = spec.assigns_variable_at {
        let idx = usize::from(idx);
        if idx < args.len() {
            return classify_variable_assignment(
                registry,
                command,
                args,
                idx,
                spec.traits,
                dialect,
                context,
            );
        }
        return CommandSideEffects {
            effects: vec![SideEffect::new(SideEffectTarget::Variable, true, true)],
            dialect: dialect.map(|profile| profile.name.to_owned()),
            ..CommandSideEffects::default()
        };
    }

    // Procedure definition (`proc`).
    if spec.traits.contains(Traits::DEFINES_PROCEDURE) {
        let mut e = SideEffect::new(SideEffectTarget::ProcDefinition, false, true);
        e.scope = StorageScope::Namespace;
        e.dialect = dialect.map(|profile| profile.name.to_owned());
        return CommandSideEffects {
            effects: vec![e],
            dialect: dialect.map(|profile| profile.name.to_owned()),
            ..CommandSideEffects::default()
        };
    }

    // Destroys a variable (`unset`).
    if spec.traits.contains(Traits::DESTROYS_VARIABLE) {
        // The destroyed variables are exactly the `VarWrite`-role args, resolved
        // through the registry's arg-role resolver — which skips the leading
        // options (`-nocomplain`, `--`) and yields *every* trailing name, not
        // just the first. So `unset -nocomplain x` keys `x` (not `-nocomplain`),
        // and `unset a b` keys both `a` and `b`.
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let targets =
            registry.arg_indices_for_role(command, &arg_refs, tcl_registry::ArgRole::VarWrite);
        let make_effect = |name: Option<&str>| {
            let mut e = SideEffect::new(SideEffectTarget::Variable, false, true);
            if let Some(name) = name {
                let (scope, namespace, key) =
                    resolved_variable_scope(name, registry, dialect, context);
                e.scope = scope;
                e.namespace = namespace;
                e.key = Some(key);
            }
            e.dialect = dialect.map(|profile| profile.name.to_owned());
            e
        };
        // No named target (`unset`, `unset -nocomplain`, `unset --`) is a
        // valid no-op destroy; still emit one untargeted Variable effect so the
        // command stays classified impure rather than pure.
        let effects: Vec<SideEffect> = if targets.is_empty() {
            vec![make_effect(None)]
        } else {
            targets
                .iter()
                .map(|&idx| make_effect(args.get(idx).map(String::as_str)))
                .collect()
        };
        return CommandSideEffects {
            effects,
            dialect: dialect.map(|profile| profile.name.to_owned()),
            ..CommandSideEffects::default()
        };
    }

    // Hints-first: consult the spec's structured `side_effects`
    // (`side_effect_hints`). Dialect-gated, subcommand hints
    // first. e.g. `puts`/`read` declare a `FileIo` write whose coarse
    // region is `NONE` — so a proc that only calls `puts` is impure
    // (`writes_any`) yet has no tracked effect region.
    let effective_sub = args.first().map(String::as_str);
    if let Some(effects) = dialect_side_effect_hints(registry, command, effective_sub, dialect) {
        return CommandSideEffects {
            effects,
            dialect: dialect.map(|profile| profile.name.to_owned()),
            ..CommandSideEffects::default()
        };
    }

    // Fallback: conservative unknown read+write.
    fallback_unknown_write(dialect)
}

/// Classify the side effects of a command invocation against one
/// document's command surface — the catalogue plus the document's own
/// `# tcl-lsp: stub` declarations.
///
/// A name the document declares answers from its declaration (nearest
/// wins): the facts a stub's flags state, read in the order
/// [`classify_side_effects`] reads a catalogue spec's — see
/// [`classify_declared`]. Every other name, and every call with a
/// `callee_summary`, is [`classify_side_effects`] over the catalogue.
#[must_use]
pub fn classify_side_effects_in(
    surface: &tcl_registry::model::DocumentCommandSurface<'_>,
    command: &str,
    args: &[String],
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    callee_summary: Option<&CalleeSummary>,
) -> CommandSideEffects {
    if callee_summary.is_none() && surface.declares(command) {
        return classify_declared(surface, command, dialect);
    }
    classify_side_effects(
        surface.commands().facts(),
        command,
        args,
        dialect,
        callee_summary,
    )
}

/// The side effects of a command the document declares, read off the facts
/// its declaration states in the order [`classify_side_effects`] reads a
/// catalogue spec's: an eval-like barrier trait first, then purity (its
/// stated effects surfaced read-only, as a pure catalogue command's hints
/// are), then the stated effects, and the conservative unknown write for a
/// declaration that states none — so a stub with no flags classifies exactly
/// as an undeclared command does.
///
/// The traits and effects come from
/// [`DocumentCommandSurface`](tcl_registry::model::DocumentCommandSurface),
/// so a declaration that redeclares a shipped command keeps that command's
/// security traits and side effects beneath its own (invariant I6).
fn classify_declared(
    surface: &tcl_registry::model::DocumentCommandSurface<'_>,
    command: &str,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> CommandSideEffects {
    let traits = surface.traits(command).unwrap_or_default();
    if traits.intersects(Traits::EVALUATES_CODE | Traits::CREATES_BARRIER) {
        return CommandSideEffects {
            effects: vec![SideEffect::new(SideEffectTarget::Unknown, true, true)],
            dynamic_barrier: true,
            dialect: dialect.map(|profile| profile.name.to_owned()),
            ..CommandSideEffects::default()
        };
    }
    let stated = surface.side_effects(command).unwrap_or_default();
    let query = dialect.map(tcl_dialect::DialectProfile::surface_query);
    if surface.is_pure_at(command, query.as_ref()) {
        return CommandSideEffects {
            effects: stated
                .iter()
                .map(|effect| {
                    let mut effect = lift_registry_effect(*effect, dialect);
                    effect.reads = true;
                    effect.writes = false;
                    effect
                })
                .collect(),
            pure: true,
            deterministic: true,
            dialect: dialect.map(|profile| profile.name.to_owned()),
            ..CommandSideEffects::default()
        };
    }
    if stated.is_empty() {
        return fallback_unknown_write(dialect);
    }
    CommandSideEffects {
        effects: stated
            .iter()
            .map(|effect| lift_registry_effect(*effect, dialect))
            .collect(),
        dialect: dialect.map(|profile| profile.name.to_owned()),
        ..CommandSideEffects::default()
    }
}

/// Translate an interprocedural [`CalleeSummary`] into a
/// [`CommandSideEffects`].
fn classify_from_callee_summary(
    summary: &CalleeSummary,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> CommandSideEffects {
    let reads = summary.effect_reads;
    let writes = summary.effect_writes;
    let commits = writes.contains(EffectRegion::RESPONSE_LIFECYCLE);
    let mut effects = Vec::new();

    if reads.contains(EffectRegion::HTTP_STATE) || writes.contains(EffectRegion::HTTP_STATE) {
        effects.push(SideEffect::new(
            SideEffectTarget::HttpHeader,
            reads.contains(EffectRegion::HTTP_STATE),
            writes.contains(EffectRegion::HTTP_STATE),
        ));
    }
    if commits {
        effects.push(SideEffect::new(
            SideEffectTarget::ResponseCommit,
            false,
            true,
        ));
    }
    if writes.contains(EffectRegion::GLOBAL_STATE) {
        let mut e = SideEffect::new(SideEffectTarget::Variable, false, true);
        e.scope = StorageScope::Global;
        effects.push(e);
    }
    if writes.contains(EffectRegion::UNKNOWN_STATE) {
        effects.push(SideEffect::new(SideEffectTarget::Unknown, true, true));
    }
    if effects.is_empty() && !summary.pure {
        effects.push(SideEffect::new(SideEffectTarget::Unknown, true, true));
    }

    CommandSideEffects {
        effects,
        pure: summary.pure,
        deterministic: summary.pure,
        dynamic_barrier: false,
        dialect: dialect.map(|profile| profile.name.to_owned()),
    }
}

/// Build a `SideEffect` for a command that assigns a variable at
/// position `idx`. Applies these heuristics:
///
/// - Read-before-write commands (`incr`, `append`, `lappend`) always
///   read and write.
/// - `set x` (single var, no value) is a read; `set x v` is a write.
/// - iRules context: `static::` targets use `ConnectionSide::Global`;
///   proc-local targets use `ConnectionSide::Both`.
fn classify_variable_assignment(
    registry: FactView<'_>,
    command: &str,
    args: &[String],
    idx: usize,
    traits: Traits,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    context: &crate::var_resolve::ResolveContext,
) -> CommandSideEffects {
    let context = variable_effect_context(context, dialect);
    let context = context.as_ref();
    let varname = &args[idx];
    let (scope, ns, key) = resolved_variable_scope(varname, registry, dialect, context);
    let st = storage_type_for_command(registry, command, args);
    let rmw = traits.contains(Traits::READS_BEFORE_WRITE);

    // When there is only the variable name and no value, it's a read
    // (`set x`); otherwise it's a write. Read-modify-write commands
    // always write even with one arg.
    let is_write = args.len() > idx + 1 || rmw;
    let is_read = rmw || args.len() == idx + 1;

    let is_irules = crate::taint::is_irules_dialect(dialect);
    let side = if is_irules {
        match scope {
            StorageScope::Static => ConnectionSide::Global,
            StorageScope::ProcLocal => ConnectionSide::Both,
            _ => ConnectionSide::None,
        }
    } else {
        ConnectionSide::None
    };

    let mut effect = SideEffect::new(SideEffectTarget::Variable, is_read, is_write);
    effect.storage_type = st;
    effect.scope = scope;
    effect.connection_side = side;
    effect.namespace = ns;
    effect.dialect = dialect.map(|profile| profile.name.to_owned());
    effect.key = Some(key);

    let mut effects = vec![effect];

    // Only the resolved root namespace cell can carry the registry's extra
    // interpreter effect. A source alias retains that owner; a same-named
    // procedure local or named namespace cell does not.
    if is_write {
        let place = crate::var_resolve::resolve_place(varname, context, false, registry);
        if let Some(target) = crate::var_resolve::root_namespace_variable_simple_name(&place)
            .and_then(|simple| {
                tcl_registry::special_vars::special_var_write_effect(
                    simple,
                    Some(tcl_registry::special_vars::surface_query_for_profile(
                        dialect,
                    )),
                )
            })
        {
            let mut extra = SideEffect::new(lift_registry_target(target), false, true);
            extra.dialect = dialect.map(|profile| profile.name.to_owned());
            effects.push(extra);
        }
    }

    CommandSideEffects {
        effects,
        dialect: dialect.map(|profile| profile.name.to_owned()),
        ..CommandSideEffects::default()
    }
}

/// The target a classified effect records. Two registry targets keep the
/// classifier's coarser reading: `Process` reads as `Unknown` (region
/// `UNKNOWN_STATE`, matching the `exec` fallback) and `ChannelIo` as
/// `FileIo` (channel I/O is file-shaped, region `NONE`).
fn lift_registry_target(target: SideEffectTarget) -> SideEffectTarget {
    match target {
        SideEffectTarget::Process => SideEffectTarget::Unknown,
        SideEffectTarget::ChannelIo => SideEffectTarget::FileIo,
        other => other,
    }
}

/// Translate a registry [`RegistryConnectionSide`] into the compiler's
/// [`ConnectionSide`] (1:1).
fn lift_registry_side(s: RegistryConnectionSide) -> ConnectionSide {
    match s {
        RegistryConnectionSide::None => ConnectionSide::None,
        RegistryConnectionSide::Client => ConnectionSide::Client,
        RegistryConnectionSide::Server => ConnectionSide::Server,
        RegistryConnectionSide::Both => ConnectionSide::Both,
        RegistryConnectionSide::Global => ConnectionSide::Global,
    }
}

/// Lift one registry [`RegistrySideEffect`] hint into a compiler
/// [`SideEffect`], stamping the active `dialect` onto it when a dialect
/// is supplied. The registry hint carries only
/// `target`/`reads`/`writes`/`connection_side`; the remaining fields
/// stay at their defaults.
fn lift_registry_effect(
    e: RegistrySideEffect,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> SideEffect {
    let mut effect = SideEffect::new(lift_registry_target(e.target), e.reads, e.writes);
    effect.connection_side = lift_registry_side(e.connection_side);
    effect.dialect = dialect.map(|profile| profile.name.to_owned());
    effect
}

/// Coarse regions of already selected normal-handler effects. This May
/// projection establishes neither successful entry nor purity and does not
/// replace the invocation's unknown or callback obligations.
pub(crate) fn normal_handler_effect_regions(
    footprint: &tcl_registry::world_effect::EffectFootprint,
) -> (EffectRegion, EffectRegion) {
    let mut reads = EffectRegion::NONE;
    let mut writes = EffectRegion::NONE;
    for effect in &footprint.legacy().side_effects {
        let region = target_to_region(lift_registry_target(effect.target), StorageScope::Unknown);
        if effect.reads {
            reads |= region;
        }
        if effect.writes {
            writes |= region;
        }
    }
    (reads, writes)
}

/// Resolve the dialect-gated structured side-effect hints for a
/// command invocation, through the registry model's one hint-selection
/// primitive (centralisation C7 —
/// [`tcl_registry::model::side_effect_hints_in_context`]): specs
/// newest-first, filtered by the resolved context's availability,
/// subcommand-level hints before command-level ones. `None` when no
/// qualifying spec declares any hint (so the caller falls back to the
/// conservative UNKNOWN write). A `None` dialect selects with no
/// availability filter, as before.
fn dialect_side_effect_hints(
    registry: FactView<'_>,
    command: &str,
    subcommand: Option<&str>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Option<Vec<SideEffect>> {
    let generation = dialect.map(crate::environment_ingress::context_for_profile);
    let hints = tcl_registry::model::side_effect_hints_in_context(
        registry,
        generation
            .as_deref()
            .map(tcl_registry::model::ContextRegistry::context),
        command,
        subcommand,
    )?;
    Some(
        hints
            .iter()
            .map(|e| lift_registry_effect(*e, dialect))
            .collect(),
    )
}

fn fallback_unknown_write(
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> CommandSideEffects {
    CommandSideEffects {
        effects: vec![SideEffect::new(SideEffectTarget::Unknown, true, true)],
        dialect: dialect.map(|profile| profile.name.to_owned()),
        ..CommandSideEffects::default()
    }
}

#[cfg(test)]
mod tests;
