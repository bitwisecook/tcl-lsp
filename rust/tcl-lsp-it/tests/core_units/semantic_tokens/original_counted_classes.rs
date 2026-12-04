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
use tcl_compiler::analyser::Analyser;
use tcl_lexer::LineIndex;
use tcl_lsp_core::semantic_tokens::{
    SemanticTokens, full_with_cu_and_analysis, legend_token_modifiers,
};
fn token_kind(name: &str) -> u32 {
    u32::try_from(
        legend_token_types()
            .iter()
            .position(|item| *item == name)
            .unwrap(),
    )
    .unwrap()
}
fn definition_modifier() -> u32 {
    1 << legend_token_modifiers()
        .iter()
        .position(|item| *item == "definition")
        .unwrap()
}
fn decode_semantic(st: &SemanticTokens) -> Vec<(u32, u32, u32, u32, u32)> {
    let (mut line, mut col) = (0, 0);
    st.data
        .chunks(5)
        .map(|c| {
            if c[0] > 0 {
                line += c[0];
                col = c[1];
            } else {
                col += c[1];
            }
            (line, col, c[2], c[3], c[4])
        })
        .collect()
}
fn kind_at(
    source: &str,
    tokens: &[(u32, u32, u32, u32, u32)],
    offset: usize,
    wanted: u32,
    modifier: u32,
) -> bool {
    let pos = LineIndex::new(source).position_at_utf16(u32::try_from(offset).unwrap(), source);
    tokens.iter().any(|&(line, col, _, kind, mods)| {
        line == pos.line && col == pos.character.get() && kind == wanted && mods == modifier
    })
}
#[test]
fn counted_nonempty_class_token_roles_colour_source_method_names() {
    super::super::install_surfaces();
    let source = "oo::class create C\\uD800 {method m\\uD801 {} {return body}}\nC\\uD800 new\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert_eq!(analysis.original_counted_class_metadata.len(), 1);
    let head = u32::try_from(source.rfind("C\\uD800 new").unwrap()).unwrap();
    let member = u32::try_from(source.find("m\\uD801").unwrap()).unwrap();
    let profile = tcl_catalogue::environment_for_dialect("tcl8.6").analyser_profile();
    let tokens = decode_semantic(&full_with_cu_and_analysis(
        source,
        profile,
        tcl_catalogue::registry_for_dialect("tcl8.6").facts(),
        None,
        Some(&analysis),
    ));
    assert!(kind_at(
        source,
        &tokens,
        usize::try_from(head).unwrap(),
        token_kind("class"),
        0
    ));
    assert!(kind_at(
        source,
        &tokens,
        usize::try_from(member).unwrap(),
        token_kind("method"),
        definition_modifier()
    ));
}
#[test]
fn counted_empty_classes_colour_only_current_authenticated_heads() {
    super::super::install_surfaces();
    let source =
        "oo::class create C\\uD800 {}\noo::class create C\\uD801 {}\nC\\uD800 new\nC\\uD801 new\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert_eq!(analysis.original_counted_class_metadata.len(), 2);
    let profile = tcl_catalogue::environment_for_dialect("tcl8.6").analyser_profile();
    let tokens = decode_semantic(&full_with_cu_and_analysis(
        source,
        profile,
        tcl_catalogue::registry_for_dialect("tcl8.6").facts(),
        None,
        Some(&analysis),
    ));
    for (name, call) in [
        ("C\\uD800 {}", "C\\uD800 new"),
        ("C\\uD801 {}", "C\\uD801 new"),
    ] {
        let declaration = u32::try_from(source.find(name).unwrap()).unwrap();
        let head = u32::try_from(source.find(call).unwrap()).unwrap();
        assert!(kind_at(
            source,
            &tokens,
            usize::try_from(declaration).unwrap(),
            token_kind("class"),
            definition_modifier()
        ));
        assert!(kind_at(
            source,
            &tokens,
            usize::try_from(head).unwrap(),
            token_kind("class"),
            0
        ));
    }
    let foreign = Analyser::new().analyse(source, "jim");
    assert_eq!(
        foreign.original_counted_class_metadata,
        [] as [tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata<
            tcl_compiler::analyser::types::OriginalCountedClass,
        >; 0]
    );
}

#[test]
fn counted_initial_method_roles_keep_exact_bytes_sides_and_source_context() {
    super::super::install_surfaces();
    let source = "oo::class create C\\uD800 {method m\\uD800 {} {}; method m\\uD800 {} {}; method m\\uD801 {} {}; self method make {} {}}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let [class] = analysis.original_counted_class_metadata.as_slice() else {
        panic!("counted class")
    };
    assert_eq!(
        class
            .metadata()
            .initial_method_declarations()
            .unwrap()
            .len(),
        4
    );
    let profile = tcl_catalogue::environment_for_dialect("tcl8.6").analyser_profile();
    let tokens = decode_semantic(&full_with_cu_and_analysis(
        source,
        profile,
        tcl_catalogue::registry_for_dialect("tcl8.6").facts(),
        None,
        Some(&analysis),
    ));
    for name in ["m\\uD800", "m\\uD801", "make"] {
        for (offset, _) in source.match_indices(name) {
            assert!(
                kind_at(
                    source,
                    &tokens,
                    offset,
                    token_kind("method"),
                    definition_modifier()
                ),
                "{name}"
            );
        }
    }
    assert_eq!(source.match_indices("m\\uD800").count(), 2);
}

#[test]
fn original_oo_roles_keep_opaque_declarations_and_actual_calls_without_ui_maps() {
    super::super::install_surfaces();
    let source = "oo::class create C\\uD800 {method m\\uD800 {} {return A}}\noo::class create C\\uD801 {method m\\uD801 {} {return B}}\nC\\uD800 create a\nC\\uD801 create b\na m\\uD800\nb m\\uD801\n";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    assert_eq!(analysis.original_class_declarations().count(), 2);
    analysis.all_classes.clear();
    analysis.global_scope.classes.clear();
    analysis.instance_classes.clear();
    analysis.created_instance_commands.clear();
    let profile = tcl_catalogue::environment_for_dialect("tcl8.6").analyser_profile();
    let tokens = decode_semantic(&full_with_cu_and_analysis(
        source,
        profile,
        tcl_catalogue::registry_for_dialect("tcl8.6").facts(),
        None,
        Some(&analysis),
    ));
    for written in ["C\\uD800", "C\\uD801"] {
        assert!(kind_at(
            source,
            &tokens,
            source.find(written).unwrap(),
            token_kind("class"),
            definition_modifier()
        ));
    }
    for written in ["m\\uD800", "m\\uD801"] {
        assert!(kind_at(
            source,
            &tokens,
            source.find(written).unwrap(),
            token_kind("method"),
            definition_modifier()
        ));
        assert!(kind_at(
            source,
            &tokens,
            source.rfind(written).unwrap(),
            token_kind("method"),
            0
        ));
    }
}
