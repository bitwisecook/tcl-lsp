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

//! Parameter traits read from the original source: authored alias and call reports, formal references, conditions and forwarding.

use super::*;

#[test]
fn original_formal_reference_parts_keep_lexical_names_and_complete_grammar() {
    for (dialect, unicode, nested) in [
        ("tcl8.6", false, false),
        ("tcl9.1", false, true),
        ("jim", true, false),
    ] {
        let profile = tcl_registry::model::ingress::resolve_known_environment(dialect)
            .unwrap()
            .unit_profile();
        let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
        let source = r"puts $café ${p($k)} $arr($k) \$escaped {$braced} [list ${nested name}]";
        let image = tcl_lexer::SourceImage::document(source);
        let plan = tcl_lexer::native_script_words_in_with_purpose(
            image,
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
            tcl_lexer::SourceSegmentationPurpose::NestedScript,
        )
        .unwrap();
        assert!(plan.fatal_tail.is_none());
        let names = original_word_reference_names(&plan.commands[0].words).unwrap();
        let expected: HashSet<String> = [
            if unicode { "café" } else { "caf" },
            "p($k)",
            "arr",
            "k",
            "nested name",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        assert_eq!(names, expected, "{dialect}");
        let source = "puts ${a{b}c}";
        let image = tcl_lexer::SourceImage::document(source);
        let plan = tcl_lexer::native_script_words_in_with_purpose(
            image,
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
            tcl_lexer::SourceSegmentationPurpose::NestedScript,
        )
        .unwrap();
        let names = original_word_reference_names(&plan.commands[0].words).unwrap();
        assert_eq!(
            names,
            HashSet::from([if nested { "a{b}c" } else { "a{b" }.to_owned()])
        );
    }
    let config = tcl_lexer::LexerConfig::for_dialect("tcl8.6");
    let node = crate::expr_ast::ExprNode::Var {
        text: "${actual name}".into(),
        name: "unrelated report".into(),
        start: 0,
        end: 14,
    };
    let params = HashSet::from(["actual name".to_owned(), "unrelated report".to_owned()]);
    let mut facts = LocalFacts::default();
    note_params_in_expr(&node, &params, &mut facts, config, 0);
    assert!(facts.param_trait_flags.contains_key("actual name"));
    assert!(!facts.param_trait_flags.contains_key("unrelated report"));
    let mut names = Vec::new();
    assert!(walk_collect_param_refs(
        &node,
        &params,
        &mut names,
        Some(config),
        0
    ));
    assert_eq!(names, ["actual name"]);
    assert!(!walk_collect_param_refs(
        &node, &params, &mut names, None, 0
    ));
    let mut facts = LocalFacts {
        param_observations_incomplete: false,
        ..LocalFacts::default()
    };
    note_params_in_expr(&node, &params, &mut facts, config, u32::MAX);
    assert!(facts.param_observations_incomplete);
}
