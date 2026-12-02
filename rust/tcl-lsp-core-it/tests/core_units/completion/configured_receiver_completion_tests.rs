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

#[test]
fn generated_member_completion_requires_current_property_source_and_registry() {
    crate::install_surfaces();
    let source = "oo::configurable create C {property p}\nset object [C new]\n$object conf";
    let analysis = Analyser::new().analyse(source, "tcl");
    let character = u32::try_from(source.lines().last().unwrap().encode_utf16().count()).unwrap();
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
