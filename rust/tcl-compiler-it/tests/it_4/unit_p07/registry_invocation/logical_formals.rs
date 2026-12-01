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

//! Moved from `tcl-compiler/src/registry_invocation/logical_formals.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
// p07-parent-use
use tcl_compiler::analyser::types::AnalysisResult; // p07-parent-use
// p07-parent-use
use std::sync::Arc; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_lexer::SourceImage; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::registry_invocation::logical_formals::*;

fn analyse(source: &str) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

#[test]
fn logical_unicode_formals_retain_literal_fields_and_original_scalar_reads() {
    crate::install_surfaces();
    // naming.minifier.logical-formal-binding-alpha
    // docs/design/analysis/name-resolution-proofs/logical-formal-binding-alpha.md
    let source = "proc identité {naïve {東京 défaut} {é😀 fixed}} {list ${naïve} ${東京} \"${é😀}/${naïve}\"; return ${東京}}\n";
    let analysis = analyse(source);
    let records = original_logical_procedure_bindings(source, &analysis).unwrap();
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert!(record.matches_source(source, analysis.resolved_input.as_ref().unwrap()));
    assert!(record.alpha_binding_lookup_closed());
    assert_eq!(
        record
            .formals()
            .iter()
            .map(OriginalLogicalFormalBinding::name)
            .collect::<Vec<_>>(),
        ["naïve", "東京", "é😀"]
    );
    assert_eq!(
        record
            .formals()
            .iter()
            .map(|formal| formal.references().len())
            .collect::<Vec<_>>(),
        [2, 2, 1]
    );
    for formal in record.formals() {
        assert_eq!(
            source.get(formal.declaration_span().as_range()),
            Some(formal.name())
        );
        assert_eq!(
            record.formal_at(formal.declaration_span().start()),
            Some(formal)
        );
        for reference in formal.references() {
            assert_eq!(
                source.get(reference.name_span().as_range()),
                Some(formal.name())
            );
            assert_eq!(
                reference.original_word().image(),
                &SourceImage::document(source)
            );
            assert_eq!(
                record.formal_at(reference.name_span().start()),
                Some(formal)
            );
        }
    }
    assert!(source.contains("{東京 défaut}"));
}

#[test]
fn logical_unicode_formals_refuse_cooked_units_and_withdrawn_source_owners() {
    crate::install_surfaces();
    // naming.minifier.logical-formal-binding-alpha
    // docs/design/analysis/name-resolution-proofs/logical-formal-binding-alpha.md
    for source in [
        r#"proc p "\u00e9" {return ${é}}"#,
        r#"proc p "\uD800" {return ${�}}"#,
        r"proc p {é é} {return ${é}}",
        "proc p {é\0} {return ${é}}",
    ] {
        let analysis = analyse(source);
        assert!(
            original_logical_procedure_bindings(source, &analysis)
                .unwrap()
                .is_empty(),
            "{source:?}"
        );
    }
    let source = "proc p {é} {return ${é}}";
    let mut analysis = analyse(source);
    assert_eq!(
        original_logical_procedure_bindings(source, &analysis)
            .unwrap()
            .len(),
        1
    );
    assert!(
        original_logical_procedure_bindings("proc p {é} {return ${other}}", &analysis).is_none()
    );
    let input = analysis.resolved_input.as_ref().unwrap().clone();
    let mut config = input.lexer_config();
    config.strict_quoting = !config.strict_quoting;
    analysis.resolved_input = Some(ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        input.context_registry(),
        config,
    ));
    assert!(original_logical_procedure_bindings(source, &analysis).is_none());
    let context = input.context_registry();
    analysis.resolved_input = Some(ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        Arc::new(context.with_command_store(context.commands().snapshot().shared_registry())),
        input.lexer_config(),
    ));
    assert!(original_logical_procedure_bindings(source, &analysis).is_none());
    analysis.resolved_input = None;
    assert!(original_logical_procedure_bindings(source, &analysis).is_none());
}

