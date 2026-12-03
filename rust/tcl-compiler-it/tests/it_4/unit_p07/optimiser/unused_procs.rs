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

//! Moved from `tcl-compiler/src/optimiser/unused_procs.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_core_types::DiagCode; // p07-parent-use // p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::optimiser::Optimisation; // p07-parent-use
// p07-parent-use
use std::collections::HashMap;
use tcl_compiler::interprocedural::InterproceduralAnalysis;
use tcl_compiler::interprocedural::ProcSummary;
use tcl_compiler::interprocedural::test_body_identity::edge_labels;
use tcl_compiler::interprocedural::test_body_identity::fixture_id;
use tcl_compiler::optimiser::unused_procs::*;

fn summary_with_calls(
    name: &str,
    calls: &[tcl_compiler::command_binding::ir::ProcedureId],
    barrier: bool,
) -> ProcSummary {
    let mut s = ProcSummary::unknown(name);
    s.calls = calls.to_vec();
    s.has_barrier = barrier;
    s
}

fn ip_with(procs: &[(&str, &[&str], bool)]) -> InterproceduralAnalysis {
    let issuer = tcl_compiler::command_binding::ir::Module::default().procedure_ids;
    let ids: HashMap<_, _> = procs
        .iter()
        .map(|(name, _, _)| (*name, issuer.allocate()))
        .collect();
    assert_eq!(
        ids.len(),
        procs.len(),
        "synthetic analytical fixture labels are unique"
    );
    let mut ip = InterproceduralAnalysis::default();
    for (name, calls, barrier) in procs {
        let edges: Vec<_> = calls
            .iter()
            .map(|name| *ids.get(name).expect("fixture callee declared"))
            .collect();
        ip.procedures
            .insert(ids[name], summary_with_calls(name, &edges, *barrier));
    }
    ip
}

fn run_pass(
    source: &str,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    ip: InterproceduralAnalysis,
) -> Vec<Optimisation> {
    let result = run_pass_borrowed(source, dialect, &ip);
    drop(ip);
    result
}

fn run_pass_borrowed(
    source: &str,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    ip: &InterproceduralAnalysis,
) -> Vec<Optimisation> {
    // `when` (and any other dialect-gated structured command)
    // is registry-resolved, so the test registry must carry the
    // dialect's command set before lowering iRule code. The shared
    // per-profile cache is the same one production resolves through,
    // and the profile catalogue canonicalises the `"irules"` alias, so
    // both spellings load the iRules pack exactly as
    // `is_irules_dialect` recognises both.
    let registry = tcl_registry::model::ingress::static_context_for(
        dialect.map_or("tcl", |profile| profile.name),
    )
    .commands();
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let mut actual = InterproceduralAnalysis::default();
    for (id, summary) in &ip.procedures {
        let body_id = fixture_id(&cu.ir_module.procedures, &summary.qualified_name);
        let mut bound = summary.clone();
        bound.calls = edge_labels(ip, &ip.procedures[id].calls)
            .iter()
            .map(|label| fixture_id(&cu.ir_module.procedures, label))
            .collect();
        actual.procedures.insert(body_id, bound);
    }
    let mut ctx =
        crate::unit_p07::optimiser::pass_context::build_pass_context(&cu, registry, dialect);
    ctx.interproc = actual;
    run(&mut ctx, &cu);
    ctx.optimisations
}

#[test]
fn event_reporting_name_cannot_turn_request_handler_into_rule_init_library() {
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("f5-irules").default_context_registry();
    let source = "proc helper {} {return unused}\nwhen HTTP_REQUEST {puts request}\n";
    let mut cu = CompilationUnit::build_for(source, context.commands().facts(), false);
    let event_id = *cu.ir_module.irules_event_bodies.keys().next().unwrap();
    cu.ir_module
        .procedures
        .get_mut(&event_id)
        .unwrap()
        .qualified_name = "::when::RULE_INIT".into();
    let reports = |cu: &CompilationUnit| {
        let mut ctx = crate::unit_p07::optimiser::pass_context::build_pass_context(
            cu,
            context.commands(),
            Some(tcl_dialect::DialectProfile::irules()),
        );
        run(&mut ctx, cu);
        ctx.optimisations
    };
    assert!(
        reports(&cu)
            .iter()
            .any(|candidate| candidate.code == DiagCode::O124)
    );
    let mut foreign = cu.ir_module.clone();
    foreign.irules_event_bodies.clear();
    cu.ir_module = foreign;
    assert_eq!(reports(&cu).len(), 0);
}

#[test]
fn non_irules_dialect_produces_nothing() {
    crate::install_surfaces();
    // Even with an unused user proc, a non-irules dialect
    // yields no O124 — gated.
    let source = "proc ::foo {} { set x 1 }\n";
    let ip = ip_with(&[("::foo", &[], false)]);
    assert_eq!(
        run_pass(
            source,
            Some(tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile()),
            ip.clone()
        )
        .len(),
        0
    );
    assert_eq!(
        run_pass(source, None, ip),
        [] as [tcl_compiler::optimiser::Optimisation; 0]
    );
}

#[test]
fn library_irule_produces_nothing() {
    crate::install_surfaces();
    // Only procs + RULE_INIT → library → skip.
    let source = "proc ::helper {} { set x 1 }\nwhen RULE_INIT { set static::y 0 }\n";
    let ip = ip_with(&[("::helper", &[], false), ("::when::RULE_INIT", &[], false)]);
    let opts = run_pass(source, Some(tcl_dialect::DialectProfile::irules()), ip);
    assert_eq!(
        opts.len(),
        0,
        "library iRule should not emit O124: {opts:?}"
    );
}

