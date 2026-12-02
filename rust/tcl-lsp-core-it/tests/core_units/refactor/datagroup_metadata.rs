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

use tcl_lexer::LineIndex;
use tcl_lsp_core::refactor::extract_to_datagroup_with_analysis;
use tcl_registry::CommandRegistry;

fn authored_output_registry() -> std::sync::Arc<CommandRegistry> {
    // An independently authored source surface, not an F5 execution model.
    const OUTPUTS: &[tcl_registry::SubCommand] = &[
        tcl_registry::SubCommand {
            name: "match",
            arity: tcl_registry::Arity::exact(3),
            ..tcl_registry::SubCommand::DEFAULT
        },
        tcl_registry::SubCommand {
            name: "lookup",
            arity: tcl_registry::Arity::exact(2),
            ..tcl_registry::SubCommand::DEFAULT
        },
    ];
    let mut registry = CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "class",
        surface: Some(tcl_dialect::model::SpecSurface::TCL90_PLUS),
        subcommands: OUTPUTS,
        ..tcl_registry::CommandSpec::DEFAULT
    });
    std::sync::Arc::new(registry)
}

#[test]
fn supplied_datagroup_advice_keeps_actual_output_availability_and_arm_horizons() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let source = "if {$x eq \"one\"} {set answer FIRST} elseif {$x eq \"two\"} {set answer SECOND}";
    let registry = authored_output_registry();
    let analysis = super::logical_analysis(source, "tcl9.0", registry.clone());
    let index = LineIndex::new(source);
    let action = extract_to_datagroup_with_analysis(source, 0, "answers", &analysis, &index)
        .expect("current authored output metadata and genuine original arm operations");
    assert_eq!(
        action.try_apply(source).unwrap(),
        "set answer [class lookup $x answers]"
    );
    assert_eq!(action.data_group.as_ref().unwrap().records.len(), 2);
    let older = super::logical_analysis(source, "tcl8.4", registry.clone());
    assert!(extract_to_datagroup_with_analysis(source, 0, "answers", &older, &index).is_none());
    for prefix in ["proc set args {}; ", "proc class args {}; "] {
        let replaced = format!("{prefix}{source}");
        let analysis = super::logical_analysis(&replaced, "tcl9.0", registry.clone());
        let cursor = u32::try_from(prefix.len()).unwrap();
        assert!(
            extract_to_datagroup_with_analysis(
                &replaced,
                cursor,
                "answers",
                &analysis,
                &LineIndex::new(&replaced)
            )
            .is_none(),
            "{prefix}"
        );
    }
}

#[test]
fn supplied_datagroup_advice_keeps_written_clauses_and_current_document_owner() {
    crate::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    let tail = "choose {$x eq \"one\"} {puts SAME} elseif {$x eq \"two\"} {puts SAME}";
    let source = format!("interp alias {{}} choose {{}} if\n{tail}");
    let registry = authored_output_registry();
    let analysis = super::logical_analysis(&source, "tcl9.0", registry.clone());
    let cursor = u32::try_from(source.rfind("choose").unwrap()).unwrap();
    let index = LineIndex::new(&source);
    assert!(
        extract_to_datagroup_with_analysis(&source, cursor, "answers", &analysis, &index).is_some()
    );
    let captured = "interp alias {} choose {} if {$x eq \"one\"}\nchoose {puts SAME} elseif {$x eq \"two\"} {puts SAME}";
    let captured_analysis = super::logical_analysis(captured, "tcl9.0", registry);
    assert!(
        extract_to_datagroup_with_analysis(
            captured,
            u32::try_from(captured.rfind("choose").unwrap()).unwrap(),
            "answers",
            &captured_analysis,
            &LineIndex::new(captured)
        )
        .is_none()
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    let mut stale = analysis.clone();
    stale.body_lexer_config.as_mut().unwrap().strict_quoting =
        !analysis.body_lexer_config.unwrap().strict_quoting;
    let mut foreign = analysis.clone();
    let input = analysis.resolved_input.as_ref().unwrap();
    foreign.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        tcl_registry::model::resolve_environment("tcl9.0").default_context_registry(),
        input.lexer_config(),
    ));
    for unavailable in [missing, stale, foreign] {
        assert!(
            extract_to_datagroup_with_analysis(&source, cursor, "answers", &unavailable, &index)
                .is_none()
        );
    }
    assert!(
        extract_to_datagroup_with_analysis("# stale", cursor, "answers", &analysis, &index)
            .is_none()
    );
}

#[test]
fn supplied_datagroup_alias_does_not_restore_a_removed_output_handler() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let source = "rename if saved_if\ninterp alias {} choose {} saved_if\nchoose {$x eq \"one\"} {puts SAME} elseif {$x eq \"two\"} {puts SAME}";
    let registry = authored_output_registry();
    let analysis = super::logical_analysis(source, "tcl9.0", registry);
    let cursor = u32::try_from(source.rfind("choose").unwrap()).unwrap();
    assert!(
        extract_to_datagroup_with_analysis(
            source,
            cursor,
            "answers",
            &analysis,
            &LineIndex::new(source)
        )
        .is_none()
    );
    for dialect in ["tcl9.0", "f5-irules"] {
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, dialect);
        assert!(!analysis.allows_retained_logical_declaration_advice());
        assert!(
            extract_to_datagroup_with_analysis(
                source,
                cursor,
                "answers",
                &analysis,
                &LineIndex::new(source)
            )
            .is_none()
        );
    }
}
