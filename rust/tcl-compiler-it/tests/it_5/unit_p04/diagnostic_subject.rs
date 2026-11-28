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

//! Moved from `tcl-compiler/src/analyser/diagnostic_subject.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::SourceUnresolvedMathFunctionSubject;
use tcl_compiler::analyser::SourceUserCallAritySubject;
use tcl_compiler::analyser::*;
mod tests {
    use std::sync::Arc;
    use tcl_compiler::analyser::SourceUnresolvedMathFunctionSubject;
    use tcl_compiler::analyser::SourceUserCallAritySubject;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::diagnostic_subject::callback::SourceCallbackArgumentCounts;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::diagnostic_subject::callback::SourceCallbackArityIssue;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::diagnostic_subject::callback::SourceCallbackAritySubject;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::diagnostic_subject::callback::SourceCallbackSignatureLookup;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::diagnostic_subject::*;
    use tcl_compiler::analyser::*;
    use tcl_compiler::command_binding::OriginalMathFunctionOccurrence;
    use tcl_compiler::command_binding::SourceCommandSlotPresence;
    use tcl_compiler::command_binding::SourceInvocationBinding;
    use tcl_compiler::signature_scan::types::SignatureCommandInvocation;
    use tcl_lexer::LexerConfig;
    use tcl_lexer::SourceImage;
    use tcl_names::word::SignatureSourceNameKey;
    use tcl_syntax::naming::NamePolicyProtocol;
    use tcl_syntax::word_rules::WordValueRules;

    use tcl_compiler::analyser::{Analyser, AnalysisResult};

    fn subject_and_invocation(
        analysis: &AnalysisResult,
    ) -> (
        &SourceUnresolvedMathFunctionSubject,
        &SignatureCommandInvocation,
    ) {
        let subject = analysis
            .diagnostics
            .iter()
            .find_map(|diagnostic| diagnostic.unresolved_math_function())
            .expect("original unresolved expression function");
        let invocation = analysis
            .command_invocations
            .iter()
            .find(|invocation| {
                invocation.is_mathfunc_call && invocation.range == subject.occurrence().span()
            })
            .unwrap();
        (subject, invocation)
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn original_math_subject_rejects_foreign_source_and_full_parser_context() {
        crate::install_surfaces();
        // naming.diagnostic.original-math-function-subject
        // docs/design/analysis/name-resolution-proofs/diagnostic-original-math-function-subject.md
        let source = "expr {Pi()}";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let (subject, invocation) = subject_and_invocation(&analysis);
        let original = subject.occurrence();
        assert_eq!(
            original.frame().layout(),
            &tcl_names::variable::VariableExecutionFrame::Global
        );
        assert_eq!(
            original.expression_context().native_syntax,
            tcl_syntax::expr::parser::ExprParseContext::for_profile(
                tcl_dialect::DialectProfile::find("tcl8.6").unwrap()
            )
            .native_syntax
        );
        assert_eq!(original.namespace().advisory_key().as_deref(), Some("::"));
        let registry = analysis.resolved_registry().unwrap();
        let image = original.source_image();
        let config = original.lexer_config();
        let issue =
            |image: &SourceImage, config: LexerConfig, registry: &tcl_registry::CommandRegistry| {
                SourceUnresolvedMathFunctionSubject::from_original_occurrence(
                    original.clone(),
                    invocation,
                    image,
                    config,
                    registry,
                    SourceCommandSlotPresence::absent(),
                )
            };
        assert_eq!(issue(image, config, registry).as_ref(), Some(subject));
        for foreign in [
            SourceImage::document("expr {Po()}"),
            SourceImage::native(source.as_bytes()),
        ] {
            assert!(issue(&foreign, config, registry).is_none());
        }
        let foreign_config = LexerConfig {
            strict_quoting: !config.strict_quoting,
            ..config
        };
        assert!(issue(image, foreign_config, registry).is_none());
        let foreign_registry =
            registry.project_for_profile(tcl_dialect::DialectProfile::find("tcl9.1").unwrap());
        assert!(issue(image, config, &foreign_registry).is_none());
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn original_math_subject_rejects_command_words_and_missing_lookup_classification() {
        crate::install_surfaces();
        // naming.diagnostic.original-math-function-subject
        // docs/design/analysis/name-resolution-proofs/diagnostic-original-math-function-subject.md
        let analysis = Analyser::new().analyse("expr {Pi()}", "tcl8.6");
        let (subject, invocation) = subject_and_invocation(&analysis);
        let original = subject.occurrence();
        let issue = |invocation: &SignatureCommandInvocation, presence| {
            SourceUnresolvedMathFunctionSubject::from_original_occurrence(
                original.clone(),
                invocation,
                original.source_image(),
                original.lexer_config(),
                analysis.resolved_registry().unwrap(),
                presence,
            )
        };
        for presence in [
            SourceCommandSlotPresence::present(),
            SourceCommandSlotPresence::conditional(),
            SourceCommandSlotPresence::unavailable(),
        ] {
            assert!(issue(invocation, presence).is_none());
        }
        let mut ordinary = invocation.clone();
        ordinary.is_mathfunc_call = false;
        let mut foreign_name = invocation.clone();
        foreign_name.name = "Po".to_owned();
        let mut foreign_span = invocation.clone();
        foreign_span.range = tcl_lexer::Span::new(7, 9);
        let mut foreign_arity = invocation.clone();
        foreign_arity.argc = Some(1);
        let mut probe = invocation.clone();
        probe.existence_probe = true;
        for foreign in [ordinary, foreign_name, foreign_span, foreign_arity, probe] {
            assert!(issue(&foreign, SourceCommandSlotPresence::absent()).is_none());
        }
        let diagnostic = analysis
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.unresolved_math_function().is_some())
            .unwrap();
        assert!(diagnostic.unresolved_command().is_none());
        assert!(diagnostic.required_package_key().is_none());
    }
}

mod user_source_call_controls {
    use tcl_compiler::analyser::SourceUnresolvedMathFunctionSubject;
    use tcl_compiler::analyser::SourceUserCallAritySubject;
    use tcl_compiler::analyser::*;

