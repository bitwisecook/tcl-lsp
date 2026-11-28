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

use super::*;
use std::sync::Arc;
use tcl_registry::{
    ArgRole, Arity, CommandRegistry, CommandSpec, InvocationArguments, ScriptTiming,
};

#[test]
fn original_bare_script_geometry_keeps_actual_text_and_value_boundaries() {
    for (source, expected) in [
        ("if 1 break", Some("break")),
        ("if 1 $", Some("$")),
        ("if 1 \"break\"", Some("break")),
        ("if 1 $body", None),
        ("if 1 prefix[body]", None),
        (r"if 1 escaped\ body", None),
        (r#"if 1 "br\u0065ak""#, None),
        ("if 1 {*}{break}", None),
    ] {
        let config = LexerConfig {
            expand_syntax: true,
            ..LexerConfig::default()
        };
        let plan = tcl_lexer::native_script_words_in(
            SourceImage::document(source),
            Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        let word = &plan.commands[0].words[2];
        let geometry = original_word_script_body_geometry(word);
        assert_eq!(
            geometry
                .as_ref()
                .map(|body| source.get(body.content.as_range()).unwrap()),
            expected,
            "{source}"
        );
        if let Some(geometry) = geometry {
            assert_eq!(&geometry.container, word);
            assert_eq!(geometry.container.config(), config);
            assert!(
                word.span().start() <= geometry.content.start()
                    && geometry.content.end() <= word.span().end()
            );
        }
    }
}

#[test]
fn complete_body_coverage_refuses_unrepresented_lambda_containers() {
    for source in ["apply {{} {puts hidden}}", "apply $lambda"] {
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
        let context = tcl_registry::model::context_for_profile(profile);
        let config = LexerConfig::for_file_grammar(profile.grammar);
        let input = crate::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            Arc::clone(&context),
            config,
        );
        let syntax =
            super::super::source_structure::OriginalSourceRegistryContext::capture(source, input);
        let command =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
                .remove(0);
        let words = syntax.words(&command).unwrap();
        assert!(
            words
                .roles()
                .unwrap()
                .iter()
                .any(|(_, role)| *role == ArgRole::LambdaLiteral)
        );
        assert!(source_script_bodies_for_mutation_coverage(&words, &context).is_none());
        assert_eq!(
            words.source_script_bodies(&context),
            [] as [crate::registry_invocation::source_scoped_body::OriginalSourceScriptBody; 0]
        );
    }
}

#[test]
fn original_lambda_bodies_retain_actual_list_container_and_unchanged_source() {
    for (source, expected) in [
        ("apply {{} {puts visible}}", Some("puts visible")),
        ("apply {{} break}", Some("break")),
        ("apply {{x} {return $x} ::N} value", Some("return $x")),
        (r#"apply {{} "puts visible"}"#, Some("puts visible")),
        (r"apply {{} puts\ visible}", None),
        (r"apply {{} {puts visible}tail}", None),
        ("apply {{} {puts hidden} ::N extra}", None),
        ("apply {{}}", None),
        ("apply $lambda", None),
        ("apply {*}{ {} {puts hidden} }", None),
    ] {
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
        let context = tcl_registry::model::context_for_profile(profile);
        let config = LexerConfig::for_file_grammar(profile.grammar);
        let input = crate::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            Arc::clone(&context),
            config,
        );
        let syntax =
            super::super::source_structure::OriginalSourceRegistryContext::capture(source, input);
        let command =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
                .remove(0);
        let Some(words) = syntax.words(&command) else {
            assert!(expected.is_none(), "missing original schema: {source}");
            continue;
        };
        let body = words.original_lambda_body_geometry(&context);
        assert!(source_script_bodies_for_mutation_coverage(&words, &context).is_none());
        assert_eq!(
            words.source_script_bodies(&context),
            [] as [crate::registry_invocation::source_scoped_body::OriginalSourceScriptBody; 0]
        );
        match expected {
            Some(expected) => {
                let body = body.expect("explicit unchanged original lambda geometry");
                assert_eq!(source.get(body.content_span().as_range()), Some(expected));
                assert_eq!(
                    body.original_container(),
                    words.original_argument_word(0).unwrap()
                );
                assert!(body.matches_source(&SourceImage::document(source), config));
                assert_eq!(body.original_container().config(), config);
                let foreign = tcl_registry::model::context_for_profile(
                    tcl_dialect::DialectProfile::find("tcl8.4").unwrap(),
                );
                assert!(words.original_lambda_body_geometry(&foreign).is_none());
            }
            None => assert!(body.is_none(), "{source}"),
        }
    }
}

fn reference_only(_arguments: InvocationArguments<'_>) -> Vec<(u8, ScriptTiming)> {
    vec![(0, ScriptTiming::ReferenceOnly)]
}

fn original_definition_parent(
    source: &str,
    dialect: &str,
) -> (crate::analyser::AnalysisResult, OriginalSourceScriptBody) {
    let analysis = crate::analyser::Analyser::new().analyse(source, dialect);
    let config = analysis.body_lexer_config.unwrap();
    let context = analysis.resolved_input.as_ref().unwrap().context_registry();
    let command =
        tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config).remove(0);
    let words =
        super::super::source_structure::source_registry_words(source, &analysis, &command).unwrap();
    let parent = words.source_script_bodies(&context).remove(0);
    (analysis, parent)
}

