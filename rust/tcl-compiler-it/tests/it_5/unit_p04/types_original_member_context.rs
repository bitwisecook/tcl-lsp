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

//! Moved from `tcl-compiler/src/analyser/types/original_member_context.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::types::OriginalLexicalMemberContext;
use tcl_compiler::analyser::types::*;
mod tests {
    use tcl_compiler::analyser::ResolvedAnalysisInput;
    use tcl_compiler::analyser::types::AnalysisResult;
    use tcl_compiler::analyser::types::ClassDef;
    use tcl_compiler::analyser::types::MemberSide;
    use tcl_compiler::analyser::types::OriginalLexicalMemberContext;
    use tcl_compiler::analyser::types::OriginalSourceMethodMetadata;
    use tcl_compiler::analyser::types::OriginalSourceSpecialMemberMetadata;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::types::original_member_context::*;
    use tcl_compiler::analyser::types::*;
    use tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata;
    use tcl_compiler::signature_scan::scope::SignatureSourceCommand;
    use tcl_compiler::signature_scan::scope::SignatureSourceLookup;
    use tcl_compiler::signature_scan::scope::SourceCommandPublication;
    use tcl_lexer::LexerConfig;
    use tcl_lexer::NativeWord;
    use tcl_lexer::SourceImage;
    use tcl_lexer::Token;
    use tcl_names::command::CommandAllocationSite;
    use tcl_names::word::SignatureSourceNameKey;
    use tcl_registry::native_compilation::NativeCompilationGrammar;
    use tcl_registry::native_tcloo_compilation::NativeTclOoHelper;
    use tcl_syntax::naming::NativeNameProtocol;
    use tcl_syntax::naming::NativeNameQualification;
    use tcl_syntax::word_rules::WordValueRules;

    use tcl_compiler::analyser::{Analyser, Scope};

    fn contexts(scope: &Scope) -> Vec<&OriginalLexicalMemberContext> {
        let mut found = scope
            .original_member_context
            .as_deref()
            .into_iter()
            .collect::<Vec<_>>();
        found.extend(scope.children.iter().flat_map(contexts));
        found
    }

