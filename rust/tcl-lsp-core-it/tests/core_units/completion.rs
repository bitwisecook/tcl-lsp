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

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_dialect::model::{Family, SurfaceLayer};
use tcl_lexer::{SourceImage, Span};
use tcl_lsp_core::completion::{CompletionItem, CompletionKind, completions};
use tcl_lsp_core::workspace_index::WorkspaceIndex;
use tcl_names::word::SignatureSourceNameKey;
use tcl_registry::CommandRegistry;

fn analyse(source: &str) -> AnalysisResult {
    Analyser::new().analyse(source, "tcl8.6").clone()
}

fn analyse_for(source: &str, environment: &str) -> AnalysisResult {
    let mut analyser = Analyser::new();
    let input = analyser
        .prepare_analysis_input(environment)
        .expect("test environment has a complete analysis input");
    analyser = analyser.with_resolved_input(input);
    analyser.analyse(source, environment).clone()
}

fn analyse9(source: &str) -> AnalysisResult {
    Analyser::new().analyse(source, "tcl9.0").clone()
}

fn irules_registry() -> CommandRegistry {
    let mut registry = CommandRegistry::build_default();
    registry.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    registry
}

fn variable_completions(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    _head: &str,
    _trigger: char,
) -> Vec<CompletionItem> {
    completions(
        source,
        line,
        character,
        analysis,
        analysis.resolved_registry(),
        None,
        analysis
            .resolved_profile()
            .unwrap_or_else(tcl_dialect::DialectProfile::plain_tcl),
    )
}

