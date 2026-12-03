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

//! What a statement gives its definitions: `incr`, alias prefixes, destructions, constants, sources, summaries and transforms.

use super::*;

#[test]
fn incr_taint_uses_the_selected_definition_name_without_reparsing_data() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let source = "set {$literal} [gets stdin]\nset literal 1\nincr {$literal}";
    let literal = top_taints(source, registry, "$literal");
    assert!(
        literal.last().is_some_and(|taint| taint.is_tainted()),
        "incr keeps the literal-named cell's taint: {literal:?}"
    );
    let stripped = top_taints(source, registry, "literal");
    assert!(
        stripped.iter().all(|taint| !taint.is_tainted()),
        "{stripped:?}"
    );
}

#[test]
fn alias_prefix_values_and_braced_literals_do_not_resubstitute_variables() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for source in [
        "set attacker [gets stdin]\ninterp alias {} collect {} list {$attacker}\nset value [collect]",
        "set attacker [gets stdin]\nset value [list {$attacker}]",
    ] {
        let value = top_taints(source, registry, "value");
        assert!(
            value.iter().all(|taint| !taint.is_tainted()),
            "{source}: {value:?}"
        );
    }
}

#[test]
fn destruction_versions_preserve_predecessor_taint_without_sanitising() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for unset in ["unset payload", "if {$c} {unset payload}"] {
        for (value, tainted) in [("SAFE", false), ("[gets stdin]", true)] {
            let source = format!("set payload {value}\n{unset}\nset after 1");
            let versions = top_taints(&source, &registry, "payload");
            assert_eq!(
                versions.last().unwrap().is_tainted(),
                tainted,
                "{source}: unset supplies neither cleaning nor new taint: {versions:?}"
            );
        }
    }
}

#[test]
fn const_assignment_is_not_tainted() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let x = top_taints("set x hello", &registry, "x");
    assert!(
        x.iter().all(|taint| !taint.is_tainted()),
        "constant assignment should not be tainted: {x:?}"
    );
}

/// Actual F5 getter properties survive an optional diagnostic dialect
/// filter; an unloaded catalogue spelling supplies no security properties.
#[test]
fn irules_http_uri_is_a_dialect_agnostic_source() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();

    let profile = tcl_dialect::DialectProfile::irules();
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    let registry = registry.project_for_profile(profile);
    for dialect in [None, Some(profile)] {
        let cu = CompilationUnit::build_for_profile(
            "set u [HTTP::uri]",
            registry.facts(),
            false,
            profile,
        )
        .with_interprocedural(registry.facts(), dialect);
        let fu = cu.function("::top").unwrap();
        let u = fu
            .taints
            .iter()
            .find(|((n, _), _)| fu.ssa.var_name(*n) == "u")
            .map(|(_, t)| *t);
        assert!(
            u.is_some_and(tcl_compiler::taint::TaintLattice::is_tainted),
            "HTTP::uri should be a taint source (dialect={dialect:?})",
        );
        assert!(
            u.is_some_and(|t| t.colours.contains(TaintColour::PATH_PREFIXED)),
            "HTTP::uri getter should carry PATH_PREFIXED (dialect={dialect:?})",
        );
    }
    let plain = CommandRegistry::build_default();
    let unit = CompilationUnit::build_for("set u [HTTP::uri]", plain.facts(), false);
    assert!(
        unit.top_level
            .taints
            .values()
            .all(|taint| { !taint.colours.contains(TaintColour::PATH_PREFIXED) }),
        "an unloaded F5 name must not donate getter safety properties"
    );
}

/// Inter-procedural: `proc id {x} { return $x }` + tainted actual
/// should taint the call's result because the passthrough parameter
/// forwards the tainted value through the proc.
#[test]
fn interprocedural_passthrough_transfers_taint() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();

    let registry = CommandRegistry::build_default();
    let cu = CompilationUnit::build_for(
        "proc ::id {x} { return $x }\n\
             set tainted [gets stdin]\n\
             set out [::id $tainted]",
        registry.facts(),
        false,
    )
    .with_interprocedural(registry.facts(), None);
    let fu = cu.function("::top").unwrap();
    assert!(
        fu.taints
            .iter()
            .any(|((n, _), t)| fu.ssa.var_name(*n) == "out" && t.is_tainted()),
        "expected 'out' to be tainted via passthrough proc: {:?}",
        fu.taints,
    );
}

#[test]
fn file_join_transform_reaches_the_live_cfg_taint_lattice() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();

    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let colour_for = |source: &str, name: &str| {
        let cu = CompilationUnit::build_for(source, registry.facts(), false);
        let fu = cu.function("::top").expect("top-level CFG built");
        fu.taints
            .iter()
            .find(|((symbol, _), _)| fu.ssa.var_name(*symbol) == name)
            .map(|(_, taint)| *taint)
            .expect("assignment has a live SSA taint value")
    };

    let joined = colour_for(
        "set raw [gets stdin]\nset joined [file join /base $raw]",
        "joined",
    );
    assert!(joined.is_tainted(), "the source taint must reach file join");
    assert!(
        joined.colours.contains(TaintColour::PATH_JOINED),
        "file join's registry transform must reach the CFG taint lattice: {joined:?}"
    );

    // Mutation control: replacing the transform-bearing `file join` with
    // a same-shape non-transform command removes the only PATH_JOINED
    // producer. If `word_taint_at` stopped applying registry transforms,
    // this and the live vector above would become indistinguishable.
    let without_transform = colour_for(
        "set raw [gets stdin]\nset joined [file tail $raw]",
        "joined",
    );
    assert!(without_transform.is_tainted());
    assert!(
        !without_transform.colours.contains(TaintColour::PATH_JOINED),
        "the mutation control must not inherit file join's transform: {without_transform:?}"
    );
}