    fn method<'a>(analysis: &'a AnalysisResult, bytes: &[u8]) -> &'a OriginalLexicalMemberContext {
        contexts(&analysis.global_scope)
            .into_iter()
            .find(|context| {
                context
                    .ordinary_method()
                    .is_some_and(|method| method.original_name_input().bytes() == bytes)
            })
            .unwrap()
    }

    #[cfg(any())] // P04-TODO
    fn call(
        context: &OriginalLexicalMemberContext,
        analysis: &AnalysisResult,
        source: &str,
    ) -> Option<OriginalLexicalNextCall> {
        let range = context.body_word().content_span().ok()?;
        let body =
            source.get(usize::try_from(range.start()).ok()?..usize::try_from(range.end()).ok()?)?;
        let commands = tcl_source::segment::segment_commands_with_offset_and_config(
            body,
            range.start(),
            context.resolved_input().lexer_config(),
        );
        OriginalLexicalNextCall::from_source(
            context,
            analysis,
            source,
            commands.first()?.argv.first()?,
        )
    }

    #[test]
    fn original_lexical_member_keeps_colons_lifecycle_and_source_ownership_separate() {
        crate::install_surfaces();
        // naming.tcloo.original-lexical-member-context
        // docs/design/analysis/name-resolution-proofs/tcloo-original-lexical-member-context.md
        let source = "oo::class create C {method a::b {} {my a::b}; constructor {} {}; destructor {}; self method a::b {} {}}";
        for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
            let mut analysis = Analyser::new().analyse(source, dialect);
            analysis.all_classes.clear();
            let context = method(&analysis, b"a::b");
            assert_eq!(
                context.class_publication().slot().simple.as_bytes(),
                b"C",
                "{dialect}"
            );
            assert_eq!(context.side(), MemberSide::Instance);
            assert!(context.source_class(&analysis).is_some());
            assert!(context.matches_source(
                &SourceImage::document(source),
                analysis.body_lexer_config.unwrap()
            ));
            assert_eq!(
                contexts(&analysis.global_scope).len(),
                3,
                "{dialect}: class-object body is separate"
            );
            let special = contexts(&analysis.global_scope)
                .into_iter()
                .filter_map(OriginalLexicalMemberContext::special_member)
                .collect::<Vec<_>>();
            assert_eq!(special.len(), 2);
            assert!(special.iter().any(|method| method.kind()
                == tcl_registry::definer::DefinitionSpecialMemberKind::Constructor));
            assert!(special.iter().any(|method| method.kind()
                == tcl_registry::definer::DefinitionSpecialMemberKind::Destructor));
            let offset = u32::try_from(source.find("my a::b").unwrap()).unwrap();
            let realm = analysis.retained_command_realm().unwrap();
            let binding = realm
                .source_bindings_ref()
                .invocation_at_source("my", offset);
            assert!(
                binding
                    .receiver_self_method_entry(analysis.resolved_registry().unwrap())
                    .is_none(),
                "{dialect}: declaration context is not an entered receiver"
            );
            assert!(!context.matches_source(
                &SourceImage::document(&source.replace("my a::b", "my other")),
                analysis.body_lexer_config.unwrap()
            ));
            let mut foreign = analysis.clone();
            let original = foreign.resolved_input.as_ref().unwrap();
            let generation = original.context_registry();
            foreign.resolved_input = Some(ResolvedAnalysisInput::new(
                original.analyser_profile(),
                original.unit_profile(),
                std::sync::Arc::new(
                    generation
                        .with_command_store(generation.commands().snapshot().shared_registry()),
                ),
                original.lexer_config(),
            ));
            assert!(
                context.source_class(&foreign).is_none(),
                "independent Registry/source entry remains distinct"
            );
        }
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn original_lexical_next_uses_counted_member_and_complete_source_mro() {
        crate::install_surfaces();
        // naming.tcloo.original-lexical-member-context
        // docs/design/analysis/name-resolution-proofs/tcloo-original-lexical-member-context.md
        let source = "oo::class create Base {method a::b {first {second value}} {}}\n\
                      oo::class create Middle {superclass Base}\n\
                      oo::class create C {superclass Middle; method a::b {} {next 1 2 3}}";
        for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
            let analysis = Analyser::new().analyse(source, dialect);
            let context = contexts(&analysis.global_scope)
                .into_iter()
                .find(|context| context.class_publication().slot().simple.as_bytes() == b"C")
                .unwrap();
            let call = call(context, &analysis, source).expect(dialect);
            assert_eq!(call.member_context(), context);
            assert_eq!(
                call.source_arity(&analysis, source),
                Some(tcl_registry::Arity::new(1, 2)),
                "{dialect}"
            );
            assert!(
                call.source_arity(&analysis, &source.replace("value", "other"))
                    .is_none()
            );
        }
        let mixed = "oo::class create M {method a::b {arg} {}}\n\
                     oo::class create C {mixin M; method a::b {} {next 1 2}}";
        let analysis = Analyser::new().analyse(mixed, "tcl9.0");
        let context = contexts(&analysis.global_scope)
            .into_iter()
            .find(|context| context.class_publication().slot().simple.as_bytes() == b"C")
            .unwrap();
        let class = context.source_class(&analysis).unwrap();
        let order =
            tcl_compiler::analyser::class_hierarchy::original_metadata::original_instance_metadata_order(
                &analysis, class,
            )
            .unwrap();
        assert_eq!(
            order
                .iter()
                .map(|class| class.name().slot().simple.as_bytes())
                .collect::<Vec<_>>(),
            [b"M".as_slice(), b"C".as_slice()]
        );
        // A mixin precedes this lexical declaring class. Its source advice
        // does not become a following provider or actual receiver dispatch.
        assert!(
            call(context, &analysis, mixed)
                .unwrap()
                .source_arity(&analysis, mixed)
                .is_none()
        );
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn original_lexical_next_count_uses_effective_words_and_whole_call_geometry() {
        crate::install_surfaces();
        // naming.tcloo.original-lexical-member-context
        // docs/design/analysis/name-resolution-proofs/tcloo-original-lexical-member-context.md
        for (invoke, minimum, indeterminate) in [
            ("next 1 2", 2, false),
            ("::::next 1 2 3", 3, false),
            ("next 1 {*}$unknown", 1, true),
            ("nextto ::Base 1 2", 2, false),
        ] {
            let source = format!(
                "oo::class create Base {{method f {{a b}} {{}}}}\noo::class create C {{superclass Base; method f {{}} {{{invoke}}}}}"
            );
            let analysis = Analyser::new().analyse(&source, "tcl9.0");
            let context = contexts(&analysis.global_scope)
                .into_iter()
                .find(|context| context.class_publication().slot().simple.as_bytes() == b"C")
                .unwrap();
            let next = call(context, &analysis, &source).expect(invoke);
            let count = next.source_argument_count().expect(invoke);
            assert_eq!(
                (count.minimum, count.indeterminate),
                (minimum, indeterminate),
                "{invoke}"
            );
            let first = next.original_words().first().unwrap().span();
            let last = next.original_words().last().unwrap().span();
            assert_eq!(
                &source
                    [usize::try_from(first.start()).unwrap()..usize::try_from(last.end()).unwrap()],
                invoke
            );
            assert_eq!(
                next.source_arity(&analysis, &source),
                Some(tcl_registry::Arity::exact(2))
            );
        }
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn original_lexical_next_declines_relative_targets_and_occupied_forward_routes() {
        crate::install_surfaces();
        // naming.tcloo.original-lexical-member-context
        // docs/design/analysis/name-resolution-proofs/tcloo-original-lexical-member-context.md
        for (invocation, expected) in [("nextto ::Base 1 2", true), ("nextto Base 1 2", false)] {
            let source = format!(
                "oo::class create Base {{method a::b {{arg}} {{}}}}\n\
                                  oo::class create C {{superclass Base; method a::b {{}} {{{invocation}}}}}"
            );
            let analysis = Analyser::new().analyse(&source, "tcl9.0");
            let context = contexts(&analysis.global_scope)
                .into_iter()
                .find(|context| context.class_publication().slot().simple.as_bytes() == b"C")
                .unwrap();
            let selected = call(context, &analysis, &source);
            assert_eq!(selected.is_some(), expected, "{invocation}");
            if let Some(selected) = selected {
                assert_eq!(
                    selected.source_arity(&analysis, &source),
                    Some(tcl_registry::Arity::exact(1))
                );
            }
        }
        let source = "oo::class create Base {forward a::b puts}\n\
                      oo::class create C {superclass Base; method a::b {} {next 1 2 3}}";
        let analysis = Analyser::new().analyse(source, "tcl9.0");
        let context = method(&analysis, b"a::b");
        assert!(
            call(context, &analysis, source)
                .unwrap()
                .source_arity(&analysis, source)
                .is_none()
        );
    }
}

