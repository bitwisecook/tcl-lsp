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
use tcl_binding::command_binding::ir::*;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_binding::variable_bindings::FunctionSourceTokens;
use tcl_lexer::LexerConfig;
use tcl_lexer::SourceMap;
use tcl_source::words::Provenance;

#[test]
fn binding_sites_are_found_by_the_span_they_have_now() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let module = tcl_lowering::lowering::lower_to_ir_with_dialect(
        "set x 1\nset y 2",
        registry.facts(),
        LexerConfig::from_grammar(profile.grammar),
        Some(profile),
    );
    let mut sites = module
        .top_level
        .command_binding_sites
        .iter()
        .cloned()
        .collect::<tcl_binding::command_binding::ir::CommandBindingSiteTable>();
    let (first, second) = (sites[0].span, sites[1].span);
    assert_eq!(sites.at_span(first).count(), 1);

    let repeated = sites[0].clone();
    sites.push(repeated);
    assert_eq!(sites.at_span(first).count(), 2);

    sites[0].span = second;
    assert_eq!(sites.at_span(first).count(), 1);
    assert_eq!(sites.at_span(second).count(), 2);
    assert!(sites.at_span(second).next() == Some(&sites[0]));

    sites.clear();
    assert_eq!(sites.at_span(second).count(), 0);
}

#[test]
fn statement_carriers_require_unanimous_ownership_and_keep_synthetic_phases_distinct() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let module = tcl_lowering::lowering::lower_to_ir_with_dialect(
        "set x 1",
        registry.facts(),
        LexerConfig::from_grammar(profile.grammar),
        Some(profile),
    );
    let mut script = module.top_level;
    let original = script.statements[0].clone();
    assert!(original.tokens().is_none(), "typed store consumed its argv");
    let carrier = script
        .retained_source_tokens_for_statement(&script.statements[0])
        .expect("retained typed store carrier")
        .clone();
    assert!(
        script
            .retained_source_tokens_for_statement(&original)
            .is_none()
    );

    let mut function = tcl_binding::command_binding::cfg::Function::new("::top", "entry");
    function.command_binding_sites = script.command_binding_sites.iter().cloned().collect();
    function
        .blocks
        .get_mut(&function.entry)
        .unwrap()
        .statements
        .push(original.clone());
    assert_eq!(
        function.source_input_tokens_at(function.entry, 0),
        Some(&carrier)
    );

    let mut conflict = function.command_binding_sites[0].clone();
    conflict.source_tokens.as_mut().unwrap().argv_texts[0].replace_range(.., "other");
    function.command_binding_sites.push(conflict.clone());
    assert!(function.source_input_tokens_at(function.entry, 0).is_none());
    let mut sites = script
        .command_binding_sites
        .iter()
        .cloned()
        .collect::<Vec<_>>();
    sites.push(conflict);
    script.command_binding_sites = sites.into();
    assert!(
        script
            .retained_source_tokens_for_statement(&script.statements[0])
            .is_none()
    );

    let mut phase = carrier;
    phase.synthetic = Some(SyntheticMarker::EvaluatedArguments);
    let boundary = Statement::Barrier {
        span: original.span(),
        reason: "captured original argv".to_owned(),
        command: "set".to_owned(),
        canonical_command: None,
        args: vec!["x".to_owned(), "1".to_owned()],
        tokens: Some(phase.clone()),
    };
    function.blocks.get_mut(&function.entry).unwrap().statements[0] = boundary.clone();
    assert_eq!(
        function.source_input_tokens_at(function.entry, 0),
        Some(&phase)
    );
    script.statements[0] = boundary;
    assert!(
        script
            .retained_source_tokens_for_statement(&script.statements[0])
            .is_none()
    );
    assert!(function.source_input_tokens_at(function.entry, 1).is_none());
}

#[test]
fn structured_variable_references_preserve_original_syntax() {
    crate::install_surfaces();
    let source = r#"list $a "${a}" "$a" $a(k) ${a(k)} "$a($i)" "$a$a" {$a}"#;
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
        let config =
            LexerConfig::for_profile(Some(registry.profile().expect("actual native grammar")));
        let commands =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
        let tokens = CommandTokens::from_segmented(&SourceMap::new(source), config, &commands[0]);
        for (index, expected) in [
            (1, "$a"),
            (2, "${a}"),
            (3, "$a"),
            (4, "$a(k)"),
            (5, "${a(k)}"),
            (6, "$a($i)"),
        ] {
            let (spelling, site) = tokens.words()[index]
                .sole_variable_substitution()
                .expect("one original reference");
            assert_eq!(spelling, expected, "{dialect}, word {index}");
            assert_eq!(site.provenance, Provenance::Source);
            let start = site.span.start() as usize;
            assert!(source[start..].starts_with(spelling));
        }
        // Two lexical reads cannot acquire one read identity; a braced
        // data word supplies none, despite containing the same name.
        assert!(tokens.words()[7].sole_variable_substitution().is_none());
        assert!(tokens.words()[8].sole_variable_substitution().is_none());
        assert_eq!(tokens.argv_texts[1], "${a}");
        assert_eq!(tokens.words()[1].legacy_text(), "${a}");
        assert_eq!(
            tokens.words()[1].sole_variable_substitution().unwrap().0,
            "$a"
        );
    }
}

#[test]
fn original_logical_declaration_cards_cover_missing_namespace_without_publication() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let source = "proc ::missing::p {argument} {set ::written VALUE}";
    let module = tcl_lowering::lowering::lower_to_ir_with(
        tcl_lowering::lowering::Lowerer::with_config(context.commands().facts(), config)
            .with_resolved_analysis_input(input),
        source,
    );
    assert!(module.source_entry().native_entry.is_none());
    assert!(module.procedures.is_empty());
    let (id, _card) = module
        .facts
        .original_logical_declaration_body_units
        .iter()
        .next()
        .expect("actual readonly source card");
    let procedure = module.body_units.get(id).unwrap();
    assert_eq!(procedure.name, "::missing::p");
    assert_eq!(procedure.params, vec!["argument"]);
    assert!(procedure.publication.is_none());
    assert!(procedure.body.executed_source.is_none());
    assert!(procedure.body.facts.native_compilation_failure.is_none());
    assert!(
        procedure
            .body
            .namespace_context
            .as_deref()
            .unwrap()
            .native_context()
            .is_none()
    );
    assert!(
        module
            .original_source_procedure_bodies()
            .any(|(body, _)| body == id)
    );
    let retained = module.facts.retained_source_bindings.as_ref().unwrap();
    let bindings = retained
        .positioned_for_module(&module, context.commands().facts())
        .unwrap();
    assert_eq!(
        bindings.installed_procedure_body_units(),
        [] as [tcl_binding::command_binding::SourceInstalledProcedureBody; 0]
    );
    let mut stale = module.clone();
    stale
        .body_units
        .get_mut(id)
        .unwrap()
        .params
        .push("changed".to_owned());
    assert!(
        !stale
            .original_source_procedure_bodies()
            .any(|(body, _)| body == id)
    );
    let mut missing = module.clone();
    missing.source_metadata_input = None;
    assert!(
        !missing
            .original_source_procedure_bodies()
            .any(|(body, _)| body == id)
    );
}