fn definition_child_at(
    source: &str,
    analysis: &crate::analyser::AnalysisResult,
    parent: &OriginalSourceScriptBody,
    head: &str,
) -> OriginalSourceScriptBody {
    let body_region = parent.content_span();
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source.get(body_region.as_range()).unwrap(),
        body_region.start(),
        analysis.body_lexer_config.unwrap(),
    )
    .into_iter()
    .find(|command| command.name() == head)
    .unwrap();
    let context = analysis.resolved_input.as_ref().unwrap().context_registry();
    super::super::source_structure::source_registry_words(source, analysis, &command)
        .unwrap()
        .source_script_bodies(&context)
        .remove(0)
}

#[test]
fn original_member_references_retain_whole_words_parent_vocabulary_and_scope() {
    // naming.core.original-member-reference-hazard
    // docs/design/analysis/name-resolution-proofs/core-original-member-reference-hazard.md
    let source = "oo::class create C {export {m space} m\\0n; self export m; export $unknown}";
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let (analysis, parent) = original_definition_parent(source, dialect);
        let context = analysis.resolved_input.as_ref().unwrap().context_registry();
        let region = parent
            .definition_member_region(&context, parent.content_span())
            .unwrap();
        let commands = region.original_commands().collect::<Vec<_>>();
        let references = region.references(commands[0]).unwrap();
        assert_eq!(references.len(), 2, "{dialect}");
        assert!(references[0].matches_reported_name("m space"));
        assert!(references[1].matches_reported_name("m\0n"));
        assert_eq!(references[1].value(), b"m\xc0\x80n");
        assert_eq!(references[0].original_word(), &commands[0][1]);
        assert_eq!(
            references[0].kind(),
            tcl_registry::definer::MemberRefKind::Method
        );
        let wrapped = region.references(commands[1]).unwrap();
        assert_eq!(wrapped.len(), 1);
        assert_eq!(wrapped[0].original_word(), &commands[1][2]);
        assert_eq!(region.references(commands[2]).unwrap(), [] as [crate::registry_invocation::source_scoped_body::OriginalSourceDefinitionMemberReference; 0]);
        assert!(region.references(&commands[0][..2]).is_none());
        let other = source.replace("m space", "n space");
        let (_, foreign) = original_definition_parent(&other, dialect);
        let foreign_region = foreign
            .definition_member_region(&context, foreign.content_span())
            .unwrap();
        let foreign_command = foreign_region.original_commands().next().unwrap();
        assert!(region.references(foreign_command).is_none());
        let retired =
            tcl_registry::model::ingress::resolve_environment("tcl8.4").default_context_registry();
        assert!(
            parent
                .definition_member_region(&retired, parent.content_span())
                .is_none()
        );
    }
}

