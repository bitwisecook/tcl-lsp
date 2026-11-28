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

use crate::interprocedural::test_body_identity::fixture_id_if_present;

#[test]
fn first_tail_command_matches_the_whole_tail_segmentation() {
    let long = "x".repeat(300);
    let sources = [
        format!("set a 1\nset b 2; set c 3\n# note\nputs $a\n{long}\n"),
        format!("proc p {{}} {{\n    set x 1\n    set y {{{long}}}\n}}\np\nset z 2\n"),
        format!("namespace eval :: {{source child.tcl}}; set q {{{long}\n}}\nset r 1\n"),
        format!("set s \"café {long}\"\nset t [list a \\\n b]\nset u 1\n"),
        format!("set v {{unclosed {long}\nset w 1\n"),
    ];
    let config = tcl_lexer::LexerConfig::for_dialect("tcl8.6").nested();
    for source in &sources {
        for (offset, _) in source.char_indices() {
            let tail = &source[offset..];
            let offset = u32::try_from(offset).unwrap();
            assert_eq!(
                super::first_tail_command(tail, offset, config),
                tcl_source::segment::segment_commands_with_offset_and_config(tail, offset, config)
                    .into_iter()
                    .next(),
                "{offset}"
            );
        }
    }
}

use super::*;

fn original_selector_analysis(source: &str) -> crate::analyser::AnalysisResult {
    let environment = tcl_registry::model::ingress::resolve_environment("tcl8.6");
    let profile = environment.analyser_profile();
    let input = crate::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        environment.default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    crate::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

#[test]
fn logical_source_words_keep_complete_receiver_catalogue_vectors_and_current_inputs() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../experiments/name-handling/patterns/composed-callback-prefix/probes/positive.tcl"
    ));
    let mut analysis = crate::analyser::Analyser::new().analyse(source, "tcl");
    let offset = u32::try_from(source.find("after idle $cb").unwrap()).unwrap();
    assert!(
        analysis
            .retained_command_realm()
            .unwrap()
            .invocation_at_source("", offset)
            .original_recorded_command()
            .is_none(),
        "the source catalogue must supply this complete vector"
    );
    let words = original_logical_source_words_at(source, &analysis, offset)
        .expect("complete original Logical receiver source vector");
    assert_eq!(
        words
            .iter()
            .map(|word| word.try_text().unwrap())
            .collect::<Vec<_>>(),
        ["after", "idle", "$cb"]
    );
    let input = analysis.resolved_input.as_ref().unwrap().clone();
    assert!(words.iter().all(
        |word| word.image() == &tcl_lexer::SourceImage::document(source)
            && word.config() == input.lexer_config()
    ));
    assert!(original_logical_source_words_at(&format!("{source} "), &analysis, offset).is_none());
    assert!(original_logical_source_words_at(source, &analysis, offset + 6).is_none());
    analysis.resolved_input = None;
    assert!(original_logical_source_words_at(source, &analysis, offset).is_none());
    analysis.resolved_input = Some(input.clone());
    let mut changed = input.lexer_config();
    changed.strict_quoting = !changed.strict_quoting;
    analysis.body_lexer_config = Some(changed);
    assert!(original_logical_source_words_at(source, &analysis, offset).is_none());
    analysis.body_lexer_config = Some(input.lexer_config());
    analysis.resolved_input = Some(crate::analyser::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
        input.lexer_config(),
    ));
    assert!(original_logical_source_words_at(source, &analysis, offset).is_none());
    let source = "list VALUE";
    let logical = crate::analyser::Analyser::new().analyse(source, "tcl");
    assert_eq!(
        original_logical_source_words_at(source, &logical, 0)
            .unwrap()
            .len(),
        2
    );
    let native = crate::analyser::Analyser::new().analyse(source, "tcl8.6");
    assert!(original_logical_source_words_at(source, &native, 0).is_none());
}

