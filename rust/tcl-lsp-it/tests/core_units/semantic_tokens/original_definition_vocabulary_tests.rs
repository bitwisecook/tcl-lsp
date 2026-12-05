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
use tcl_ide_tokens::semantic_tokens::{
    NamedInstanceMap, TokenAnalysis, TokenHighlighter, WorkspaceTokenFacts,
};
use tcl_ide_tokens::{SemanticTokens, legend_token_modifiers};
use tcl_lexer::LineIndex;
fn token_kind(name: &str) -> u32 {
    u32::try_from(
        legend_token_types()
            .iter()
            .position(|item| *item == name)
            .unwrap(),
    )
    .unwrap()
}
fn default_library_modifier() -> u32 {
    1 << legend_token_modifiers()
        .iter()
        .position(|item| *item == "defaultLibrary")
        .unwrap()
}
fn decode_semantic(st: &SemanticTokens) -> Vec<(u32, u32, u32, u32, u32)> {
    let mut line = 0u32;
    let mut col = 0u32;
    let mut out = Vec::new();
    for c in st.data.chunks(5) {
        let (dl, dc, len, kind, mods) = (c[0], c[1], c[2], c[3], c[4]);
        if dl > 0 {
            line += dl;
            col = dc;
        } else {
            col += dc;
        }
        out.push((line, col, len, kind, mods));
    }
    out
}
use tcl_diagnostics::analyser::Analyser;

#[test]
fn conditional_named_instance_reports_cannot_enter_legacy_label_classification() {
    super::super::install_surfaces();
    let library = Analyser::new().analyse(
        "oo::class create C {method ping {} {}}; C create obj",
        "tcl",
    );
    let cards =
        tcl_binding::registry_invocation::source_structure::OriginalProjectClassCards::capture(
            &library,
        )
        .unwrap();
    let mut reports = NamedInstanceMap::default();
    reports.extend_conditional_source_cards(&cards);
    assert_eq!(reports.get("::obj"), Some("::C"));
    assert_eq!(
        reports.report_rows().collect::<Vec<_>>(),
        vec![("::obj", "::C")]
    );
    let mut merged = NamedInstanceMap::default();
    merged.merge_reports(&reports);
    assert_eq!(merged, reports);
    let source = "obj ping";
    let caller = Analyser::new().analyse(source, "tcl");
    let tokens = TokenHighlighter::default().full(
        source,
        None,
        TokenAnalysis::Workspace {
            facts: WorkspaceTokenFacts {
                classes: Some(library.class_hierarchy()),
                project_classes: None,
                proc_roles: None,
                named_instances: Some(&merged),
                analysis: Some(&caller),
            },
            standalone: None,
        },
    );
    assert_ne!(
        token_kind_at(
            source,
            &decode_semantic(&tokens),
            source.find("ping").unwrap()
        ),
        Some(token_kind("method"))
    );
    let providers = [cards];
    let tokens = TokenHighlighter::default().full(
        source,
        None,
        TokenAnalysis::Workspace {
            facts: WorkspaceTokenFacts {
                classes: Some(library.class_hierarchy()),
                project_classes: Some(&providers),
                proc_roles: None,
                named_instances: Some(&merged),
                analysis: Some(&caller),
            },
            standalone: None,
        },
    );
    assert_eq!(
        token_kind_at(
            source,
            &decode_semantic(&tokens),
            source.find("ping").unwrap()
        ),
        Some(token_kind("method"))
    );
}

#[test]
// naming.core.original-math-function-selection
// docs/design/analysis/name-resolution-proofs/core-original-math-function-selection.md
fn logical_math_default_library_uses_configured_source_catalogue() {
    super::super::install_surfaces();
    let source = "expr {sqrt(4) + cbrt(8) + invented(0)}";
    let tokens = retained_tokens(source, "tcl");
    for (name, expected) in [
        ("sqrt", default_library_modifier()),
        ("cbrt", 0),
        ("invented", 0),
    ] {
        let start = u32::try_from(source.find(name).unwrap()).unwrap();
        assert!(
            tokens.iter().any(|&(line, col, _, kind, modifiers)| {
                line == 0 && col == start && kind == token_kind("function") && modifiers == expected
            }),
            "{name}: {tokens:?}"
        );
    }
}