fn public_completions_at(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Vec<CompletionItem> {
    completions(
        source,
        line,
        character,
        analysis,
        analysis.resolved_registry(),
        None,
        analysis
            .resolved_profile()
            .unwrap_or_else(tcl_dialect::DialectProfile::plain_tcl),
    )
}

fn source_completions_at(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Vec<CompletionItem> {
    completions(
        source,
        line,
        character,
        analysis,
        None,
        None,
        analysis
            .resolved_profile()
            .unwrap_or_else(tcl_dialect::DialectProfile::plain_tcl),
    )
    .into_iter()
    .filter(|item| {
        item.kind == CompletionKind::Function
            && item
                .sort_text
                .as_deref()
                .is_some_and(|sort| sort.starts_with("A0"))
    })
    .collect()
}

fn inserted_slot(
    item: &CompletionItem,
    config: tcl_lexer::LexerConfig,
    policy: tcl_syntax::naming::NamePolicyProtocol,
) -> tcl_core_types::ByteCommandSlot {
    let image = SourceImage::document(&item.insert_text);
    let command = tcl_lexer::native_script_words_in(
        image,
        Span::new(0, u32::try_from(item.insert_text.len()).unwrap()),
        config,
    )
    .unwrap();
    assert_eq!(command.commands.len(), 1);
    assert_eq!(command.commands[0].words.len(), 1);
    let key = SignatureSourceNameKey::from_original_native_word(
        &command.commands[0].words[0],
        tcl_syntax::word_rules::WordValueRules::from_config(&config),
        policy,
    )
    .unwrap();
    tcl_compiler::signature_scan::scope::SignatureSourceCommand::procedure_from_key(
        &tcl_names::namespace::SignatureNamespaceScope::C(
            tcl_core_types::ByteNamespacePath::root(),
        ),
        &key,
    )
    .unwrap()
    .slot()
    .clone()
}

mod configured_receiver_completion_tests {
    use super::*;

    #[test]
    fn generated_member_completion_requires_current_property_source_and_registry() {
        crate::install_surfaces();
        let source = "oo::configurable create C {property p}\nset object [C new]\n$object conf";
        let analysis = Analyser::new().analyse(source, "tcl");
        let character =
            u32::try_from(source.lines().last().unwrap().encode_utf16().count()).unwrap();
        let items = completions(
            source,
            2,
            character,
            &analysis,
            analysis.resolved_registry(),
            None,
            analysis.resolved_profile().unwrap(),
        );
        let configure = items
            .iter()
            .find(|item| item.label == "configure")
            .expect("generated configure method for declared property");
        assert_eq!(configure.insert_text, "configure");
    }
    #[test]
    fn logical_array_completion_keeps_original_literal_data_and_computed_index_syntax() {
        crate::install_surfaces();
        let source = "set {arr($literal)} ONE\nset {arr([list redirected])} TWO\nset {arr(\\x41)} THREE\nset {arr(key)} KEY\nset value $arr($computed)\nputs $arr(";
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let selected = tcl_registry::model::ingress::resolve_environment(environment);
            let config = tcl_lexer::LexerConfig::for_profile(Some(selected.analyser_profile()));
            let analysis = Analyser::new()
                .with_resolved_input(tcl_compiler::analyser::ResolvedAnalysisInput::new(
                    profile,
                    profile,
                    selected.default_context_registry(),
                    config,
                ))
                .analyse(source, "display only");
            let items = variable_completions(source, 5, 10, &analysis, "arr(", '$');
            for reference in [
                "${arr($literal)}",
                "${arr([list redirected])}",
                "${arr(\\x41)}",
                "$arr(key)",
                "$arr($computed)",
            ] {
                assert!(
                    items.iter().any(|item| item.insert_text == reference),
                    "{environment}: {reference}: {items:?}"
                );
            }
            assert_eq!(
                variable_completions(&format!("#{source}"), 5, 10, &analysis, "arr(", '$'),
                [] as [CompletionItem; 0]
            );
        }
    }

    #[test]
    fn logical_member_completion_quotes_actual_selected_name_data() {
        crate::install_surfaces();
        let source = "oo::class create C {method {$literal} {} {}; export {$literal}; method {two words} {} {}}\nset o [C new]\n$o ";
        let analysis = Analyser::new().analyse(source, "tcl");
        let items = completions(
            source,
            2,
            3,
            &analysis,
            analysis.resolved_registry(),
            None,
            analysis.resolved_profile().unwrap(),
        );
        for (name, expected) in [("$literal", "{$literal}"), ("two words", "{two words}")] {
            let item = items
                .iter()
                .find(|item| item.label == name)
                .expect("actual selected method name");
            assert_eq!(item.insert_text, expected);
        }
    }
    #[test]
    fn logical_method_completion_keeps_grouped_scalar_receiver_names() {
        crate::install_surfaces();
        for (declaration, head) in [
            ("{two words}", "${two words}"),
            ("{$literal}", "${$literal}"),
        ] {
            for selector in ["longMet", "longMethd"] {
                let source = format!(
                    "oo::class create C {{method longMethod {{}} {{}}}}\nset {declaration} [C new]\n{head} {selector}"
                );
                let analysis = Analyser::new().analyse(&source, "tcl");
                let character =
                    u32::try_from(source.lines().nth(2).unwrap().encode_utf16().count()).unwrap();
                let items = completions(
                    &source,
                    2,
                    character,
                    &analysis,
                    analysis.resolved_registry(),
                    None,
                    analysis.resolved_profile().unwrap(),
                );
                assert!(
                    items.iter().any(|item| item.label == "longMethod"),
                    "{source}: {items:?}"
                );
            }
        }
    }
    #[test]
    fn logical_method_completion_keeps_whole_scalar_heads_and_current_source() {
        crate::install_surfaces();
        // naming.consumer.original-receiver-completion-domain
        // docs/design/analysis/name-resolution-proofs/original-receiver-completion-domain.md
        let source_for = |head: &str, selector: &str| {
            format!(
                "oo::class create C {{method longMethod {{}} {{}}}}\nset {{箱}} [C new]\n{head} {selector}"
            )
        };
        for selector in ["longMet", "longMethd"] {
            let source = source_for("${箱}", selector);
            let analysis = Analyser::new().analyse(&source, "tcl");
            assert!(analysis.allows_lexical_declaration_advice());
            let character =
                u32::try_from(source.lines().nth(2).unwrap().encode_utf16().count()).unwrap();
            let items = completions(
                &source,
                2,
                character,
                &analysis,
                analysis.resolved_registry(),
                None,
                analysis.resolved_profile().unwrap(),
            );
            assert!(
                items.iter().any(|item| item.label == "longMethod"),
                "{items:?}"
            );
            let changed = format!("# changed\n{source}");
            assert_eq!(
                completions(
                    &changed,
                    3,
                    character,
                    &analysis,
                    analysis.resolved_registry(),
                    None,
                    analysis.resolved_profile().unwrap()
                ),
                [] as [CompletionItem; 0]
            );
            for head in [
                "${箱}suffix",
                "${箱}[list suffix]",
                "$箱",
                "\\${箱}",
                "${箱(k)}",
                "$arr(k)",
            ] {
                let source = source_for(head, selector);
                let analysis = Analyser::new().analyse(&source, "tcl");
                let character =
                    u32::try_from(source.lines().nth(2).unwrap().encode_utf16().count()).unwrap();
                let items = completions(
                    &source,
                    2,
                    character,
                    &analysis,
                    analysis.resolved_registry(),
                    None,
                    analysis.resolved_profile().unwrap(),
                );
                assert!(
                    items.iter().all(|item| item.label != "longMethod"),
                    "{head}: {items:?}"
                );
            }
        }
    }
    #[test]
    fn logical_object_completion_keeps_selected_names_and_visibility_masks() {
        crate::install_surfaces();
        let source = "oo::class create C {method m {} {}}\nset o [C new]\noo::objdefine $o {method {two words} {} {}; method {$literal} {} {}; export {$literal}; unexport m}\n$o ";
        let analysis = Analyser::new().analyse(source, "tcl");
        let items = completions(
            source,
            3,
            3,
            &analysis,
            analysis.resolved_registry(),
            None,
            analysis.resolved_profile().unwrap(),
        );
        for (name, expected) in [("two words", "{two words}"), ("$literal", "{$literal}")] {
            let item = items
                .iter()
                .find(|item| item.label == name)
                .expect("actual per-object selected name");
            assert_eq!(item.insert_text, expected);
        }
        assert!(items.iter().all(|item| item.label != "m"));
    }
    #[test]
    fn logical_variable_completion_keeps_actual_release_reference_closers() {
        crate::install_surfaces();
        let source = "set alpha 1\nputs ${a{b}c}\n";
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        for (environment, expected_end) in [
            ("tcl8.4", 11),
            ("tcl8.5", 11),
            ("tcl8.6", 11),
            ("tcl9.0", 13),
            ("tcl9.1", 13),
            ("jim", 11),
        ] {
            let selected = tcl_registry::model::ingress::resolve_environment(environment);
            let config = tcl_lexer::LexerConfig::for_profile(Some(selected.analyser_profile()));
            let analysis = tcl_compiler::analyser::Analyser::new()
                .with_resolved_input(tcl_compiler::analyser::ResolvedAnalysisInput::new(
                    profile,
                    profile,
                    selected.default_context_registry(),
                    config,
                ))
                .analyse(source, "display only");
            assert!(analysis.allows_retained_logical_declaration_advice());
            let items = variable_completions(source, 1, 8, &analysis, "a", '{');
            let item = items
                .iter()
                .find(|item| item.insert_text == "${alpha}")
                .expect("actual Logical declared candidate");
            let edit = item.text_edit.as_ref().unwrap();
            assert_eq!(edit.start_char, 5, "{environment}");
            assert_eq!(edit.end_char, expected_end, "{environment}");
            assert_eq!(edit.new_text, "${alpha}");
        }
    }
    #[test]
    fn logical_variable_insertions_use_exact_current_reference_grammar() {
        crate::install_surfaces();
        let source = "set {a{b}c} VALUE\nset {a\\b} SLASH\nset a_\\}_closebrace BAD\nputs $";
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let selected = tcl_registry::model::ingress::resolve_environment(environment);
            let config = tcl_lexer::LexerConfig::for_profile(Some(selected.analyser_profile()));
            let analysis = Analyser::new()
                .with_resolved_input(tcl_compiler::analyser::ResolvedAnalysisInput::new(
                    profile,
                    profile,
                    selected.default_context_registry(),
                    config,
                ))
                .analyse(source, "display only");
            let items = variable_completions(source, 3, 6, &analysis, "", '$');
            assert!(
                items.iter().any(|item| item.insert_text == "${a\\b}"),
                "{environment}: {items:?}"
            );
            let nested = config.braced_var == tcl_dialect::BracedVarStyle::Tcl9Nesting;
            assert_eq!(
                items.iter().any(|item| item.insert_text == "${a{b}c}"),
                nested,
                "{environment}: {items:?}"
            );
            assert!(items.iter().all(|item| !item.label.contains("closebrace")));
            assert_eq!(
                variable_completions(&format!("#{source}"), 3, 6, &analysis, "", '$'),
                [] as [CompletionItem; 0]
            );
        }
        let source = "namespace eval N {set {a{b}c} VALUE}\nputs $";
        let selected = tcl_registry::model::ingress::resolve_environment("tcl9.1");
        let config = tcl_lexer::LexerConfig::for_profile(Some(selected.analyser_profile()));
        let analysis = Analyser::new()
            .with_resolved_input(tcl_compiler::analyser::ResolvedAnalysisInput::new(
                profile,
                profile,
                selected.default_context_registry(),
                config,
            ))
            .analyse(source, "display only");
        let items = variable_completions(source, 1, 6, &analysis, "", '$');
        assert!(
            items.iter().any(|item| item.insert_text == "${::N::a{b}c}"),
            "{items:?}"
        );
    }
    #[test]
    fn variable_cursor_completion_keeps_braced_dollars_spaces_and_edit_extent() {
        crate::install_surfaces();
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let selected = tcl_registry::model::ingress::resolve_environment("tcl9.1");
        let config = tcl_lexer::LexerConfig::for_profile(Some(selected.analyser_profile()));
        for (name, partial) in [
            ("cash$name", "cash$"),
            ("a b", "a "),
            ("scalar(open", "scalar("),
        ] {
            let source = format!("set {{{name}}} VALUE\nputs ${{{name}}}suffix");
            let analysis = Analyser::new()
                .with_resolved_input(tcl_compiler::analyser::ResolvedAnalysisInput::new(
                    profile,
                    profile,
                    selected.default_context_registry(),
                    config,
                ))
                .analyse(&source, "display only");
            let cursor = 7 + u32::try_from(partial.encode_utf16().count()).unwrap();
            let items = public_completions_at(&source, 1, cursor, &analysis);
            let spelling = format!("${{{name}}}");
            let item = items
                .iter()
                .find(|item| item.insert_text == spelling)
                .expect("original declared braced-name candidate");
            let edit = item.text_edit.as_ref().unwrap();
            assert_eq!(edit.start_char, 5);
            assert_eq!(
                edit.end_char,
                8 + u32::try_from(name.encode_utf16().count()).unwrap()
            );
            assert_eq!(edit.new_text, spelling);
            assert_eq!(
                public_completions_at(&format!("#{source}"), 1, cursor, &analysis),
                [] as [CompletionItem; 0]
            );
        }
    }
    #[test]
    fn variable_cursor_completion_rejects_non_utf16_boundaries() {
        crate::install_surfaces();
        let source = "set alpha 1\nputs ${😀alpha}";
        let analysis = Analyser::new().analyse(source, "tcl9.1");
        assert_eq!(
            public_completions_at(source, 1, 8, &analysis),
            [] as [CompletionItem; 0]
        );
        assert_eq!(
            public_completions_at(source, 1, 1000, &analysis),
            [] as [CompletionItem; 0]
        );
    }
}
mod logical_scoped_environment_tests {
    use super::*;
    #[test]
    fn logical_scoped_completion_keeps_actual_parent_body_after_reporting_region_erasure() {
        crate::install_surfaces();
        let source = "# 😀\r\n::report::defstyle st {} {\r\n    to\r\n}\r\n";
        let analysis = Analyser::new().analyse(source, "tcl");
        let cursor = source.find("    to").unwrap() + 6;
        let index = tcl_lexer::LineIndex::new_lsp(source);
        let position = index.position_at_utf16(u32::try_from(cursor).unwrap(), source);
        let items = completions(
            source,
            position.line,
            position.character.get(),
            &analysis,
            None,
            None,
            analysis.resolved_profile().unwrap(),
        );
        assert!(items.iter().any(|item| item.label == "top"));
        assert!(
            completions(
                &source.replace("st", "zz"),
                position.line,
                position.character.get(),
                &analysis,
                None,
                None,
                analysis.resolved_profile().unwrap(),
            )
            .iter()
            .all(|item| item.label != "top")
        );
    }
    #[test]
    fn logical_scoped_vocabulary_follows_genuine_alias_parent_and_known_shadow_barriers() {
        crate::install_surfaces();
        let source = "interp alias {} style {} ::report::defstyle\nstyle st {} {\n to\n}\n";
        let analysis = Analyser::new().analyse(source, "tcl");
        let cursor = source.find(" to").unwrap() + 3;
        let index = tcl_lexer::LineIndex::new_lsp(source);
        let position = index.position_at_utf16(u32::try_from(cursor).unwrap(), source);
        let items = completions(
            source,
            position.line,
            position.character.get(),
            &analysis,
            None,
            None,
            analysis.resolved_profile().unwrap(),
        );
        assert!(items.iter().any(|item| item.label == "top"));
        for prefix in [
            "namespace eval ::report {}; proc ::report::defstyle args {}\n",
            "rename ::report::defstyle {}\n",
        ] {
            let source = format!("{prefix}::report::defstyle st {{}} {{\n to\n}}\n");
            let analysis = Analyser::new().analyse(&source, "tcl");
            let cursor = source.find(" to").unwrap() + 3;
            let position = tcl_lexer::LineIndex::new_lsp(&source)
                .position_at_utf16(u32::try_from(cursor).unwrap(), &source);
            let items = completions(
                &source,
                position.line,
                position.character.get(),
                &analysis,
                None,
                None,
                analysis.resolved_profile().unwrap(),
            );
            assert!(items.iter().all(|item| item.label != "top"));
        }
    }
    #[test]
    fn scoped_vocabulary_inherits_same_source_frame_and_stops_at_genuine_procedure_body() {
        crate::install_surfaces();
        for (source, expected) in [
            ("::report::defstyle st {} {if {1} {\n to\n}}", true),
            ("::report::defstyle st {} {proc p {} {\n to\n}}", false),
        ] {
            let analysis = Analyser::new().analyse(source, "tcl");
            let cursor = source.find(" to").unwrap() + 3;
            let position = tcl_lexer::LineIndex::new_lsp(source)
                .position_at_utf16(u32::try_from(cursor).unwrap(), source);
            let items = completions(
                source,
                position.line,
                position.character.get(),
                &analysis,
                None,
                None,
                analysis.resolved_profile().unwrap(),
            );
            assert_eq!(items.iter().any(|item| item.label == "top"), expected);
        }
        let source = "puts to";
        let analysis = Analyser::new().analyse(source, "tcl");
        let items = completions(
            source,
            0,
            u32::try_from(source.encode_utf16().count()).unwrap(),
            &analysis,
            None,
            None,
            analysis.resolved_profile().unwrap(),
        );
        assert!(items.iter().all(|item| item.label != "top"));
    }
}
mod original_command_cursor_tests {
    use super::*;
    #[test]
    fn command_completion_replaces_actual_escaped_and_delimited_words() {
        crate::install_surfaces();
        for dialect in ["tcl", "tcl8.6"] {
            for (written, extends_to_eof) in [
                (r"two\ wo<|>suffix", false),
                ("{two wo<|>suffix}", false),
                ("\"two wo<|>suffix\"", false),
                ("{two wo<|>", true),
            ] {
                const HEADER: &str = "proc {two words} {} {}; ";
                let marked = format!("{HEADER}{written} remaining");
                let cursor = marked.find("<|>").unwrap();
                let source = marked.replacen("<|>", "", 1);
                let analysis = Analyser::new().analyse(&source, dialect);
                let index = tcl_lexer::LineIndex::new(&source);
                let position = index.position_at_utf16(u32::try_from(cursor).unwrap(), &source);
                let items = completions(
                    &source,
                    position.line,
                    position.character.get(),
                    &analysis,
                    None,
                    None,
                    analysis.resolved_profile().unwrap(),
                );
                let item = items
                    .iter()
                    .find(|item| item.label == "two words")
                    .expect("the actual source declaration remains a candidate");
                let edit = item.text_edit.as_ref().expect("original container edit");
                let start = u32::try_from(HEADER.encode_utf16().count()).unwrap();
                let end = if extends_to_eof {
                    u32::try_from(source.encode_utf16().count()).unwrap()
                } else {
                    start
                        + u32::try_from(written.replace("<|>", "").encode_utf16().count()).unwrap()
                };
                assert_eq!((edit.start_char, edit.end_char), (start, end));
                assert_eq!(edit.new_text, item.insert_text);
                assert!(edit.start_char < position.character.get());
                if !extends_to_eof {
                    assert!(source[end as usize..].starts_with(" remaining"));
                }
            }
        }
    }
    #[test]
    fn command_cursor_cannot_promote_data_comments_or_invalid_utf16_points() {
        crate::install_surfaces();
        for tail in ["puts {two wo<|>rds}", "# two wo<|>rds", "{*}two\\ wo<|>rds"] {
            let marked = format!("proc {{two words}} {{}} {{}}; {tail}");
            let cursor = marked.find("<|>").unwrap();
            let source = marked.replacen("<|>", "", 1);
            let analysis = Analyser::new().analyse(&source, "tcl");
            let position = tcl_lexer::LineIndex::new(&source)
                .position_at_utf16(u32::try_from(cursor).unwrap(), &source);
            assert!(
                !completions(
                    &source,
                    position.line,
                    position.character.get(),
                    &analysis,
                    None,
                    None,
                    analysis.resolved_profile().unwrap()
                )
                .iter()
                .any(|item| item.label == "two words")
            );
        }
        let source = "proc 😀name {} {}; 😀";
        let analysis = Analyser::new().analyse(source, "tcl");
        let end = tcl_lexer::LineIndex::new(source)
            .position_at_utf16(u32::try_from(source.len()).unwrap(), source);
        assert_eq!(
            completions(
                source,
                0,
                end.character.get() - 1,
                &analysis,
                None,
                None,
                analysis.resolved_profile().unwrap()
            ),
            [] as [CompletionItem; 0]
        );
    }
    #[test]
    fn switch_completion_keeps_actual_prefix_and_complete_original_container() {
        crate::install_surfaces();
        let marked = r"lsearch \x2dno<|>suffix";
        let cursor = marked.find("<|>").unwrap();
        let source = marked.replacen("<|>", "", 1);
        let analysis = Analyser::new().analyse(&source, "tcl8.6");
        let position = tcl_lexer::LineIndex::new(&source)
            .position_at_utf16(u32::try_from(cursor).unwrap(), &source);
        let items = completions(
            &source,
            0,
            position.character.get(),
            &analysis,
            None,
            None,
            analysis.resolved_profile().unwrap(),
        );
        let edit = items
            .iter()
            .find(|item| item.label == "-nocase")
            .unwrap()
            .text_edit
            .as_ref()
            .unwrap();
        assert_eq!(edit.start_char, 8);
        assert_eq!(edit.end_char, u32::try_from(source.len()).unwrap());
        assert_eq!(edit.new_text, "-nocase");
    }
}
mod original_context;
mod original_document_grammar_tests {
    use super::*;
    #[test]
    fn original_document_grammar_completion_preserves_full_source_configuration() {
        crate::install_surfaces();
        // Implementation contract: naming.core.original-document-grammar-completion
        // docs/design/analysis/name-resolution-proofs/original-document-grammar-completion.md
        let source = "\u{feff}endpoint www {\n    hsts {\n        \n    }\n}\n";
        let profile =
            tcl_registry::model::ingress::resolve_environment("sslictcl").analyser_profile();
        let context = tcl_registry::model::ingress::context_for_profile(profile);
        let analyse = |leading_bom| {
            let config = tcl_lexer::LexerConfig {
                leading_bom,
                ..tcl_lexer::LexerConfig::for_file_grammar(profile.grammar)
            };
            let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
                profile,
                profile,
                std::sync::Arc::clone(&context),
                config,
            );
            tcl_compiler::analyser::Analyser::new()
                .with_resolved_input(input)
                .analyse(source, profile.name)
        };
        let labels = |analysis: &AnalysisResult| {
            completions(source, 2, 8, analysis, None, None, profile)
                .into_iter()
                .map(|item| item.label)
                .collect::<Vec<_>>()
        };
        let skipping = analyse(tcl_lexer::LeadingBom::Skip);
        let nested = labels(&skipping);
        assert!(nested.iter().any(|label| label == "max-age"), "{nested:?}");
        assert!(
            !nested.iter().any(|label| label == "endpoint"),
            "{nested:?}"
        );
        let literal = analyse(tcl_lexer::LeadingBom::Content);
        let root = labels(&literal);
        assert!(root.iter().any(|label| label == "endpoint"), "{root:?}");
        assert!(!root.iter().any(|label| label == "max-age"), "{root:?}");
    }
}
mod original_expression_completion_tests {
    use super::*;
    #[test]
    fn incomplete_nested_expression_offers_math_functions() {
        crate::install_surfaces();
        let source = "set a [expr {si\n";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let items = completions(
            source,
            0,
            15,
            &analysis,
            analysis.resolved_registry(),
            None,
            analysis.resolved_profile().unwrap(),
        );
        assert!(items.iter().any(|item| item.label == "sin"));

        let source = "proc sizzler {} {}\nset a [expr {si\n";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let items = completions(
            source,
            1,
            15,
            &analysis,
            analysis.resolved_registry(),
            None,
            analysis.resolved_profile().unwrap(),
        );
        assert!(items.iter().any(|item| item.label == "sin"));
        assert!(!items.iter().any(|item| item.label == "sizzler"));
    }
    #[test]
    fn incomplete_root_expression_offers_registry_math_functions() {
        crate::install_surfaces();
        for (source, needle, expected) in [
            ("if {ma\n", "ma", true),
            ("expr {si\n", "si", true),
            ("proc if args {}; if {ma\n", "ma", false),
            ("set data {ma\n", "ma", false),
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let cursor = u32::try_from(source.rfind(needle).unwrap() + needle.len()).unwrap();
            let items = completions(
                source,
                0,
                cursor,
                &analysis,
                analysis.resolved_registry(),
                None,
                analysis.resolved_profile().unwrap(),
            );
            assert_eq!(
                items
                    .iter()
                    .any(|item| item.detail.as_deref() == Some("expr math function")),
                expected,
                "{source}"
            );
        }
    }
    #[test]
    fn original_expression_completion_does_not_borrow_a_shadowed_role() {
        crate::install_surfaces();
        for (source, expected) in [
            ("expr {si}", true),
            ("proc expr args {}; expr {si}", false),
            ("set data {si}", false),
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let cursor = u32::try_from(source.rfind("si").unwrap() + 2).unwrap();
            let registry = analysis.resolved_registry().unwrap();
            let items = completions(
                source,
                0,
                cursor,
                &analysis,
                Some(registry),
                None,
                analysis.resolved_profile().unwrap(),
            );
            assert_eq!(
                items
                    .iter()
                    .any(|item| item.detail.as_deref() == Some("expr math function")),
                expected,
                "{source}"
            );
        }
    }
}
mod original_opaque {
    use super::*;

