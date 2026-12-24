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

//! Sink classification from the registry: network and interpreter sinks, iRules sinks and their dialect gate.

use super::*;

/// The taint reports (code, sink label) for `statement` reading a tainted
/// `$x` inside an iRules event, under `dialect`.
fn tainted_sinks(
    registry: &CommandRegistry,
    statement: &str,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<(DiagCode, String)> {
    let source = format!("when HTTP_REQUEST {{\n    set x [HTTP::uri]\n    {statement}\n}}\n");
    source_warnings(&source, registry, dialect)
        .into_iter()
        .map(|warning| (warning.code, warning.sink_command))
        .collect()
}

/// The taint reports (code, sink label) for a Tcl `statement` reading a
/// `$x` set from `[gets stdin]`.
fn tcl_tainted_sinks(registry: &CommandRegistry, statement: &str) -> Vec<(DiagCode, String)> {
    let source = format!("set x [gets stdin]\n{statement}\n");
    source_warnings(&source, registry, None)
        .into_iter()
        .map(|warning| (warning.code, warning.sink_command))
        .collect()
}

#[test]
fn classify_network_interp_sinks_maps_socket_and_interp() {
    crate::install_surfaces();
    let reg = CommandRegistry::build_default();
    assert!(
        tcl_tainted_sinks(&reg, "socket $x 80").contains(&(DiagCode::T104, "socket".to_owned()))
    );
    assert!(
        tcl_tainted_sinks(&reg, "interp eval $c $x")
            .contains(&(DiagCode::T105, "interp eval".to_owned()))
    );
    // A non-eval interp subcommand and a plain command map to no network
    // or interpreter sink.
    for statement in ["interp share $x stdout", "puts $x"] {
        assert!(
            tcl_tainted_sinks(&reg, statement)
                .iter()
                .all(|(code, _)| !matches!(code, DiagCode::T104 | DiagCode::T105)),
            "{statement}"
        );
    }
}

#[test]
fn classify_irules_sink_http_respond() {
    crate::install_surfaces();
    let reg = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let hits = tainted_sinks(
        reg,
        "HTTP::respond 200 content $x",
        Some(tcl_dialect::DialectProfile::irules()),
    );
    assert!(
        hits.iter().any(|(code, _)| *code == DiagCode::Irule3001),
        "{hits:?}"
    );
}

#[test]
fn classify_irules_sink_http_header_insert() {
    crate::install_surfaces();
    let reg = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let hits = tainted_sinks(
        reg,
        "HTTP::header insert X-Foo $x",
        Some(tcl_dialect::DialectProfile::irules()),
    );
    let hit = hits
        .iter()
        .find(|(code, _)| *code == DiagCode::Irule3002)
        .unwrap_or_else(|| panic!("{hits:?}"));
    assert_eq!(hit.1, "HTTP::header insert");
}

#[test]
fn classify_irules_sink_http_cookie_replace() {
    crate::install_surfaces();
    let reg = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let hits = tainted_sinks(
        reg,
        "HTTP::cookie replace sid $x",
        Some(tcl_dialect::DialectProfile::irules()),
    );
    let hit = hits
        .iter()
        .find(|(code, _)| *code == DiagCode::Irule3002)
        .unwrap_or_else(|| panic!("{hits:?}"));
    assert_eq!(hit.1, "HTTP::cookie replace");
}

/// BIG-IP reads a shortened subcommand as the cookie's name (#3490), so only
/// the full `insert` is the IRULE3002 output sink.
#[test]
fn classify_irules_sink_needs_the_full_subcommand() {
    crate::install_surfaces();
    let reg = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let sinks = |script| tainted_sinks(reg, script, Some(tcl_dialect::DialectProfile::irules()));
    let hits = sinks("HTTP::cookie insert sid $x");
    let hit = hits
        .iter()
        .find(|(code, _)| *code == DiagCode::Irule3002)
        .unwrap_or_else(|| panic!("{hits:?}"));
    assert_eq!(hit.1, "HTTP::cookie insert");
    let hits = sinks("HTTP::cookie ins sid $x");
    assert!(
        hits.iter().all(|(code, _)| *code != DiagCode::Irule3002),
        "{hits:?}"
    );
}

#[test]
fn classify_irules_sink_http_header_remove_is_none() {
    crate::install_surfaces();
    let reg = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let hits = tainted_sinks(
        reg,
        "HTTP::header remove $x",
        Some(tcl_dialect::DialectProfile::irules()),
    );
    assert!(
        hits.iter().all(|(code, _)| *code != DiagCode::Irule3002),
        "remove subcommand must not emit IRULE3002: {hits:?}"
    );
}

#[test]
fn classify_irules_sink_log() {
    crate::install_surfaces();
    let reg = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let dialect = Some(tcl_dialect::DialectProfile::irules());
    {
        let (statement, expected) = ("log local0.info $x", DiagCode::Irule3003);
        let hits = tainted_sinks(reg, statement, dialect);
        assert!(
            hits.iter().any(|(code, _)| *code == expected),
            "{statement}: {hits:?}"
        );
    }
}

#[test]
fn classify_sink_skips_irules_without_dialect() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let hits = tainted_sinks(&registry, "HTTP::respond 200 content $x", None);
    assert!(
        hits.iter().all(|(code, _)| *code != DiagCode::Irule3001),
        "no dialect → no IRULE3001, got {hits:?}"
    );
}

