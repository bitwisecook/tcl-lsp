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

//! IRULE3001 to IRULE3004 through the full pass: response bodies, header values, logs, redirects and mitigating colours.

use super::*;

// IRULE3001–3004 sink classifier + end-to-end detection

fn irules_warnings_for(source: &str) -> Vec<TaintWarning> {
    use tcl_compiler::compilation_unit::CompilationUnit;
    let mut registry = CommandRegistry::build_default();
    registry.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    let profile = tcl_dialect::DialectProfile::irules();
    let registry = registry.project_for_profile(profile);
    let cu = CompilationUnit::build_for_profile(source, registry.facts(), false, profile)
        .with_interprocedural(registry.facts(), Some(profile));
    tcl_compiler::taint::find_taint_warnings_for_cu(&cu, registry.facts(), Some(profile))
}

#[test]
fn irule3001_fires_on_tainted_respond_body() {
    crate::install_surfaces();
    let w = irules_warnings_for("set u [HTTP::uri]\nHTTP::respond 200 content $u");
    assert!(
        w.iter().any(|x| x.code == DiagCode::Irule3001),
        "expected IRULE3001, got {w:?}"
    );
}

#[test]
fn irule3001_no_warning_for_literal_body() {
    crate::install_surfaces();
    let w = irules_warnings_for("HTTP::respond 200 content \"hello\"");
    assert!(
        w.iter().all(|x| x.code != DiagCode::Irule3001),
        "expected no IRULE3001 on literal body, got {w:?}"
    );
}

#[test]
fn irule3002_fires_on_tainted_header_value() {
    crate::install_surfaces();
    let w = irules_warnings_for("set v [HTTP::header X-Src]\nHTTP::header insert X-Echo $v");
    assert!(
        w.iter().any(|x| x.code == DiagCode::Irule3002),
        "expected IRULE3002, got {w:?}"
    );
}

#[test]
fn irule3002_fires_in_command_sub_form() {
    crate::install_surfaces();
    // Regression: `set _ [HTTP::header insert X-Foo $v]` — sink is
    // inside a command substitution, so the AssignValue branch must
    // preserve the subcommand args so classify_irules_sink sees
    // "insert" at arg-index 0.
    let w =
        irules_warnings_for("set v [HTTP::header X-Src]\nset _ [HTTP::header insert X-Echo $v]");
    assert!(
        w.iter().any(|x| x.code == DiagCode::Irule3002),
        "expected IRULE3002 inside command-sub sink, got {w:?}"
    );
}

#[test]
fn irule3002_skipped_on_remove_subcommand() {
    crate::install_surfaces();
    let w = irules_warnings_for("set v [HTTP::header X-Src]\nHTTP::header remove $v");
    assert!(
        w.iter().all(|x| x.code != DiagCode::Irule3002),
        "remove subcommand must not fire IRULE3002, got {w:?}"
    );
}

#[test]
fn irule3003_fires_on_tainted_log() {
    crate::install_surfaces();
    let w = irules_warnings_for("set u [HTTP::uri]\nlog local0.info $u");
    assert!(
        w.iter().any(|x| x.code == DiagCode::Irule3003),
        "expected IRULE3003, got {w:?}"
    );
}

#[test]
fn irule3004_fires_on_tainted_redirect() {
    crate::install_surfaces();
    let w = irules_warnings_for("set target [HTTP::header Location]\nHTTP::redirect $target");
    assert!(
        w.iter().any(|x| x.code == DiagCode::Irule3004),
        "expected IRULE3004, got {w:?}"
    );
}

#[test]
fn irule_sinks_do_not_fire_without_dialect() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    // Without `with_interprocedural(Some(tcl_dialect::DialectProfile::irules()))`, no dialect
    // is active, and HTTP commands aren't sinks.
    let cu = CompilationUnit::build_for(
        "set u [HTTP::uri]\nHTTP::respond 200 content $u",
        registry.facts(),
        false,
    );
    let fu = cu.function("::top").unwrap();
    let warnings = find_taint_warnings(
        &fu.cfg,
        &fu.ssa,
        &fu.taints,
        &fu.sccp.executable_blocks,
        registry.facts(),
        None,
        &HashSet::new(),
    );
    assert!(
        warnings
            .iter()
            .all(|w| !w.code.as_str().starts_with("IRULE")),
        "no IRULE warnings without dialect, got {warnings:?}"
    );
}

#[test]
fn irule3002_detects_the_measured_header_setter_forms() {
    crate::install_surfaces();
    for call in [
        "HTTP::header X-Echo $value",
        "HTTP::header value X-Echo $value",
        "HTTP::header insert X-Echo $value",
    ] {
        let warnings = irules_warnings_for(&format!("set value [HTTP::header X-Input]\n{call}"));
        assert!(
            warnings
                .iter()
                .any(|warning| warning.code == DiagCode::Irule3002),
            "{call}"
        );
    }
}

/// The iRules sink classification is registry-driven (via
/// `TAINT_SINK` and `EVALUATES_CODE` traits): tainted data into
/// `expr` (which carries `TAINT_SINK`) raises T100. The trait
/// is the single source of truth — flipping it removes the
/// classification.
#[test]
fn arch3_irules_sink_is_registry_driven() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let expr_spec = registry.get("expr").expect("expr in registry");
    assert!(
        expr_spec.traits.contains(tcl_registry::Traits::TAINT_SINK),
        "expr must carry TAINT_SINK in the registry",
    );

    // End-to-end: tainted iRules data (`HTTP::uri`) into expr
    // surfaces T100 under the iRules dialect.
    let w = irules_warnings_for("set u [HTTP::uri]\nexpr $u");
    assert!(
        w.iter().any(|d| d.code == DiagCode::T100),
        "expected T100 on tainted expr sink under iRules, got {w:?}",
    );
}