    mod tests {
        use super::*;
        fn complete(marked: &str) -> Vec<CompletionItem> {
            let cursor = u32::try_from(marked.find("<|>").expect("cursor marker")).unwrap();
            let source = marked.replacen("<|>", "", 1);
            let analysis = Analyser::new().analyse(&source, "sslictcl");
            let position = tcl_lexer::LineIndex::new(&source).position_at_utf16(cursor, &source);
            completions(
                &source,
                position.line,
                position.character.get(),
                &analysis,
                analysis.resolved_registry(),
                None,
                analysis.resolved_profile().unwrap(),
            )
        }
        #[test]
        fn opaque_command_authoring_offers_registry_without_parent_or_binding_advice() {
            crate::install_surfaces();
            let source = "# 😀\nsslictcl 1\npolicy baseline {\n check bespoke {\n  predicate {\n   se<|>\n  }\n }\n}\n";
            let items = complete(source);
            let set = items
                .iter()
                .find(|item| item.label == "set")
                .expect("ordinary command authoring");
            let edit = set.text_edit.as_ref().unwrap();
            assert_eq!((edit.start_char, edit.end_char), (3, 5));
            assert_eq!(edit.new_text, "set");
            let all = complete(&source.replace("se<|>", "<|>"));
            for prohibited in ["severity", "sslictcl", "policy", "endpoint", "my", "self"] {
                assert!(
                    !all.iter().any(|item| item.label == prohibited),
                    "{prohibited}: {all:?}"
                );
            }
            for body in [
                "set x se<|>",
                "set known value\n puts $kn<|>",
                "set data {se<|>}",
                "# se<|>",
            ] {
                let marked = source.replace("se<|>", body);
                assert!(complete(&marked).is_empty(), "{body}");
            }
        }
        #[test]
        fn opaque_command_authoring_public_entry_keeps_current_source_and_opt_in() {
            crate::install_surfaces();
            let source = "policy p {check c {predicate {set banner 😀; se}}}";
            let analysis = Analyser::new().analyse(source, "sslictcl");
            let profile = analysis.resolved_profile().unwrap();
            let cursor = u32::try_from(source.find("; se").unwrap() + 4).unwrap();
            let position = tcl_lexer::LineIndex::new(source).position_at_utf16(cursor, source);
            let query = |text: &str, character: u32, offer: bool| {
                super::super::completions(
                    text,
                    0,
                    character,
                    &analysis,
                    analysis.resolved_registry().filter(|_| offer),
                    None,
                    profile,
                )
            };
            assert!(
                query(source, position.character.get(), true)
                    .iter()
                    .any(|item| item.label == "set")
            );
            assert_eq!(
                query(source, position.character.get(), false),
                [] as [CompletionItem; 0]
            );
            assert_eq!(
                query(
                    &source.replace("banner", "marker"),
                    position.character.get(),
                    true
                ),
                [] as [CompletionItem; 0]
            );
            // The astral character starts at UTF16 column41;42 splits its pair.
            assert_eq!(query(source, 42, true), [] as [CompletionItem; 0]);
        }
        #[test]
        fn opaque_command_authoring_refuses_lookalike_data_through_public_completion() {
            crate::install_surfaces();
            for marked in [
                "set data {se<|>}",
                "policy p {check c {message {se<|>}}}",
                "policy p {check c {$head {se<|>}}}",
                "policy p {check c {{*}predicate {se<|>}}}",
                "policy p {check c {predicate {*}{se<|>}}}",
                "policy p {check c {predicate \"s\\x65<|>\"}}",
                "policy p {check c {predicate \"se<|>$suffix\"}}",
                "policy p {check c {predicate {se<|>} extra}}",
            ] {
                let items = complete(marked);
                assert!(
                    !items.iter().any(|item| item.label == "set"),
                    "opaque-looking data must not donate command authoring: {marked}: {items:?}"
                );
            }
        }
        #[test]
        fn opaque_command_authoring_replaces_the_whole_word_after_same_line_utf16() {
            crate::install_surfaces();
            let marked = "policy p {check c {predicate {set banner 😀; se<|>suffix}}}";
            let items = complete(marked);
            let item = items
                .iter()
                .find(|item| item.label == "set")
                .expect("actual opaque command authoring");
            let edit = item.text_edit.as_ref().unwrap();
            assert_eq!((edit.start_char, edit.end_char), (45, 53));
            let source = marked.replacen("<|>", "", 1);
            let mut after = source.encode_utf16().collect::<Vec<_>>();
            after.splice(
                usize::try_from(edit.start_char).unwrap()..usize::try_from(edit.end_char).unwrap(),
                edit.new_text.encode_utf16(),
            );
            assert_eq!(
                String::from_utf16(&after).unwrap(),
                "policy p {check c {predicate {set banner 😀; set}}}"
            );
        }
    }
}
mod original_package_completion_tests {
    use super::*;
    #[test]
    fn original_package_completion_uses_retained_context_and_ignores_reported_names() {
        crate::install_surfaces();
        // Implementation contract: naming.core.original-package-completion-advice
        // docs/design/analysis/name-resolution-proofs/original-package-completion-advice.md
        let source = "package require Tk\nbutt\n";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        assert!(analysis.package_requires[0].original_name.is_some());
        analysis.package_requires[0].name = "Other".to_owned();
        let wrong_profile = tcl_dialect::DialectProfile::find("f5-irules").unwrap();
        let items = completions(
            source,
            1,
            4,
            &analysis,
            analysis.resolved_registry(),
            None,
            wrong_profile,
        );
        assert!(items.iter().any(|item| item.label == "button"));
        assert_eq!(
            completions(
                &format!("{source} "),
                1,
                4,
                &analysis,
                analysis.resolved_registry(),
                None,
                wrong_profile
            ),
            [] as [CompletionItem; 0]
        );
        let plain_source = "package require Tk\nbutt\n";
        let plain = Analyser::new().analyse(plain_source, "tcl9.1");
        let items = completions(
            plain_source,
            1,
            4,
            &plain,
            plain.resolved_registry(),
            None,
            tcl_dialect::DialectProfile::find("tcl9.1").unwrap(),
        );
        assert!(items.iter().any(|item| item.label == "button"));
    }
}
mod original_proc_completion_tests {
    use super::*;

