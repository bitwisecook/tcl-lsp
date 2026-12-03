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

//! Moved from `tcl-compiler/src/connection_scope.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashMap;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::compilation_unit::FunctionUnit;
use tcl_compiler::connection_scope::*;
use tcl_compiler::interprocedural::test_body_identity::fixture_id_if_present;
use tcl_registry::CommandRegistry;

fn cu(source: &str) -> CompilationUnit {
    // `when` is registry-resolved.  This
    // module's tests all lower iRule code (`when
    // CLIENT_ACCEPTED { ... }`), so the test registry must
    // load iRules to make `when` resolve to `LoweringHookId
    // ::When`.  Without the load, `when` would fall through
    // to `lower_default` and no `::when::*` procedures would
    // be registered for the connection-scope builder to walk.
    let registry =
        CommandRegistry::build_default().project_for_profile(tcl_dialect::DialectProfile::irules());
    CompilationUnit::build_for(source, registry.facts(), false)
}

fn fixture_id(
    module: &tcl_compiler::command_binding::ir::Module,
    label: &str,
) -> tcl_compiler::command_binding::ir::ProcedureId {
    let ids = module
        .procedures
        .iter()
        .filter(|(_, procedure)| procedure.qualified_name == label)
        .map(|(id, _)| *id)
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 1, "fixture must retain exactly one {label}");
    ids[0]
}

fn when_procs(
    cu: &CompilationUnit,
) -> HashMap<tcl_compiler::command_binding::ir::ProcedureId, FunctionUnit> {
    cu.procedures
        .iter()
        .filter(|(_, unit)| unit.irules_event_body.is_some())
        .map(|(id, fu)| (*id, fu.clone()))
        .collect()
}

fn supplied_unit(
    source: &str,
    profile: &'static tcl_dialect::DialectProfile,
    context: &std::sync::Arc<tcl_registry::model::ContextRegistry>,
    native: bool,
) -> (CompilationUnit, Option<tcl_vm::Vm>) {
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(context),
        config,
    );
    let (owner, entry) = if native {
        let (owner, entry) =
            crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
        (
            Some(owner),
            Some(tcl_compiler::command_binding::SourceAnalysisEntry {
                native_entry: Some(std::sync::Arc::new(entry)),
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(
                ),
                ..Default::default()
            }),
        )
    } else {
        (None, None)
    };
    let unit = CompilationUnit::build_with_analysis_input(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: context.commands().facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        entry.as_ref(),
        &input,
    );
    (unit, owner)
}

#[test]
fn original_event_bodies_with_equal_reporting_labels_remain_independent() {
    crate::install_surfaces();
    let environment = tcl_registry::model::ingress::resolve_environment("f5-irules");
    let context = environment.default_context_registry();
    let (unit, _owner) = supplied_unit(
        "when HTTP_REQUEST {set first 1}\nwhen HTTP_REQUEST {set second 2}",
        environment.unit_profile(),
        &context,
        false,
    );
    let mut handlers = when_procs(&unit);
    assert_eq!(handlers.len(), 2);
    for function in handlers.values_mut() {
        function.name = "equal display label".to_owned();
    }
    let scope = build_connection_scope_with_registry(
        &handlers,
        context.commands().facts(),
        &unit.ir_module,
    );
    assert_eq!(scope.handlers.len(), 2);
    for id in handlers.keys() {
        assert!(scope.handlers.contains_key(id));
    }
    assert_eq!(scope.summaries.len(), 1);
    assert!(scope.summaries.contains_key("HTTP_REQUEST"));
    let foreign =
        tcl_compiler::lowering::lower_to_ir("proc other {} {}", context.commands().facts());
    let foreign_id = *foreign.procedures.keys().next().unwrap();
    let mut moved = handlers.clone();
    let actual_id = *moved.keys().next().unwrap();
    let mut function = moved.remove(&actual_id).unwrap();
    function.body_id = Some(foreign_id);
    moved.insert(foreign_id, function);
    let rejected =
        build_connection_scope_with_registry(&moved, context.commands().facts(), &unit.ir_module);
    assert_eq!(rejected.handlers.len(), 1);
    assert!(!rejected.handlers.contains_key(&foreign_id));
    assert!(!rejected.handlers.contains_key(&actual_id));
}

#[test]
fn build_connection_scope_empty_when_no_when_procs() {
    crate::install_surfaces();
    let cu = cu("proc foo {} {}");
    let cs = build_connection_scope(&cu);
    assert!(cs.summaries.is_empty());
    assert!(cs.cross_event_defs.is_empty());
    assert!(cs.cross_event_imports.is_empty());
    assert!(cs.racy_static_defs.is_empty());
}