fn selected_source_variable_names(
    invocation: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> Vec<(usize, tcl_registry::ArgRole)> {
    invocation.authored_source_variable_name_arguments()
}

#[test]
fn original_single_source_child_keeps_whole_operand_and_refuses_literal_brackets() {
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    for (source, expected) in [
        ("set x [list cb]", true),
        ("set x {[list cb]}", false),
        ("set x \"[list cb]suffix\"", false),
        ("set x [list cb; list other]", false),
    ] {
        let image = tcl_lexer::SourceImage::document(source);
        let plan = tcl_lexer::native_script_words_in(
            image.clone(),
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert!(plan.fatal_tail.is_none());
        let operand = &plan.commands[0].words[2];
        let child = original_single_source_command_substitution(operand);
        assert_eq!(child.is_some(), expected, "{source}");
        if let Some(child) = child {
            assert_eq!(child.original_operand(), operand);
            assert_eq!(child.command().words.len(), 2);
            assert!(
                child
                    .command()
                    .words
                    .iter()
                    .all(|word| word.image() == &image)
            );
            assert!(child.command().span.start() > operand.span().start());
            assert!(child.command().span.end() < operand.span().end());
        }
    }
}

#[test]
fn original_case_fold_child_keeps_declaration_realm_and_refuses_foreign_source_owners() {
    // naming.compiler.original-unknown-handler-source-context
    // docs/design/analysis/name-resolution-proofs/compiler-original-unknown-handler-source-context.md
    // Original conditional child syntax, not a Native folded value or body entry.
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let input = logical_schema_input(std::sync::Arc::clone(&context));
    let source = "proc f {cmd} {puts [string tolower $cmd]}";
    let mut lowerer =
        crate::lowering::Lowerer::with_config(context.commands(), input.lexer_config())
            .with_resolved_analysis_input(input.clone());
    let module = lowerer.lower(source);
    let body = &fixture_id_if_present(&module.procedures, "::f")
        .and_then(|id| module.procedures.get(&id))
        .unwrap()
        .body;
    let tokens = body
        .retained_source_tokens_for_statement(&body.statements[0])
        .unwrap();
    let metadata =
        super::super::InvocationMetadataContext::for_analysis_input(context.commands(), &input)
            .unwrap();
    let subject = &tokens.words()[1];
    let folded = original_folded_case_subject(tokens, subject, context.commands(), metadata)
        .expect("original Logical declaration child retains its selected schema realm");
    assert!(
        matches!(folded, tcl_source::words::WordExpr::Variable { ref spelling, .. } if spelling == "$cmd")
    );
    assert_eq!(
        folded.source().span.start(),
        u32::try_from(source.find("$cmd").unwrap()).unwrap()
    );
    let calls = crate::word_subst::checked_original_lifted_calls_with_metadata_context(
        tokens,
        input.lexer_config(),
        context.commands(),
        metadata,
    )
    .unwrap();
    assert_eq!(calls.len(), 1);
    let child = calls[0].tokens.as_ref().unwrap();
    let binding = child.source_binding.as_ref().unwrap();
    assert!(
        binding.invocation_realm().is_none(),
        "conditional declaration is not a reached child"
    );
    assert!(
        binding
            .original_source_realm_for_input(child, &input, context.commands())
            .is_some()
    );
    assert!(
        binding
            .original_source_word_dialect_for_tokens(child)
            .unwrap()
            .native_name_protocol()
            .is_none()
    );
    let mut missing = tokens.clone();
    missing.nested_bindings_mut().clear();
    assert!(
        original_folded_case_subject(&missing, &missing.words()[1], context.commands(), metadata)
            .is_none()
    );
    let mut config = input.lexer_config();
    config.strict_quoting = !config.strict_quoting;
    let mut foreign_store = tcl_registry::CommandRegistry::build_default();
    foreign_store.insert(tcl_registry::CommandSpec {
        name: "foreign_case_child_axis",
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let foreign =
        std::sync::Arc::new(context.with_command_store(std::sync::Arc::new(foreign_store)));
    for changed in [
        crate::analyser::ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            std::sync::Arc::clone(&context),
            config,
        ),
        logical_schema_input(foreign),
    ] {
        let metadata = super::super::InvocationMetadataContext::for_analysis_input(
            changed.borrowed_context_registry().commands(),
            &changed,
        )
        .unwrap();
        assert!(
            original_folded_case_subject(tokens, subject, context.commands(), metadata).is_none()
        );
    }
}

fn selected_subcommand_diagnostic(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> Option<tcl_registry::AuthoredSourceSubcommandDiagnostic> {
    schema.authored_source_subcommand_diagnostic()
}
fn selected_argument_roles(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> (Vec<(u8, tcl_registry::ArgRole)>, bool) {
    schema.authored_source_argument_roles()
}
fn selected_rule_procedure_operand(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> Option<usize> {
    schema.authored_source_rule_procedure_operand()
}

fn logical_schema_input(
    context: std::sync::Arc<tcl_registry::model::ContextRegistry>,
) -> crate::analyser::ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = crate::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    assert!(input.has_logical_source_name_context());
    input
}

fn last_logical_schema(
    source: &str,
    input: &crate::analyser::ResolvedAnalysisInput,
) -> Option<OriginalRegistryWords> {
    let analysis = crate::analyser::Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, "tcl");
    let segment = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        input.lexer_config(),
    )
    .pop()?;
    source_registry_words(source, &analysis, &segment)
}

#[test]
fn jim_source_trace_filter_selects_only_member_stages() {
    for stage in [
        "constructor.image",
        "jim.alias.receipt",
        "jim.own_member.recipe",
        "jim.own_member.debt.UnknownEarlierMutation",
        "jim.own_member.supported",
        "jim.own_members.recipe",
    ] {
        assert!(jim_source_trace_stage_selected(stage, None));
        assert_eq!(
            jim_source_trace_stage_selected(stage, Some(std::ffi::OsStr::new("member-only-v1"))),
            stage.starts_with("jim.own_member.")
        );
    }
}

#[test]
fn jim_source_trace_filter_preserves_unset_mode_and_selects_only_alias_stages() {
    for stage in [
        "constructor.image",
        "constructor.input",
        "jim.alias.receipt",
        "analyser.proc.shape",
        "jim.alias.publication",
    ] {
        assert!(jim_source_trace_stage_selected(stage, None));
        assert_eq!(
            jim_source_trace_stage_selected(stage, Some(std::ffi::OsStr::new("alias-only-v1"))),
            stage.starts_with("jim.alias.")
        );
        for unknown in ["", "all", "alias-only-v2", "ALIAS-ONLY-V1"] {
            assert!(!jim_source_trace_stage_selected(
                stage,
                Some(std::ffi::OsStr::new(unknown))
            ));
        }
    }
}

fn assert_source_cut_captured_and_expanded_origins_refused(
    input: &crate::analyser::ResolvedAnalysisInput,
) {
    let captured = last_logical_schema(
        "interp alias {} pick {} list {CAPTURE $literal}; pick written",
        input,
    )
    .unwrap();
    assert!(matches!(
        captured.origins().get(1),
        Some(crate::registry_invocation::InvocationWordOrigin::BindingPrefix(0))
    ));
    assert!(!super::super::source_cut_declaration_origins(&captured));
    let expanded = last_logical_schema("list {*}{ONE TWO}", input).unwrap();
    assert!(matches!(
        expanded.origins().get(1),
        Some(crate::registry_invocation::InvocationWordOrigin::ExpandedElement { .. })
    ));
    assert!(!super::super::source_cut_declaration_origins(&expanded));
}

#[test]
fn source_cut_head_origins_keep_written_operands_and_refuse_captured_or_expanded() {
    let input = logical_schema_input(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
    );
    let written = last_logical_schema("proc helper {} {return HELPER}", &input).unwrap();
    assert_eq!(
        written.origins().first(),
        Some(&crate::registry_invocation::InvocationWordOrigin::Written(
            0
        ))
    );
    assert!(super::super::source_cut_declaration_origins(&written));
    let source = "proc helper {} {return HELPER}";
    let analysis = crate::analyser::Analyser::new().analyse(source, "tcl8.6");
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        analysis.body_lexer_config.unwrap(),
    )
    .pop()
    .unwrap();
    let selected = source_registry_words(source, &analysis, &command).unwrap();
    assert_eq!(
        selected.origins().first(),
        Some(&crate::registry_invocation::InvocationWordOrigin::ResolvedHead)
    );
    assert!(super::super::source_cut_declaration_origins(&selected));
    let realm = analysis.retained_command_realm().unwrap();
    let image = realm.original_source_image().unwrap();
    let config = analysis.body_lexer_config.unwrap();
    let mut tokens = crate::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::from_image(image),
        config,
        &command,
    );
    realm.stamp_original_tokens(&mut tokens);
    let context = analysis
        .resolved_input
        .as_ref()
        .unwrap()
        .borrowed_context_registry();
    let head = super::super::source_cut_resolved_head_correspondence(
        source,
        config,
        analysis.resolved_input.as_ref().unwrap(),
        realm,
        context,
        &tokens,
        &selected,
    )
    .unwrap();
    assert_eq!(head.left().origins().first(), written.origins().first());
    assert_eq!(head.right().origins().first(), selected.origins().first());
    assert!(head.matches_selected_source(&selected));
    assert!(!head.matches_selected_source(&written));
    assert!(
        super::super::source_cut_resolved_head_correspondence(
            &(source.to_owned() + " "),
            config,
            analysis.resolved_input.as_ref().unwrap(),
            realm,
            context,
            &tokens,
            &selected,
        )
        .is_none()
    );
    let mut foreign_config = config;
    foreign_config.strict_quoting = !foreign_config.strict_quoting;
    assert!(
        super::super::source_cut_resolved_head_correspondence(
            source,
            foreign_config,
            analysis.resolved_input.as_ref().unwrap(),
            realm,
            context,
            &tokens,
            &selected,
        )
        .is_none()
    );
    let foreign = crate::analyser::Analyser::new().analyse(source, "tcl8.6");
    assert!(
        super::super::source_cut_resolved_head_correspondence(
            source,
            config,
            analysis.resolved_input.as_ref().unwrap(),
            foreign.retained_command_realm().unwrap(),
            context,
            &tokens,
            &selected,
        )
        .is_none()
    );

    assert_source_cut_captured_and_expanded_origins_refused(&input);
}

#[test]
fn original_captured_word_projection_keeps_producer_geometry_and_origin() {
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let source = "interp alias {} pick {} list {CAPTURE $literal}; pick written";
    let logical = logical_schema_input(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
    );
    let native = crate::analyser::Analyser::new().analyse(source, "tcl8.6");
    let native_segment = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        native.body_lexer_config.unwrap(),
    )
    .pop()
    .unwrap();
    for words in [
        last_logical_schema(source, &logical).unwrap(),
        source_registry_words(source, &native, &native_segment).unwrap(),
    ] {
        assert_eq!(
            words.origins()[1],
            crate::registry_invocation::InvocationWordOrigin::BindingPrefix(0)
        );
        assert!(
            words.operands()[0].is_none(),
            "no written call operand is fabricated"
        );
        let word = words
            .original_argument_word(0)
            .expect("authentic capture allocation word");
        assert_eq!(&source[word.span().as_range()], "{CAPTURE $literal}");
        assert!(word.span().end() < words.head_source().unwrap().span().start());
        assert_eq!(
            words.arguments()[0].literal_bytes(),
            Some(b"CAPTURE $literal".as_slice())
        );
        assert_eq!(
            &source[words.original_argument_word(1).unwrap().span().as_range()],
            "written"
        );
        for axis in 0..4 {
            let mut changed = words.clone();
            match axis {
                0 => {
                    changed.origins[1] =
                        crate::registry_invocation::InvocationWordOrigin::BindingPrefix(1);
                }
                1 => changed.config.strict_quoting = !changed.config.strict_quoting,
                2 => changed.image = tcl_lexer::SourceImage::document("unrelated source"),
                _ => {
                    changed.origins[1] =
                        crate::registry_invocation::InvocationWordOrigin::Written(1);
                }
            }
            assert!(
                changed.original_argument_word(0).is_none(),
                "capture axis {axis}"
            );
        }
    }
    let words = last_logical_schema(source, &logical).unwrap();
    assert!(
        words
            .with_source_value_projection(
                logical.borrowed_context_registry(),
                &[(0, "CHANGED")],
                |_| ()
            )
            .is_none(),
        "capture cannot borrow a CU call operand"
    );
}