fn retained_tokens(source: &str, dialect: &str) -> Vec<(u32, u32, u32, u32, u32)> {
    let analysis = Analyser::new().analyse(source, dialect);
    decode_semantic(&TokenHighlighter::default().full(
        source,
        None,
        TokenAnalysis::Analysed(&analysis),
    ))
}

fn token_kind_at(source: &str, tokens: &[(u32, u32, u32, u32, u32)], offset: usize) -> Option<u32> {
    let position = LineIndex::new(source).position_at_utf16(u32::try_from(offset).unwrap(), source);
    tokens.iter().find_map(|&(line, column, _, kind, _)| {
        (line == position.line && column == position.character.get()).then_some(kind)
    })
}

#[test]
fn member_source_roles_keep_original_heads_names_formals_and_availability() {
    super::super::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        for source in [
            r"oo::class create C {self self metho\u0064 café {argument {optional 2}} {puts visible}}",
            r"oo::class create C {}; oo::define C self metho\u0064 café {argument {optional 2}} {puts visible}",
        ] {
            let tokens = retained_tokens(source, dialect);
            for (word, kind) in [
                (r"metho\u0064", token_kind("keyword")),
                ("café", token_kind("method")),
                ("argument", token_kind("parameter")),
                ("puts visible", token_kind("function")),
            ] {
                assert_eq!(
                    token_kind_at(source, &tokens, source.find(word).unwrap()),
                    Some(kind),
                    "{dialect}: {source}: {tokens:?}"
                );
            }
        }
    }
    let source = "oo::class create C {self property name}";
    let tokens = retained_tokens(source, "tcl8.6");
    assert_ne!(
        token_kind_at(source, &tokens, source.find("property").unwrap()),
        Some(token_kind("keyword"))
    );
    let source = "oo::class create C {definitionnamespace -instance ::defs}";
    let tokens = retained_tokens(source, "tcl9.0");
    for (word, kind) in [
        ("-instance", token_kind("decorator")),
        ("::defs", token_kind("namespace")),
    ] {
        assert_eq!(
            token_kind_at(source, &tokens, source.find(word).unwrap()),
            Some(kind)
        );
    }
    let source =
        r"proc oo::class args {}; oo::class create C {metho\u0064 hidden {argument} {puts inert}}";
    let tokens = retained_tokens(source, "tcl");
    assert_ne!(
        token_kind_at(source, &tokens, source.find("hidden").unwrap()),
        Some(token_kind("method"))
    );
}

#[test]
fn original_definition_colours_use_genuine_wrappers_and_clear_ordinary_bodies() {
    super::super::install_surfaces();
    // naming.core.original-command-source-schema
    // docs/design/analysis/name-resolution-proofs/original-command-source-schema.md
    // tclsh 8.6.18, 9.0.4 and 9.1.0 run this and report `{plain café} café`
    // for the class and object methods. `self self {…}` is not a wrapper
    // (8.6: invalid command name "self"; 9.0: wrong # args), and a bare
    // `apply` of the lambda raises invalid command name "method", so the
    // wrapper is `self {…}` and the lambda's error is caught.
    let source = "oo::class create C {\nself {method café {} {puts wrapper}}\nif 1 {method café {} {puts immediate}}\nmethod plain {} {method ordinary {} {puts inert}}\nproc p {} {method ordinary {} {puts inert}}\ncatch {apply {{} {method ordinary {} {puts inert}}}}\n}";
    let tokens = retained_tokens(source, "tcl8.6");
    for (offset, _) in source.match_indices("method café") {
        assert_eq!(
            token_kind_at(source, &tokens, offset),
            Some(token_kind("keyword")),
            "{offset}: {tokens:?}"
        );
    }
    for word in ["puts wrapper", "puts immediate"] {
        assert_eq!(
            token_kind_at(source, &tokens, source.find(word).unwrap()),
            Some(token_kind("function")),
            "{word}: {tokens:?}"
        );
    }
    for (offset, _) in source.match_indices("method ordinary") {
        assert_eq!(
            token_kind_at(source, &tokens, offset),
            Some(token_kind("function"))
        );
    }
    for (offset, _) in source.match_indices("puts inert") {
        assert_ne!(
            token_kind_at(source, &tokens, offset),
            Some(token_kind("function"))
        );
    }
}

