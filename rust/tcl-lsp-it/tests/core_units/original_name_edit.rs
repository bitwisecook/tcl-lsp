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

use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
use tcl_ide_names::original_name_edit::original_name_input_edits;
use tcl_lexer::{SourceImage, Span};
use tcl_registry::native_compiler_words::NativeCompilerWords;

#[test]
fn static_expanded_container_preserves_marker_and_baked_cardinality() {
    crate::install_surfaces();
    let source = "list {*}{first second third}";
    let image = SourceImage::document(source);
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
    let registry = tcl_registry::CommandRegistry::build_default();
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            ..Default::default()
        },
    );
    let original = tcl_lexer::native_script_words_in(
        image.clone(),
        Span::new(0, u32::try_from(source.len()).unwrap()),
        config,
    )
    .unwrap();
    let parent = bindings
        .original_written_name_input_at_span_in_source(
            &image,
            original.commands[0].words[1].span(),
            config,
        )
        .unwrap();
    assert!(
        parent.original_word_key().is_none(),
        "expanded parent is not an ordinary word key"
    );
    let child = parent.original_list_element(1).unwrap();
    let edits =
        original_name_input_edits(&image, &[(child, b"middle value".as_slice().into())]).unwrap();
    assert_eq!(edits.len(), 1);
    assert!(edits[0].text().starts_with("{*}"));
    let mut after = source.to_owned();
    after.replace_range(edits[0].span().as_range(), edits[0].text());
    let parsed = tcl_lexer::native_script_words_in(
        SourceImage::document(&after),
        Span::new(0, u32::try_from(after.len()).unwrap()),
        config,
    )
    .unwrap();
    assert_eq!(parsed.commands[0].words.len(), 2);
    assert!(parsed.commands[0].words[1].group().expand);
    let protocol = dialect.authored_name_policy().unwrap().string_protocol();
    let values = NativeCompilerWords::capture(&parsed.commands[0].words[1..], protocol).unwrap();
    let value = values.literal(0).unwrap();
    let values = tcl_syntax::list::split_native_list_bytes(
        value,
        dialect.authored_name_policy().unwrap().string_protocol(),
    )
    .unwrap();
    assert_eq!(
        values
            .iter()
            .map(std::convert::AsRef::as_ref)
            .collect::<Vec<_>>(),
        [b"first".as_slice(), b"middle value", b"third"]
    );
}

#[test]
fn computed_source_text_requires_an_original_value_producer() {
    crate::install_surfaces();
    let source = "set target first; list $target";
    let image = SourceImage::document(source);
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
    let registry = tcl_registry::CommandRegistry::build_default();
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            ..Default::default()
        },
    );
    let start = u32::try_from(source.find("$target").unwrap()).unwrap();
    let span = Span::new(start, start + 7);
    assert!(bindings.matches_original_source_image(&image, config));
    let (word, call_offset) = bindings
        .original_written_word_at_span_in_source(&image, span, config)
        .unwrap();
    assert_eq!(word.span(), span);
    assert_eq!(
        call_offset,
        u32::try_from(source.find("list").unwrap()).unwrap()
    );
    let binding = bindings.invocation_at_source("list", call_offset);
    assert_eq!(binding.invocation_site().unwrap().offset, call_offset);
    assert_eq!(
        binding.evaluated_argument_values,
        [Some("first".to_owned())].into()
    );
    assert_eq!(
        binding
            .original_retained_written_name_input(0)
            .unwrap()
            .bytes(),
        b"list"
    );
    assert!(binding.original_retained_written_name_input(1).is_none());
    assert!(
        bindings
            .original_written_name_input_at_span_in_source(&image, span, config)
            .is_none()
    );
}

#[test]
fn logical_formal_fields_remain_readonly_without_static_container() {
    crate::install_surfaces();
    let source = "apply {{first} {return $first}} ONE";
    let image = SourceImage::document(source);
    let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl");
    assert!(
        analysis
            .resolved_input
            .as_ref()
            .unwrap()
            .has_logical_source_name_context()
    );
    let offset = u32::try_from(source.find("first").unwrap()).unwrap();
    let occurrence = analysis.original_variable_symbol_at_offset(offset).unwrap();
    let input = occurrence.original_name_input().clone();
    assert!(matches!(
        input,
        SignatureSourceNameInput::OriginalLogicalListField(_)
    ));
    assert_eq!(input.bytes(), b"first");
    assert!(input.original_word_key().is_none());
    assert!(input.original_static_list_container().is_none());
    assert!(original_name_input_edits(&image, &[(input, b"other".as_slice().into())]).is_none());
}