    #[test]
    fn document_completion_unicode_uses_the_selected_ingress_recipe() {
        crate::install_surfaces();
        for engine in ["tcl8.4", "tcl8.5", "tcl9.0", "tcl9.1"] {
            let source = "proc café😀 {} {}\ncaf";
            let analysis = Analyser::new().analyse(source, engine);
            let declaration = analysis.original_procedure_declarations().next().unwrap();
            let items = source_completions_at(source, 1, 3, &analysis);
            assert_eq!(items.len(), 1, "{engine}");
            assert_eq!(
                inserted_slot(
                    &items[0],
                    declaration.name_input().lexer_config(),
                    declaration.name().policy()
                ),
                *declaration.name().slot(),
                "{engine}"
            );
        }
    }
    #[test]
    fn eda_proc_completion_uses_the_selected_authored_tcl_layer() {
        crate::install_surfaces();
        let source = "proc greet {value} {return $value}\ngre";
        let analysis = Analyser::new().analyse(source, "xilinx-eda-tcl");
        assert!(!analysis.allows_lexical_declaration_advice());
        let declaration = analysis.original_procedure_declarations().next().unwrap();
        let policy = declaration.name().policy();
        assert_eq!(
            policy.authority(),
            tcl_syntax::naming::NamePolicyAuthority::AuthoredSimulation
        );
        assert_eq!(
            policy.recipe(),
            tcl_syntax::naming::NativeNameProtocol::C(tcl_dialect::TclVersion::V8_5)
        );
        let expected = declaration.name().slot().clone();
        let items = source_completions_at(source, 1, 3, &analysis);
        assert_eq!(items.len(), 1, "{items:?}");
        assert_eq!(items[0].label, "greet");
        assert_eq!(
            inserted_slot(&items[0], analysis.body_lexer_config.unwrap(), policy),
            expected
        );
    }
    #[test]
    fn logical_proc_completion_inserts_original_headers_after_report_labels_change() {
        crate::install_surfaces();
        let source = "namespace eval N {proc helper {arg} {return $arg}}\nhel";
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl");
        let original = source_completions_at(source, 1, 3, &analysis);
        assert_eq!(original.len(), 1);
        assert_eq!(original[0].label, "helper");
        assert_eq!(original[0].insert_text, "::N::helper");
    }
    #[test]
    fn moved_and_deleted_completions_use_conditional_source_publication_slots() {
        crate::install_surfaces();
        let source =
            "proc old {value} {}; proc deleted {} {}; rename old moved; rename deleted {}\n";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        // naming.source.original-procedure-publications
        // docs/design/analysis/name-resolution-proofs/source-original-procedure-publications.md
        let items = source_completions_at(source, 1, 0, &analysis);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "moved");
        assert_eq!(items[0].detail.as_deref(), Some("value"));
        assert_eq!(
            source_completions_at(&format!("{source}old"), 1, 3, &analysis),
            [] as [CompletionItem; 0]
        );
        let policy = analysis
            .original_procedure_declarations()
            .next()
            .unwrap()
            .name()
            .policy();
        assert_eq!(
            inserted_slot(&items[0], analysis.body_lexer_config.unwrap(), policy)
                .simple
                .as_bytes(),
            b"moved"
        );
    }

    #[test]
    fn original_hosted_proc_completion_preserves_source_candidates_without_a_native_recipe() {
        crate::install_surfaces();
        let source = "proc greet {value} {return $value}\ngre";
        let analysis = Analyser::new().analyse(source, "f5-irules");
        assert!(!analysis.allows_lexical_declaration_advice());
        assert!(analysis.has_original_vendor_source_names());
        assert_eq!(analysis.original_vendor_procedure_declarations().count(), 1);
        let items = source_completions_at(source, 1, 3, &analysis);
        assert_eq!(items.len(), 1, "{items:?}");
        assert_eq!(items[0].label, "greet");
        assert_eq!(items[0].insert_text, "greet");
        assert!(
            items[0]
                .detail
                .as_deref()
                .unwrap()
                .starts_with("Source declaration:")
        );
    }
    #[test]
    fn original_vendor_command_completion_keeps_owned_unknown_names_out_of_suggestions() {
        crate::install_surfaces();
        // Implementation contract: naming.vendor.original-source-declaration-consumers
        // docs/design/analysis/name-resolution-proofs/vendor-original-source-declaration-consumers.md
        let source = "proc helper {argument} {return $argument}\nproc p\\uD800 {} {}\nhel";
        let analysis = Analyser::new().analyse(source, "f5-iapps");
        assert_eq!(analysis.original_vendor_procedure_declarations().count(), 2);
        let profile = tcl_lsp_core::profile_for_analysis(&analysis);
        let items = completions(source, 2, 3, &analysis, None, None, profile);
        let helper = items.iter().find(|item| item.label == "helper").unwrap();
        assert!(
            helper
                .detail
                .as_deref()
                .unwrap()
                .starts_with("Source declaration:")
        );
        assert!(items.iter().all(|item| !item.label.contains("D800")));
        assert_eq!(
            completions(
                &format!("# displaced\n{source}"),
                2,
                3,
                &analysis,
                None,
                None,
                profile
            ),
            [] as [CompletionItem; 0]
        );
    }
}
mod original_properties {
    use super::*;
    fn items(
        source: &str,
        cursor: u32,
        _line: u32,
        analysis: &AnalysisResult,
        _partial: &str,
    ) -> Option<Vec<CompletionItem>> {
        let profile = analysis.resolved_profile()?;
        let position = tcl_lexer::LineIndex::new(source).position_at_utf16(cursor, source);
        let result = completions(
            source,
            position.line,
            position.character.get(),
            analysis,
            None,
            None,
            profile,
        );
        (!result.is_empty()).then_some(result)
    }
    mod source_instance_tests {
        use super::*;
        #[test]
        fn original_property_options_share_symbolic_and_captured_receiver_source_argv() {
            crate::install_surfaces();
            // naming.tcloo.original-property-accessor-source-advice
            // docs/design/analysis/name-resolution-proofs/tcloo-original-property-accessor-source-advice.md
            // naming.core.original-source-instance-completion
            // docs/design/analysis/name-resolution-proofs/core-original-source-instance-completion.md
            for source in [
                "oo::configurable create C {property readable -kind readable writable -kind writable}; set o [C new]; $o configure ",
                "oo::configurable create C {property readable -kind readable writable -kind writable}; C create object; interp alias {} read {} object configure; read ",
            ] {
                let analysis = Analyser::new().analyse(source, "tcl9.0");
                let cursor = u32::try_from(source.len()).unwrap();
                let options = items(source, cursor, 0, &analysis, "").unwrap();
                assert_eq!(
                    options
                        .iter()
                        .map(|item| item.label.as_str())
                        .collect::<Vec<_>>(),
                    ["-readable", "-writable"]
                );
                assert!(options.iter().all(|item| {
                    item.text_edit
                        .as_ref()
                        .is_some_and(|edit| edit.start_char == cursor && edit.end_char == cursor)
                }));
                let with_value = format!("{source}ordinary-value");
                let value_analysis = Analyser::new().analyse(&with_value, "tcl9.0");
                let value_cursor = u32::try_from(with_value.len()).unwrap();
                assert_eq!(
                    items(
                        &with_value,
                        value_cursor,
                        0,
                        &value_analysis,
                        "ordinary-value"
                    )
                    .unwrap_or_default(),
                    [] as [tcl_lsp_core::completion::CompletionItem; 0]
                );
            }
        }
    }
    mod tests {
        use super::*;
        #[test]
        fn original_property_options_require_receiver_selector_currency_and_do_not_retag_values() {
            crate::install_surfaces();
            // naming.tcloo.original-property-accessor-source-advice
            // docs/design/analysis/name-resolution-proofs/tcloo-original-property-accessor-source-advice.md
            let source = "oo::configurable create C {property readable -kind readable writable -kind writable}\nset object [C new]\n$object configure \n";
            let analysis = Analyser::new().analyse(source, "tcl9.0").clone();
            let cursor = u32::try_from(source.len() - 1).unwrap();
            let index = tcl_lexer::LineIndex::new(source);
            let line = index.position_at(cursor).line;
            let completed = items(source, cursor, line, &analysis, "").unwrap();
            assert_eq!(completed.len(), 2, "{completed:?}");
            assert!(items(&format!("#{source}"), cursor, line, &analysis, "").is_none());
            let no_receiver = "oo::configurable create C {property readable}\nunknown configure \n";
            let analysis = Analyser::new().analyse(no_receiver, "tcl9.0").clone();
            let cursor = u32::try_from(no_receiver.len() - 1).unwrap();
            assert!(items(no_receiver, cursor, 1, &analysis, "").is_none());
            let old = Analyser::new().analyse(source, "tcl8.6").clone();
            assert!(
                items(
                    source,
                    u32::try_from(source.len() - 1).unwrap(),
                    line,
                    &old,
                    ""
                )
                .is_none()
            );
        }
    }
}
mod original_receiver_domain_tests {
    use super::*;

