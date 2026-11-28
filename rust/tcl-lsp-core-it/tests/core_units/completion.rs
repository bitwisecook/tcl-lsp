// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published
// by the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program. If not, see <https://www.gnu.org/licenses/>.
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
mod original_context {
    use super::*;
    fn items(
        source: &str,
        _cursor: u32,
        line: u32,
        character: u32,
        analysis: &AnalysisResult,
        _partial: &str,
    ) -> Option<Vec<CompletionItem>> {
        let profile = analysis.resolved_profile()?;
        let result = completions(
            source,
            line,
            character,
            analysis,
            analysis.resolved_registry(),
            None,
            profile,
        );
        (!result.is_empty()).then_some(result)
    }
    fn logical_analysis(
        source: &str,
        environment: &str,
        store: std::sync::Arc<CommandRegistry>,
    ) -> AnalysisResult {
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
        let context = std::sync::Arc::new(
            tcl_registry::model::ingress::static_context_for(environment).with_command_store(store),
        );
        Analyser::new()
            .with_resolved_input(tcl_compiler::analyser::ResolvedAnalysisInput::new(
                profile, profile, context, config,
            ))
            .analyse(source, profile.name)
    }
    mod selected_argument_gap_tests {
        use super::*;
        #[test]
        fn original_registry_argument_slots_use_selected_separator_and_continuation_grammar() {
            crate::install_surfaces();
            for (gap, expected) in [
                (" ", true),
                ("\r", false),
                (
                    " \\
\t", true,
                ),
                ("\n", false),
                ("; ", false),
                (" # comment", false),
            ] {
                let source = format!("string is{gap}");
                let analysis = Analyser::new().analyse(&source, "tcl8.6");
                let cursor = u32::try_from(source.len()).unwrap();
                let position =
                    tcl_lexer::LineIndex::new(&source).position_at_utf16(cursor, &source);
                let items = completions(
                    &source,
                    position.line,
                    position.character.get(),
                    &analysis,
                    analysis.resolved_registry(),
                    None,
                    analysis.resolved_profile().unwrap(),
                );
                assert_eq!(
                    items.iter().any(|item| item.label == "alnum"),
                    expected,
                    "{gap:?}: {items:?}"
                );
            }
        }
    }
    mod tests {
        use super::*;
        #[test]
        fn original_completion_switches_use_actual_option_surface_and_current_source() {
            crate::install_surfaces();
            // naming.core.original-registry-context-completion
            // docs/design/analysis/name-resolution-proofs/original-registry-context-completion.md
            let store = std::sync::Arc::new(tcl_registry::CommandRegistry::build_default());
            let source = "chan configure stdin -inputm";
            let cursor = u32::try_from(source.len()).unwrap();
            let current = logical_analysis(source, "tcl9.0", store.clone());
            assert!(
                items(source, cursor, 0, cursor, &current, "inputm")
                    .unwrap()
                    .iter()
                    .any(|item| item.label == "-inputmode")
            );
            let old = logical_analysis(source, "tcl8.6", store);
            assert!(
                !items(source, cursor, 0, cursor, &old, "inputm")
                    .unwrap_or_default()
                    .iter()
                    .any(|item| item.label == "-inputmode")
            );
            assert!(
                items(
                    "chan configure stdin -inputx",
                    cursor,
                    0,
                    cursor,
                    &current,
                    "inputm"
                )
                .is_none()
            );
        }
        #[test]
        fn original_context_completion_preserves_actual_handler_and_effective_ordinals() {
            crate::install_surfaces();
            let source = "string is al";
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let result = items(
                source,
                u32::try_from(source.len()).unwrap(),
                0,
                u32::try_from(source.len()).unwrap(),
                &analysis,
                "al",
            )
            .expect("actual Registry context");
            assert!(result.iter().any(|item| item.label == "alnum"));
            let shadow = "proc string args {}; string is al";
            let analysis = Analyser::new().analyse(shadow, "tcl8.6");
            assert!(
                items(
                    shadow,
                    u32::try_from(shadow.len()).unwrap(),
                    0,
                    u32::try_from(shadow.len()).unwrap(),
                    &analysis,
                    "al"
                )
                .is_none()
            );
            for source in ["interp alias {} classify {} string is\nclassify al"] {
                let analysis = Analyser::new().analyse(source, "tcl8.6");
                let cursor = u32::try_from(source.rfind("al").unwrap() + 2).unwrap();
                let (line, character) = if source.contains('\n') {
                    (1, 11)
                } else {
                    (0, cursor)
                };
                let result = items(source, cursor, line, character, &analysis, "al")
                    .unwrap_or_else(|| panic!("no completion for {source:?}"));
                assert!(result.iter().any(|item| item.label == "alnum"), "{source}");
            }
        }
        #[test]
        fn original_context_completion_rejects_stale_owners_and_keeps_hosted_schema() {
            crate::install_surfaces();
            let source = "when HTTP_RE";
            let analysis = Analyser::new().analyse(source, "f5-irules");
            let result =
                items(source, 12, 0, 12, &analysis, "HTTP_RE").expect("hosted authored role");
            assert!(result.iter().any(|item| item.label == "HTTP_REQUEST"));
            let blank = "when ";
            let blank_analysis = Analyser::new().analyse(blank, "f5-irules");
            assert!(
                items(blank, 5, 0, 5, &blank_analysis, "HTTP_RE")
                    .unwrap()
                    .iter()
                    .any(|item| item.label == "HTTP_REQUEST")
            );
            assert!(items("when CLIENT_A", 12, 0, 12, &analysis, "HTTP_RE").is_none());
        }
        #[test]
        fn original_logical_completion_uses_actual_availability_and_captured_ordinals() {
            crate::install_surfaces();
            // naming.core.original-registry-context-completion
            // docs/design/analysis/name-resolution-proofs/original-registry-context-completion.md
            let mut registry = tcl_registry::CommandRegistry::build_default();
            let surface = registry.get("dict").unwrap().surface;
            let subcommands = registry.get("string").unwrap().subcommands;
            registry.insert(tcl_registry::CommandSpec {
                name: "source_classify",
                surface,
                subcommands,
                ..tcl_registry::CommandSpec::DEFAULT
            });
            let store = std::sync::Arc::new(registry);
            for source in [
                "source_classify is al",
                "interp alias {} classify {} source_classify is\nclassify al",
            ] {
                let current = logical_analysis(source, "tcl8.6", store.clone());
                assert!(current.allows_lexical_declaration_advice());
                let cursor = u32::try_from(source.len()).unwrap();
                let (line, column) = if source.contains('\n') {
                    (1, 11)
                } else {
                    (0, cursor)
                };
                let result = items(source, cursor, line, column, &current, "al").unwrap();
                assert!(result.iter().any(|item| item.label == "alnum"), "{source}");
                let old = logical_analysis(source, "tcl8.4", store.clone());
                assert!(items(source, cursor, line, column, &old, "al").is_none());
            }
            let source = "proc source_classify args {}; source_classify is al";
            let current = logical_analysis(source, "tcl8.6", store);
            assert!(
                items(
                    source,
                    u32::try_from(source.len()).unwrap(),
                    0,
                    u32::try_from(source.len()).unwrap(),
                    &current,
                    "al"
                )
                .is_none()
            );
        }
        #[test]
        fn source_option_value_completion_keeps_selected_options_and_currency() {
            crate::install_surfaces();
            let source = "fconfigure stdout -blocking ";
            let analysis = Analyser::new().analyse(source, "tcl");
            let cursor = u32::try_from(source.len()).unwrap();
            let result = items(source, cursor, 0, cursor, &analysis, "").unwrap();
            assert!(result.iter().any(|item| item.label == "true"));
            assert!(
                items(
                    "fconfigure stderr -blocking ",
                    cursor,
                    0,
                    cursor,
                    &analysis,
                    ""
                )
                .is_none()
            );
        }
    }
}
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
                assert!(
                    items(
                        &with_value,
                        value_cursor,
                        0,
                        &value_analysis,
                        "ordinary-value"
                    )
                    .unwrap_or_default()
                    .is_empty()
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
mod original_variables {
    use super::*;
    fn items(
        source: &str,
        line: u32,
        character: u32,
        analysis: &AnalysisResult,
        _partial: &str,
        _trigger: char,
    ) -> Option<Vec<CompletionItem>> {
        let profile = analysis.resolved_profile()?;
        let result = completions(source, line, character, analysis, None, None, profile);
        (!result.is_empty()).then_some(result)
    }
    mod tests {
        use super::*;
        #[test]
        fn display_labels_preserve_the_validated_variable_edit() {
            crate::install_surfaces();
            for (source, cursor, partial, trigger, label, insertion, end) in [
                (
                    "set greeting hello\nputs ${gre",
                    10,
                    "gre",
                    '{',
                    "$greeting",
                    "${greeting}",
                    10,
                ),
                (
                    "set greeting hello\nputs ${gre}",
                    10,
                    "gre",
                    '{',
                    "$greeting",
                    "${greeting}",
                    11,
                ),
                (
                    "set \"foo-bar\" 1\nputs $",
                    6,
                    "",
                    '$',
                    "$foo-bar",
                    "${foo-bar}",
                    6,
                ),
                (
                    "set {first last} 1\nputs $",
                    6,
                    "",
                    '$',
                    "$first last",
                    "${first last}",
                    6,
                ),
                ("set myé 1\nputs ${my", 9, "my", '{', "$myé", "${myé}", 9),
                (
                    "set arr(name) 1\nputs ${arr(na",
                    13,
                    "arr(na",
                    '{',
                    "$arr(name)",
                    "${arr(name)}",
                    13,
                ),
            ] {
                let analysis = Analyser::new().analyse(source, "tcl8.6");
                let result = items(source, 1, cursor, &analysis, partial, trigger).unwrap();
                let item = result
                    .iter()
                    .find(|item| item.label == label)
                    .expect(source);
                assert_eq!(item.insert_text, insertion);
                assert_eq!(item.filter_text.as_deref(), Some(insertion));
                let edit = item.text_edit.as_ref().unwrap();
                assert_eq!((edit.start_char, edit.end_char), (5, end));
                assert_eq!(edit.new_text, insertion);
                let line = source.lines().nth(1).unwrap();
                let applied = format!(
                    "{}{}{}",
                    &line[..edit.start_char as usize],
                    edit.new_text,
                    &line[edit.end_char as usize..]
                );
                assert_eq!(applied, format!("puts {insertion}"));
                assert_eq!(
                    items(
                        &format!("{source} "),
                        1,
                        cursor,
                        &analysis,
                        partial,
                        trigger
                    )
                    .unwrap_or_default(),
                    [] as [CompletionItem; 0]
                );
            }
        }
        #[test]
        fn loop_list_candidates_are_conditional_same_frame_source_fields() {
            crate::install_surfaces();
            for body in [
                "dict for {k v} {a 1} {puts $}",
                "foreach {k v} {a 1} {puts $}",
            ] {
                let source = format!("proc p {{}} {{{body}}}");
                let analysis = Analyser::new().analyse(&source, "tcl8.6");
                let offset = u32::try_from(source.find("puts $").unwrap() + 6).unwrap();
                let index = tcl_lexer::LineIndex::new(&source);
                let position = index.position_at_utf16(offset, &source);
                let got = items(
                    &source,
                    position.line,
                    position.character.get(),
                    &analysis,
                    "",
                    '$',
                )
                .unwrap_or_default();
                for name in ["$k", "$v"] {
                    assert!(
                        got.iter().any(|item| item.insert_text == name
                            && item.detail.as_deref()
                                == Some("variable — conditional loop-list source candidate")),
                        "{body}: {got:?}"
                    );
                }
            }
            for source in [
                r"proc p {} {foreach {a\x62 arr(x)} {} {puts $}}",
                "proc p {} {foreach {k v} {} {}}; proc q {} {puts $}",
            ] {
                let analysis = Analyser::new().analyse(source, "tcl8.6");
                let offset = u32::try_from(source.find("puts $").unwrap() + 6).unwrap();
                let index = tcl_lexer::LineIndex::new(source);
                let position = index.position_at_utf16(offset, source);
                let got = items(
                    source,
                    position.line,
                    position.character.get(),
                    &analysis,
                    "",
                    '$',
                )
                .unwrap_or_default();
                assert!(
                    !got.iter().any(|item| item.detail.as_deref()
                        == Some("variable — conditional loop-list source candidate")),
                    "{got:?}"
                );
            }
        }
        #[test]
        fn loop_list_observer_shadow_and_stale_context_stay_conditional() {
            crate::install_surfaces();
            let shadowed = "proc dict args {}; proc p {} {dict for {k v} {} {puts $}}";
            let traced = "proc observe args {}; trace add execution dict enter observe; proc p {} {dict for {k v} {} {puts $}}";
            for (source, shadow) in [(shadowed, true), (traced, false)] {
                let analysis = Analyser::new().analyse(source, "tcl8.6");
                let offset = u32::try_from(source.find("puts $").unwrap() + 6).unwrap();
                let index = tcl_lexer::LineIndex::new(source);
                let position = index.position_at_utf16(offset, source);
                let got = items(
                    source,
                    position.line,
                    position.character.get(),
                    &analysis,
                    "",
                    '$',
                )
                .unwrap_or_default();
                let relevant = got
                    .iter()
                    .filter(|item| item.insert_text == "$k" || item.insert_text == "$v")
                    .collect::<Vec<_>>();
                if shadow {
                    assert!(relevant.is_empty(), "{relevant:?}");
                } else {
                    assert!(
                        relevant.iter().all(|item| item.detail.as_deref()
                            == Some("variable — conditional loop-list source candidate")),
                        "{relevant:?}"
                    );
                }
                let changed = format!("{source} ");
                assert_eq!(
                    items(
                        &changed,
                        position.line,
                        position.character.get(),
                        &analysis,
                        "",
                        '$'
                    )
                    .unwrap_or_default(),
                    [] as [CompletionItem; 0]
                );
            }
        }
        #[test]
        fn original_variable_completion_selects_actual_formal_frame_and_alias_spelling() {
            crate::install_surfaces();
            // Implementation contract: naming.compiler.original-variable-alias-source-schema
            // docs/design/analysis/name-resolution-proofs/original-variable-alias-source-schema.md
            // Implementation contract: naming.variable.original-body-cursor-frame
            // docs/design/analysis/name-resolution-proofs/original-body-cursor-frame.md
            let source = "set shared 1\nproc first {argument} {set local 1; global shared; upvar #0 shared link; puts $}\nproc second {other} {set foreign 1}\n";
            let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
            let offset = u32::try_from(source.find("puts $").unwrap() + "puts $".len()).unwrap();
            let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
            let completed = items(
                source,
                position.line,
                position.character.get(),
                &analysis,
                "",
                '$',
            )
            .unwrap();
            let names = completed
                .iter()
                .map(|item| item.insert_text.as_str())
                .collect::<Vec<_>>();
            for expected in ["$argument", "$local", "$shared", "$link", "$::shared"] {
                assert!(names.contains(&expected), "{expected}: {names:?}");
            }
            assert!(
                !names.contains(&"$other") && !names.contains(&"$foreign"),
                "{names:?}"
            );
            assert_eq!(
                items(
                    &format!("{source} "),
                    position.line,
                    position.character.get(),
                    &analysis,
                    "",
                    '$'
                )
                .unwrap_or_default(),
                [] as [CompletionItem; 0]
            );
        }
        #[test]
        fn original_variable_completion_uses_static_array_indices_without_reporting_maps() {
            crate::install_surfaces();
            let source = "set arr(first) 1\nset arr(second) 2\nputs $arr(f)\n";
            let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
            let offset = u32::try_from(source.find("$arr(f").unwrap() + "$arr(f".len()).unwrap();
            let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
            let completed = items(
                source,
                position.line,
                position.character.get(),
                &analysis,
                "arr(f",
                '$',
            )
            .unwrap();
            assert_eq!(completed.len(), 1, "{completed:?}");
            assert_eq!(completed[0].insert_text, "$arr(first)");
            assert_eq!(completed[0].text_edit.as_ref().unwrap().end_char, 12);
        }
        #[test]
        fn original_vendor_variable_completion_uses_authentic_body_and_formal_source_advice() {
            crate::install_surfaces();
            // Implementation contract: naming.vendor.original-source-declaration-consumers
            // docs/design/analysis/name-resolution-proofs/vendor-original-source-declaration-consumers.md
            let source = "proc first {argument} {set local 1; set v\\uD800 2; puts $}\nproc second {other} {set foreign 1}\n";
            let analysis = Analyser::new().analyse(source, "f5-iapps");
            assert!(analysis.has_original_vendor_source_names());
            let offset = u32::try_from(source.find("puts $").unwrap() + "puts $".len()).unwrap();
            let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
            let completed = items(
                source,
                position.line,
                position.character.get(),
                &analysis,
                "",
                '$',
            )
            .unwrap();
            let names = completed
                .iter()
                .map(|item| item.insert_text.as_str())
                .collect::<Vec<_>>();
            assert!(names.contains(&"${argument}"), "{names:?}");
            assert!(names.contains(&"${local}"), "{names:?}");
            assert!(
                !names.contains(&"${other}") && !names.contains(&"${foreign}"),
                "{names:?}"
            );
            assert!(names.iter().all(|name| !name.contains("D800")));
            assert_eq!(
                items(
                    &format!("{source} "),
                    position.line,
                    position.character.get(),
                    &analysis,
                    "",
                    '$'
                )
                .unwrap_or_default(),
                [] as [CompletionItem; 0]
            );
        }
    }
    mod write_advice_tests {
        use super::*;
        #[test]
        fn original_conditional_write_candidates_require_a_genuine_home_and_current_source() {
            crate::install_surfaces();
            let source = "set own 1\nputs $o\n";
            let mut analysis = Analyser::new().analyse(source, "tcl8.6");
            assert!(
                analysis
                    .original_variable_write_advice
                    .iter()
                    .any(|advice| {
                        advice.original_name_input().bytes() == b"own"
                            && advice.original_namespace().is_some()
                    })
            );
            analysis.original_variable_symbols.clear();
            analysis.global_scope.variables.clear();
            let candidates = items(source, 1, 7, &analysis, "o", '$').unwrap();
            assert_eq!(
                candidates
                    .iter()
                    .map(|item| item.insert_text.as_str())
                    .collect::<Vec<_>>(),
                ["$own"]
            );
            assert_eq!(
                candidates[0].detail.as_deref(),
                Some("variable — conditional write-name candidate")
            );
            assert_eq!(
                items(&format!("# displaced\n{source}"), 2, 7, &analysis, "o", '$')
                    .unwrap_or_default(),
                [] as [CompletionItem; 0]
            );
            analysis.original_variable_write_advice.clear();
            assert_eq!(
                items(source, 1, 7, &analysis, "o", '$').unwrap_or_default(),
                [] as [CompletionItem; 0]
            );
        }
    }
}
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
        crate::install_surfaces();
        use tcl_compiler::analyser::Analyser;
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
mod tests {
    use super::*;
    fn irule_snippet_labels(
        source: &str,
        line: u32,
        character: u32,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> Vec<String> {
        let analysis = Analyser::new().analyse(source, dialect.name);
        let registry = irules_registry();
        completions(
            source,
            line,
            character,
            &analysis,
            Some(&registry),
            None,
            dialect,
        )
        .into_iter()
        .filter(|item| item.label.starts_with("iRule"))
        .map(|item| item.label)
        .collect()
    }
    mod argument_values {
        use super::*;
        #[test]
        fn event_completion_does_not_fire_in_plain_tcl_dialect() {
            crate::install_surfaces();
            // The default registry doesn't carry the `when` spec —
            // completion should fall through to plain command + proc
            // completion (which won't surface `HTTP_REQUEST`).
            let src = "when HT\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                7,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                !labels.contains(&"HTTP_REQUEST"),
                "event completion should not fire outside iRules; got {labels:?}",
            );
        }
        #[test]
        fn event_completion_marks_detail_as_irules_event() {
            crate::install_surfaces();
            let src = "when CL\n";
            let analysis = analyse(src);
            let registry = irules_registry();
            let items = completions(
                src,
                0,
                7,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            assert!(
                items
                    .iter()
                    .all(|i| i.detail.as_deref() == Some("F5 iRules event")),
                "every event completion should be labelled as an iRules event; got {items:?}",
            );
        }
        #[test]
        fn event_completion_skipped_at_word_index_other_than_1() {
            crate::install_surfaces();
            // `when HTTP_REQUEST f` — word-index 2 (after the event
            // name).  Event completion must not fire.
            let src = "when HTTP_REQUEST f\n";
            let analysis = analyse(src);
            let registry = irules_registry();
            let items = completions(
                src,
                0,
                19,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                !labels.iter().any(|l| l.contains("HTTP_REQUEST")),
                "event completion should not fire at word-index 2; got {labels:?}",
            );
        }
        #[test]
        fn event_completion_surfaces_when_handler_first_arg() {
            crate::install_surfaces();
            // `when HT` inside iRules — should list every event
            // starting with `HT` (HTTP_REQUEST, HTTP_RESPONSE, …).
            let src = "when HT\n";
            let analysis = analyse_for(src, "f5-irules");
            let registry = irules_registry();
            let items = completions(
                src,
                0,
                7,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("f5-irules").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"HTTP_REQUEST"),
                "expected `HTTP_REQUEST`; got {labels:?}",
            );
            assert!(
                labels.iter().all(|l| l.starts_with("HT")),
                "all results should start with `HT`; got {labels:?}",
            );
        }
        #[test]
        fn fuzzy_subcommand_offers_length_for_lenght() {
            crate::install_surfaces();
            let src = "string lenght\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                13,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert_eq!(labels, vec!["length"], "typo'd subcommand fragment");
            assert_eq!(items[0].filter_text.as_deref(), Some("lenght"));
        }
        #[test]
        fn fuzzy_switch_offers_nocase_for_ncoase() {
            crate::install_surfaces();
            let src = "lsort -ncoase\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                13,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let nocase = items
                .iter()
                .find(|i| i.label == "-nocase")
                .unwrap_or_else(|| panic!("expected fuzzy -nocase, got {items:?}"));
            // The filter text carries the dash, matching the replaced range.
            assert_eq!(nocase.filter_text.as_deref(), Some("-ncoase"));
            let edit = nocase.text_edit.as_ref().expect("switch replace edit");
            assert_eq!(edit.new_text, "-nocase");
        }
        #[test]
        fn irules_subcommand_completion_uses_configured_bigip_version() {
            crate::install_surfaces();
            let source = "SSL::c3d ";
            let analysis_21_0 = Analyser::new()
                .with_bigip_version(Some("21.0.0".to_owned()))
                .analyse(source, "f5-irules");
            let labels_21_0: Vec<String> = public_completions_at(source, 0, 9, &analysis_21_0)
                .into_iter()
                .map(|item| item.label)
                .collect();
            assert!(!labels_21_0.iter().any(|label| label == "cert_lifespan"));
            assert!(!labels_21_0.iter().any(|label| label == "cert_start_date"));

            let analysis_21_1 = Analyser::new()
                .with_bigip_version(Some("21.1.0".to_owned()))
                .analyse(source, "f5-irules");
            let labels_21_1: Vec<String> = public_completions_at(source, 0, 9, &analysis_21_1)
                .into_iter()
                .map(|item| item.label)
                .collect();
            assert!(labels_21_1.iter().any(|label| label == "cert_lifespan"));
            assert!(labels_21_1.iter().any(|label| label == "cert_start_date"));
        }
        #[test]
        fn option_enum_value_completion_offers_members() {
            crate::install_surfaces();
            // `button .b -relief ra` — cursor on the value word after a closed-set
            // option offers the relief members, filtered by the partial.
            let src = "button .b -relief ra";
            let cur = analyse(src);
            let registry = CommandRegistry::build_default();
            let col = u32::try_from(src.len()).unwrap();
            let items = completions(
                src,
                0,
                col,
                &cur,
                Some(&registry),
                None,
                tcl_lsp_core::profile_for_dialect("tk"),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"raised"),
                "expected `raised` among relief completions; got {labels:?}"
            );
        }
        #[test]
        fn prefix_subcommand_list_pinned() {
            crate::install_surfaces();
            let src = "string to\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                9,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert_eq!(labels, vec!["tolower", "totitle", "toupper"]);
            assert!(items.iter().all(|i| i.filter_text.is_none()));
        }
        #[test]
        fn string_is_class_detail_is_surfaced() {
            crate::install_surfaces();
            let src = "string is alnum\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                15,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let alnum = items.iter().find(|i| i.label == "alnum").expect("alnum");
            assert!(
                alnum
                    .detail
                    .as_deref()
                    .unwrap_or("")
                    .contains("alphabet or digit"),
                "{alnum:?}",
            );
        }
        #[test]
        fn string_is_completes_character_classes() {
            crate::install_surfaces();
            // `string is a` — cursor at the class arg (word 2);
            // expect the `a*` classes (alnum, alpha, ascii).
            let src = "string is a\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                11,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(labels.contains(&"alnum"), "{labels:?}");
            assert!(labels.contains(&"alpha"), "{labels:?}");
            assert!(labels.contains(&"ascii"), "{labels:?}");
            // Every result is an enum value, not a proc / command.
            for it in &items {
                assert_eq!(it.kind, CompletionKind::EnumValue, "{it:?}");
            }
            // Non-`a` classes filtered out.
            assert!(!labels.contains(&"digit"), "{labels:?}");
        }
        #[test]
        fn string_is_lists_all_classes_with_empty_partial() {
            crate::install_surfaces();
            // `string is ` — cursor just past the space, empty
            // partial → all 22 character classes.
            let src = "string is \n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                10,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(labels.contains(&"boolean"), "{labels:?}");
            assert!(labels.contains(&"wordchar"), "{labels:?}");
            assert!(
                labels.len() >= 20,
                "expected the full class set; got {labels:?}"
            );
            // Sorted.
            let mut sorted = labels.clone();
            sorted.sort_unstable();
            assert_eq!(labels, sorted);
        }
        #[test]
        fn sub_subcommand_completion_surfaces_at_word_index_2() {
            crate::install_surfaces();
            // After `info object ` (word-index 2), offer the
            // OBJECT INTROSPECTION operations with their descriptions.
            let src = "info object \n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                12,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"class"),
                "expected `class`; got {labels:?}"
            );
            assert!(
                labels.contains(&"methods"),
                "expected `methods`; got {labels:?}"
            );
            // Descriptions are surfaced as detail.
            assert!(
                items
                    .iter()
                    .find(|i| i.label == "class")
                    .and_then(|i| i.detail.as_deref())
                    .is_some_and(|d| !d.is_empty()),
                "expected a detail on the `class` op",
            );
            // Partial filters: `info class super` → `superclasses`.
            let src = "info class super\n";
            let analysis = analyse(src);
            let items = completions(
                src,
                0,
                16,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert_eq!(
                labels,
                vec!["superclasses"],
                "prefix should filter; got {labels:?}"
            );
        }
        #[test]
        fn subcommand_completion_falls_through_when_word_index_not_1() {
            crate::install_surfaces();
            // `string length f` — cursor at word-index 2, the string operand.
            // Subcommand completion must not fire, and a data operand offers no
            // command names either.
            let src = "string length f\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                15,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                !labels.iter().any(|l| l.starts_with('f')),
                "a data operand offers no command names; got {labels:?}",
            );
            // String's `length` subcommand should NOT be in the
            // result — we're past word-index 1.
            assert!(
                !labels.contains(&"length"),
                "should not surface `length` subcommand at word-index 2; got {labels:?}",
            );
        }
        #[test]
        fn subcommand_completion_is_version_gated_by_the_profile() {
            crate::install_surfaces();
            let src = "dict \n";
            let analysis = analyse_for(src, "tcl8.6");
            let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
            // 8.6 buffer: 9.0-only subcommands are not offered.
            let items = completions(
                src,
                0,
                5,
                &analysis,
                Some(registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(labels.contains(&"get"), "{labels:?}");
            assert!(
                !labels.contains(&"getwithdefault"),
                "dict getwithdefault is 9.0+ and must not be offered under tcl8.6: {labels:?}"
            );
            // 9.0 buffer: it is offered.
            let registry90 = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
            let analysis90 = analyse_for(src, "tcl9.0");
            let items90 = completions(
                src,
                0,
                5,
                &analysis90,
                Some(registry90),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            );
            let labels90: Vec<&str> = items90.iter().map(|i| i.label.as_str()).collect();
            assert!(labels90.contains(&"getwithdefault"), "{labels90:?}");
        }
        #[test]
        fn subcommand_completion_lists_all_subcommands_with_empty_partial() {
            crate::install_surfaces();
            // `string ` (cursor just past the space) — empty partial,
            // word-index 1 of `string`.  Should list every `string`
            // subcommand, alphabetically.
            let src = "string \n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                7,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            // `string` has at minimum `length`, `match`, `range`,
            // `tolower`, `toupper` across all dialects.
            assert!(labels.contains(&"length"), "{labels:?}");
            assert!(labels.contains(&"match"), "{labels:?}");
            // Should be sorted.
            let mut sorted = labels.clone();
            sorted.sort_unstable();
            assert_eq!(labels, sorted, "expected sorted subcommands");
        }
        #[test]
        fn subcommand_completion_skipped_when_command_has_no_subcommands() {
            crate::install_surfaces();
            // `puts hel` — `puts` declares no subcommands, and `hel` is the
            // string it writes: data, where no procedure name is offered.
            let src = "proc helper {} {}\nputs hel\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                1,
                8,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                !labels.contains(&"helper"),
                "a data operand offers no procedure names; got {labels:?}",
            );
        }
        #[test]
        fn subcommand_completion_surfaces_subcommands_at_word_index_1() {
            crate::install_surfaces();
            // `string l` — partial `l`, cursor at word-index 1 of
            // `string`.  The registry declares many `string`
            // subcommands; expect `length` and similar `l*` ones.
            let src = "string l\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                8,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"length"),
                "expected `length` subcommand; got {labels:?}",
            );
            // No proc / unrelated commands should leak through.
            assert!(
                !labels.contains(&"puts"),
                "subcommand context should not include `puts`; got {labels:?}",
            );
        }
        #[test]
        fn subcommand_without_arg_values_falls_through() {
            crate::install_surfaces();
            // `string length x` — `length` has no arg_values, so
            // word-index 2 falls through to plain completion (no
            // enum-value items).
            let src = "string length x\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                15,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            assert!(
                items.iter().all(|i| i.kind != CompletionKind::EnumValue),
                "no enum-value completions expected; got {items:?}",
            );
        }
        #[test]
        fn switch_completion_gates_options_by_dialect() {
            crate::install_surfaces();
            // `lsearch -stride` is Tcl 9.0+ (see the W004 diagnostic for the same
            // gate).  Completion must not suggest it under an older dialect, and
            // must once the document's dialect supports it.
            let registry = CommandRegistry::build_default();
            let src = "lsearch -s {a b} x\n";
            let old_analysis = analyse_for(src, "tcl8.6");
            let old: Vec<String> = completions(
                src,
                0,
                10,
                &old_analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            )
            .into_iter()
            .map(|i| i.label)
            .collect();
            assert!(
                !old.iter().any(|l| l == "-stride"),
                "tcl8.6 must not offer -stride: {old:?}",
            );
            let new_analysis = analyse_for(src, "tcl9.0");
            let new: Vec<String> = completions(
                src,
                0,
                10,
                &new_analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            )
            .into_iter()
            .map(|i| i.label)
            .collect();
            assert!(
                new.iter().any(|l| l == "-stride"),
                "tcl9.0 must offer -stride: {new:?}",
            );
        }
        #[test]
        fn switch_completion_gates_options_by_package_version() {
            crate::install_surfaces();
            // `entry -placeholder` was introduced in Tk 8.7.  Completion must gate
            // it on the version resolved from `package require Tk <req>`.
            let registry = CommandRegistry::build_default();
            let older = "package require Tk 8.6\nentry .e -p\n";
            let a1 = analyse(older);
            let l1: Vec<String> = completions(
                older,
                1,
                11,
                &a1,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            )
            .into_iter()
            .map(|i| i.label)
            .collect();
            assert!(
                !l1.iter().any(|l| l == "-placeholder"),
                "Tk 8.6 must not offer -placeholder: {l1:?}",
            );

            let newer = "package require Tk 8.7\nentry .e -p\n";
            let a2 = analyse(newer);
            let l2: Vec<String> = completions(
                newer,
                1,
                11,
                &a2,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            )
            .into_iter()
            .map(|i| i.label)
            .collect();
            assert!(
                l2.iter().any(|l| l == "-placeholder"),
                "Tk 8.7 must offer -placeholder: {l2:?}",
            );
        }
        #[test]
        fn switch_completion_lists_all_options_for_bare_dash() {
            crate::install_surfaces();
            // `lsearch -` — partial `-`, every option should
            // surface.
            let src = "lsearch -\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                9,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            // Every result must start with `-`.
            for l in &labels {
                assert!(l.starts_with('-'), "non-switch in result: {l}");
            }
            // Sorted.
            let mut sorted = labels.clone();
            sorted.sort_unstable();
            assert_eq!(labels, sorted);
        }
        #[test]
        fn switch_completion_resolves_subcommand_scoped_options() {
            crate::install_surfaces();
            // `chan configure -inputmode` is a subcommand-scoped, Tcl 9.0+
            // option that lives only on the `configure` SubCommand's own table —
            // absent from `chan`'s top-level option table entirely.  Completion
            // must resolve the typed subcommand to find it, and still gate it by
            // dialect exactly like W004 does.
            let registry = CommandRegistry::build_default();
            let src = "chan configure $chan -i\n";
            let old_analysis = analyse_for(src, "tcl8.6");
            let old: Vec<String> = completions(
                src,
                0,
                23,
                &old_analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            )
            .into_iter()
            .map(|i| i.label)
            .collect();
            assert!(
                !old.iter().any(|l| l == "-inputmode"),
                "tcl8.6 must not offer -inputmode: {old:?}",
            );
            let new_analysis = analyse_for(src, "tcl9.0");
            let new: Vec<String> = completions(
                src,
                0,
                23,
                &new_analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            )
            .into_iter()
            .map(|i| i.label)
            .collect();
            assert!(
                new.iter().any(|l| l == "-inputmode"),
                "tcl9.0 must offer -inputmode: {new:?}",
            );
        }
        #[test]
        fn switch_completion_surfaces_options_for_dash_partial() {
            crate::install_surfaces();
            // `lsearch -n` — partial `-n`.  The `lsearch` spec
            // declares many `-...` options; expect at least one
            // starting with `-n` (`-nocase`).
            let src = "lsearch -n\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                10,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.iter().any(|l| l.starts_with("-n")),
                "expected at least one `-n*` switch; got {labels:?}",
            );
            // No unrelated commands / procs.
            assert!(
                !labels.iter().any(|l| !l.starts_with('-')),
                "all switch-completion items must start with '-'; got {labels:?}",
            );
        }
        #[test]
        fn switch_option_completion_respects_profile_gating() {
            crate::install_surfaces();
            // Option completion under f5-iapps follows the measured fork:
            // F5 reclassification (measurements §4/§4a,
            // `docs/design/f5/bigip-irule-parser-measurements.md`) — the iApps
            // host is the 8.4.6 `f5-tcl` fork, not the falsified 8.5.13
            // hypothesis, so the 8.5+ `switch -nocase` is not offered
            // there, and the 9.0-only `regsub
            // -command` stays out. The 8.4-real `-exact` is offered, so
            // the composed vendor mask keeps working.
            let src = "switch -\n";
            let analysis = analyse_for(src, "f5-iapps");
            let registry = tcl_registry::model::ingress::static_context_for("f5-iapps").commands();
            let items = completions(
                src,
                0,
                8,
                &analysis,
                Some(registry),
                None,
                tcl_registry::model::ingress::resolve_environment("f5-iapps").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"-exact"),
                "switch -exact is 8.4 core, offered under f5-iapps: {labels:?}"
            );
            assert!(
                !labels.contains(&"-nocase"),
                "switch -nocase is 8.5+ and the iApps host is a measured 8.4.6 fork: {labels:?}"
            );

            let src9 = "regsub -\n";
            let analysis9 = analyse_for(src9, "f5-iapps");
            let items9 = completions(
                src9,
                0,
                8,
                &analysis9,
                Some(registry),
                None,
                tcl_registry::model::ingress::resolve_environment("f5-iapps").analyser_profile(),
            );
            let labels9: Vec<&str> = items9.iter().map(|i| i.label.as_str()).collect();
            assert!(
                !labels9.contains(&"-command"),
                "regsub -command is 9.0-only, hidden under f5-iapps: {labels9:?}"
            );
        }
    }
    mod commands {
        use super::*;
        #[test]
        fn a_character_past_the_line_end_completes_at_the_line_end() {
            crate::install_surfaces();
            // LSP: a character beyond the line length defaults back to the line end.
            let src = "proc greet {} {}\nproc shout {} {}\ng\n";
            let analysis = analyse(src);
            let profile =
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
            let labels = |character| {
                completions(src, 2, character, &analysis, None, None, profile)
                    .into_iter()
                    .map(|item| item.label)
                    .collect::<Vec<_>>()
            };
            assert_eq!(labels(1), ["greet"]);
            assert_eq!(labels(7), labels(1));
        }
        #[test]
        fn builtin_completion_detail_shows_provenance() {
            crate::install_surfaces();
            // A core built-in shows `built-in`; a stdlib command shows its
            // `stdlib (PKG)` provenance from the registry `required_package`.
            let src = "pu\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                2,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let puts = items.iter().find(|i| i.label == "puts").expect("puts");
            assert_eq!(puts.detail.as_deref(), Some("built-in"), "{puts:?}");

            // `http::geturl` is a stdlib command requiring the `http` package.
            let src = "http::ge\n";
            let analysis = analyse(src);
            let items = completions(
                src,
                0,
                8,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            if let Some(geturl) = items.iter().find(|i| i.label == "http::geturl") {
                assert_eq!(
                    geturl.detail.as_deref(),
                    Some("stdlib (http)"),
                    "{geturl:?}"
                );
            }
        }
        #[test]
        fn builtin_completion_filters_by_partial() {
            crate::install_surfaces();
            // Partial `whi` should yield `while` but not unrelated
            // commands like `puts`.
            let src = "whi\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                3,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"while"),
                "expected `while`; got {labels:?}"
            );
            assert!(
                !labels.contains(&"puts"),
                "should NOT contain `puts` for partial `whi`; got {labels:?}",
            );
        }
        #[test]
        fn builtin_completion_lists_registry_commands_at_command_position() {
            crate::install_surfaces();
            // No user-defined procs, partial `pu` → `puts` (and any
            // other registered command beginning with `pu`) should
            // surface.
            let src = "pu\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                2,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"puts"),
                "expected `puts` from registry; got {labels:?}",
            );
        }
        #[test]
        fn builtin_completion_merges_procs_and_registry() {
            crate::install_surfaces();
            // Both a user-defined proc and built-in commands should
            // surface when both apply.
            let src = "proc parade {} {}\npar\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                1,
                3,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"parade"),
                "expected user proc `parade`; got {labels:?}",
            );
            // `parray` is a stdlib command starting with `par`.
            assert!(
                labels.contains(&"parray"),
                "expected built-in `parray`; got {labels:?}",
            );
        }
        #[test]
        fn builtin_completion_none_registry_keeps_minimal_behaviour() {
            crate::install_surfaces();
            // Passing `None` for the registry must not regress the
            // minimal port's behaviour — proc-name completion alone.
            let src = "proc helper {} {}\nhe\n";
            let analysis = analyse(src);
            let items_no_registry = completions(
                src,
                1,
                2,
                &analysis,
                None,
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels_no_registry: Vec<&str> =
                items_no_registry.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels_no_registry.contains(&"helper"),
                "expected `helper` proc; got {labels_no_registry:?}",
            );
            // No registry commands surface without the registry.
            assert_eq!(items_no_registry.len(), 1, "{items_no_registry:?}");
        }
        #[test]
        fn builtin_completion_skipped_inside_variable_trigger() {
            crate::install_surfaces();
            // Variable trigger (`$par`) must take precedence and
            // suppress built-in command completions even when a
            // registry is supplied, via the `variable_completions`
            // short-circuit at the top of `completions`.
            let src = "set apple 1\nset $par\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                1,
                8,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            // Only variable completions allowed here.
            for it in &items {
                assert_eq!(
                    it.kind,
                    CompletionKind::Variable,
                    "variable trigger should suppress built-ins; got {it:?}",
                );
            }
        }
        #[test]
        fn builtin_completion_skips_math_operators() {
            crate::install_surfaces();
            // The registry registers `+` / `-` / `*` / etc. as
            // commands (Tcl 9 `tcl::mathop`), but they don't make
            // sense as completion items at a command position.
            let src = "+\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                1,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            for op in &["+", "-", "*", "/", ">", ">=", "<", "<=", "==", "!="] {
                assert!(
                    !labels.contains(op),
                    "math operator `{op}` should be filtered out; got {labels:?}",
                );
            }
        }
        #[test]
        fn builtin_completion_skips_word_form_operators() {
            crate::install_surfaces();
            let src = "\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                0,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            for op in &["eq", "ne", "in", "ni", "lt", "le", "gt", "ge"] {
                assert!(
                    !labels.contains(op),
                    "word-form operator `{op}` should be filtered out; got {labels:?}",
                );
            }
        }
        #[test]
        fn call_completion_does_not_fire_in_plain_tcl_dialect() {
            crate::install_surfaces();
            // Plain Tcl registry has no `call` spec, so `help` is an argument of
            // an unknown command: data, where no command name is offered.
            let src = "proc helper {} {}\ncall help\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                1,
                9,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                !labels.contains(&"helper"),
                "the iRules `call` completion must not fire; got {labels:?}",
            );
        }
        #[test]
        fn call_completion_excludes_builtin_commands() {
            crate::install_surfaces();
            // Built-in `puts` starts with `p`.  In a `call p`
            // context, the completion list should contain user
            // procs starting with `p` but never `puts`.
            let src = "proc parade {} {}\ncall p\n";
            let analysis = analyse_for(src, "f5-irules");
            let registry = irules_registry();
            let items = completions(
                src,
                1,
                6,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(labels.contains(&"parade"), "{labels:?}");
            assert!(
                !labels.contains(&"puts"),
                "`puts` is a built-in; should not surface in `call` context: {labels:?}",
            );
        }
        #[test]
        fn call_completion_skipped_at_word_index_other_than_1() {
            crate::install_surfaces();
            // `call helper extra` — word-index 2 is an argument of the called
            // procedure: data, where neither procedures nor built-ins are offered.
            let src = "proc helper {} {}\ncall helper e\n";
            let analysis = analyse_for(src, "f5-irules");
            let registry = irules_registry();
            let items = completions(
                src,
                1,
                14,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.is_empty(),
                "no command name belongs at word-index 2; got {labels:?}",
            );
        }
        #[test]
        fn call_completion_surfaces_user_procs_at_word_index_1() {
            crate::install_surfaces();
            // Two user procs starting with `he`, plus one that
            // doesn't.  Built-in `puts` starts with `p` so won't
            // surface against `he` either way — but we use it as
            // additional cover.
            let src = "proc helper {} {}\nproc help_inner {} {}\nproc unrelated {} {}\ncall he\n";
            let analysis = analyse_for(src, "f5-irules");
            let registry = irules_registry();
            let items = completions(
                src,
                3,
                7,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"helper") && labels.contains(&"help_inner"),
                "expected user procs `helper` and `help_inner`; got {labels:?}",
            );
            assert!(
                !labels.contains(&"unrelated"),
                "should filter on partial `he`; got {labels:?}",
            );
            // Every result must be a user proc — built-in commands
            // are excluded from the `call` context.
            for it in &items {
                assert_eq!(
                    it.kind,
                    CompletionKind::Function,
                    "every call-completion item should be a Function; got {it:?}",
                );
            }
        }
        #[test]
        fn command_completion_gates_commands_by_package_version() {
            crate::install_surfaces();
            // `ttk::button` needs Tk 8.5. On a tcl8.4 host the shipped Tk is
            // 8.4 (the §7.1 TracksBase pin) and a require cannot raise it —
            // not offered. On a tcl8.6 host the shipped Tk is 8.6 even when
            // the file writes `package require Tk 8.4` (a minimum, not a
            // downgrade) — offered; the old require-only floor wrongly hid it.
            let registry = CommandRegistry::build_default();
            let older = "package require Tk 8.4\nttk::b\n";
            let a1 = analyse_for(older, "tcl8.4");
            let l1: Vec<String> = completions(
                older,
                1,
                6,
                &a1,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
            )
            .into_iter()
            .map(|i| i.label)
            .collect();
            assert!(
                !l1.iter().any(|l| l == "ttk::button"),
                "a tcl8.4 host (Tk 8.4) must not offer ttk::button: {l1:?}",
            );

            let a1_86 = analyse_for(older, "tcl8.6");
            let l1_86: Vec<String> = completions(
                older,
                1,
                6,
                &a1_86,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            )
            .into_iter()
            .map(|i| i.label)
            .collect();
            assert!(
                l1_86.iter().any(|l| l == "ttk::button"),
                "a tcl8.6 host ships Tk 8.6; `require Tk 8.4` does not downgrade it: {l1_86:?}",
            );

            let newer = "package require Tk 8.5\nttk::b\n";
            let a2 = analyse_for(newer, "tcl8.6");
            let l2: Vec<String> = completions(
                newer,
                1,
                6,
                &a2,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            )
            .into_iter()
            .map(|i| i.label)
            .collect();
            assert!(
                l2.iter().any(|l| l == "ttk::button"),
                "Tk 8.5 must offer ttk::button: {l2:?}",
            );
        }
        #[test]
        fn command_completion_uses_profile_availability() {
            crate::install_surfaces();
            let src = "dic\n";
            let analysis = analyse_for(src, "f5-iapps");
            // iApps ride the `f5-tcl` trunk — a fork of Tcl at 8.4.6
            // (measured, bigip-irule-parser-measurements.md §4a: `dict` fails
            // in `IAppImplementation`) — so `dict` is NOT offered there…
            let registry = tcl_registry::model::ingress::static_context_for("f5-iapps").commands();
            let items = completions(
                src,
                0,
                3,
                &analysis,
                Some(registry),
                None,
                tcl_registry::model::ingress::resolve_environment("f5-iapps").analyser_profile(),
            );
            assert!(
                !items.iter().any(|i| i.label == "dict"),
                "dict must not be offered under f5-iapps (8.4.6 trunk, measured)"
            );
            // …while the banned iRules commands never surface there.
            let irules_reg =
                tcl_registry::model::ingress::static_context_for("f5-irules").commands();
            let exec_src = "exe\n";
            let exec_analysis = analyse_for(exec_src, "f5-irules");
            let irules_items = completions(
                exec_src,
                0,
                3,
                &exec_analysis,
                Some(irules_reg),
                None,
                tcl_dialect::DialectProfile::irules(),
            );
            assert!(
                !irules_items.iter().any(|i| i.label == "exec"),
                "exec is banned in iRules and must not be completed"
            );
        }
        #[test]
        fn completion_items_expose_command_provenance_details() {
            crate::install_surfaces();
            let source = "pu\n";
            let analysis = analyse_for(source, "tcl8.6");
            let items = completions(
                source,
                0,
                2,
                &analysis,
                analysis.resolved_registry(),
                None,
                analysis.resolved_profile().unwrap(),
            );
            let puts = items.iter().find(|item| item.label == "puts").unwrap();
            assert_eq!(puts.detail.as_deref(), Some("built-in"));
        }
        #[test]
        fn empty_partial_lists_all_procs() {
            crate::install_surfaces();
            let src = "proc alpha {} {}\nproc beta {} {}\n\n";
            let analysis = analyse(src);
            let items = completions(
                src,
                2,
                0,
                &analysis,
                None,
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(labels.contains(&"alpha"));
            assert!(labels.contains(&"beta"));
        }
        #[test]
        fn fuzzy_fallback_offers_lsearch_for_lsaerch() {
            crate::install_surfaces();
            let src = "lsaerch\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                7,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let lsearch = items
                .iter()
                .find(|i| i.label == "lsearch")
                .unwrap_or_else(|| panic!("expected fuzzy lsearch, got {items:?}"));
            // Decorated so editors neither hide nor re-order the item.
            assert_eq!(lsearch.filter_text.as_deref(), Some("lsaerch"));
            assert_eq!(lsearch.sort_text.as_deref(), Some("F00_lsearch"));
        }
        #[test]
        fn fuzzy_fallback_skips_one_char_fragment() {
            crate::install_surfaces();
            // `q` prefix-matches no command and is below the fragment
            // minimum — the response stays empty rather than fuzzing.
            let src = "q\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                0,
                1,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            assert!(items.is_empty(), "got {items:?}");
        }
        #[test]
        fn invoked_proc_completions_fuzzy_falls_back() {
            crate::install_surfaces();
            let src = "proc greet {} {}\nproc shout {} {}\ngret";
            let analysis = analyse(src);
            let items = completions(
                src,
                2,
                4,
                &analysis,
                analysis.resolved_registry(),
                None,
                analysis.resolved_profile().unwrap(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert_eq!(labels, vec!["greet"]);
            assert_eq!(items[0].filter_text.as_deref(), Some("gret"));
        }
        #[test]
        fn prefix_proc_list_pinned() {
            crate::install_surfaces();
            let src = "proc alpha {} {}\nproc beta {} {}\nal\n";
            let analysis = analyse(src);
            let items = completions(
                src,
                2,
                2,
                &analysis,
                None,
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert_eq!(labels, vec!["alpha"]);
            assert_eq!(items[0].insert_text, "::alpha");
            assert_eq!(
                items[0].filter_text, None,
                "prefix matches stay undecorated"
            );
        }

        #[test]
        fn proc_completion_lists_user_defined_procs() {
            crate::install_surfaces();
            let src = "proc greet {} {}\nproc shout {} {}\ng\n";
            let analysis = analyse(src);
            // Cursor right after `g` on third line.
            let items = completions(
                src,
                2,
                1,
                &analysis,
                None,
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            assert_eq!(items.len(), 1, "{items:?}");
            assert_eq!(items[0].kind, CompletionKind::Function);
            assert_eq!(items[0].label, "greet");
        }
        #[test]
        fn proc_completion_quotes_retained_callable_source() {
            crate::install_surfaces();
            let source = "proc {odd name} {} {}\nodd";
            for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
                let analysis = Analyser::new().analyse(source, engine);
                let items = public_completions_at(source, 1, 3, &analysis);
                assert_eq!(items.len(), 1, "{engine}: {items:?}");
                assert_eq!(items[0].insert_text, "\"::odd name\"", "{engine}");
            }
        }
        #[test]
        fn proc_completion_withdraws_unaddressable_colon_publication() {
            crate::install_surfaces();
            let source = "namespace eval N {proc :f {} {return LOCAL}}\n:f";
            for engine in ["tcl8.6", "tcl9.0", "tcl9.1"] {
                let analysis = Analyser::new().analyse(source, engine);
                assert!(
                    source_completions_at(source, 1, 2, &analysis).is_empty(),
                    "{engine}"
                );
            }
        }
        #[test]
        fn proc_sort_text_has_lower_bucket_for_used_procs() {
            crate::install_surfaces();
            // Three calls to `greet` and zero calls to `shout`.
            // The completion-list partial is empty (cursor on
            // line 6 col 0), so both procs surface — `greet` in
            // bucket 3 (≥3 calls) and `shout` in bucket 5 (no
            // calls).
            let src = "proc greet {} {}\nproc shout {} {}\ngreet\ngreet\ngreet\n\n";
            let analysis = analyse(src);
            let items = completions(
                src,
                5,
                0,
                &analysis,
                None,
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let greet = items
                .iter()
                .find(|i| i.label == "greet")
                .unwrap_or_else(|| panic!("greet missing from {items:?}"));
            let greet_sort = greet.sort_text.as_deref().unwrap_or("");
            assert!(
                greet_sort.starts_with("A003_"),
                "greet sort_text {greet_sort:?} should land in bucket 3",
            );
            let shout = items
                .iter()
                .find(|i| i.label == "shout")
                .unwrap_or_else(|| panic!("shout missing from {items:?}"));
            let shout_sort = shout.sort_text.as_deref().unwrap_or("");
            assert!(
                shout_sort.starts_with("A005_"),
                "shout sort_text {shout_sort:?} should land in bucket 5",
            );
            // Lower bucket sorts first.
            assert!(greet_sort < shout_sort);
        }
        #[test]
        fn tk_commands_never_offered_in_irules() {
            crate::install_surfaces();
            // Even a stray `package require Tk` cannot make Tk valid in iRules —
            // the command is dialect-gated out.
            let registry = CommandRegistry::build_default();
            let src = "package require Tk\nbutt\n";
            let analysis = analyse_for(src, "f5-irules");
            let items = completions(
                src,
                1,
                4,
                &analysis,
                Some(&registry),
                None,
                tcl_dialect::DialectProfile::irules(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                !labels.contains(&"button"),
                "Tk `button` must never surface in iRules: {labels:?}",
            );
        }
        #[test]
        fn tk_commands_offered_in_wish_tk_dialect() {
            crate::install_surfaces();
            // A `wish`-labelled document (`tk` dialect) is implicitly Tk-loaded.
            let registry = CommandRegistry::build_default();
            let src = "butt\n";
            let analysis = analyse_for(src, "tk");
            let items = completions(
                src,
                0,
                4,
                &analysis,
                Some(&registry),
                None,
                tcl_lsp_core::profile_for_dialect("tk"),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"button"),
                "Tk `button` should surface in the `tk` dialect: {labels:?}",
            );
        }
        #[test]
        fn tk_commands_only_offered_when_tk_is_loaded() {
            crate::install_surfaces();
            let registry = CommandRegistry::build_default();

            // Plain `.tcl` (tcl8.6) with no `package require Tk`: Tk widget
            // commands must NOT be offered, even though the registry knows them.
            let src = "butt\n";
            let analysis = analyse(src);
            let items = completions(
                src,
                0,
                4,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                !labels.contains(&"button"),
                "Tk `button` must not surface without `package require Tk`: {labels:?}",
            );

            // Once `package require Tk` is declared, `button` becomes available.
            let src = "package require Tk\nbutt\n";
            let analysis = analyse(src);
            let items = completions(
                src,
                1,
                4,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"button"),
                "Tk `button` should surface after `package require Tk`: {labels:?}",
            );
        }
        #[test]
        fn tk_completion_follows_the_placement_not_the_environment_name() {
            crate::install_surfaces();
            let registry = CommandRegistry::build_default();
            let offers = |src: &str, line: u32, character: u32, dialect: &str| {
                let analysis = analyse_for(src, dialect);
                completions(
                    src,
                    line,
                    character,
                    &analysis,
                    Some(&registry),
                    None,
                    tcl_lsp_core::profile_for_dialect(dialect),
                )
                .iter()
                .any(|item| item.label == "button")
            };
            // Ambient: `wish` under either spelling of its identity.
            assert!(offers("butt\n", 0, 4, "tk"), "tk");
            assert!(offers("butt\n", 0, 4, "wish"), "wish");
            // Hosted: offered only once this document requires it.
            assert!(!offers("butt\n", 0, 4, "tcl8.6"), "tcl8.6 bare");
            assert!(!offers("butt\n", 0, 4, "tcl"), "lenient sink bare");
            assert!(
                offers("package require Tk\nbutt\n", 1, 4, "tcl8.6"),
                "tcl8.6 with a require"
            );
            // Unhostable: a vendor shell declares no Tk placement, so a stray
            // require changes nothing.
            for shell in ["f5-iapps", "xilinx-eda-tcl", "bpf"] {
                assert!(
                    !offers("package require Tk\nbutt\n", 1, 4, shell),
                    "{shell}"
                );
            }
        }
        #[test]
        fn workspace_none_keeps_single_doc_behaviour() {
            crate::install_surfaces();
            let cur_src = "proc greet {} {}\ngr\n";
            let cur = analyse(cur_src);
            let items = completions(
                cur_src,
                1,
                2,
                &cur,
                None,
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert_eq!(labels, vec!["greet"], "{labels:?}");
        }
        #[test]
        fn workspace_procs_do_not_duplicate_local_procs() {
            crate::install_surfaces();
            use tcl_lsp_core::workspace_index::WorkspaceIndex;
            // Both the current doc and the index contain `greet`.
            // The result must list `greet` once (the local entry).
            let cur_src = "proc greet {} {}\ngr\n";
            let cur = analyse(cur_src);
            let index = WorkspaceIndex::from_documents([("file:///cur.tcl", &cur)]);
            let items = completions(
                cur_src,
                1,
                2,
                &cur,
                None,
                Some(&index),
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let count = items.iter().filter(|i| i.label == "greet").count();
            assert_eq!(count, 1, "{items:?}");
        }
        #[test]
        fn workspace_procs_surface_in_completion() {
            crate::install_surfaces();
            use tcl_lsp_core::workspace_index::WorkspaceIndex;
            // Current doc defines `local_proc`; a sibling doc
            // defines `shared_helper`.  Completing `s` should
            // surface the cross-document proc.
            let cur_src = "proc local_proc {} {}\ns\n";
            let cur = analyse(cur_src);
            let other = analyse("proc shared_helper {} {}\n");
            let index = WorkspaceIndex::from_documents([
                ("file:///cur.tcl", &cur),
                ("file:///other.tcl", &other),
            ]);
            let items = completions(
                cur_src,
                1,
                1,
                &cur,
                None,
                Some(&index),
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"shared_helper"),
                "expected cross-doc proc; got {labels:?}",
            );
            // It's tagged as a workspace proc in the detail.
            let helper = items.iter().find(|i| i.label == "shared_helper").unwrap();
            assert!(
                helper.detail.as_deref().unwrap_or("").contains("workspace"),
                "{helper:?}",
            );
            assert!(helper.sort_text.as_deref().unwrap_or("").starts_with("C0_"));
        }
    }
    mod methods {
        use super::*;
        fn labels(source: &str, dialect: &'static str, line: u32) -> Vec<String> {
            let analysis = analyse_for(source, dialect);
            let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
            completions(
                source,
                line,
                5,
                &analysis,
                Some(registry),
                None,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            )
            .into_iter()
            .map(|item| item.label)
            .collect()
        }
        #[test]
        fn bareword_completion_does_not_leak_unrelated_variable_class() {
            crate::install_surfaces();
            let src = "oo::class create Bar {\n    method get {} {}\n}\nset b [Bar new]\nb \n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                4,
                2,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                !labels.contains(&"get"),
                "bareword `b` was never created — must not complete as `Bar`: {labels:?}"
            );
        }
        #[test]
        fn class_command_completion_honours_a_self_scoped_unexport() {
            crate::install_surfaces();
            // The class-side half. Ignoring a `self`-scoped `unexport` leaves the
            // class command offering a member `::Counter m` rejects at runtime;
            // routing the flip to the class-object side makes it honour it.
            let hidden = "oo::class create Counter {\n    self {\n        method m {} {}\n        unexport m\n    }\n}\nCounter \n";
            let shown = "oo::class create Counter {\n    self {\n        method m {} {}\n    }\n}\nCounter \n";
            let registry = CommandRegistry::build_default();
            for (src, line, want) in [(hidden, 6, false), (shown, 5, true)] {
                let analysis = analyse(src);
                let items = completions(
                    src,
                    line,
                    8,
                    &analysis,
                    Some(&registry),
                    None,
                    tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
                );
                let offered = items.iter().any(|i| {
                    i.label == "m" && i.detail.as_deref().unwrap_or("").contains("::Counter")
                });
                assert_eq!(offered, want, "{src}");
            }
        }
        #[test]
        fn class_command_completion_ignores_an_unwrapped_unexport() {
            crate::install_surfaces();
            // The mirror direction, and the false positive an un-sided setter
            // causes: an *unwrapped* `unexport` acts on the
            // instance side, so a class-object-side member of that name keeps its
            // exported state. Oracle: `oo::class create E2 { self { method
            // onlyclass {} {…} } }; oo::define E2 { unexport onlyclass }` leaves
            // `info object methods ::E2` -> onlyclass and `::E2 onlyclass` -> oc.
            let src = "oo::class create Counter {\n    self {\n        method onlyclass {} {}\n    }\n}\noo::define Counter {\n    unexport onlyclass\n}\nCounter \n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                8,
                8,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            );
            assert!(
                items.iter().any(|i| i.label == "onlyclass"),
                "an instance-side unexport must not hide a class-side method: {:?}",
                items.iter().map(|i| &i.label).collect::<Vec<_>>(),
            );
        }
        #[test]
        fn fuzzy_method_surfaces_when_response_would_be_empty() {
            crate::install_surfaces();
            // `$d brk` — no method prefix-matches and no command comes
            // within the edit budget, so the response-level fallback offers
            // the instance's `bark`.
            let src = "oo::class create Dog {\n    method bark {} {}\n    method beg {} {}\n}\nset d [Dog new]\n$d brk\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                5,
                6,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let bark = items
                .iter()
                .find(|i| i.label == "bark")
                .unwrap_or_else(|| panic!("expected fuzzy bark, got {items:?}"));
            assert!(
                bark.detail.as_deref().unwrap_or("").starts_with("method"),
                "method item expected, got {:?}",
                bark.detail,
            );
        }
        #[test]
        fn malformed_braced_instance_head_does_not_offer_method_completion() {
            crate::install_surfaces();
            let src = "oo::class create Dog {\n    method bark {} {}\n}\nset x [Dog new]\n${x ba\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                4,
                6,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            assert!(
                !items.iter().any(|item| item.label == "bark"),
                "malformed `${{x` must not dispatch through real `x`: {items:?}"
            );
        }
        #[test]
        fn method_typo_does_not_hijack_command_prefix_matches() {
            crate::install_surfaces();
            // `$d xy` — no method prefix-matches, but the proc `xyz` does;
            // the fall-through command/proc list must stay exactly as
            // before (no fuzzy methods creep in alongside it).
            let src = "oo::class create Dog {\n    method xx {} {}\n}\nproc xyz {} {}\nset d [Dog new]\n$d xy\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                5,
                5,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(labels.contains(&"xyz"), "prefix proc expected: {labels:?}");
            assert!(
                !labels.contains(&"xx"),
                "fuzzy method must not pad a prefix-matching response: {labels:?}",
            );
            assert!(items.iter().all(|i| i.filter_text.is_none()));
        }
        #[test]
        fn obj_method_completion_excludes_class_side_methods() {
            crate::install_surfaces();
            // `classmethod build` is callable on the *class* command, not on an
            // instance.  `$obj ` completion must offer the instance method
            // (`bark`) but not the class-side `build`.
            let src = "oo::class create Dog {\n    method bark {} {}\n    classmethod build {} {}\n}\nset d [Dog new]\n$d \n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            // Cursor after `$d ` on line 5.
            let items = completions(
                src,
                5,
                3,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"bark"),
                "instance method missing: {labels:?}"
            );
            assert!(
                !labels.contains(&"build"),
                "class-side method must not appear on an instance: {labels:?}",
            );
        }
        #[test]
        fn obj_method_completion_filters_by_partial() {
            crate::install_surfaces();
            let src = "oo::class create Dog {\n    method bark {} {}\n    method beg {} {}\n    method sit {} {}\n}\nset d [Dog new]\n$d b\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                6,
                4,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"bark") && labels.contains(&"beg"),
                "{labels:?}"
            );
            assert!(
                !labels.contains(&"sit"),
                "partial `b` should exclude sit: {labels:?}"
            );
        }
        #[test]
        fn obj_method_completion_includes_a_literal_foreach_installed_method() {
            crate::install_surfaces();
            // The loop-installed names must be offered exactly
            // like an ordinary written method — completion, like hover /
            // definition / outline, reads the same `ClassDef::methods` table.
            let src = concat!(
                "oo::class create Widget {\n",
                "    foreach m {alpha beta gamma} {\n",
                "        method $m {args} { return $args }\n",
                "    }\n",
                "    method fetch {item} { return $item }\n",
                "}\n",
                "set d [Widget new]\n",
                "$d \n",
            );
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            // Cursor after `$d ` on line 7.
            let items = completions(
                src,
                7,
                3,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            for name in ["alpha", "beta", "gamma", "fetch"] {
                assert!(labels.contains(&name), "{name} missing: {labels:?}");
            }
        }
        #[test]
        fn obj_method_completion_includes_generated_property_accessors() {
            crate::install_surfaces();
            // W308 and the semantic-token
            // classifier accept the `configure` an `oo::configurable`
            // class generates for its `property` members — completion must
            // offer the same surface, or the editor colours a method it will
            // not complete.  `cget` is not generated (`configurable.n`) and
            // must not be offered.
            let src = "oo::configurable create Point {\n    property x\n    method shift {} {}\n}\nset p [Point new]\n$p \n";
            let analysis = analyse9(src);
            let registry = CommandRegistry::build_default();
            // Cursor after `$p ` on line 5.
            let items = completions(
                src,
                5,
                3,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(labels.contains(&"shift"), "declared method: {labels:?}");
            assert!(
                labels.contains(&"configure"),
                "generated accessor missing: {labels:?}"
            );
            assert!(
                !labels.contains(&"cget"),
                "cget is not generated and must not be offered: {labels:?}"
            );
            let configure = items.iter().find(|i| i.label == "configure").unwrap();
            assert!(
                configure
                    .detail
                    .as_deref()
                    .unwrap_or("")
                    .contains("generated"),
                "{:?}",
                configure.detail
            );
        }
        #[test]
        fn obj_method_completion_includes_inherited() {
            crate::install_surfaces();
            let src = "oo::class create Animal {\n    method eat {} {}\n}\noo::class create Dog {\n    superclass Animal\n    method bark {} {}\n}\nset d [Dog new]\n$d \n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            // Cursor after `$d ` on line 8.
            let items = completions(
                src,
                8,
                3,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(labels.contains(&"bark"), "own method missing: {labels:?}");
            assert!(
                labels.contains(&"eat"),
                "inherited method missing: {labels:?}"
            );
            assert!(labels.contains(&"destroy"), "builtin missing: {labels:?}");
            // The inherited one is labelled as such.
            let eat = items.iter().find(|i| i.label == "eat").unwrap();
            assert!(
                eat.detail
                    .as_deref()
                    .unwrap_or("")
                    .contains("inherited from ::Animal"),
                "{:?}",
                eat.detail
            );
        }
        #[test]
        fn obj_method_completion_inherits_generated_accessors_through_plain_subclass() {
            crate::install_surfaces();
            // A plain `oo::class` subclass of a configurable class inherits the
            // generated `configure` as a real method — same MRO fold as W308.
            let src = "oo::configurable create Point {\n    property x\n}\noo::class create Point3 {\n    superclass Point\n    property z\n}\nset p [Point3 new]\n$p \n";
            let analysis = analyse9(src);
            let registry = CommandRegistry::build_default();
            // Cursor after `$p ` on line 8.
            let items = completions(
                src,
                8,
                3,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"configure"),
                "inherited generated accessor missing: {labels:?}"
            );
        }
        #[test]
        fn obj_method_completion_layers_per_object_members_and_flips() {
            crate::install_surfaces();
            // Per-object member state reaches completion: a
            // `oo::objdefine`d method is offered ahead of the class chain, a
            // per-object `unexport` masks a class-provided member (oracle:
            // `$d bark` → `unknown method "bark"`, tclsh 9.0.4 / 8.6.14), and a
            // per-object `export` revives one the name rule left unexported.
            let src = "oo::class create Dog {\n    method bark {} {}\n    method Fetch {} {}\n}\n\
                           set d [Dog new]\n\
                           oo::objdefine $d {\n    method roll {} {}\n    unexport bark\n    export Fetch\n}\n\
                           $d \n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            // Cursor after `$d ` on line 10.
            let items = completions(
                src,
                10,
                3,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"roll"),
                "the per-object member must be offered: {labels:?}",
            );
            assert!(
                !labels.contains(&"bark"),
                "a per-object unexport masks the class member: {labels:?}",
            );
            assert!(
                labels.contains(&"Fetch"),
                "a per-object export revives an unexported class member: {labels:?}",
            );
            let roll = items.iter().find(|i| i.label == "roll").unwrap();
            assert!(
                roll.detail.as_deref().unwrap_or("").contains("per-object"),
                "{:?}",
                roll.detail
            );
        }
        #[test]
        fn obj_method_completion_leaves_sibling_objects_untouched() {
            crate::install_surfaces();
            // TN (CRITICAL FP guard) for the per-object layering: another instance of
            // the same class carries none of the first object's per-object state.
            let src = "oo::class create Dog {\n    method bark {} {}\n}\n\
                           set d [Dog new]\n\
                           set e [Dog new]\n\
                           oo::objdefine $d {\n    method roll {} {}\n    unexport bark\n}\n\
                           $e \n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                9,
                3,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"bark"),
                "the sibling's class member survives: {labels:?}",
            );
            assert!(
                !labels.contains(&"roll"),
                "another object's per-object member must not be offered: {labels:?}",
            );
        }
        #[test]
        fn obj_method_completion_offers_no_accessor_on_a_plain_class() {
            crate::install_surfaces();
            // The other direction: a plain `oo::class` with no configurable
            // ancestor has no `configure` — offering one would complete a
            // method that fails at dispatch (the W308 true positive's twin).
            let src =
                "oo::class create Plain {\n    method only {} {}\n}\nset p [Plain new]\n$p \n";
            let analysis = analyse9(src);
            let registry = CommandRegistry::build_default();
            // Cursor after `$p ` on line 4.
            let items = completions(
                src,
                4,
                3,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                !labels.contains(&"configure"),
                "plain class must not offer configure: {labels:?}"
            );
        }
        #[test]
        fn obj_method_completion_offers_the_builtin_destroy_as_the_class_exports_it() {
            crate::install_surfaces();
            // tclsh 8.6.18, 9.0.4 and 9.1.0:
            //   oo::class create A {method bark {} {}; unexport destroy}
            //   oo::class create P {unexport destroy}
            //   oo::class create C {superclass P; method bark {} {}}
            //   oo::class create D {superclass A; export destroy}
            //   info object methods [X new] -all  ->  A: bark  C: bark  D: bark destroy
            //   and `$o destroy` fails on A and C and runs on D.
            let decls = "oo::class create A {method bark {} {}; unexport destroy}\n\
                         oo::class create P {unexport destroy}\n\
                         oo::class create C {superclass P; method bark {} {}}\n\
                         oo::class create D {superclass A; export destroy}\n";
            for (class, offered) in [("A", false), ("C", false), ("D", true)] {
                let src = format!("{decls}set o [{class} new]\n$o \n");
                let analysis = analyse(&src);
                let registry = CommandRegistry::build_default();
                let items = completions(
                    &src,
                    5,
                    3,
                    &analysis,
                    Some(&registry),
                    None,
                    tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                );
                let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
                assert!(labels.contains(&"bark"), "{class}: {labels:?}");
                assert_eq!(labels.contains(&"destroy"), offered, "{class}: {labels:?}");
            }
        }
        #[test]
        fn obj_method_completion_omits_an_unwrapped_deleted_method() {
            crate::install_surfaces();
            // The same provider, destructive half. An unwrapped
            // `deletemethod` removes the instance method in real Tcl, so offering
            // it would complete a name the interpreter does not have.
            let src = "oo::class create Dog {\n    method bark {} {}\n    method sit {} {}\n    deletemethod bark\n}\nset d [Dog new]\n$d \n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                6,
                3,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(labels.contains(&"sit"), "sibling missing: {labels:?}");
            assert!(
                !labels.contains(&"bark"),
                "deleted method must not be offered: {labels:?}",
            );
        }
        #[test]
        fn obj_method_completion_survives_a_self_scoped_unexport_of_the_same_name() {
            crate::install_surfaces();
            // The visibility flip is sided: a class-object-side `unexport bark`
            // must not un-export the instance method of the same name, or
            // instance completion (which keeps only `visibility == "public"`)
            // drops `bark` entirely.
            // Oracle, byte-identical on tclsh 9.0.4 and 8.6.14:
            //   oo::class create C { method m {} {return inst-m}
            //                        self { method m {} {return class-m}
            //                               unexport m } }
            //   info class methods ::C  -> m        (instance side still exported)
            //   [::C new] m             -> inst-m   (still dispatches)
            let src = "oo::class create Dog {\n    method bark {} {}\n    self {\n        method bark {} {}\n        unexport bark\n    }\n}\nset d [Dog new]\n$d \n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            // Cursor after `$d ` on line 8.
            let items = completions(
                src,
                8,
                3,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"bark"),
                "a `self`-scoped unexport must not hide the instance method: {labels:?}",
            );
        }
        #[test]
        fn object_member_completion_keeps_own_methods_and_ignores_a_nul_mask() {
            crate::install_surfaces();
            let labels = |src: &str| {
                let analysis = analyse_for(src, "tcl");
                completions(
                    src,
                    1,
                    4,
                    &analysis,
                    None,
                    None,
                    tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
                )
                .into_iter()
                .map(|item| item.label)
                .collect::<Vec<_>>()
            };
            assert_eq!(
                labels(
                    "oo::class create C {}; set o [C new]; oo::objdefine $o {method prior {} {}}\n$o p"
                ),
                ["prior"]
            );
            assert_eq!(
                labels(
                    "oo::class create C {method run {} {}}; set o [C new]; oo::objdefine $o {unexport {nul\0mask}}\n$o r"
                ),
                ["run"]
            );
        }
        #[test]
        fn widget_bareword_completion_offers_subcommands() {
            crate::install_surfaces();
            let src = "package require Tk\nttk::treeview .t\n.t i\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            // Cursor after `.t i` on line 2.
            let items = completions(
                src,
                2,
                4,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(
                labels.contains(&"instate")
                    && labels.contains(&"identify")
                    && labels.contains(&"insert"),
                "{labels:?}"
            );
            assert!(
                !labels.contains(&"curselection"),
                "must not offer an unrelated widget's subcommand: {labels:?}"
            );
        }
        #[test]
        fn widget_method_completion_follows_the_document_tk_floor() {
            crate::install_surfaces();
            fn labels(source: &str, dialect: &'static str, line: u32) -> Vec<String> {
                let analysis = analyse_for(source, dialect);
                let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
                completions(
                    source,
                    line,
                    5,
                    &analysis,
                    Some(registry),
                    None,
                    tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
                )
                .into_iter()
                .map(|item| item.label)
                .collect()
            }

            let plain = "package require Tk\nttk::treeview .t\n.t c\n";
            assert!(
                !labels(plain, "tcl9.0", 2)
                    .iter()
                    .any(|name| name == "current")
            );
            assert!(
                labels(plain, "tcl9.1", 2)
                    .iter()
                    .any(|name| name == "current")
            );

            let raised = "package require Tk 9.1\nttk::treeview .t\n.t c\n";
            assert!(
                labels(raised, "tcl9.0", 2)
                    .iter()
                    .any(|name| name == "current"),
                "an unconditional package require must raise the completion floor"
            );
        }
        #[test]
        fn widget_methods_need_the_widget_package() {
            crate::install_surfaces();
            let src = "ttk::treeview .t\n.t i\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                1,
                4,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            assert!(
                !items.iter().any(|item| item.label == "instate"),
                "{:?}",
                items.iter().map(|item| &item.label).collect::<Vec<_>>()
            );
        }
        #[test]
        fn widget_var_captured_completion_offers_subcommands() {
            crate::install_surfaces();
            let src = "package require Tk\nset lb [listbox .l]\n$lb cu\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                2,
                6,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(labels.contains(&"curselection"), "{labels:?}");
        }
    }
    mod variables {
        use super::*;
        fn dollar_labels(source: &str, line: u32, character: u32) -> Vec<String> {
            let analysis = analyse_for(source, "tcl8.6");
            let registry = CommandRegistry::build_default();
            completions(
                source,
                line,
                character,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            )
            .into_iter()
            .map(|item| item.label)
            .collect()
        }
        #[test]
        fn an_upvar_alias_completes_after_its_declaration() {
            crate::install_surfaces();
            let src = "proc inner {var} {\n    upvar 1 $var alias\n    puts $\n}\n";
            assert!(dollar_labels(src, 2, 10).contains(&"$alias".to_owned()));
        }
        #[test]
        fn array_element_completion_does_not_eat_trailing_text_when_unclosed() {
            crate::install_surfaces();
            // `$arr(k more stuff` with no `)` — accepting `$arr(key)` must replace
            // only up to the cursor, not to end-of-line, so ` more stuff` survives
            // (issue 181).
            let src = "set arr(key) 1\nset v $arr(k more stuff\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            // Line 1, cursor just after `k`: `set v $arr(k` → char col 12.
            let items = completions(
                src,
                1,
                12,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let key = items
                .iter()
                .find(|i| i.label == "$arr(key)")
                .expect("array-element completion offered");
            let edit = key.text_edit.as_ref().expect("has a replace edit");
            assert_eq!(
                edit.end_char, 12,
                "replace range must stop at the cursor, not run to EOL"
            );
        }
        #[test]
        fn array_element_completion_swallows_existing_close_paren() {
            crate::install_surfaces();
            // With a closing `)`, the replace range extends through it so the old
            // index is fully replaced.
            let src = "set arr(key) 1\nset v $arr(k)\n";
            let analysis = analyse(src);
            let registry = CommandRegistry::build_default();
            let items = completions(
                src,
                1,
                12,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let key = items
                .iter()
                .find(|i| i.label == "$arr(key)")
                .expect("array-element completion offered");
            let edit = key.text_edit.as_ref().expect("has a replace edit");
            assert_eq!(edit.end_char, 13, "replace range must cover the `)`");
        }
        #[test]
        fn dict_with_keys_of_a_literal_complete_in_its_body() {
            crate::install_surfaces();
            let src = "proc p {} {\n    set d {name alice age 30}\n    dict with d {\n        puts $\n    }\n}\n";
            let labels = dollar_labels(src, 3, 14);
            assert!(labels.contains(&"$name".to_owned()), "{labels:?}");
            assert!(labels.contains(&"$age".to_owned()), "{labels:?}");
        }
        #[test]
        fn fuzzy_array_element_offers_key_for_kye() {
            crate::install_surfaces();
            let src = "set arr(key) 1\nset v $arr(kye\n";
            let analysis = analyse(src);
            let items = completions(
                src,
                1,
                14,
                &analysis,
                None,
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert_eq!(labels, vec!["$arr(key)"], "typo'd array index");
            assert_eq!(items[0].filter_text.as_deref(), Some("$arr(kye"));
        }
        #[test]
        fn fuzzy_variable_offers_banana_for_bnaana() {
            crate::install_surfaces();
            let src = "set apple 1\nset banana 2\nputs $bnaana\n";
            let analysis = analyse(src);
            let items = completions(
                src,
                2,
                12,
                &analysis,
                None,
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert_eq!(labels, vec!["$banana"], "typo'd variable fragment");
            // Sigil included, matching the replaced `$…` range.
            assert_eq!(items[0].filter_text.as_deref(), Some("$bnaana"));
            let edit = items[0].text_edit.as_ref().expect("variable replace edit");
            assert_eq!(edit.new_text, "$banana");
        }
        #[test]
        fn special_variable_completion_uses_current_release() {
            crate::install_surfaces();
            for (dialect, precision) in [("tcl8.4", true), ("tcl9.0", false)] {
                let source = "puts $tcl_";
                let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, dialect);
                let profile =
                    tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
                let items = completions(source, 0, 10, &analysis, None, None, profile);
                assert_eq!(
                    items.iter().any(|item| item.label == "$tcl_precision"),
                    precision,
                    "{dialect}: {items:?}"
                );
                assert!(
                    items.iter().any(|item| item.label == "$tcl_platform"),
                    "{dialect}: {items:?}"
                );

                let local = "proc p {} {puts $tcl_}";
                let analysis = tcl_compiler::analyser::Analyser::new().analyse(local, dialect);
                let items = completions(local, 0, 21, &analysis, None, None, profile);
                assert!(items.is_empty(), "{dialect}: {items:?}");

                let source = "puts $tcl_platform(";
                let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, dialect);
                let items = completions(source, 0, 19, &analysis, None, None, profile);
                if dialect == "tcl8.4" {
                    assert_eq!(items.len(), 7, "{dialect}: {items:?}");
                }
                assert!(
                    items.iter().any(|item| item.label == "$tcl_platform(os)"),
                    "{dialect}: {items:?}"
                );
            }
        }
        #[test]
        fn try_on_error_bindings_complete_inside_the_handler() {
            crate::install_surfaces();
            let src = "proc p {} {\n    try {\n        error boom\n    } on error {try_msg try_opts} {\n        puts $\n    }\n}\n";
            let labels = dollar_labels(src, 4, 14);
            assert!(labels.contains(&"$try_msg".to_owned()), "{labels:?}");
            assert!(labels.contains(&"$try_opts".to_owned()), "{labels:?}");
        }
        #[test]
        fn uplevel_hash_zero_body_completes_global_variables_only() {
            crate::install_surfaces();
            let src = "set ::globalvar 9\nproc p {} {\n    set local_var 1\n    uplevel #0 {\n        set inside_var 99\n        puts $\n    }\n}\n";
            let labels = dollar_labels(src, 5, 14);
            assert!(labels.contains(&"$::globalvar".to_owned()), "{labels:?}");
            assert!(labels.contains(&"$inside_var".to_owned()), "{labels:?}");
            assert!(!labels.contains(&"$local_var".to_owned()), "{labels:?}");
        }
        #[test]
        fn uplevel_one_body_offers_its_own_variables_not_the_procs_locals() {
            crate::install_surfaces();
            let src = "proc p {} {\n    set local_var 1\n    uplevel 1 {\n        set body_var 5\n        puts $\n    }\n}\n";
            let labels = dollar_labels(src, 4, 14);
            assert!(!labels.contains(&"$local_var".to_owned()), "{labels:?}");
            assert!(labels.contains(&"$body_var".to_owned()), "{labels:?}");
        }
        #[test]
        fn variable_completion_filters_by_partial() {
            crate::install_surfaces();
            let src = "set apple 1\nset banana 2\nset $b\n";
            let analysis = analyse(src);
            let items = completions(
                src,
                2,
                6,
                &analysis,
                None,
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert_eq!(labels, vec!["$banana"]);
        }
        #[test]
        fn variable_completion_lists_globals_alphabetically() {
            crate::install_surfaces();
            let src = "set apple 1\nset banana 2\nset $\n";
            let analysis = analyse(src);
            // Cursor after `$` on the third line.
            let items = completions(
                src,
                2,
                5,
                &analysis,
                None,
                None,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            assert!(!items.is_empty(), "expected variable completions");
            assert_eq!(items[0].kind, CompletionKind::Variable);
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            // Alphabetical order.
            let mut sorted = labels.clone();
            sorted.sort_unstable();
            assert_eq!(labels, sorted);
            assert!(labels.contains(&"$apple"));
            assert!(labels.contains(&"$banana"));
        }
    }

    #[test]
    fn irules_event_snippets_suppressed_inside_when_body() {
        crate::install_surfaces();
        // Cursor inside a `when HTTP_REQUEST { }` body → the top-level
        // guard suppresses every event template.
        let src = "when HTTP_REQUEST {\n    irule\n}\n";
        let labels = irule_snippet_labels(src, 1, 9, tcl_dialect::DialectProfile::irules());
        assert!(
            labels.is_empty(),
            "event templates must not offer inside a when block; got {labels:?}",
        );
    }
    #[test]
    fn irules_event_snippets_surface_at_top_level() {
        crate::install_surfaces();
        // `irule` partial at a top-level command position in the iRules
        // dialect, including canonicalised legacy aliases, offers every
        // event template.
        for dialect in ["f5-irules", "irules", "tcl-irule"] {
            let labels = irule_snippet_labels(
                "irule",
                0,
                5,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(
                labels.iter().any(|l| l == "iRule RULE_INIT"),
                "{dialect}: expected RULE_INIT; got {labels:?}",
            );
            assert!(
                labels.iter().any(|l| l == "iRule HTTP_REQUEST"),
                "{dialect}: expected HTTP_REQUEST; got {labels:?}",
            );
        }
    }
    #[test]
    fn irules_snippets_decline_for_already_declared_event() {
        crate::install_surfaces();
        // `when RULE_INIT { }` already declared → the RULE_INIT template
        // drops out, but other event templates remain.
        let src = "when RULE_INIT {\n}\nirule";
        let labels = irule_snippet_labels(src, 2, 5, tcl_dialect::DialectProfile::irules());
        assert!(
            !labels.iter().any(|l| l == "iRule RULE_INIT"),
            "RULE_INIT already declared, should decline; got {labels:?}",
        );
        assert!(
            labels.iter().any(|l| l == "iRule HTTP_REQUEST"),
            "HTTP_REQUEST not declared, should remain; got {labels:?}",
        );
    }
    #[test]
    fn irules_snippets_hidden_in_plain_tcl_dialect() {
        crate::install_surfaces();
        // Same source, but the `tcl8.6` dialect carries no iRule
        // templates at all.
        let labels = irule_snippet_labels(
            "irule",
            0,
            5,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert!(labels.is_empty(), "got {labels:?}");
    }
}
