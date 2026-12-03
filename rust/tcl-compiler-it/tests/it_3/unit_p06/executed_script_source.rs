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

//! Moved from `tcl-compiler/src/command_binding/executed_script_source.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::command_binding::*;
use tcl_lexer::LexerConfig;
use tcl_names::command::CommandAllocationSite;
use tcl_names::origin::ExecutedScriptMapping;
use tcl_names::origin::ExecutedScriptSource;
use tcl_names::origin::SourceOriginId;
use tcl_source::words::WordExpr;
use tcl_syntax::word_rules::WordValueRules;

fn operand(source: &str, config: LexerConfig) -> (CommandAllocationSite, WordExpr) {
    let command = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
        .into_iter()
        .next()
        .unwrap();
    let tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        &command,
    );
    (
        CommandAllocationSite {
            source: Arc::new(SourceOriginId::authored(&Arc::from(source))),
            offset: 0,
        },
        tokens.words()[1].clone(),
    )
}

#[test]
fn original_script_list_geometry_uses_the_same_selected_grammar_as_values() {
    crate::install_surfaces();
    // Implementation contract: naming.source.original-native-script-body-value
    // docs/design/analysis/name-resolution-proofs/original-native-script-body-value.md
    let profile = tcl_registry::model::ingress::static_context_for("jim");
    let config = LexerConfig::for_profile(profile.commands().profile());
    for (source, value) in [
        ("switch {x {puts x}tail}", "x {puts x}tail"),
        ("switch {x \"puts x}", "x \"puts x"),
    ] {
        let (parent, word) = operand(source, config);
        let list = ExecutedScriptSource::from_word(parent.clone(), 0, &word, value, config);
        let body = list
            .list_element(parent.clone(), 0, 1, WordValueRules::JIM)
            .unwrap();
        assert_eq!(body.text.bytes(), b"puts x");
        assert_eq!(body.origin, parent.source);
        assert_eq!(
            body.mapping,
            ExecutedScriptMapping::Contiguous {
                base: u32::try_from(source.find("puts x").unwrap()).unwrap(),
            }
        );
        assert!(
            list.list_element(parent, 0, 1, WordValueRules::TCL)
                .is_none()
        );
    }
}

#[test]
fn brace_continuation_mapping_obeys_the_actual_word_policy() {
    crate::install_surfaces();
    let source = "catch {puts A\\
    B}";
    let c = LexerConfig::default();
    let (parent, word) = operand(source, c);
    // The fold only rewrites a separator, so the authored bytes keep
    // their coordinates (#2505).
    let script = ExecutedScriptSource::from_word(parent.clone(), 0, &word, "puts A B", c);
    assert_eq!(
        script.mapping,
        ExecutedScriptMapping::Contiguous { base: 7 }
    );
    assert_eq!(script.text.bytes(), b"puts A\\\n    B");
    // Any other decoded difference still materialises.
    let script = ExecutedScriptSource::from_word(parent, 0, &word, "puts A  C", c);
    assert_eq!(script.mapping, ExecutedScriptMapping::Materialised);
    let jim = LexerConfig::for_profile(Some(
        tcl_registry::model::ingress::static_context_for("jim")
            .commands()
            .profile()
            .unwrap(),
    ));
    let (parent, word) = operand(source, jim);
    let value = source
        .strip_prefix("catch {")
        .unwrap()
        .strip_suffix('}')
        .unwrap();
    let script = ExecutedScriptSource::from_word(parent, 0, &word, value, jim);
    assert!(matches!(
        script.mapping,
        ExecutedScriptMapping::Contiguous { .. }
    ));
}

#[test]
fn original_counted_body_operand_keeps_native_image_without_document_coordinates() {
    crate::install_surfaces();
    // Implementation contract: naming.variable.scalar-formal-body-alpha-equivalence
    // docs/design/analysis/name-resolution-proofs/scalar-formal-body-alpha-equivalence.md
    let source = "proc p {longé😀} {return ${longé😀}}";
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let config = LexerConfig::from_grammar(dialect.lexer_grammar);
    let image = tcl_lexer::SourceImage::document(source);
    let parsed = tcl_lexer::native_script_words_in(
        image.clone(),
        tcl_lexer::Span::new(0, u32::try_from(image.len()).unwrap()),
        config,
    )
    .unwrap();
    let body = tcl_names::word::SignatureSourceNameKey::from_original_native_word(
        &parsed.commands[0].words[3],
        tcl_syntax::word_rules::WordValueRules::from_config(&config),
        dialect.authored_name_policy().unwrap(),
    )
    .unwrap();
    assert!(std::str::from_utf8(body.bytes()).is_err());
    let origin = Arc::new(SourceOriginId::authored(&Arc::from(source)));
    assert_eq!(origin.source_image(), &image);
}
