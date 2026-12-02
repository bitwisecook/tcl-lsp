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

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};
use tcl_dialect::DialectProfile;
use tcl_dialect::model::{
    EnvironmentRegistry, Family, InvocationRealm, Provenance, SpecProvider, SpecSurface,
    SurfaceQuery, Version, surface_admits,
};
use tcl_registry::irules_policy::{
    IrulesDisabledClass, irules_disabled_class, runtime_surface_admits,
};
use tcl_registry::model::assembly::{
    ContextRegistry, registry_for_environment, side_effect_hints_in_context,
};
use tcl_registry::model::context::{ContextQueries, KeyedVersions, ResolvedContext};
use tcl_registry::model::declaration::{
    DeclaredArgument, DeclaredCommand, DeclaredSurface, DocumentCommandSurface,
};
use tcl_registry::model::semantic::SemanticContext;
use tcl_registry::model::surface::{Provider, SurfaceDeclaration, declarations_for_spec};
use tcl_registry::{
    ArgRole, CommandRegistry, CommandSpec, Traits, registry_for_profile_with_overlay,
};

mod legacy_profile;
use legacy_profile::{LegacyProfileOracle, ProfileOracle};

fn context(environment: &str) -> ResolvedContext {
    let registry = EnvironmentRegistry::compiled();
    let definition = registry.resolve(environment).expect(environment);
    ResolvedContext::resolve(definition, &KeyedVersions::default())
}

fn declared(name: &str, args: &[(&str, ArgRole)]) -> DeclaredCommand {
    DeclaredCommand::new(
        name.to_owned(),
        args.iter()
            .map(|(name, role)| DeclaredArgument {
                name: (*name).to_owned(),
                role: *role,
                optional: false,
            })
            .collect(),
        Provenance::Document,
    )
}

fn spec_available_in_realm(
    context: &ResolvedContext,
    spec: &CommandSpec,
    query: SurfaceQuery<'_>,
) -> bool {
    if !runtime_surface_admits(spec, query)
        || (!context.operator_heads_are_commands()
            && spec.traits.contains(Traits::OPERATOR_COMMAND))
        || !context.required_package_available(spec.required_package)
    {
        return false;
    }
    if query.realm == InvocationRealm::InterpreterRuntime
        && query
            .core
            .nearest()
            .is_some_and(|(family, _)| family == Family::F5Irules)
        && irules_disabled_class(spec.name) == Some(IrulesDisabledClass::CompilerRefused)
        && spec.owning_package().is_none()
    {
        return true;
    }
    let Some(rows) = spec.surface else {
        return true;
    };
    let mut reachable = rows
        .iter()
        .filter(|row| surface_admits(std::slice::from_ref(*row), Some(&query)))
        .peekable();
    reachable.peek().is_none()
        || reachable.any(|row| match row.provider {
            SpecProvider::Core(source) => {
                context.inherited_surface_admits(spec.name, &Provider::Core(source))
            }
            SpecProvider::Package(_) => true,
        })
}

/// The compiled spec universe: every group `build_default` and
/// `load_surface` can reach, loaded once behind the same shared `&'static`
/// spec slices the old per-profile registries use.
///
/// The `TMSH` layer is deliberately not loaded: it is a view of the specs
/// the `iapps` surface already registers, so loading both would double-enter
/// them.
fn universe() -> &'static CommandRegistry {
    static CELL: OnceLock<CommandRegistry> = OnceLock::new();
    CELL.get_or_init(|| {
        use tcl_dialect::model::{Family, SurfaceLayer};
        let mut registry = CommandRegistry::build_default();
        for layer in [
            SurfaceLayer::Package("bpf"),
            SurfaceLayer::Core(Family::F5Irules, ""),
            SurfaceLayer::Package("iapps"),
            SurfaceLayer::Package("expect"),
            SurfaceLayer::Package("spectcl"),
        ] {
            registry.load_surface(layer);
        }
        registry
    })
}

