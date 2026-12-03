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
use crate::command_binding::ExecutedScriptWords;
#[test]
fn original_declared_body_parse_cut_keeps_only_the_complete_original_prefix() {
    // naming.source.original-declaration-layout-visits
    // docs/design/analysis/name-resolution-proofs/source-original-declaration-layout-visits.md
    // These are source lexical cuts, with no entered frame or Native admission.
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let config = tcl_lexer::LexerConfig {
        base_offset: 700,
        base_line: 9,
        base_col: 4,
        ..tcl_lexer::LexerConfig::for_file_grammar(profile.grammar)
    };
    let body = "# retained comment\n\u{feff}puts pre; puts ${a{b}\nputs after";
    let whole = format!("proc p {{}} {{{body}}}");
    let origin = Arc::new(tcl_names::origin::SourceOriginId::authored(&Arc::from(
        whole.as_str(),
    )));
    let base = u32::try_from(whole.find(body).unwrap()).unwrap();
    let source = ExecutedScriptSource::contiguous(Arc::clone(&origin), body, base).unwrap();
    let mut syntax = NestedLayoutSyntax::default();
    let prefix = syntax.commands(&source, config).unwrap();
    assert_eq!(prefix.len(), 1);
    assert_eq!(prefix[0].tokens.argv_texts, ["\u{feff}puts", "pre"]);
    assert_eq!(prefix[0].site.source, origin);
    assert_eq!(
        prefix[0].site.offset,
        base + u32::try_from(body.find('\u{feff}').unwrap()).unwrap()
    );
    assert_eq!(prefix[0].tokens.argv[0].start(), prefix[0].site.offset);
    assert!(prefix[0].tokens.facts.source_binding.is_none());
    assert!(Arc::ptr_eq(
        &prefix,
        &syntax.commands(&source, config).unwrap()
    ));
    assert!(syntax.commands.keys().any(|key| key.config == config));
    let first_close = tcl_lexer::LexerConfig {
        braced_var: tcl_lexer::BracedVarStyle::FirstClose,
        ..config
    };
    let complete = syntax.commands(&source, first_close).unwrap();
    assert_eq!(complete.len(), 3);
    assert_eq!(complete[1].tokens.argv_texts, ["puts", "${a{b}"]);
    assert_eq!(complete[2].tokens.argv_texts, ["puts", "after"]);
    assert!(!Arc::ptr_eq(&prefix, &complete));
}

#[test]
fn original_declared_body_parse_cut_uses_geometry_after_f5_segment_merging() {
    // naming.source.original-declaration-layout-visits
    // docs/design/analysis/name-resolution-proofs/source-original-declaration-layout-visits.md
    // The merged source projection supplies no selected command or execution.
    let profile = tcl_dialect::DialectProfile::find("f5-irules").unwrap();
    let config = tcl_lexer::LexerConfig {
        braced_var: tcl_lexer::BracedVarStyle::Tcl9Nesting,
        ..tcl_lexer::LexerConfig::for_file_grammar(profile.grammar)
    };
    assert!(config.brace_line_continuation.continues());
    let parent = CommandAllocationSite {
        source: Arc::new(tcl_names::origin::SourceOriginId::authored(&Arc::from(
            "eval $body",
        ))),
        offset: 0,
    };
    let source = ExecutedScriptSource::materialised(
        parent.clone(),
        vec![0],
        "if {1} {puts yes}\nelse {puts no}\nputs ${a{b}\nputs after",
    );
    let mut syntax = NestedLayoutSyntax::default();
    let prefix = syntax.commands(&source, config).unwrap();
    assert_eq!(prefix.len(), 1);
    assert_eq!(
        prefix[0].tokens.argv_texts,
        ["if", "1", "puts yes", "else", "puts no"]
    );
    assert_eq!(prefix[0].site.source, source.origin);
    assert_eq!(prefix[0].site.offset, 0);
    let first_close = tcl_lexer::LexerConfig {
        braced_var: tcl_lexer::BracedVarStyle::FirstClose,
        ..config
    };
    let complete = syntax.commands(&source, first_close).unwrap();
    assert_eq!(complete.len(), 3);
    assert_eq!(complete[0].tokens.argv_texts, prefix[0].tokens.argv_texts);
    assert_eq!(complete[2].tokens.argv_texts, ["puts", "after"]);
    let malformed_clause =
        ExecutedScriptSource::materialised(parent, vec![0], "if {1} {puts yes}\nelse ${a{b}");
    let clean_if = syntax.commands(&malformed_clause, config).unwrap();
    assert_eq!(clean_if.len(), 1);
    assert_eq!(clean_if[0].tokens.argv_texts, ["if", "1", "puts yes"]);
}

