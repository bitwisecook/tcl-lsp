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

//! Lookup and visibility: rooted names, the most specific visible spec, floors, providers and declared commands.

use super::*;

#[test]
fn get_for_dialect_picks_the_most_specific_visible_spec() {
    // §5.3/D6 — the single selection rule. Three specs of one name,
    // registered deliberately most-specific-FIRST so the old
    // last-match rule would pick the catch-all:
    //   1. a TCL86-scoped spec (tightest),
    //   2. a wider TCL86|TCL90 spec,
    //   3. a catch-all (`surface: None`).
    let mut reg = CommandRegistry::from_surfaces(&[]);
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
    let under_86 = reg.get_for_surface("d6_probe", Some(SurfaceQuery::core(Family::Tcl, "8.6")));
    assert_eq!(under_86.and_then(|s| s.surface), Some(SpecSurface::TCL86));
    // Under 9.0 the tightest visible spec is the two-bit one.
    let under_90 = reg.get_for_surface("d6_probe", Some(SurfaceQuery::core(Family::Tcl, "9.0")));
    assert_eq!(
        under_90.and_then(|s| s.surface),
        Some(surface![SpecSurface::core_in(
            Family::Tcl,
            &[("8.6", Some("9.1"))]
        )])
    );
    // Where no scoped spec is visible, the catch-all still resolves.
    let under_84 = reg.get_for_surface("d6_probe", Some(SurfaceQuery::core(Family::Tcl, "8.4")));
    assert!(under_84.is_some_and(|s| s.surface.is_none()));
}

#[test]
fn get_for_dialect_breaks_specificity_ties_by_last_registration() {
    // Curated pack overrides re-register a name at the same scope; the
    // later registration must keep winning (the old `.rev()` guarantee,
    // preserved as the D6 tie-break).
    let mut reg = CommandRegistry::from_surfaces(&[]);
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
            let scope_tightness = std::cmp::Reverse(spec.surface.map_or(u32::MAX, surface_breadth));
            (spec.surface.is_some(), nearness, scope_tightness, index)
        })
        .map(|(_, spec)| *spec)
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
    let registry = CommandRegistry::from_surfaces(&[]);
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
    let disjoint_old = synthetic_spec("d6_disjoint_old", Some(SpecSurface::TCL85), Traits::empty());
    let disjoint_new = synthetic_spec("d6_disjoint_new", Some(SpecSurface::TCL90), Traits::empty());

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
fn an_unscoped_pack_override_beats_a_scoped_shipped_spec() {
    let mut registry = CommandRegistry::from_surfaces(&[]);
    let shipped = synthetic_spec(
        "d6_pack_override_precedence",
        Some(SpecSurface::TCL86),
        Traits::empty(),
    );
    let override_spec = synthetic_spec("d6_pack_override_precedence", None, Traits::empty());
    registry.insert_pack_origin(
        override_spec,
        crate::pack_origin::PackOrigin {
            pack: "precedence-test".to_owned(),
            content_hash: 1,
            vocabulary_version: "2.0".to_owned(),
            provenance: tcl_dialect::model::Provenance::WorkspaceTrusted,
        },
    );

    let query = Some(SurfaceQuery::core(Family::Tcl, "8.6"));
    assert_eq!(
        registry
            .best_visible(&[override_spec, shipped], query)
            .map(std::ptr::from_ref),
        Some(std::ptr::from_ref(override_spec)),
        "an installed pack override has provenance precedence over core scope"
    );
    assert_eq!(
        registry
            .best_visible(&[shipped, override_spec], query)
            .map(std::ptr::from_ref),
        Some(std::ptr::from_ref(override_spec)),
        "candidate registration order does not let a scoped core row take precedence"
    );
}

#[test]
fn best_visible_prefers_the_nearer_core_point() {
    use tcl_dialect::model::CorePoints;

    let registry = CommandRegistry::from_surfaces(&[]);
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
        realm: tcl_dialect::model::InvocationRealm::RuleLoader,
        core: CorePoints::two((Family::Jim, None), (Family::Tcl, Some("8.6"))),
        packages: tcl_dialect::model::PackageFloors::Borrowed(&[]),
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
    let registry = CommandRegistry::from_surfaces(&[]);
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
    crate::install(&[]).expect("empty surface set installs");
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
    let irules = CommandRegistry::from_surfaces(&[])
        .project_for_profile(tcl_dialect::DialectProfile::irules());
    assert_best_visible_matches_reference(&irules, &specs, irules.own_surface_query());
    let plain = CommandRegistry::from_surfaces(&[])
        .project_for_profile(tcl_dialect::DialectProfile::plain_tcl());
    assert_best_visible_matches_reference(&plain, &specs, plain.own_surface_query());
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
    crate::install(&[]).expect("empty surface set installs");
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let iapps = tcl_dialect::DialectProfile::find("f5-iapps").expect("catalogue profile");
    assert!(!iapps.operators_as_commands);
    let mut registry = CommandRegistry::from_surfaces(&[]).project_for_profile(iapps);
    registry.insert_ambient_package("iapps", "1.0");
    let own = registry.own_surface_query();
    let query = own.expect("a profiled registry has a point");
    assert_eq!(
        query.package("iapps"),
        Some(PackageFloor::at("iapps", "1.0"))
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
    // The `tk` environment runs on its 8.6 core and ships the Tk that
    // tracks it: its own Tk 8.6 floor admits a Tk 8.6 command whatever
    // weaker floor is declared, and its core never admits a Tk 9 one.
    const FROM_8_6: &[tcl_dialect::model::SpecWindow] = &[("8.6", None)];
    const FROM_9_0: &[tcl_dialect::model::SpecWindow] = &[("9.0", None)];
    crate::install(&[]).expect("empty surface set installs");
    let probes = [
        synthetic_spec(
            "floor_probe_from_86",
            Some(surface![SpecSurface::package_in("Tk", FROM_8_6)]),
            Traits::empty(),
        ),
        synthetic_spec(
            "floor_probe_from_90",
            Some(surface![SpecSurface::package_in("Tk", FROM_9_0)]),
            Traits::empty(),
        ),
    ];
    for floor in [None, Some("8.5"), Some("9.0")] {
        let mut authored = CommandRegistry::from_surfaces(&[]);
        for probe in probes {
            authored.insert_static(probe);
        }
        let mut registry = authored.project_for_profile(tcl_dialect::DialectProfile::tk());
        if let Some(floor) = floor {
            registry.insert_ambient_package("Tk", floor);
        }
        assert!(
            registry.has_command_in_this_dialect("floor_probe_from_86"),
            "under a floor of {floor:?}"
        );
        assert!(
            !registry.has_command_in_this_dialect("floor_probe_from_90"),
            "under a floor of {floor:?}"
        );
    }
}