#[test]
fn original_deferred_source_schema_keeps_shadow_and_produced_script_boundaries() {
    // naming.package.original-file-candidate-provenance
    // docs/design/analysis/name-resolution-proofs/original-package-file-candidate-provenance.md
    for prefix in ["proc source args {return custom}\n", "rename source {}\n"] {
        let source = format!("{prefix}package ifneeded P 1.0 {{source actual.tcl}}");
        let analysis = crate::analyser::Analyser::new().analyse(&source, "tcl8.6");
        let config = analysis.body_lexer_config.unwrap();
        let offset = u32::try_from(source.find("source actual.tcl").unwrap()).unwrap();
        let command = tcl_source::segment::segment_commands_with_offset_and_config(
            "source actual.tcl",
            offset,
            config,
        )
        .remove(0);
        assert!(source_registry_words(&source, &analysis, &command).is_none());
    }
    let source = "package ifneeded P 1.0 [list source [file join $dir produced.tcl]]";
    let analysis = crate::analyser::Analyser::new().analyse(source, "tcl8.6");
    let config = analysis.body_lexer_config.unwrap();
    let command =
        tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config).remove(0);
    let words = source_registry_words(source, &analysis, &command).unwrap();
    let context = analysis.resolved_input.as_ref().unwrap().context_registry();
    assert_eq!(
        words.source_script_bodies(&context),
        [] as [crate::registry_invocation::source_scoped_body::OriginalSourceScriptBody; 0]
    );
}