mod original_member_body_purpose_tests {
    use tcl_compiler::analyser::types::OriginalLexicalMemberContext;
    use tcl_compiler::analyser::types::*;

    use tcl_compiler::analyser::{Analyser, Scope};

    fn member(scope: &Scope) -> Option<&OriginalLexicalMemberContext> {
        scope
            .original_member_context
            .as_deref()
            .filter(|context| context.class_publication().slot().simple.as_bytes() == b"C")
            .or_else(|| scope.children.iter().find_map(member))
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn original_next_body_keeps_bom_alias_and_complete_member_input() {
        crate::install_surfaces();
        // naming.tcloo.original-lexical-member-context
        // docs/design/analysis/name-resolution-proofs/tcloo-original-lexical-member-context.md
        // Lexical helper schema/count only; the class body supplies no entered receiver frame.
        let mut prepared = Analyser::new();
        let base = prepared.prepare_analysis_input("tcl9.1").unwrap();
        let config = LexerConfig {
            leading_bom: tcl_lexer::LeadingBom::Skip,
            braced_var: tcl_lexer::BracedVarStyle::FirstClose,
            strict_quoting: true,
            ..base.lexer_config()
        };
        let input = ResolvedAnalysisInput::new(
            base.analyser_profile(),
            base.unit_profile(),
            base.context_registry(),
            config,
        );
        let source = "\u{feff}interp alias {} \u{feff}chain {} ::oo::Helpers::next\noo::class create Base {method f {arg} {}}\noo::class create C {superclass Base; method f {} {\u{feff}chain VALUE}}";
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "presentation");
        let context = member(&analysis.global_scope).unwrap();
        assert_eq!(context.resolved_input(), &input);
        assert_eq!(context.body_word().config(), config);
        assert_eq!(context.body_word().image(), &SourceImage::document(source));
        let range = context.body_word().content_span().unwrap();
        let body = source.get(range.as_range()).unwrap();
        assert_eq!(body, "\u{feff}chain VALUE");
        let commands = tcl_source::segment::segment_commands_with_offset_and_config(
            body,
            range.start(),
            tcl_lexer::SourceSegmentationPurpose::NestedScript.config(config),
        );
        let head = commands[0].argv[0];
        let call = OriginalLexicalNextCall::from_source(context, &analysis, source, &head).unwrap();
        assert_eq!(call.source_argument_count().unwrap().minimum, 1);
        assert_eq!(
            call.source_arity(&analysis, source),
            Some(tcl_registry::Arity::exact(1))
        );
        assert_eq!(
            call.original_words()[0].try_text().unwrap(),
            "\u{feff}chain"
        );
        assert!(
            call.original_words()
                .iter()
                .all(|word| word.config() == config && word.image() == context.body_word().image())
        );
        assert!(
            OriginalLexicalNextCall::from_source(
                context,
                &analysis,
                &source.replace("VALUE", "OTHER"),
                &head
            )
            .is_none()
        );
        let mut foreign = analysis.clone();
        foreign.resolved_input = Some(ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            input.context_registry(),
            config.nested(),
        ));
        assert!(OriginalLexicalNextCall::from_source(context, &foreign, source, &head).is_none());
        foreign.resolved_input = None;
        assert!(OriginalLexicalNextCall::from_source(context, &foreign, source, &head).is_none());
    }
}