    #[test]
    fn native_fuzzy_unknown_receiver_cannot_borrow_nominal_widget_reports() {
        crate::install_surfaces();
        // naming.consumer.original-receiver-completion-domain
        // docs/design/analysis/name-resolution-proofs/original-receiver-completion-domain.md
        let source = ".w confgure";
        let analysis = Analyser::new().analyse(source, "tk");
        let character = u32::try_from(source.encode_utf16().count()).unwrap();
        let items = completions(
            source,
            0,
            character,
            &analysis,
            analysis.resolved_registry(),
            None,
            analysis.resolved_profile().unwrap(),
        );
        assert!(items.iter().all(|item| {
            !item
                .detail
                .as_deref()
                .is_some_and(|detail| detail.starts_with("method — button"))
        }));
        let foreign = format!("#{source}");
        let foreign_items = completions(
            &foreign,
            0,
            character,
            &analysis,
            analysis.resolved_registry(),
            None,
            analysis.resolved_profile().unwrap(),
        );
        assert!(foreign_items.iter().all(|item| {
            !item
                .detail
                .as_deref()
                .is_some_and(|detail| detail.starts_with("method — button"))
        }));
    }
}
mod original_scoped_completion_tests {
    use super::*;
    #[test]
    fn original_scoped_completion_uses_source_body_receipts_and_current_owners() {
        crate::install_surfaces();
        // Implementation contract: naming.core.original-scoped-body-completion
        // docs/design/analysis/name-resolution-proofs/original-scoped-body-completion.md
        let source = "::report::defstyle st {} {\n    to\n}\n";
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
        let profile = analysis.resolved_profile().unwrap();
        let labels = completions(source, 1, 6, &analysis, None, None, profile)
            .into_iter()
            .map(|item| item.label)
            .collect::<Vec<_>>();
        assert!(labels.iter().any(|label| label == "top"), "{labels:?}");
        assert_eq!(
            completions(
                &source.replace("st", "zz"),
                1,
                6,
                &analysis,
                None,
                None,
                profile
            ),
            [] as [CompletionItem; 0]
        );
        for prefix in [
            "namespace eval ::report {}\nproc ::report::defstyle {args} {}\n",
            "namespace eval ::report {}\nproc ::report::defstyle {args} {}\nrename ::report::defstyle {}\n",
        ] {
            let custom = format!("{prefix}{source}");
            let blocked = tcl_compiler::analyser::Analyser::new().analyse(&custom, "tcl8.6");
            let cursor = u32::try_from(custom.find("    to").unwrap() + 6).unwrap();
            let position =
                tcl_lexer::LineIndex::new_lsp(&custom).position_at_utf16(cursor, &custom);
            let items = completions(
                &custom,
                position.line,
                position.character.get(),
                &blocked,
                None,
                None,
                blocked.resolved_profile().unwrap(),
            );
            assert!(items.iter().all(|item| item.label != "top"));
        }
    }
}
mod original_snippet_context_tests {
    use super::*;
    fn at(source: &str, analysis: &AnalysisResult, offset: usize) -> Vec<CompletionItem> {
        let position = tcl_lexer::LineIndex::new(source)
            .position_at_utf16(u32::try_from(offset).unwrap(), source);
        completions(
            source,
            position.line,
            position.character.get(),
            analysis,
            analysis.resolved_registry(),
            None,
            analysis.resolved_profile().unwrap(),
        )
    }
    #[test]
    fn logical_snippet_choices_use_current_scope_and_selected_source_reference_grammar() {
        crate::install_surfaces();
        let source = "set {two words} LIST\nset {a{b}c} LIST\nset a_\\}_closebrace LIST\nproc p {} {\nset local LIST\ntcl-foreach\n}\n";
        let cursor = source.find("tcl-foreach").unwrap() + "tcl-foreach".len();
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let selected = tcl_registry::model::ingress::resolve_environment(environment);
            let config = tcl_lexer::LexerConfig::for_profile(Some(selected.analyser_profile()));
            let analysis = Analyser::new()
                .with_resolved_input(tcl_compiler::analyser::ResolvedAnalysisInput::new(
                    profile,
                    profile,
                    selected.default_context_registry(),
                    config,
                ))
                .analyse(source, "display only");
            let candidates = at(source, &analysis, cursor);
            let snippet = candidates
                .iter()
                .find(|item| item.label == "Foreach")
                .unwrap();
            assert!(
                snippet.insert_text.contains("$local"),
                "{environment}: {}",
                snippet.insert_text
            );
            assert!(
                snippet.insert_text.contains("${::two words}"),
                "{environment}: {}",
                snippet.insert_text
            );
            assert!(
                !snippet.insert_text.contains("closebrace"),
                "{environment}: {}",
                snippet.insert_text
            );
            assert_eq!(
                snippet.insert_text.contains("${::a{b}c}"),
                config.braced_var == tcl_dialect::BracedVarStyle::Tcl9Nesting,
                "{environment}: {}",
                snippet.insert_text,
            );
            assert_eq!(
                at(&format!("#{source}"), &analysis, cursor + 1),
                [] as [CompletionItem; 0]
            );
        }
    }
    #[test]
    fn original_snippet_events_keep_retained_cards_and_actual_script_placement() {
        crate::install_surfaces();
        // naming.core.original-snippet-source-context
        // docs/design/analysis/name-resolution-proofs/original-snippet-source-context.md
        let source = "when RULE_INIT {\n  irule-http-request\n}\nirule-http-request";
        let analysis = Analyser::new().analyse(source, "f5-irules");
        let inside = source.find("irule-http-request").unwrap() + "irule-http-request".len();
        let outside = source.len();
        assert!(
            !at(source, &analysis, inside)
                .iter()
                .any(|item| item.label == "iRule HTTP_REQUEST")
        );
        assert!(
            at(source, &analysis, outside)
                .iter()
                .any(|item| item.label == "iRule HTTP_REQUEST")
        );
    }
    #[test]
    fn original_snippet_variable_choices_keep_source_references_after_ui_erasure() {
        crate::install_surfaces();
        // naming.core.original-snippet-source-context
        // docs/design/analysis/name-resolution-proofs/original-snippet-source-context.md
        let source = "set {café🙂} LIST\nset v\\uD800 OTHER\ntcl-foreach";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let candidates = at(source, &analysis, source.len());
        let snippet = candidates
            .iter()
            .find(|item| item.label == "Foreach")
            .unwrap();
        assert!(
            snippet.insert_text.contains("${café🙂}"),
            "{}",
            snippet.insert_text
        );
        assert!(!snippet.insert_text.contains("D800"));
        assert_eq!(
            at(&format!("#{source}"), &analysis, source.len() + 1),
            [] as [CompletionItem; 0]
        );
    }
}
mod original_source_instance_completion_tests {
    use super::*;
    #[test]
    fn original_source_instance_methods_reach_prefix_and_fuzzy_consumers_without_reports() {
        crate::install_surfaces();
        // naming.core.original-source-instance-completion
        // docs/design/analysis/name-resolution-proofs/core-original-source-instance-completion.md
        for selector in ["longMet", "longMethd"] {
            let source = format!(
                "oo::class create C {{method longMethod {{}} {{}}}}; set o [C new]; $o {selector}"
            );
            let analysis = Analyser::new().analyse(&source, "tcl8.6");
            let items = completions(
                &source,
                0,
                u32::try_from(source.len()).unwrap(),
                &analysis,
                analysis.resolved_registry(),
                None,
                analysis.resolved_profile().unwrap(),
            );
            let method = items
                .iter()
                .find(|item| item.label == "longMethod")
                .expect("source method candidate");
            assert!(
                method
                    .detail
                    .as_deref()
                    .is_some_and(|detail| detail.contains("source declaration candidate"))
            );
            if selector == "longMet" {
                let edit = method
                    .text_edit
                    .as_ref()
                    .expect("independent complete selector edit");
                assert_eq!(
                    edit.start_char,
                    u32::try_from(source.rfind(selector).unwrap()).unwrap()
                );
                assert_eq!(edit.end_char, u32::try_from(source.len()).unwrap());
                assert_eq!(edit.new_text, "longMethod");
                assert!(method.filter_text.is_none());
            } else {
                assert_eq!(method.filter_text.as_deref(), Some(selector));
                assert!(
                    method
                        .sort_text
                        .as_deref()
                        .is_some_and(|sort| sort.starts_with("F00_"))
                );
            }
        }
        let source = "oo::class create C {method longMethod args {}}; C create object; interp alias {} fixed {} object longMethod; fixed argument";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let items = completions(
            source,
            0,
            u32::try_from(source.len()).unwrap(),
            &analysis,
            analysis.resolved_registry(),
            None,
            analysis.resolved_profile().unwrap(),
        );
        assert!(items.iter().all(|item| item.label != "longMethod"));
    }
}
mod original_variables;
mod original_workspace {
    use super::*;
    fn items(
        source: &str,
        character: u32,
        analysis: &AnalysisResult,
        workspace: &WorkspaceIndex,
        _partial: &str,
    ) -> Vec<CompletionItem> {
        let Some(profile) = analysis.resolved_profile() else {
            return Vec::new();
        };
        completions(
            source,
            0,
            character,
            analysis,
            None,
            Some(workspace),
            profile,
        )
    }
    mod tests {
        use super::*;
        #[test]
        fn logical_workspace_insertion_uses_original_header_and_current_indexed_source() {
            crate::install_surfaces();
            let source = "namespace eval N {proc helper {arg} {return $arg}}";
            let producer = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl");
            let consumer = tcl_compiler::analyser::Analyser::new().analyse("hel\n", "tcl");
            let index = WorkspaceIndex::from_documents([("file:///producer.tcl", &producer)]);
            let original = items("hel\n", 3, &consumer, &index, "hel");
            assert_eq!(original.len(), 1);
            assert_eq!(original[0].label, "helper");
            assert_eq!(original[0].insert_text, "::N::helper");
            assert_eq!(
                items("# changed\nhel\n", 3, &consumer, &index, "hel"),
                [] as [CompletionItem; 0]
            );
        }
        #[test]
        fn original_workspace_completion_keeps_opaque_slots_and_source_spelling() {
            crate::install_surfaces();
            // Implementation contract: naming.core.original-workspace-procedure-completion
            // docs/design/analysis/name-resolution-proofs/original-workspace-procedure-completion.md
            let source = "p\n";
            let consumer = Analyser::new().analyse(source, "tcl8.6");
            let producer_source =
                r"proc p\uD800 {} {}; proc p\uD801 {} {}; proc {p $[literal]} {} {}";
            let producer = Analyser::new().analyse(producer_source, "tcl8.6");
            let expected = producer
                .original_procedure_declarations()
                .map(|row| row.name().slot().clone())
                .collect::<Vec<_>>();
            assert_eq!(expected.len(), 3);
            let index = WorkspaceIndex::from_documents([("file:///producer.tcl", &producer)]);
            let suggestions = items(source, 1, &consumer, &index, "p");
            let literal = suggestions
                .iter()
                .find(|item| item.label == "p $[literal]")
                .expect("literal workspace procedure suggestion");
            let policy = producer
                .original_procedure_declarations()
                .next()
                .unwrap()
                .name()
                .policy();
            assert_eq!(
                inserted_slot(literal, consumer.body_lexer_config.unwrap(), policy),
                expected[2]
            );
            assert_eq!(
                items("# changed\np\n", 1, &consumer, &index, "p"),
                [] as [CompletionItem; 0]
            );
        }
        #[test]
        fn original_workspace_completion_requires_the_consumers_own_protocol() {
            crate::install_surfaces();
            // Implementation contract: naming.core.original-workspace-procedure-completion
            // docs/design/analysis/name-resolution-proofs/original-workspace-procedure-completion.md
            let producer = Analyser::new().analyse("proc public {} {}", "tcl8.6");
            let index = WorkspaceIndex::from_documents([("file:///producer.tcl", &producer)]);
            for dialect in ["jimtcl", "tcl9.0", "f5-irules"] {
                let consumer = Analyser::new().analyse("p\n", dialect);
                assert!(
                    items("p\n", 1, &consumer, &index, "p").is_empty(),
                    "{dialect}"
                );
            }
            let consumer = Analyser::new().analyse("p\n", "tcl8.6");
            let suggestions = items("p\n", 1, &consumer, &index, "p");
            assert_eq!(suggestions.len(), 1);
            assert_eq!(suggestions[0].label, "public");
            assert!(
                suggestions[0]
                    .detail
                    .as_ref()
                    .unwrap()
                    .contains("Source declaration")
            );
        }
        #[test]
        fn original_workspace_completion_uses_shared_conditional_procedure_slots() {
            crate::install_surfaces();
            // naming.source.original-procedure-publications
            // docs/design/analysis/name-resolution-proofs/source-original-procedure-publications.md
            // naming.core.original-workspace-procedure-completion
            // docs/design/analysis/name-resolution-proofs/original-workspace-procedure-completion.md
            let source = "m\n";
            let consumer = Analyser::new().analyse(source, "tcl8.6");
            let producer_source = "proc original {value} {}; proc removed {} {}; rename original moved; rename removed {}";
            let producer = Analyser::new().analyse(producer_source, "tcl8.6");
            let mut index = WorkspaceIndex::from_documents([("file:///producer.tcl", &producer)]);
            let suggestions = items(source, 1, &consumer, &index, "");
            assert_eq!(suggestions.len(), 1, "{suggestions:?}");
            assert_eq!(suggestions[0].label, "moved");
            assert!(suggestions[0].detail.as_ref().unwrap().contains("value"));
            let replacement = Analyser::new()
                .analyse("proc original {value} {}; rename original other", "tcl8.6");
            index.replace_document("file:///producer.tcl", &replacement);
            let other_source = "o\n";
            let other_consumer = Analyser::new().analyse(other_source, "tcl8.6");
            let suggestions = items(other_source, 1, &other_consumer, &index, "o");
            assert_eq!(suggestions.len(), 1, "{suggestions:?}");
            assert_eq!(suggestions[0].label, "other");
            index.remove_document("file:///producer.tcl");
            assert_eq!(
                items(source, 1, &consumer, &index, ""),
                [] as [CompletionItem; 0]
            );
        }
        #[test]
        fn original_workspace_hosted_completion_preserves_its_own_source_policy_and_unknown_inputs()
        {
            crate::install_surfaces();
            // Implementation contract: naming.core.original-workspace-procedure-completion
            // docs/design/analysis/name-resolution-proofs/original-workspace-procedure-completion.md
            let source = "p\n";
            let consumer = Analyser::new().analyse(source, "f5-irules");
            let producer = Analyser::new().analyse(
                r"proc public {value} {return $value}; proc p\uD800 {} {}",
                "f5-irules",
            );
            assert_eq!(producer.original_vendor_procedure_declarations().count(), 2);
            assert!(
                producer
                    .original_vendor_procedure_declarations()
                    .any(|row| row.name_input().literal_units(row.purpose()).is_none())
            );
            let index = WorkspaceIndex::from_documents([("file:///producer.tcl", &producer)]);
            let suggestions = items(source, 1, &consumer, &index, "p");
            assert_eq!(suggestions.len(), 1, "{suggestions:?}");
            assert_eq!(suggestions[0].insert_text, "public");
            assert!(
                suggestions[0]
                    .detail
                    .as_ref()
                    .unwrap()
                    .contains("Hosted source declaration")
            );
            let foreign = Analyser::new().analyse(source, "f5-iapps");
            assert_eq!(
                items(source, 1, &foreign, &index, "p"),
                [] as [CompletionItem; 0]
            );
            assert_eq!(
                items("# displaced\np\n", 1, &consumer, &index, "p"),
                [] as [CompletionItem; 0]
            );
        }
    }
}
mod source_catalogue_word_tests {
    use super::*;

    #[test]
    fn event_candidates_use_the_actual_configured_placement() {
        use tcl_compiler::analyser::Analyser;
        crate::install_surfaces();
        let source = "when ";
        let old = Analyser::new()
            .with_bigip_version(Some("9.4.0".to_owned()))
            .analyse(source, "f5-irules");
        let current = Analyser::new()
            .with_bigip_version(Some("16.1.0".to_owned()))
            .analyse(source, "f5-irules");
        let old_items = public_completions_at(source, 0, 5, &old);
        assert!(old_items.iter().any(|item| item.label == "HTTP_REQUEST"));
        assert!(
            old_items
                .iter()
                .any(|item| item.label == "XML_BEGIN_DOCUMENT")
        );
        let current_items = public_completions_at(source, 0, 5, &current);
        assert!(
            current_items
                .iter()
                .any(|item| item.label == "HTTP_REQUEST")
        );
        assert!(
            !current_items
                .iter()
                .any(|item| item.label == "XML_BEGIN_DOCUMENT")
        );
    }
}
mod tests;
