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

//! Moved from `tcl-compiler/src/command_binding/source_declared_command.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::analyser::types::AnalysisResult;
use tcl_compiler::registry_invocation::source_structure::source_declared_command_words;

fn last_command(source: &str, analysis: &AnalysisResult) -> tcl_source::segment::SegmentedCommand {
    tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        analysis.body_lexer_config.unwrap(),
    )
    .into_iter()
    .last()
    .unwrap()
}

#[test]
fn original_declared_words_keep_roles_provenance_and_direct_ordinals() {
    crate::install_surfaces();
    // naming.source.original-declared-command-word-contract
    // docs/design/analysis/name-resolution-proofs/source-original-declared-command-word-contract.md
    let source = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub select {?kind? expression:expr}\n# tcl-lsp: stubs-end\nselect {$value + 1}";
    for profile in ["tcl8.6", "tcl9.0", "tcl"] {
        let analysis = Analyser::new().analyse(source, profile);
        let command = last_command(source, &analysis);
        let receipt = source_declared_command_words(source, &analysis, &command).expect(profile);
        assert_eq!(
            receipt.descriptor().provenance(),
            tcl_dialect::model::Provenance::Document
        );
        assert_eq!(receipt.original_head().bytes(), b"select");
        assert_eq!(receipt.source_arity(), Some(tcl_registry::Arity::new(1, 2)));
        assert_eq!(
            receipt.supplied_argument_roles(),
            Some(vec![(0, tcl_registry::ArgRole::Expr)])
        );
        assert_eq!(receipt.written_argument(0), Some(0));
        assert_eq!(receipt.written_argument(1), None);
        assert_eq!(
            receipt.argument_word(0).unwrap().image(),
            &tcl_lexer::SourceImage::document(source)
        );
        assert!(
            source_declared_command_words(&(source.to_owned() + " "), &analysis, &command)
                .is_none()
        );
    }
}

#[test]
fn original_declared_script_bodies_keep_source_roles_without_timing_authority() {
    crate::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    use tcl_compiler::registry_invocation::OriginalSourceScriptPurpose;
    let source = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub hold {?kind? script:body}\n# tcl-lsp: stubs-end\nhold {\n# café 😀 \\\nputs hidden\n}";
    for profile in ["tcl8.6", "tcl9.0", "tcl"] {
        let analysis = Analyser::new().analyse(source, profile);
        let command = last_command(source, &analysis);
        let words = source_declared_command_words(source, &analysis, &command).unwrap();
        let bodies = words.source_script_bodies_for(OriginalSourceScriptPurpose::Syntax);
        let [body] = bodies.as_slice() else {
            panic!("{profile}: {bodies:?}");
        };
        assert_eq!(body.original_container(), words.argument_word(0).unwrap());
        assert_eq!(body.source_words(), &words);
        assert_eq!(
            source.get(body.content_span().as_range()),
            Some("\n# café 😀 \\\nputs hidden\n")
        );
        assert!(body.matches_source(
            &tcl_lexer::SourceImage::document(source),
            analysis.body_lexer_config.unwrap()
        ));
        assert!(
            body.matches_context(&analysis.resolved_input.as_ref().unwrap().context_registry())
        );
        assert!(
            words
                .source_script_bodies_for(OriginalSourceScriptPurpose::PotentialEvaluation)
                .is_empty(),
            "a declared Body role supplies no timing"
        );
        assert!(!body.matches_source(
            &tcl_lexer::SourceImage::document(&format!("{source} ")),
            analysis.body_lexer_config.unwrap()
        ));
        let mut stale = analysis.clone();
        stale.resolved_input = None;
        assert!(source_declared_command_words(source, &stale, &command).is_none());
    }
}