#[test]
fn classify_sink_skips_irules_without_dialect_even_when_specs_loaded() {
    crate::install_surfaces();
    // The registry here *does* have the iRules specs loaded (as a shared
    // multi-dialect registry might); the IRULE3001 classification is still
    // withheld because the active document dialect (`None`) isn't iRules.
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    assert!(registry.get("HTTP::respond").is_some());
    let hits = tainted_sinks(&registry, "HTTP::respond 200 content $x", None);
    assert!(
        hits.iter().all(|(code, _)| *code != DiagCode::Irule3001),
        "no dialect → no IRULE3001 even with iRules specs loaded, got {hits:?}"
    );
}

// registry-driven source / sink / setter-constraint coverage

/// The Tcl-core source classification flows from the registry's
/// [`Traits::TAINT_SOURCE`] flag: registry-side query and
/// end-to-end taint-warning emission must agree on `gets` /
/// `read` / `exec` / `socket`.
#[test]
fn arch3_tcl_core_source_is_registry_driven() {
    use tcl_unit::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    // Registry-side: TAINT_SOURCE trait is stamped on these.
    for cmd in ["gets", "read", "exec", "socket"] {
        let spec = registry.get(cmd).unwrap_or_else(|| panic!("{cmd} missing"));
        assert!(
            spec.traits.contains(tcl_registry::Traits::TAINT_SOURCE),
            "{cmd} must carry TAINT_SOURCE in the registry",
        );
    }
    // Same fact via the registry-side taint helper.
    assert!(tcl_registry::taint::is_taint_source(
        registry.facts(),
        "gets",
        &["stdin"],
        None,
    ));

    // End-to-end: `gets` → `eval` raises T100. The fact reaches
    // the diagnostic via the registry, not via a compiler-side
    // command-name table.
    let cu = CompilationUnit::build_for("set x [gets stdin]\neval $x", registry.facts(), false)
        .with_interprocedural(registry.facts(), None);
    let mut warnings: Vec<TaintWarning> = Vec::new();
    for fu in cu.analysable_functions() {
        warnings.extend(find_taint_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.taints,
            &fu.sccp.executable_blocks,
            registry.facts(),
            None,
            &HashSet::new(),
        ));
    }
    assert!(
        warnings.iter().any(|w| w.code == DiagCode::T100),
        "expected T100 from gets→eval with registry-driven source, got {warnings:?}",
    );
}