#[test]
fn original_declared_body_parse_cut_keeps_unavailable_distinct_from_empty() {
    // naming.source.original-declaration-layout-visits
    // docs/design/analysis/name-resolution-proofs/source-original-declaration-layout-visits.md
    // Hard lexical/Unicode refusal is not a complete empty source tape.
    let config = tcl_lexer::LexerConfig::for_dialect("tcl9.0");
    let parent = CommandAllocationSite {
        source: Arc::new(tcl_names::origin::SourceOriginId::authored(&Arc::from(
            "eval $body",
        ))),
        offset: 0,
    };
    let mut syntax = NestedLayoutSyntax::default();
    for body in ["puts ${a{b}", "puts [list \"unterminated]"] {
        let source = ExecutedScriptSource::materialised(parent.clone(), vec![0], body);
        assert!(
            syntax.commands(&source, config).unwrap().is_empty(),
            "{body}"
        );
    }
    let clean = ExecutedScriptSource::materialised(parent.clone(), vec![0], "# only comment");
    assert!(syntax.commands(&clean, config).unwrap().is_empty());
    let welded = ExecutedScriptSource::materialised(
        parent.clone(),
        vec![0],
        "puts before; puts \"bad\"tail; puts after",
    );
    let prefix = syntax.commands(&welded, config).unwrap();
    assert_eq!(prefix.len(), 1);
    assert_eq!(prefix[0].tokens.argv_texts, ["puts", "before"]);
    let strict = tcl_lexer::LexerConfig {
        strict_quoting: true,
        ..config
    };
    assert!(syntax.commands(&welded, strict).is_none());
    let parsed = syntax.parsed_scripts;
    assert!(syntax.commands(&welded, strict).is_none());
    assert_eq!(syntax.parsed_scripts, parsed);
    let opaque = ExecutedScriptSource::materialised_image(
        parent,
        vec![0],
        tcl_lexer::SourceImage::native(b"puts \xff".as_slice()),
    );
    assert!(syntax.commands(&opaque, config).is_none());
    let mut overflow = clean;
    overflow.mapping = tcl_names::origin::ExecutedScriptMapping::Contiguous { base: u32::MAX };
    assert!(syntax.commands(&overflow, config).is_none());
}

#[test]
fn original_declared_body_parser_keeps_bom_value_and_complete_parent_cache_key() {
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // A decoded original script value owns its derived origin. Lexical
    // layout sharing provides no frame, entry, Native head or body execution.
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    assert_eq!(config.leading_bom, tcl_lexer::LeadingBom::Skip);
    let source = "eval \"\\uFEFFputs done\"";
    let image = tcl_lexer::SourceImage::document(source);
    let segment =
        tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config).remove(0);
    let tokens = super::super::source_command_tokens_boxed(&image, 0, config, &segment);
    let parent = CommandAllocationSite {
        source: Arc::new(tcl_names::origin::SourceOriginId::authored(&Arc::from(
            source,
        ))),
        offset: 0,
    };
    let word = &tokens.words()[1];
    let value = effective_invocation_word(
        word,
        config.escapes,
        tcl_syntax::word_rules::WordValueRules::from_config(&config),
    );
    let value = std::str::from_utf8(value.literal_bytes().unwrap()).unwrap();
    assert_eq!(value, "\u{feff}puts done");
    let body = ExecutedScriptSource::from_word(parent.clone(), 0, word, value, config);
    assert_eq!(
        body.mapping,
        tcl_names::origin::ExecutedScriptMapping::Materialised
    );
    assert_eq!(body.base(), 0);
    assert_ne!(body.origin, parent.source);
    let mut syntax = NestedLayoutSyntax::default();
    let first = syntax.commands(&body, config).unwrap();
    assert_eq!(first[0].tokens.argv_texts, ["\u{feff}puts", "done"]);
    assert_eq!(first[0].site.offset, 0);
    assert_eq!(first[0].site.source, body.origin);
    assert!(first[0].tokens.facts.source_binding.is_none());
    assert!(Arc::ptr_eq(
        &first,
        &syntax.commands(&body, config).unwrap()
    ));
    let mut content = config;
    content.leading_bom = tcl_lexer::LeadingBom::Content;
    let second = syntax.commands(&body, content).unwrap();
    assert_eq!(second[0].tokens.argv_texts, first[0].tokens.argv_texts);
    assert!(
        !Arc::ptr_eq(&first, &second),
        "complete parent configurations remain distinct keys"
    );
    assert!(syntax.commands.keys().any(|key| key.config == config));
    assert!(syntax.commands.keys().any(|key| key.config == content));
    let whole =
        tcl_source::segment::segment_commands_image_with_offset_and_config(&body.text, 0, config)
            .unwrap();
    assert_eq!(
        whole[0].texts[0], "puts",
        "the actual whole-file purpose is independent"
    );
    let mut first_close = config;
    first_close.braced_var = tcl_lexer::BracedVarStyle::FirstClose;
    let indexed = ExecutedScriptSource::materialised(parent, vec![0], "puts ${a{b}");
    let selected = syntax.commands(&indexed, first_close).unwrap();
    assert_eq!(selected[0].tokens.argv_texts, ["puts", "${a{b}"]);
    assert!(syntax.commands(&indexed, config).unwrap().is_empty());
}