#[test]
fn original_declared_script_bodies_refuse_dynamic_cooked_and_shadowed_geometry() {
    crate::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    use tcl_compiler::registry_invocation::OriginalSourceScriptPurpose;
    for suffix in [
        "hold $script",
        "hold [list x]",
        r#"hold "\u0023 note\nputs hidden""#,
        "hold prefix{body}",
    ] {
        let source = format!(
            "# tcl-lsp: stubs-begin\n# tcl-lsp: stub hold {{script:body}}\n# tcl-lsp: stubs-end\n{suffix}"
        );
        let analysis = Analyser::new().analyse(&source, "tcl8.6");
        let command = last_command(&source, &analysis);
        let words = source_declared_command_words(&source, &analysis, &command).unwrap();
        assert!(
            words
                .source_script_bodies_for(OriginalSourceScriptPurpose::Syntax)
                .is_empty(),
            "{suffix}"
        );
    }
    let source = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub hold {script:body}\n# tcl-lsp: stubs-end\nproc hold {value} {}\nhold {\n# note \\\nputs hidden\n}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert!(
        source_declared_command_words(source, &analysis, &last_command(source, &analysis))
            .is_none()
    );
}

#[test]
fn original_declared_words_refuse_replacements_and_builtin_trait_donation() {
    crate::install_surfaces();
    // naming.source.original-declared-command-word-contract
    // docs/design/analysis/name-resolution-proofs/source-original-declared-command-word-contract.md
    let source = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub expr {value}\n# tcl-lsp: stubs-end\nexpr {$value + 1}";
    for profile in ["tcl8.6", "tcl9.0", "tcl"] {
        let analysis = Analyser::new().analyse(source, profile);
        let command = last_command(source, &analysis);
        let receipt = source_declared_command_words(source, &analysis, &command).expect(profile);
        assert_eq!(
            receipt.supplied_argument_roles(),
            Some(vec![(0, tcl_registry::ArgRole::Value)])
        );
        assert!(
            tcl_compiler::registry_invocation::source_structure::source_registry_words(
                source, &analysis, &command
            )
            .is_none()
        );
        for suffix in [
            "proc expr {args} {}; expr {$value + 1}",
            "rename expr {}; expr {$value + 1}",
            "expr {*}{one two}",
            "$selected {$value + 1}",
        ] {
            let changed = format!(
                "# tcl-lsp: stubs-begin\n# tcl-lsp: stub expr {{value}}\n# tcl-lsp: stubs-end\n{suffix}"
            );
            let result = Analyser::new().analyse(&changed, profile);
            assert!(
                source_declared_command_words(&changed, &result, &last_command(&changed, &result))
                    .is_none(),
                "{profile}: {suffix}"
            );
        }
    }
}

#[test]
fn original_declared_words_use_current_contracts_in_every_document_ingress() {
    crate::install_surfaces();
    // naming.source.original-declared-command-word-contract
    // docs/design/analysis/name-resolution-proofs/source-original-declared-command-word-contract.md
    let source = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub check {expression:expr}\n# tcl-lsp: stubs-end\ncheck {$value + 1}";
    let config =
        tcl_lexer::LexerConfig::for_file_grammar(tcl_dialect::DialectProfile::plain_tcl().grammar);
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
    let results = [
        Analyser::new().analyse(source, "tcl8.6"),
        Analyser::new()
            .analyse_chunked(source, vec![commands.clone()], "tcl8.6")
            .0,
        Analyser::new().analyse_commands(source, &commands, "tcl8.6", true),
    ];
    for analysis in results {
        let receipt =
            source_declared_command_words(source, &analysis, &last_command(source, &analysis))
                .unwrap();
        assert_eq!(
            receipt.descriptor().provenance(),
            tcl_dialect::model::Provenance::Document
        );
        assert_eq!(
            receipt.supplied_argument_roles(),
            Some(vec![(0, tcl_registry::ArgRole::Expr)])
        );
    }
}

fn command_at(
    source: &str,
    analysis: &AnalysisResult,
    fragment: &str,
) -> tcl_source::segment::SegmentedCommand {
    tcl_source::segment::segment_commands_with_offset_and_config(
        fragment,
        u32::try_from(source.find(fragment).unwrap()).unwrap(),
        analysis.body_lexer_config.unwrap(),
    )
    .remove(0)
}

fn logical_receipt_at(
    source: &str,
    fragment: &str,
) -> (AnalysisResult, tcl_source::segment::SegmentedCommand) {
    let analysis = Analyser::new().analyse(source, "tcl");
    let command = command_at(source, &analysis, fragment);
    (analysis, command)
}