#[test]
fn original_script_inventory_separates_reference_syntax_from_potential_evaluation() {
    // naming.source.original-script-region-purpose
    // docs/design/analysis/name-resolution-proofs/original-script-region-purpose.md
    let source = "reference-script {format reference}\nrun-script {format potential}";
    let mut registry = CommandRegistry::build_default();
    registry.insert(CommandSpec {
        name: "reference-script",
        arity: Arity::exact(1),
        arg_roles: &[(0, ArgRole::Body)],
        script_timing_resolver: Some(reference_only),
        ..CommandSpec::DEFAULT
    });
    registry.insert(CommandSpec {
        name: "run-script",
        arity: Arity::exact(1),
        arg_roles: &[(0, ArgRole::Body)],
        ..CommandSpec::DEFAULT
    });
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let generation = tcl_registry::model::context_for_profile(profile);
    let context = Arc::new(generation.with_command_store(Arc::new(registry)));
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input =
        crate::analyser::ResolvedAnalysisInput::new(profile, profile, Arc::clone(&context), config);
    let syntax =
        super::super::source_structure::OriginalSourceRegistryContext::capture(source, input);
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
    let reference = syntax.words(&commands[0]).unwrap();
    assert_eq!(reference.source_script_bodies(&context).len(), 1);
    assert_eq!(
        reference
            .source_script_bodies_for(&context, OriginalSourceScriptPurpose::PotentialEvaluation),
        [] as [crate::registry_invocation::source_scoped_body::OriginalSourceScriptBody; 0]
    );
    let potential = syntax.words(&commands[1]).unwrap();
    assert_eq!(
        potential
            .source_script_bodies_for(&context, OriginalSourceScriptPurpose::PotentialEvaluation)
            .len(),
        1
    );
    assert_eq!(
        potential.with_source_schema(&context, |schema| schema
            .authored_source_script_timing_at(0)),
        Some(Some(ScriptTiming::SameInvocation))
    );
    assert_eq!(
        source_script_bodies_for_mutation_coverage(&reference, &context),
        Some(vec![])
    );
}

#[test]
fn original_definition_coverage_requires_complete_parent_and_member_plans() {
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        let source = "oo::class create C {constructor {} { }; method ping {} {}}";
        let (analysis, parent) = original_definition_parent(source, dialect);
        let context = analysis.resolved_input.as_ref().unwrap().context_registry();
        let region = parent
            .definition_member_region(&context, parent.content_span())
            .unwrap();
        let commands = region.complete_original_commands().expect(dialect);
        assert_eq!(commands.len(), 2);
        let constructor = region.script_bodies(&commands[0]).unwrap().remove(0);
        assert_eq!(constructor.complete_original_commands(), Some(Vec::new()));
        let prefix = parent
            .definition_member_region(
                &context,
                Span::new(
                    parent.content_span().start(),
                    commands[0].last().unwrap().span().end(),
                ),
            )
            .unwrap();
        assert!(prefix.complete_original_commands().is_none(), "{dialect}");

        let (analysis, parent) = original_definition_parent(
            "oo::class create C {constructor {} { }; \"unterminated}",
            dialect,
        );
        let context = analysis.resolved_input.as_ref().unwrap().context_registry();
        let region = parent
            .definition_member_region(&context, parent.content_span())
            .unwrap();
        assert!(region.complete_original_commands().is_none(), "{dialect}");

        let (analysis, parent) = original_definition_parent(
            "oo::class create C {constructor {} {\"unterminated}}",
            dialect,
        );
        let context = analysis.resolved_input.as_ref().unwrap().context_registry();
        let region = parent
            .definition_member_region(&context, parent.content_span())
            .unwrap();
        let command = region.original_commands().next().unwrap();
        let constructor = region.script_bodies(command).unwrap().remove(0);
        assert!(
            constructor.complete_original_commands().is_none(),
            "{dialect}"
        );
    }
}
