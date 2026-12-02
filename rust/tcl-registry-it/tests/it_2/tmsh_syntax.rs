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

use tcl_dialect::model::{Version, VersionAxisId, VersionSet};
use tcl_lib_tmsh::tmsh_syntax::*;
use tcl_registry::invocation_words::InvocationArguments;
use tcl_registry::invocation_words::InvocationWord;

const fn words<'a>(values: &'a [InvocationWord<'a>]) -> InvocationArguments<'a> {
    InvocationArguments::structured(values)
}

const fn literal(value: &str) -> InvocationWord<'_> {
    InvocationWord::Literal(value)
}

/// F5's own multi-version example: two selections in one
/// `script::run`, and the statements between them resolve against
/// different grammars. An environment-level version chosen once for
/// the file cannot express this.
#[test]
fn two_selections_in_one_script_are_two_states() {
    let mut state = TmshSyntaxState::ApplianceDefault;
    assert_eq!(state.version(), None);
    assert!(state.is_resolvable());

    for expected in ["11.5.0", "11.6.0"] {
        let args = [
            literal("cli"),
            literal("version"),
            literal("active"),
            literal(expected),
        ];
        let transition =
            tmsh_syntax_transition_for("tmsh::modify", words(&args)).expect("the selector form");
        assert_eq!(
            transition.selection,
            TmshSyntaxSelection::Constant(expected.to_owned())
        );
        assert!(
            !transition.scope_is_measured,
            "the realm scope is unprobed (§12)"
        );
        state = transition.resulting_state();
        assert_eq!(state.version(), Some(expected));
    }
}

/// A dynamic argument widens to `Unknown` instead of guessing.
#[test]
fn a_dynamic_version_widens_the_state() {
    let args = [
        literal("cli"),
        literal("version"),
        literal("active"),
        InvocationWord::Dynamic,
    ];
    let transition =
        tmsh_syntax_transition_for("tmsh::modify", words(&args)).expect("the selector form");
    assert!(matches!(
        transition.selection,
        TmshSyntaxSelection::Dynamic(_)
    ));
    let state = transition.resulting_state();
    assert_eq!(state, TmshSyntaxState::Unknown);
    assert!(!state.is_resolvable());
    assert_eq!(state.version(), None);
}

/// Only the exact `cli version active` form transitions; every other
/// `tmsh::modify` is an ordinary configuration write.
#[test]
fn only_the_selector_form_transitions() {
    let other = [literal("/ltm/pool/app"), literal("members")];
    assert_eq!(
        tmsh_syntax_transition_for("tmsh::modify", words(&other)),
        None
    );
    let partial = [literal("cli"), literal("version")];
    assert_eq!(
        tmsh_syntax_transition_for("tmsh::modify", words(&partial)),
        None
    );
    let wrong_command = [
        literal("cli"),
        literal("version"),
        literal("active"),
        literal("11.6.0"),
    ];
    assert_eq!(
        tmsh_syntax_transition_for("tmsh::create", words(&wrong_command)),
        None
    );
}

/// The axis is typed: a tmsh syntax version can never be compared with
/// a Tcl core release or a BIG-IP build, even though all three are
/// dotted numbers.
#[test]
fn the_axis_is_not_comparable_with_tcl_or_bigip() {
    let versioned = VersionSet::from_requirements(
        TmshSyntaxState::axis(),
        &[&format!("{TMSH_SYNTAX_VERSIONED_SINCE}-")],
    )
    .expect("tmsh requirement");
    assert!(versioned.contains(&Version::parse("11.6.0").expect("version")));
    assert!(!versioned.contains(&Version::parse("11.4.0").expect("version")));

    let bigip = VersionSet::from_requirements(VersionAxisId::big_ip(), &["21.1.0.1-"])
        .expect("bigip requirement");
    assert!(versioned.intersect(&bigip).is_err(), "F6: distinct axes");
    assert!(
        versioned
            .intersect(
                &VersionSet::from_requirements(
                    VersionAxisId::core(tcl_dialect::model::family::Family::F5Tcl),
                    &["0-"]
                )
                .expect("core requirement")
            )
            .is_err()
    );
}

#[test]
fn tmsh_surface_matches_the_shared_iapps_rows() {
    use tcl_dialect::model::SurfaceLayer;
    let owned = tcl_lib_tmsh::SURFACE.specs();
    let shared = tcl_lib_tmsh::SURFACE
        .specs_for_layer(SurfaceLayer::Package("iapps"))
        .expect("the iApps layer shares the tmsh surface");
    assert!(!owned.is_empty());
    assert_eq!(owned.len(), shared.len());
    assert!(
        owned
            .iter()
            .zip(shared)
            .all(|(owned, shared)| std::ptr::eq(*owned, *shared))
    );

    super::install_surfaces();
    let mut registry = tcl_registry::CommandRegistry::build_default();
    registry.load_surface(SurfaceLayer::Package("iapps"));
    for spec in shared {
        assert!(
            registry
                .specs(spec.name)
                .iter()
                .any(|loaded| std::ptr::eq(*loaded, *spec)),
            "{}",
            spec.name
        );
    }
}
