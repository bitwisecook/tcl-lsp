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

//! Registry construction over the installed Tcl surface.

use tcl_dialect::model::{Family, SpecSurface, SurfaceLayer, SurfaceQuery};
use tcl_registry::{Arity, registry::CommandRegistry};

#[test]
fn build_default_has_commands() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    assert!(!reg.is_empty());
    assert!(reg.get("for").is_some());
    assert!(reg.get("set").is_some());
    assert!(reg.get("nonexistent_command").is_none());
}

#[test]
fn tcl9_commands_from_pr_433_are_registered() {
    super::install_surfaces();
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
    super::install_surfaces();
    // Verify these two commands remain registered and visible to
    // the LSP.
    let reg = CommandRegistry::build_default();
    assert!(reg.get("coroinject").is_some());
    assert!(reg.get("coroprobe").is_some());
}

#[test]
fn tcl9_commands_gated_to_tcl90() {
    super::install_surfaces();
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
fn timerate_registered_with_body_and_int_hint() {
    // `timerate` measures the rate of execution of a script.
    use tcl_registry::arg_role::ArgRole;
    use tcl_registry::side_effects::SideEffectTarget;
    use tcl_registry::types::TclType;
    super::install_surfaces();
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
            .lower_bound()
            .iter()
            .any(|e| e.target == SideEffectTarget::Unknown && e.reads && e.writes),
        "timerate should declare an UNKNOWN read+write side effect",
    );
}

#[test]
fn leading_zero_is_octal_tracks_tcl_version() {
    super::install_surfaces();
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
fn profile_projection_keeps_surface_less_authored_override_of_core_name() {
    super::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    let mut override_spec = registry.get("set").expect("core set spec").clone();
    override_spec.surface = None;
    override_spec.arity = Arity::exact(17);
    registry.insert(override_spec);

    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile();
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