#[test]
fn original_declared_words_retain_qualified_and_nested_procedure_scope() {
    crate::install_surfaces();
    // naming.source.original-declared-command-word-contract
    // docs/design/analysis/name-resolution-proofs/source-original-declared-command-word-contract.md
    use tcl_compiler::command_binding::{
        OriginalDeclaredSourceBodyFrame, OriginalDeclaredSourceObligation,
    };
    let prefix = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub check {value}\n# tcl-lsp: stubs-end\n# tcl-lsp: stubs-begin\n# tcl-lsp: stub ::N::check {expression:expr}\n# tcl-lsp: stubs-end\n";
    for definition in [
        "proc ::N::p {} {check {$value + 1}}",
        "proc ::N::p {} {if {1} {check {$value + 1}}}",
        "proc ::N::p {} {proc q {} {check {$value + 1}}}",
    ] {
        let source = format!("{prefix}{definition}");
        let (analysis, command) = logical_receipt_at(&source, "check {$value + 1}");
        let receipt =
            source_declared_command_words(&source, &analysis, &command).expect(definition);
        let scope = receipt.logical_body_context().expect(definition);
        assert_eq!(
            scope.frame_recipe(),
            OriginalDeclaredSourceBodyFrame::Procedure
        );
        assert_eq!(scope.namespace_recipe().as_segments()[0].as_bytes(), b"N");
        assert_eq!(receipt.descriptor().name, "::N::check");
        assert_eq!(
            receipt.supplied_argument_roles(),
            Some(vec![(0, tcl_registry::ArgRole::Expr)])
        );
        assert_eq!(receipt.written_argument(0), Some(0));
        assert_eq!(
            scope.body().original_container().image(),
            &tcl_lexer::SourceImage::document(&source)
        );
        assert!(
            receipt
                .obligations()
                .contains(&OriginalDeclaredSourceObligation::DeferredLogicalBodyApplicability)
        );
        assert!(
            tcl_compiler::registry_invocation::source_structure::source_registry_words(
                &source, &analysis, &command
            )
            .is_none()
        );
        assert!(
            source_declared_command_words(&(source.clone() + " "), &analysis, &command).is_none()
        );
    }
}

#[test]
fn original_declared_body_scope_keeps_global_fallback_without_root_stamping() {
    crate::install_surfaces();
    // naming.source.original-declared-command-word-contract
    // docs/design/analysis/name-resolution-proofs/source-original-declared-command-word-contract.md
    for (definition, namespace) in [
        ("proc p {} {check {argument}}", None),
        ("proc ::N::p {} {check {argument}}", Some("N")),
    ] {
        let source = format!(
            "# tcl-lsp: stubs-begin\n# tcl-lsp: stub check {{value}}\n# tcl-lsp: stubs-end\n{definition}"
        );
        let (analysis, command) = logical_receipt_at(&source, "check {argument}");
        let receipt =
            source_declared_command_words(&source, &analysis, &command).expect(definition);
        let scope = receipt.logical_body_context().unwrap();
        assert_eq!(receipt.descriptor().name, "check");
        assert_eq!(
            receipt.supplied_argument_roles(),
            Some(vec![(0, tcl_registry::ArgRole::Value)])
        );
        match namespace {
            Some(name) => assert_eq!(
                scope.namespace_recipe().as_segments()[0].as_bytes(),
                name.as_bytes()
            ),
            None => assert!(scope.namespace_recipe().is_root()),
        }
    }
}