#[test]
fn original_definition_keyword_colours_preserve_whole_escaped_source_extent() {
    super::super::install_surfaces();
    // naming.core.original-command-source-schema
    // docs/design/analysis/name-resolution-proofs/original-command-source-schema.md
    let source = r"oo::class create C {metho\u0064 café {} {puts visible}}";
    let tokens = retained_tokens(source, "tcl8.6");
    let start = source.find("metho").unwrap();
    let position = LineIndex::new(source).position_at_utf16(u32::try_from(start).unwrap(), source);
    let head = tokens
        .iter()
        .find(|&&(line, column, _, kind, _)| {
            line == position.line
                && column == position.character.get()
                && kind == token_kind("keyword")
        })
        .unwrap();
    assert_eq!(
        head.2, 11,
        "the raw escape stays within the one original word"
    );
    assert_eq!(
        token_kind_at(source, &tokens, source.find("puts").unwrap()),
        Some(token_kind("function"))
    );
    assert!(
        !tokens
            .iter()
            .any(|&(line, column, _, _, _)| line == position.line
                && position.character.get() < column
                && column < position.character.get() + head.2)
    );
}

#[test]
fn original_definition_colours_keep_keyword_body_and_release_applicability_separate() {
    super::super::install_surfaces();
    // naming.core.original-command-source-schema
    // docs/design/analysis/name-resolution-proofs/original-command-source-schema.md
    for (source, dialect, keyword, body) in [
        // A substituted parameter list does not hide the body. The list is
        // bound first: with `params` unset tclsh 8.6.18 stops at
        // `can't read "params"` and defines nothing; bound, it prints
        // `café` for `info class methods C`. (tclsh 9.0.4 cannot read a
        // global from the definition script, so this row is 8.6 only.)
        (
            "set params {}\noo::class create C {method café $params {puts visible}}",
            "tcl8.6",
            true,
            true,
        ),
        (
            "oo::class create C {method café -private {} {puts visible}}",
            "tcl9.0",
            true,
            true,
        ),
        (
            "oo::class create C {method café -private {} {puts hidden}}",
            "tcl8.6",
            true,
            false,
        ),
        (
            r#"oo::class create C {method café {} "\u0070uts hidden"}"#,
            "tcl8.6",
            true,
            false,
        ),
        (
            "oo::class create C {property p -get {puts hidden}}",
            "tcl8.6",
            false,
            false,
        ),
        (
            "oo::class create C {property p -get {puts visible}}",
            "tcl9.1",
            true,
            true,
        ),
    ] {
        let tokens = retained_tokens(source, dialect);
        let offset = source
            .find("method")
            .or_else(|| source.find("property"))
            .unwrap();
        assert_eq!(
            token_kind_at(source, &tokens, offset) == Some(token_kind("keyword")),
            keyword,
            "{dialect}: {source}: {tokens:?}"
        );
        if let Some(offset) = source.find("puts") {
            assert_eq!(
                token_kind_at(source, &tokens, offset) == Some(token_kind("function")),
                body,
                "{dialect}: {source}: {tokens:?}"
            );
        } else {
            assert!(
                !tokens.iter().any(|&(line, column, _, kind, _)| {
                    let begin = source.find("\\u0070uts").unwrap();
                    let position = LineIndex::new(source)
                        .position_at_utf16(u32::try_from(begin).unwrap(), source);
                    line == position.line
                        && column == position.character.get()
                        && kind == token_kind("function")
                }),
                "cooked source has no original executable body extent"
            );
        }
    }
}
