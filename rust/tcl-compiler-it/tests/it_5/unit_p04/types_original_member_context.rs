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
}

mod original_class_object_source_tests {
    use tcl_compiler::analyser::types::OriginalLexicalMemberContext;
    use tcl_compiler::analyser::types::*;

    use tcl_compiler::analyser::Analyser;
}