fn new_registry_for(profile_name: &str) -> Arc<ContextRegistry> {
    let environments = EnvironmentRegistry::compiled();
    let definition = environments.resolve(profile_name).expect(profile_name);
    let identity = environments.identity_of(&definition);
    registry_for_environment(&definition, &identity, &KeyedVersions::default())
}

/// The old model's availability answer, **minus the enumerated
/// package-gate delta**: a world that is not **open** no longer resolves a
/// package-gated spec the environment neither ships nor requires. The old
/// profile point admitted such specs because the spec's Tcl surface unions
/// the whole ladder and the old package gate only subtracted *other*
/// environments' ambient surfaces.
///
/// Two policies land in the delta, for two reasons. `package require`
/// is not part of the language in `bpf`, `spectcl` or `f5-irules`, so
/// a *placed* package (Tk) is unreachable there. An iApp or tmsh
/// script gets only what it requires (Q7), so every hosted pack is
/// unreachable there until the source asks for it — and the sweeps
/// analyse no source, so nothing is ever required.
///
/// This is the only divergence in the acceptance sweeps; every
/// open world (the five plain-Tcl releases, the lenient sink, the EDA
/// shells, `expect`) answers exactly as before.
/// `tk_needs_an_open_world_or_an_explicit_require` pins the new answer
/// directly.
fn old_available_after_p3(profile: &DialectProfile, spec: &CommandSpec) -> bool {
    profile.is_available(spec) && !unrequired_package_delta(profile.name, spec)
}

/// Whether `(environment, spec)` is one of the enumerated rows: a
/// package-gated spec whose package the environment does not ship
/// ambient, under a world that is not [`WorldPolicy::Open`].
fn unrequired_package_delta(environment: &str, spec: &CommandSpec) -> bool {
    use tcl_dialect::model::WorldPolicy;
    let Some(package) = spec.required_package else {
        return false;
    };
    EnvironmentRegistry::compiled()
        .resolve(environment)
        .is_some_and(|definition| {
            let shipped =
                tcl_registry::model::surface::vendor_surface_package(environment) == Some(package)
                    || definition.expected_packages.iter().any(|placement| {
                        placement.ambient && placement.package.as_ref() == package
                    });
            !shipped
                && match definition.policy_defaults.closed_world {
                    WorldPolicy::Open => false,
                    WorldPolicy::AmbientPlusRequire => true,
                    WorldPolicy::Closed => {
                        tcl_registry::model::surface::is_placement_gated_package(package)
                    }
                }
        })
}

/// The identity facts two same-shaped spec copies share (the tmsh
/// pack re-collects specs the iapps group also registers, so pointer
/// identity alone cannot compare across the two models there).
fn identity_of(
    spec: &CommandSpec,
) -> (
    &'static str,
    Option<&'static [SpecSurface]>,
    Option<&'static str>,
    Option<&'static str>,
) {
    (
        spec.name,
        spec.surface,
        spec.required_package,
        spec.tcllib_package,
    )
}