#[test]
fn reachable_proc_not_flagged() {
    crate::install_surfaces();
    let source = "proc ::helper {} { set x 1 }\nwhen HTTP_REQUEST { ::helper }\n";
    let ip = ip_with(&[
        ("::helper", &[], false),
        ("::when::HTTP_REQUEST", &["::helper"], false),
    ]);
    let opts = run_pass(source, Some(tcl_dialect::DialectProfile::irules()), ip);
    assert_eq!(
        opts.len(),
        0,
        "reachable proc should not be flagged: {opts:?}"
    );
}

#[test]
fn barrier_in_reachable_proc_suppresses_pass() {
    crate::install_surfaces();
    let source = "proc ::a {} { eval {set x 1} }\n\
                  proc ::b {} { set y 2 }\n\
                  when HTTP_REQUEST { ::a }\n";
    let ip = ip_with(&[
        ("::a", &[], true), // has_barrier
        ("::b", &[], false),
        ("::when::HTTP_REQUEST", &["::a"], false),
    ]);
    let opts = run_pass(source, Some(tcl_dialect::DialectProfile::irules()), ip);
    assert_eq!(
        opts.len(),
        0,
        "barrier in reachable proc should suppress all O124: {opts:?}",
    );
}

#[test]
fn unused_proc_reported_with_o124() {
    crate::install_surfaces();
    let source = "proc ::used {} { return 1 }\n\
                  proc ::dead {} { return 2 }\n\
                  when HTTP_REQUEST { ::used }\n";
    let ip = ip_with(&[
        ("::used", &[], false),
        ("::dead", &[], false),
        ("::when::HTTP_REQUEST", &["::used"], false),
    ]);
    let opts = run_pass(source, Some(tcl_dialect::DialectProfile::irules()), ip);
    assert_eq!(opts.len(), 1);
    let opt = &opts[0];
    assert_eq!(opt.code, DiagCode::O124);
    assert!(opt.message.contains("dead"));
    assert!(opt.replacement.contains("[O124] Unused proc"));
    assert!(opt.replacement.contains("# proc ::dead"));
}

/// The gate accepts the profile an *alias* spelling resolves to, not just
/// the canonical one.
///
/// This used to pass `DialectProfile::irules()` directly, which made it a
/// duplicate of `unused_proc_reported_with_o124` and left the alias path
/// its name promises unexercised (#2072). `find` is what a `#
/// tcl-dialect:` directive and a `--dialect` flag both go through, so
/// that is the door to knock on.
#[test]
fn irules_alias_dialect_accepted() {
    crate::install_surfaces();
    let source = "proc ::used {} { return 1 }\n\
                  proc ::dead {} { return 2 }\n\
                  when HTTP_REQUEST { ::used }\n";
    for alias in ["irules", "tcl-irule"] {
        let profile = tcl_dialect::DialectProfile::find(alias)
            .unwrap_or_else(|| panic!("`{alias}` resolves to a profile"));
        assert_eq!(
            profile.name,
            tcl_dialect::DialectProfile::irules().name,
            "`{alias}` canonicalises to the iRules profile"
        );
        let ip = ip_with(&[
            ("::used", &[], false),
            ("::dead", &[], false),
            ("::when::HTTP_REQUEST", &["::used"], false),
        ]);
        let opts = run_pass(source, Some(profile), ip);
        assert_eq!(opts.len(), 1, "`{alias}` reaches the iRules gate");
        assert_eq!(opts[0].code, DiagCode::O124);
    }
}

#[test]
fn unused_procs_reported_in_qualified_name_order() {
    crate::install_surfaces();
    let source = "proc ::beta {} { return 2 }\n\
                  proc ::alpha {} { return 1 }\n\
                  proc ::gamma {} { return 3 }\n\
                  when HTTP_REQUEST { set x 0 }\n";
    let ip = ip_with(&[
        ("::alpha", &[], false),
        ("::beta", &[], false),
        ("::gamma", &[], false),
        ("::when::HTTP_REQUEST", &[], false),
    ]);
    let opts = run_pass(source, Some(tcl_dialect::DialectProfile::irules()), ip);
    assert_eq!(opts.len(), 3);
    // Results are sorted by qualified name.
    let names: Vec<&str> = opts.iter().map(|o| o.message.as_str()).collect();
    assert!(names[0].contains("alpha"));
    assert!(names[1].contains("beta"));
    assert!(names[2].contains("gamma"));
}

// Sanity: per-proc summaries can carry non-empty parameter
// traits without affecting this pass (it only consults `calls`
// + `has_barrier`).
#[test]
fn param_traits_ignored_by_pass() {
    crate::install_surfaces();
    let issuer = tcl_compiler::command_binding::ir::Module::default().procedure_ids;
    let foo_id = issuer.allocate();
    let event_id = issuer.allocate();
    let mut ip = InterproceduralAnalysis::default();
    let mut s = summary_with_calls("::foo", &[], false);
    s.param_traits.insert(
        "x".into(),
        [tcl_compiler::interprocedural::ProcArgTrait::UsedInCondition]
            .into_iter()
            .collect(),
    );
    ip.procedures.insert(foo_id, s);
    // Force-use the HashMap import the outer module expects.
    let _scratch = HashMap::<&str, i32>::new();

    let source = "proc ::foo {x} { return $x }\nwhen HTTP_REQUEST { set x 0 }\n";
    ip.procedures.insert(
        event_id,
        summary_with_calls("::when::HTTP_REQUEST", &[], false),
    );
    let opts = run_pass(source, Some(tcl_dialect::DialectProfile::irules()), ip);
    assert_eq!(opts.len(), 1);
}
