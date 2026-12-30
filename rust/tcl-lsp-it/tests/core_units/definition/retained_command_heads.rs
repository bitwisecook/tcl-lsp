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

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_ide_model::positions::LspRange;
use tcl_ide_names::call_resolution::command_head_and_namespace_at;
use tcl_ide_nav::definition::definition;
use tcl_lexer::LineIndex;

fn logical_procedure_navigation_analysis(source: &str) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

#[test]
fn logical_autoload_head_uses_the_retained_source_namespace_and_refuses_stale_heads() {
    crate::install_surfaces();
    let source = "namespace eval ::scope {proc p {} {}; p 1}";
    let analysis = logical_procedure_navigation_analysis(source);
    assert!(analysis.allows_retained_logical_declaration_advice());
    let cursor = source.rfind("p 1").unwrap();
    assert_eq!(
        command_head_and_namespace_at(source, &analysis, 0, u32::try_from(cursor).unwrap(),),
        Some(("p".to_owned(), "::scope".to_owned()))
    );
    assert!(
        command_head_and_namespace_at(
            &format!("{source} "),
            &analysis,
            0,
            u32::try_from(cursor).unwrap(),
        )
        .is_none()
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(
        command_head_and_namespace_at(source, &missing, 0, u32::try_from(cursor).unwrap(),)
            .is_none()
    );

    let computed = "namespace eval ::scope {set head p; $head}";
    let computed_analysis = logical_procedure_navigation_analysis(computed);
    let computed_cursor = computed.rfind("$head").unwrap() + 1;
    assert!(
        command_head_and_namespace_at(
            computed,
            &computed_analysis,
            0,
            u32::try_from(computed_cursor).unwrap(),
        )
        .is_none()
    );
}

#[test]
fn retained_loaded_indirect_definition_does_not_use_a_local_qname_decoy() {
    use std::sync::Arc;
    use tcl_binding::command_binding::SourceAnalysisEntry;
    use tcl_model::input::TrustedSourceModuleLoader;
    use tcl_names::origin::SourceOriginKind;
    crate::install_surfaces();
    let source = "proc greet {} { return local }\nsource provider.tcl\nset cmd greet\n$cmd\n";
    let entry = Arc::new(SourceAnalysisEntry {
        trusted_source_modules: vec![TrustedSourceModuleLoader::new(
            tcl_dialect::model::Family::Tcl,
            "provider.tcl".to_owned(),
            None,
            "loaded-provider".to_owned(),
            &Arc::from("proc greet {} {return loaded}"),
        )],
        invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(
            tcl_dialect::TclVersion::V8_6,
        )),
        native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
            mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
            ..Default::default()
        },
        ..Default::default()
    });
    let analysis = Analyser::new()
        .with_source_analysis_entry(entry)
        .analyse(source, "tcl8.6")
        .clone();
    let invocation = analysis
        .command_invocations
        .iter()
        .find(|invocation| invocation.indirect)
        .expect("positioned indirect call");
    let offset = invocation.range.start();
    let receipt = invocation
        .resolved_definition
        .as_ref()
        .expect("actual loaded definition receipt");
    assert!(matches!(
        receipt.allocation().site.source.kind(),
        SourceOriginKind::Loaded { .. }
    ));
    let reference = invocation
        .resolved_command_reference
        .as_ref()
        .expect("full actual loaded reference");
    assert_eq!(reference.definition(), Some(receipt));
    if let Some(linked) = reference.linked_definition() {
        assert!(
            matches!(
                linked.allocation().site.source.kind(),
                SourceOriginKind::Loaded { .. }
            ),
            "linked current definition must retain its foreign implementation: {linked:?}"
        );
    }
    let pos = LineIndex::new(source).position_at_utf16(offset, source);
    // The word reads `cmd`, so its assignment answers, and never the local
    // procedure of the loaded one's name.
    let assigned = LineIndex::new(source).position_at_utf16(
        u32::try_from(source.find("cmd greet").unwrap()).unwrap(),
        source,
    );
    let found = definition(source, pos.line, pos.character.get(), &analysis);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].start_line, found[0].start_character),
        (assigned.line, assigned.character.get())
    );
}

#[test]
fn indirect_alias_wrapper_does_not_borrow_a_displaced_class_definition() {
    crate::install_surfaces();
    let source = "oo::class create C {}\nrename C savedClass\ninterp alias {} C {} list ALIAS\nset ns ::\n${ns}C\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
    let invocation = analysis
        .command_invocations
        .iter()
        .find(|invocation| invocation.indirect)
        .expect("retained indirect alias lookup");
    let reference = invocation
        .resolved_command_reference
        .as_ref()
        .unwrap_or_else(|| {
            panic!(
                "actual alias slot reference: {:?}",
                analysis
                    .command_invocations
                    .iter()
                    .map(|call| (
                        call.range,
                        call.name.as_str(),
                        call.resolved_qualified_name.as_deref(),
                        call.resolved_command_reference
                            .as_ref()
                            .and_then(tcl_binding::command_binding::SourceCommandReference::slot),
                    ))
                    .collect::<Vec<_>>()
            )
        });
    assert!(reference.definition().is_none());
    assert!(reference.linked_definition().is_none());
    assert!(matches!(
        reference.binding(),
        tcl_binding::command_binding::SourceCommandReferenceBinding::Direct {
            kind: tcl_names::command::BindingKind::Alias,
            ..
        }
    ));
    assert!(invocation.resolved_definition.is_none());
    assert!(!invocation.resolved_user_definition);
    assert_eq!(definition(source, 4, 5, &analysis), [] as [LspRange; 0]);
}