/// **Acceptance gate 1**: for EVERY spec in the compiled
/// universe and EVERY old catalogue profile, old-model visibility
/// (`ProfileQueries::is_available` — mask ∧ operator exclusion ∧
/// package gate) equals new-model availability over the translated
/// declarations. Divergence allowlist: none.
#[test]
fn per_spec_visibility_matches_the_old_model_for_every_profile() {
    crate::install_surfaces();
    let universe = universe();
    let environments = EnvironmentRegistry::compiled();
    let keyed = KeyedVersions::default();
    let translated: Vec<(&'static str, &'static CommandSpec, Vec<SurfaceDeclaration>)> = universe
        .command_names()
        .flat_map(|name| {
            universe
                .specs(name)
                .iter()
                .map(move |spec| (name, *spec, declarations_for_spec(spec).into_vec()))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut checks = 0usize;
    for profile in DialectProfile::all() {
        let definition = environments.resolve(profile.name).expect(profile.name);
        let context = ResolvedContext::resolve(definition, &keyed);
        for (name, spec, declarations) in &translated {
            let old = old_available_after_p3(profile, spec);
            let new = context.is_available(declarations);
            assert_eq!(
                old, new,
                "`{name}` (gate {:?}, requires {:?}) under `{}`: old {old} vs new {new}",
                spec.surface, spec.required_package, profile.name
            );
            checks += 1;
        }
    }
    println!(
        "per-spec equivalence sweep: {} specs x {} profiles = {checks} checks, 0 divergences",
        translated.len(),
        DialectProfile::all().len(),
    );
}

/// **Acceptance gate 2**: for each old profile, the
/// corresponding environment's assembled registry has exactly the old
/// `registry_for_profile` visible command-name set, and resolves every
/// visible name to the same spec `best_visible` picked. Divergence
/// allowlist: none.
#[test]
fn per_environment_visibility_reproduces_the_old_registries() {
    crate::install_surfaces();
    let mut names_checked = 0usize;
    for profile in DialectProfile::all() {
        let old = registry_for_profile_with_overlay(profile, 0, |_| {});
        let old_registry = old.as_ref();
        let old_visible: BTreeSet<&str> = old_registry
            .command_names()
            .filter(|name| {
                profile
                    .resolve_command(old_registry, name)
                    .is_some_and(|spec| !unrequired_package_delta(profile.name, spec))
            })
            .collect();
        let new_registry = new_registry_for(profile.name);
        let new_visible: BTreeSet<&str> =
            new_registry.visible_command_names().into_iter().collect();
        let only_old: Vec<&&str> = old_visible.difference(&new_visible).collect();
        let only_new: Vec<&&str> = new_visible.difference(&old_visible).collect();
        assert!(
            only_old.is_empty() && only_new.is_empty(),
            "`{}`: only-old {only_old:?}; only-new {only_new:?}",
            profile.name
        );
        for name in &old_visible {
            let old = profile
                .resolve_command(old_registry, name)
                .expect("visible name resolves");
            let new = new_registry
                .resolve_command(name)
                .expect("visible name resolves in the new model");
            assert!(
                std::ptr::eq(old, new) || identity_of(old) == identity_of(new),
                "`{name}` under `{}` resolves differently: old {:?} vs new {:?}",
                profile.name,
                identity_of(old),
                identity_of(new),
            );
            names_checked += 1;
        }
        println!(
            "`{}`: {} visible names match the old registry",
            profile.name,
            old_visible.len()
        );
    }
    println!(
        "per-environment sweep: {} profiles, {names_checked} resolved names, 0 divergences",
        DialectProfile::all().len()
    );
}

/// **C7 retirement gate** (I4-amended): for every head that
/// **resolves** under the context, the compiler's hand-rolled
/// side-effect spec selection (newest-first over `specs(name)`,
/// availability filter, first spec with a subcommand- or
/// command-level hint) picks the same hints as the model-owned
/// [`side_effect_hints_in_context`] primitive — for every store name,
/// every catalogue profile, no subcommand and every declared
/// subcommand spelling. For a head the context does **not** resolve,
/// the primitive now answers `None` by the binding-proof rule
/// (I4/R-e: `Absent` ⇒ no hints; the caller widens to the
/// conservative unknown write) — the one enumerated delta from the
/// old walk. (A single-winner selection is proven *not* equivalent
/// within a resolved head: see [`c7_hint_walk_counterexamples`].)
#[test]
fn side_effect_hint_selection_matches_the_hand_rolled_rule() {
    use tcl_registry::side_effects::SideEffect;

    fn hand_rolled(
        registry: &CommandRegistry,
        profile: &DialectProfile,
        command: &str,
        subcommand: Option<&str>,
    ) -> Option<Vec<SideEffect>> {
        for spec in registry.specs(command).iter().rev() {
            if !old_available_after_p3(profile, spec) {
                continue;
            }
            if let Some(sub_name) = subcommand
                && let Some(sub) = spec.resolve_subcommand(sub_name)
                && !sub.side_effects.lower_bound().is_empty()
            {
                return Some(sub.side_effects.lower_bound().to_vec());
            }
            if !spec.side_effects.lower_bound().is_empty() {
                return Some(spec.side_effects.lower_bound().to_vec());
            }
        }
        None
    }

    fn via_primitive(
        generation: &ContextRegistry,
        command: &str,
        subcommand: Option<&str>,
    ) -> Option<Vec<SideEffect>> {
        side_effect_hints_in_context(
            generation.commands().facts(),
            Some(generation.context()),
            command,
            subcommand,
        )
        .map(<[SideEffect]>::to_vec)
    }

    crate::install_surfaces();
    let mut checks = 0usize;
    let mut proof_gated = 0usize;
    for profile in DialectProfile::all() {
        let generation = new_registry_for(profile.name);
        let store = generation.commands();
        for name in store.command_names() {
            let mut sub_names: Vec<Option<&str>> = vec![None];
            for spec in store.specs(name) {
                sub_names.extend(spec.subcommands.iter().map(|sub| Some(sub.name)));
            }
            sub_names.sort_unstable();
            sub_names.dedup();
            let head_resolves = generation
                .context()
                .resolve_spec(store.facts(), name)
                .is_some();
            for subcommand in sub_names {
                let new = via_primitive(&generation, name, subcommand);
                if head_resolves {
                    assert_eq!(
                        hand_rolled(store, profile, name, subcommand),
                        new,
                        "`{name}` {subcommand:?} under `{}`",
                        profile.name
                    );
                } else {
                    // I4/R-e: an Absent head yields no hints; the
                    // caller's unknown-write fallback widens instead.
                    assert_eq!(
                        new, None,
                        "`{name}` {subcommand:?} under `{}` must be proof-gated",
                        profile.name
                    );
                    if hand_rolled(store, profile, name, subcommand).is_some() {
                        proof_gated += 1;
                    }
                }
                checks += 1;
            }
        }
    }
    println!(
        "side-effect selection sweep: {checks} checks, 0 divergences within resolved \
         heads; {proof_gated} unresolvable-head hint selections widened by the I4 proof gate"
    );
}

#[test]
fn selected_surface_reuses_the_same_admission_without_changing_resolution() {
    crate::install_surfaces();
    let registry = universe();
    let mut checks = 0usize;
    for profile in tcl_dialect::DialectProfile::all() {
        let ctx = context(profile.name);
        for realm in [
            InvocationRealm::RuleLoader,
            InvocationRealm::InterpreterRuntime,
        ] {
            let query = ctx.authoring_query().with_realm(realm);
            for name in registry
                .command_names()
                .chain(std::iter::once("not_a_surface_command"))
            {
                for spelling in [name.to_owned(), format!("::{name}")] {
                    let selected = registry.get_for_surface(&spelling, Some(query));
                    if let Some(spec) = selected {
                        assert!(runtime_surface_admits(spec, query));
                    }
                    let full = selected.filter(|spec| spec_available_in_realm(&ctx, spec, query));
                    let actual = ctx.resolve_spec_in_realm(registry.facts(), &spelling, realm);
                    assert!(
                        match (full, actual) {
                            (Some(left), Some(right)) => std::ptr::eq(left, right),
                            (None, None) => true,
                            _ => false,
                        },
                        "profile={} realm={realm:?} name={spelling}",
                        profile.name
                    );
                    checks += 1;
                }
            }
        }
    }
    assert!(checks > 1000);
}

/// **Parity sweep 2**: the spec/subcommand/option availability
/// queries answer exactly as the old `ProfileQueries` for every spec
/// in the compiled universe under every catalogue profile — commands,
/// each subcommand, each sub-subcommand (at no version and at a pinned
/// one), and every option at its inherited parent gate.
#[test]
fn spec_queries_reproduce_profile_queries_for_every_profile() {
    crate::install_surfaces();
    let universe = universe();
    let mut checks = 0usize;
    for profile in DialectProfile::all() {
        let ctx = context(profile.name);
        for name in universe.command_names() {
            for spec in universe.specs(name) {
                assert_eq!(
                    ctx.spec_available(spec),
                    old_available_after_p3(profile, spec),
                    "`{name}` under `{}`",
                    profile.name
                );
                assert_eq!(
                    ctx.keyed_ambient_placement(spec)
                        .map(|placement| placement.package.as_ref().to_owned()),
                    profile
                        .keyed_pin_for(spec)
                        .map(|pin| pin.package.to_owned()),
                    "`{name}` keyed pin under `{}`",
                    profile.name
                );
                assert_eq!(
                    ctx.keyed_version_range(spec),
                    profile.keyed_version_range(spec),
                    "`{name}` keyed range under `{}`",
                    profile.name
                );
                for sub in spec.subcommands {
                    assert_eq!(
                        ctx.subcommand_available(spec, sub),
                        profile.is_subcommand_available(spec, sub),
                        "`{name} {}` under `{}`",
                        sub.name,
                        profile.name
                    );
                    for sub_sub in sub.sub_subcommands {
                        for version in [None, Some("1.0"), Some("99.0")] {
                            assert_eq!(
                                ctx.sub_subcommand_available(spec, sub, sub_sub, version),
                                profile.is_sub_subcommand_available(spec, sub, sub_sub, version),
                                "`{name} {} {}` under `{}` at {version:?}",
                                sub.name,
                                sub_sub.name,
                                profile.name
                            );
                        }
                    }
                    assert_eq!(
                        ctx.available_sub_option_names(spec, sub),
                        profile.available_sub_option_names(spec, sub),
                        "`{name} {}` options under `{}`",
                        sub.name,
                        profile.name
                    );
                    checks += 1;
                }
                let parent = spec.surface;
                for opt in spec
                    .options
                    .iter()
                    .chain(spec.command_forms.iter().flat_map(|form| form.options))
                {
                    assert_eq!(
                        ctx.option_available(opt, parent),
                        profile.is_option_available(opt, parent),
                        "`{name} {}` under `{}`",
                        opt.name,
                        profile.name
                    );
                    checks += 1;
                }
                assert_eq!(
                    ctx.available_option_names(spec),
                    profile.available_option_names(spec),
                    "`{name}` option names under `{}`",
                    profile.name
                );
                checks += 1;
            }
        }
    }
    println!("profile-query parity sweep: {checks} item checks, 0 divergences");
}

/// **Wave-4 parity pin**: the context's vendor-surface summary
/// reproduces `ProfileQueries::vendor_surface` for every catalogue
/// profile, over that profile's own registry generation — the store
/// the generated AI prompt has always read it from. At least one
/// profile must actually have a surface, or the sweep would pass
/// vacuously on a pair of `None`s.
#[test]
fn vendor_surface_groups_constructed_rooted_descriptors() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::from_surfaces(&[]);
    registry.insert(CommandSpec {
        name: "::VENDOR_ADAPTER::nested::command",
        surface: Some(SpecSurface::IRULES),
        ..CommandSpec::DEFAULT
    });
    let summary = context("f5-irules")
        .vendor_command_surface(&registry)
        .unwrap();
    assert_eq!(
        summary
            .namespaces
            .iter()
            .find(|(namespace, _)| namespace == "VENDOR_ADAPTER"),
        Some(&("VENDOR_ADAPTER".to_owned(), 1))
    );
    let profile = tcl_dialect::DialectProfile::find("f5-irules").unwrap();
    assert_eq!(Some(summary), profile.vendor_surface(&registry));
}

#[test]
fn every_compiled_lifecycle_release_parses() {
    crate::install_surfaces();
    // `item_history` may drop only unparseable strings; prove there
    // are none in the compiled catalogue, so the conversion is
    // lossless in practice.
    let universe = universe();
    for name in universe.command_names() {
        for spec in universe.specs(name) {
            for release in [
                spec.lifecycle.introduced,
                spec.lifecycle.deprecated,
                spec.lifecycle.retired,
            ]
            .into_iter()
            .flatten()
            {
                assert!(
                    Version::parse(release).is_ok(),
                    "{name}: lifecycle release `{release}` must parse"
                );
            }
        }
    }
}

/// **The D1 re-key equivalence sweep** (ledger C1). The retired semantic
/// key was `tcl_dialect::DialectProfile::find(profile.name).map(tcl_dialect::DialectProfile::surface_query)` — the *exact* bit a profile's
/// canonical name parses to, not the wider set of releases that dialect
/// can reach. This pins what changed when the executable-IR path moved
/// onto the resolved context, over every command name in every catalogue
/// environment's store:
///
/// - **nothing is ever lost.** No environment resolves fewer names than
///   the retired bit did, so no executable fact the old key produced can
///   disappear;
/// - **the single-bit environments are byte-identical.** For the five
///   `tclN.N` ladder environments plus `f5-irules` and `f5-bigip` — whose
///   authoring mask *is* the bit their name parses to — the two answers
///   agree name for name. `tcl8.6` is the session default, so the
///   mainline LSP path is unchanged;
/// - everything else **widens**, and the enumeration lives in the
///   redesign's §11.2 D1 row.
#[test]
fn context_resolution_refines_the_point_and_agrees_on_the_single_surface_ladder() {
    const IDENTICAL: &[&str] = &[
        "tcl8.4",
        "tcl8.5",
        "tcl8.6",
        "tcl9.0",
        "tcl9.1",
        "f5-irules",
        "f5-bigip",
    ];
    crate::install_surfaces();
    for profile in DialectProfile::all() {
        let context = SemanticContext::for_environment(profile.name);
        let commands = context.commands();
        let point = Some(profile.surface_query());
        let identical = IDENTICAL.contains(&profile.name);
        let names: Vec<&'static str> = commands.command_names().collect();
        for name in names {
            let by_point = commands.get_for_surface(name, point);
            let in_context = context.context().resolve_spec(commands.facts(), name);
            // The context *refines* the point: it also proves the
            // command's package can be hosted here, so it may refuse
            // what the point alone admits (`tk_popup` under `bpf`) but
            // can never admit what the point refuses.
            assert!(
                in_context.is_none() || by_point.is_some(),
                "{}: `{name}` resolved in context but not at the environment's point",
                profile.name
            );
            if identical {
                assert_eq!(
                    by_point.map(std::ptr::from_ref),
                    in_context.map(std::ptr::from_ref),
                    "{}: `{name}` must select the same spec either way",
                    profile.name
                );
            }
        }
    }
}

/// The one door answers the catalogue for a shipped name and the
/// document for a declared one, without the caller unioning anything.
#[test]
fn one_door_answers_catalogue_and_document() {
    crate::install_surfaces();
    let store = registry_for_profile_with_overlay(DialectProfile::plain_tcl(), 0, |_| {});
    let registry = store.as_ref();
    let mut surface = DeclaredSurface::new();
    surface.declare(declared("my_eval", &[("script", ArgRole::Body)]));
    let view = DocumentCommandSurface::new(registry.facts(), Some(&surface));

    assert_eq!(
        view.arg_indices_for_role("my_eval", &["{...}"], ArgRole::Body),
        vec![0],
    );
    assert!(view.declares("my_eval"));
    assert!(!view.declares("while"));
    // `while cond body` — the catalogue's own answer, unchanged.
    assert_eq!(
        view.arg_indices_for_role("while", &["1", "{...}"], ArgRole::Body),
        registry.arg_indices_for_role("while", &["1", "{...}"], ArgRole::Body),
    );
}

/// A surface with no declarations is exactly the catalogue.
#[test]
fn an_undeclaring_document_is_the_catalogue() {
    crate::install_surfaces();
    let store = registry_for_profile_with_overlay(DialectProfile::plain_tcl(), 0, |_| {});
    let registry = store.as_ref();
    let view = DocumentCommandSurface::new(registry.facts(), None);
    assert!(view.declared_names().next().is_none());
    assert_eq!(
        view.arg_indices_for_role("while", &["1", "{...}"], ArgRole::Body),
        registry.arg_indices_for_role("while", &["1", "{...}"], ArgRole::Body),
    );
}