mod original_class_object_source_tests {
    use tcl_compiler::analyser::types::OriginalLexicalMemberContext;
    use tcl_compiler::analyser::types::*;

    use tcl_compiler::analyser::Analyser;

    #[cfg(any())] // P04-TODO
    #[test]
    fn original_class_object_next_keeps_its_actual_member_and_source_purpose() {
        crate::install_surfaces();
        let source = "oo::class create Meta {superclass ::oo::class; self method create {name body} {next $name $body}}";
        let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
        let class = analysis
            .all_classes
            .values()
            .find(|class| class.name == "Meta")
            .unwrap();
        let methods = tcl_compiler::analyser::class_hierarchy::original_metadata::original_definition_members_for_class(&analysis, class, MemberSide::ClassObject).unwrap();
        let method = methods
            .iter()
            .find(|method| method.original_name_input().bytes() == b"create")
            .unwrap();
        let context =
            OriginalLexicalMemberContext::from_original_definition_method(&analysis, class, method)
                .unwrap();
        assert_eq!(context.side(), MemberSide::ClassObject);
        assert_eq!(context.ordinary_method(), Some(method));
        let body = context.body_word().content_span().unwrap();
        let command = tcl_source::segment::segment_commands_with_offset_and_config(
            source.get(body.as_range()).unwrap(),
            body.start(),
            context.input.lexer_config().nested(),
        )
        .into_iter()
        .next()
        .unwrap();
        let next = OriginalLexicalNextCall::from_source(
            &context,
            &analysis,
            source,
            command.argv.first().unwrap(),
        )
        .unwrap();
        assert!(!next.has_target_class());
        assert_eq!(next.original_direct_argument_words().unwrap().len(), 2);
        assert!(next.source_arity(&analysis, source).is_none());
        let changed = source.replace("$body", "$other");
        assert!(
            OriginalLexicalNextCall::from_source(
                &context,
                &analysis,
                &changed,
                command.argv.first().unwrap()
            )
            .is_none()
        );
        let mut missing = class.clone();
        missing.original_members =
            tcl_compiler::analyser::types::OriginalSourceMemberLedger::default();
        assert!(
            OriginalLexicalMemberContext::from_original_definition_method(
                &analysis, &missing, method
            )
            .is_none()
        );
    }
    #[cfg(any())] // P04-TODO
    #[test]
    fn original_factory_parameter_reads_require_actual_substitution_geometry() {
        crate::install_surfaces();
        for (name, body, represented) in [
            ("$name", "$body", true),
            ("{$name}", "$body", false),
            ("$name:tail", "$body", false),
            ("$name", "{$body}", false),
            ("$name", "[set body]", false),
        ] {
            let source = format!(
                "oo::class create Meta {{superclass ::oo::class; self method create {{name body}} {{next {name} {body}}}}}"
            );
            let analysis = Analyser::new().analyse(&source, "tcl8.6").clone();
            let class = analysis
                .all_classes
                .values()
                .find(|class| class.name == "Meta")
                .unwrap();
            let methods = tcl_compiler::analyser::class_hierarchy::original_metadata::original_definition_members_for_class(&analysis, class, MemberSide::ClassObject).unwrap();
            let method = methods
                .iter()
                .find(|method| method.original_name_input().bytes() == b"create")
                .unwrap();
            let original = method.original_parameter_names_and_body(&analysis).unwrap();
            let word = original.body_word();
            let plan = tcl_lexer::native_script_words_in(
                word.image().clone(),
                word.content_span().unwrap(),
                word.config(),
            )
            .unwrap();
            let arguments = &plan.commands[0].words;
            let selected = original
                .scalar_parameter_read(&arguments[1])
                .zip(original.body_parameter_read(&arguments[2]));
            assert_eq!(selected.is_some(), represented, "{source}");
            if represented {
                assert_eq!(selected, Some((0, 1)));
            }
        }
    }
    #[cfg(any())] // P04-TODO
    #[test]
    fn logical_member_formals_keep_original_source_and_agreeing_grammars() {
        crate::install_surfaces();
        for (formals, expected) in [
            ("name body", true),
            ("{{name}} body", false),
            ("&name body", false),
            ("name {body X}", false),
            ("name args", false),
        ] {
            let source = format!(
                "oo::class create Meta {{superclass ::oo::class; self method create {{{formals}}} {{next $name $body}}}}"
            );
            let analysis = Analyser::new().analyse(&source, "tcl").clone();
            let class = analysis
                .all_classes
                .values()
                .find(|class| class.name == "Meta")
                .unwrap();
            let methods = tcl_compiler::analyser::class_hierarchy::original_metadata::original_definition_members_for_class(&analysis, class, MemberSide::ClassObject).unwrap();
            let method = methods
                .iter()
                .find(|method| method.original_name_input().bytes() == b"create")
                .unwrap();
            let member = method.original_parameter_names_and_body(&analysis);
            assert_eq!(member.is_some(), expected, "{source}");
            if let Some(member) = member {
                assert_eq!(
                    member.parameter_names().collect::<Vec<_>>(),
                    ["name", "body"]
                );
                let changed = Analyser::new()
                    .analyse(&(source.clone() + " "), "tcl")
                    .clone();
                assert!(method.original_parameter_names_and_body(&changed).is_none());
            }
        }
    }
}