#[test]
fn logical_formal_alpha_closure_keeps_observers_aliases_and_unknowns_outside() {
    crate::install_surfaces();
    // naming.minifier.logical-formal-binding-alpha
    // docs/design/analysis/name-resolution-proofs/logical-formal-binding-alpha.md
    for body in [
        "mystery $longleft",
        "info locals; return $longleft",
        "global longleft; return $longleft",
        "upvar 1 external longleft; return $longleft",
        "trace add variable longleft read hook; return $longleft",
        "set longleft changed; return $longleft",
        "return $longleft(index)",
        "return [list $longleft]",
        "if {$longleft} {return $longright}",
    ] {
        let source = format!("proc p {{longleft longright}} {{{body}}}");
        let analysis = analyse(&source);
        let records = original_logical_procedure_bindings(&source, &analysis).unwrap();
        assert_eq!(records.len(), 1, "{body}");
        assert!(!records[0].alpha_binding_lookup_closed(), "{body}");
    }
    let source = "proc p {longleft longright} {mystery $longleft; return $longleft}";
    let records = original_logical_procedure_bindings(source, &analyse(source)).unwrap();
    assert_eq!(records[0].formals()[0].references().len(), 1);
    assert_eq!(
        source.get(
            records[0].formals()[0].references()[0]
                .name_span()
                .as_range()
        ),
        Some("longleft")
    );
    let source = "proc p {longleft longright} {global longleft; return $longleft}";
    let records = original_logical_procedure_bindings(source, &analyse(source)).unwrap();
    assert_eq!(records[0].formals()[0].references(), []);
    let source = "mystery; proc p {longleft longright} {return $longleft}";
    assert!(
        !original_logical_procedure_bindings(source, &analyse(source)).unwrap()[0]
            .alpha_binding_lookup_closed()
    );
    let source = "proc p {longleft longleft} {return $longleft}";
    assert_eq!(
        original_logical_procedure_bindings(source, &analyse(source)).unwrap(),
        [] as [tcl_compiler::registry_invocation::logical_formals::OriginalLogicalProcedureBindings;
            0]
    );
    let source = r#"proc p {longleft} "return\u0020$longleft""#;
    assert_eq!(
        original_logical_procedure_bindings(source, &analyse(source)).unwrap(),
        [] as [tcl_compiler::registry_invocation::logical_formals::OriginalLogicalProcedureBindings;
            0]
    );
}

#[test]
fn logical_formal_inventory_keeps_variadic_and_native_domains_separate() {
    crate::install_surfaces();
    // naming.minifier.logical-formal-binding-alpha
    // docs/design/analysis/name-resolution-proofs/logical-formal-binding-alpha.md
    let source = "proc p {longleft args} {return $longleft}";
    let records = original_logical_procedure_bindings(source, &analyse(source)).unwrap();
    assert_eq!(
        records[0]
            .formals()
            .iter()
            .map(OriginalLogicalFormalBinding::name)
            .collect::<Vec<_>>(),
        ["longleft"]
    );
    for environment in ["tcl8.4", "tcl8.6", "tcl9.1", "jim", "f5-irules"] {
        let owner = tcl_registry::model::ingress::resolve_environment(environment);
        let input = ResolvedAnalysisInput::new(
            owner.analyser_profile(),
            owner.unit_profile(),
            owner.default_context_registry(),
            tcl_lexer::LexerConfig::for_file_grammar(owner.analyser_profile().grammar),
        );
        let analysis = tcl_compiler::analyser::Analyser::new()
            .with_resolved_input(input)
            .analyse(source, environment);
        assert!(
            original_logical_procedure_bindings(source, &analysis).is_none(),
            "{environment}"
        );
    }
}

#[test]
fn logical_formal_bindings_retain_general_fields_and_original_reads() {
    crate::install_surfaces();
    // naming.minifier.logical-formal-binding-alpha
    // docs/design/analysis/name-resolution-proofs/logical-formal-binding-alpha.md
    let source = "proc p {longleft {longright fixed}} {list $longleft ${longright} $longleft; return \"$longright/$longleft\"}\n";
    let analysis = analyse(source);
    let records = original_logical_procedure_bindings(source, &analysis).unwrap();
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert!(record.matches_source(source, analysis.resolved_input.as_ref().unwrap()));
    assert!(record.alpha_binding_lookup_closed());
    assert_eq!(
        record
            .formals()
            .iter()
            .map(OriginalLogicalFormalBinding::name)
            .collect::<Vec<_>>(),
        ["longleft", "longright"]
    );
    assert_eq!(record.formals()[0].references().len(), 3);
    assert_eq!(record.formals()[1].references().len(), 2);
    for formal in record.formals() {
        assert_eq!(
            source.get(formal.declaration_span().as_range()),
            Some(formal.name())
        );
        for reference in formal.references() {
            assert_eq!(
                source.get(reference.name_span().as_range()),
                Some(formal.name())
            );
            assert_eq!(
                record.formal_at(reference.name_span().start()),
                Some(formal)
            );
        }
    }
    let changed = format!("{source}# different source\n");
    assert!(original_logical_procedure_bindings(&changed, &analysis).is_none());
    let input = analysis.resolved_input.as_ref().unwrap();
    let foreign = ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        Arc::new(
            input.context_registry().with_command_store(
                input
                    .context_registry()
                    .commands()
                    .snapshot()
                    .shared_registry(),
            ),
        ),
        input.lexer_config(),
    );
    assert!(!record.matches_source(source, &foreign));
}