#[test]
fn build_connection_scope_flags_racy_static() {
    crate::install_surfaces();
    // ``static::counter`` written in HTTP_REQUEST and read
    // in HTTP_RESPONSE — both per-request events; the
    // cross-event flow is racy.
    let source = "
        when HTTP_REQUEST { incr static::counter }
        when HTTP_RESPONSE { log local0. \"$static::counter\" }
    ";
    let cu = cu(source);
    let cs = build_connection_scope(&cu);
    assert!(cs.racy_static_defs.contains("::static::counter"));
}

#[test]
fn build_connection_scope_skips_rule_init_static() {
    crate::install_surfaces();
    // ``static::`` written in RULE_INIT is **not** racy —
    // RULE_INIT runs once at iRule load.
    let source = "
        when RULE_INIT { set static::config 1 }
        when HTTP_REQUEST { log local0. \"$static::config\" }
    ";
    let cu = cu(source);
    let cs = build_connection_scope(&cu);
    assert!(!cs.racy_static_defs.contains("::static::config"));
}

#[test]
fn build_connection_scope_reads_unset_through_its_canonical_name() {
    crate::install_surfaces();
    // Lowering stamps the resolved `::unset` on the statement, so a
    // surface-only `command == "unset"` test misses the globally
    // qualified spelling and mistakes the unset for a live def.
    let unsets_for = |source: &str| {
        let cu = cu(source);
        build_connection_scope(&cu)
            .summaries
            .get("HTTP_REQUEST")
            .expect("HTTP_REQUEST summary")
            .unsets
            .clone()
    };
    let bare = unsets_for("when HTTP_REQUEST { set static::c 1\nunset static::c }");
    let qualified = unsets_for("when HTTP_REQUEST { set static::c 1\n::unset static::c }");
    assert!(
        bare.contains("::static::c"),
        "bare spelling records the unset"
    );
    assert_eq!(bare, qualified, "both spellings are the same command");
}

#[test]
fn build_connection_scope_merges_duplicate_events() {
    crate::install_surfaces();
    // Two ``when CLIENT_ACCEPTED`` blocks — their summaries
    // are merged.
    let source = "
        when CLIENT_ACCEPTED { set a 1 }
        when CLIENT_ACCEPTED { set b 2 }
        when HTTP_REQUEST { log local0. \"$a $b\" }
    ";
    let cu = cu(source);
    let cs = build_connection_scope(&cu);
    let s = cs
        .summaries
        .get("CLIENT_ACCEPTED")
        .expect("CLIENT_ACCEPTED summary");
    assert!(
        s.cell_defs.contains_key(&EventCell::Connection("a".into()))
            && s.cell_defs.contains_key(&EventCell::Connection("b".into())),
        "{s:?}"
    );
}
#[test]
fn initialisation_globals_do_not_define_connection_locals() {
    crate::install_surfaces();
    let unit = cu("when RULE_INIT {set config 1}\nwhen HTTP_REQUEST {log local0. $config}");
    let scope = build_connection_scope(&unit);
    assert!(!scope.cross_event_imports.contains("config"));
    assert!(
        scope.summaries["RULE_INIT"]
            .cell_defs
            .contains_key(&EventCell::Namespace("::config".into()),)
    );
}

#[test]
fn absolute_and_relative_static_spellings_share_the_worker_cell() {
    crate::install_surfaces();
    let unit = cu(
        "when RULE_INIT {set static::app_flag 1}\nwhen HTTP_REQUEST {log local0. $::static::app_flag}",
    );
    let scope = build_connection_scope(&unit);
    assert!(scope.cross_event_defs.contains("::static::app_flag"));
    assert!(scope.cross_event_imports.contains("::static::app_flag"));
}

#[test]
fn conditional_assignment_is_a_may_definition() {
    crate::install_surfaces();
    let unit = cu(
        "when CLIENT_ACCEPTED {if {[IP::client_addr] eq {x}} {set flag 1}}\nwhen HTTP_REQUEST {log local0. $flag}",
    );
    let scope = build_connection_scope(&unit);
    let summary = &scope.summaries["CLIENT_ACCEPTED"];
    assert!(
        summary
            .cell_defs
            .contains_key(&EventCell::Connection("flag".into()))
    );
    assert!(
        !summary
            .must_defs
            .contains(&EventCell::Connection("flag".into()))
    );
}

#[test]
fn literal_info_exists_text_is_not_a_cross_event_read() {
    crate::install_surfaces();
    let unit = cu(
        "when CLIENT_ACCEPTED {set value 1}\nwhen HTTP_REQUEST {log local0. {info exists value}}",
    );
    let scope = build_connection_scope(&unit);
    assert!(!scope.cross_event_defs.contains("value"));
}

#[test]
fn unknown_connection_subject_preserves_possible_switch_body_definitions() {
    crate::install_surfaces();
    let sources = [
        "when CLIENT_ACCEPTED {switch $mode {loud {set debug 1} default {set debug 0}}}\nwhen HTTP_REQUEST {if {$debug} {log local0. hi}}",
        "when CLIENT_ACCEPTED { switch $mode { loud { set debug 1 } default { set debug 0 } } }\nwhen HTTP_REQUEST { if {$debug} { log local0. hi } }",
    ];
    for source in sources {
        let unit = cu(source);
        let scope = build_connection_scope(&unit);
        let debug = EventCell::Connection("debug".into());
        assert!(
            scope.summaries["CLIENT_ACCEPTED"]
                .cell_defs
                .contains_key(&debug),
            "scope: {scope:?}"
        );
        assert!(
            !scope.summaries["CLIENT_ACCEPTED"]
                .must_defs
                .contains(&debug)
        );
    }
}

#[test]
// Implementation contract: naming.variable.registry-event-frame-identity
// docs/design/analysis/name-resolution-proofs/variable-registry-event-frame-identity.md
fn original_event_frames_require_the_selected_body_and_not_function_labels() {
    crate::install_surfaces();
    let registry =
        CommandRegistry::build_default().project_for_profile(tcl_dialect::DialectProfile::irules());
    let source = "when HTTP_REQUEST {set local 1}";
    let unit = CompilationUnit::build_for(source, registry.facts(), false);
    let event = fixture_id_if_present(&unit.procedures, "::when::HTTP_REQUEST")
        .and_then(|id| unit.procedures.get(&id))
        .unwrap();
    let body = event
        .irules_event_body
        .as_ref()
        .expect("selected original event body");
    assert_eq!(body.event(), "HTTP_REQUEST");
    assert!(body.matches_source(
        &tcl_lexer::SourceImage::document(source),
        unit.ir_module.lexer_config
    ));
    assert!(!body.matches_source(
        &tcl_lexer::SourceImage::document(&format!("{source}# changed")),
        unit.ir_module.lexer_config
    ));
    let mut changed_config = unit.ir_module.lexer_config;
    changed_config.strict_quoting = !changed_config.strict_quoting;
    assert!(!body.matches_source(&tcl_lexer::SourceImage::document(source), changed_config));
    let points = event
        .ssa
        .point_contexts
        .as_ref()
        .expect("actual event point contexts");
    let (&first, _) = event
        .cfg
        .blocks
        .iter()
        .find(|(_, block)| !block.statements.is_empty())
        .unwrap();
    let actual_entry = points.context_before(first, 0).unwrap();
    assert_eq!(
        actual_entry.frame_kind,
        tcl_compiler::var_resolve::VariableFrameKind::Local
    );
    assert_eq!(
        actual_entry.hosted_execution_context,
        Some(tcl_registry::f5::BigIpExecutionContext::TmmIRule)
    );
    assert_eq!(actual_entry.execution, None);
    let mut renamed = event.clone();
    renamed.name = "report label unrelated to event".to_owned();
    let id = fixture_id(&unit.ir_module, "::when::HTTP_REQUEST");
    let handlers = HashMap::from([(id, renamed)]);
    let scope = build_connection_scope_with_registry(&handlers, registry.facts(), &unit.ir_module);
    assert!(scope.summaries.contains_key("HTTP_REQUEST"));
    assert!(
        !scope
            .summaries
            .contains_key("report label unrelated to event")
    );
    let mut unowned = event.clone();
    unowned.irules_event_body = None;
    let scope = build_connection_scope_with_registry(
        &HashMap::from([(id, unowned)]),
        registry.facts(),
        &unit.ir_module,
    );
    assert!(
        scope.summaries.is_empty(),
        "a display label cannot manufacture event policy"
    );
}

#[test]
fn build_connection_scope_records_defs_and_uses() {
    crate::install_surfaces();
    // Two when blocks: CLIENT_ACCEPTED writes ``ip``,
    // HTTP_REQUEST reads ``ip``.  Cross-event flow is
    // valid (CLIENT_ACCEPTED fires before HTTP_REQUEST).
    let source = "
        when CLIENT_ACCEPTED { set ip [IP::client_addr] }
        when HTTP_REQUEST { log local0. \"$ip\" }
    ";
    let cu = cu(source);
    let cs = build_connection_scope(&cu);
    // Each handler keeps its own captured SSA proof key, while the
    // lifecycle joins their common physical connection cell.
    let _cell = EventCell::Connection("ip".into());
    assert!(cs.cross_event_defs.contains("ip"));
    assert!(cs.cross_event_imports.contains("ip"));
    assert!(cs.source_names().contains("ip"));
    assert!(
        cs.cross_event_defs
            .iter()
            .all(|name| !name.starts_with("@frame:"))
    );
    // No static:: var ⇒ no racy_static_defs.
    assert!(cs.racy_static_defs.is_empty());
}