    use tcl_compiler::analyser::{Analyser, ResolvedAnalysisInput};

    #[test]
    fn conditional_user_signature_keeps_real_alias_prefix_and_written_extents() {
        crate::install_surfaces();
        for logical in [false, true] {
            let source =
                "proc target {a b c} {}; interp alias {} selected {} target first second; selected";
            let profile = if logical {
                tcl_dialect::DialectProfile::plain_tcl()
            } else {
                tcl_dialect::DialectProfile::find("tcl8.6").unwrap()
            };
            let input = ResolvedAnalysisInput::new(
                profile,
                profile,
                tcl_registry::model::ingress::resolve_environment("tcl8.6")
                    .default_context_registry(),
                tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
            );
            let result = Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(source, "tcl");
            let subject = result
                .diagnostics
                .iter()
                .find_map(|diagnostic| diagnostic.user_source_arity())
                .unwrap();
            assert_eq!(subject.is_logical_source(), logical);
            assert_eq!(subject.captured_argument_count(), 2);
            assert_eq!(subject.declared_arity().min, 3);
            assert_eq!(subject.original_words().len(), 1);
            assert!(subject.matches_source(source, &result));
            assert!(!subject.matches_source(&format!("{source} changed"), &result));
            assert!(subject.obligations().contains(
                &tcl_compiler::command_binding::SourceCommandTransitionObligation::UnavailableActualLookup
            ));
            let complete = Analyser::new()
                .with_resolved_input(input)
                .analyse(&format!("{source} third"), "tcl");
            assert!(
                !complete
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.user_source_arity().is_some())
            );
        }
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn literal_sigil_head_uses_original_word_and_deleted_target_cannot_reissue() {
        crate::install_surfaces();
        let source = "proc {$literal} {a b} {}; {$literal} one";
        let result = Analyser::new().analyse(source, "tcl8.6");
        let subject = result
            .diagnostics
            .iter()
            .find_map(|diagnostic| diagnostic.user_source_arity())
            .unwrap();
        assert_eq!(subject.original_words().len(), 2);
        assert!(subject.matches_source(source, &result));
        let deleted = "proc target {a b} {}; rename target {}; target one";
        let result = Analyser::new().analyse(deleted, "tcl8.6");
        assert!(
            SourceUserCallAritySubject::capture(
                deleted,
                &result,
                u32::try_from(deleted.rfind("target").unwrap()).unwrap()
            )
            .is_none()
        );
    }
}