#[test]
fn original_declared_words_retain_static_namespace_source_ancestry() {
    crate::install_surfaces();
    // naming.source.original-declared-command-word-contract
    // docs/design/analysis/name-resolution-proofs/source-original-declared-command-word-contract.md
    use tcl_compiler::command_binding::OriginalDeclaredSourceBodyFrame;
    for (definition, expected) in [
        ("namespace eval ::N {check {$value + 1}}", vec!["N"]),
        (
            "namespace eval ::N {namespace eval child {check {$value + 1}}}",
            vec!["N", "child"],
        ),
        (
            "namespace eval ::N {proc p {} {check {$value + 1}}}",
            vec!["N"],
        ),
    ] {
        let name = format!("::{}::check", expected.join("::"));
        let source = format!(
            "# tcl-lsp: stubs-begin\n# tcl-lsp: stub {name} {{expression:expr}}\n# tcl-lsp: stubs-end\n{definition}"
        );
        let (analysis, command) = logical_receipt_at(&source, "check {$value + 1}");
        let receipt =
            source_declared_command_words(&source, &analysis, &command).expect(definition);
        let scope = receipt.logical_body_context().unwrap();
        let namespace: Vec<_> = scope
            .namespace_recipe()
            .as_segments()
            .iter()
            .map(tcl_core_types::NameBytes::as_bytes)
            .collect();
        assert_eq!(
            namespace,
            expected.into_iter().map(str::as_bytes).collect::<Vec<_>>()
        );
        assert_eq!(
            scope.frame_recipe(),
            if definition.contains("proc p") {
                OriginalDeclaredSourceBodyFrame::Procedure
            } else {
                OriginalDeclaredSourceBodyFrame::Namespace
            }
        );
        assert_eq!(receipt.descriptor().name, name);
        assert_eq!(
            scope.scope_name_input().unwrap().original_word().image(),
            &tcl_lexer::SourceImage::document(&source)
        );
    }
}

#[test]
fn original_declared_body_scope_refuses_unowned_names_and_known_replacements() {
    crate::install_surfaces();
    // naming.source.original-declared-command-word-contract
    // docs/design/analysis/name-resolution-proofs/source-original-declared-command-word-contract.md
    let prefix = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub check {expression:expr}\n# tcl-lsp: stubs-end\n# tcl-lsp: stubs-begin\n# tcl-lsp: stub ::N::check {expression:expr}\n# tcl-lsp: stubs-end\n";
    for body in [
        "proc ::N::p {} {proc check {args} {}; check {$value + 1}}",
        "proc ::N::p {} {rename check {}; check {$value + 1}}",
        "namespace eval $unknown {check {$value + 1}}",
        "namespace eval [set name ::N] {check {$value + 1}}",
        "set data {check {$value + 1}}",
        "namespace inscope ::N {check {$value + 1}}",
    ] {
        let source = format!("{prefix}{body}");
        let (analysis, command) = logical_receipt_at(&source, "check {$value + 1}");
        assert!(
            source_declared_command_words(&source, &analysis, &command).is_none(),
            "{body}"
        );
    }
    let source =
        format!("{prefix}namespace eval ::N {{proc ::check {{args}} {{}}}}\ncheck {{$value + 1}}");
    let analysis = Analyser::new().analyse(&source, "tcl");
    assert!(
        source_declared_command_words(&source, &analysis, &last_command(&source, &analysis))
            .is_none()
    );
}

#[test]
fn original_declared_words_require_the_authentic_stub_block() {
    crate::install_surfaces();
    // naming.source.original-declared-command-word-contract
    // docs/design/analysis/name-resolution-proofs/source-original-declared-command-word-contract.md
    for profile in ["tcl8.6", "tcl9.0", "tcl"] {
        let orphan = "# tcl-lsp: stub check {expression:expr}\ncheck {$value + 1}";
        let analysis = Analyser::new().analyse(orphan, profile);
        assert!(
            source_declared_command_words(orphan, &analysis, &last_command(orphan, &analysis),)
                .is_none()
        );
        let framed = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub check {expression:expr}\n# tcl-lsp: stubs-end\ncheck {$value + 1}";
        let analysis = Analyser::new().analyse(framed, profile);
        let receipt =
            source_declared_command_words(framed, &analysis, &last_command(framed, &analysis))
                .expect(profile);
        assert_eq!(receipt.descriptor().name, "check");
        assert_eq!(
            receipt.supplied_argument_roles(),
            Some(vec![(0, tcl_registry::ArgRole::Expr)])
        );
        assert_eq!(
            receipt.argument_word(0).unwrap().image(),
            &tcl_lexer::SourceImage::document(framed)
        );
    }
}
