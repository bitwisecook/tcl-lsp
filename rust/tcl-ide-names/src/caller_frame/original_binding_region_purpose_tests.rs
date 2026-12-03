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

use tcl_lexer::{BracedVarStyle, LexerConfig, SourceImage};
use tcl_source::segment::segment_script_image_with_offset_and_config;

#[test]
fn original_binding_regions_keep_selected_frame_body_and_whole_file_purposes() {
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = LexerConfig::for_file_grammar(profile.grammar);
    let source = "\u{feff}proc p {} {\u{feff}set x 1; puts $x}";
    let start = source.find("\u{feff}set").unwrap();
    let end = source.rfind('}').unwrap();
    let document =
        segment_script_image_with_offset_and_config(&SourceImage::document(source), 0, config)
            .unwrap();
    assert_eq!(document.commands[0].name(), "proc");

    for (text, offset) in [
        (&source[start..end], u32::try_from(start).unwrap()),
        ("\u{feff}set x 1", 0),
    ] {
        let nested = segment_script_image_with_offset_and_config(
            &SourceImage::document(text),
            offset,
            config.nested(),
        )
        .unwrap();
        assert_eq!(nested.commands[0].name(), "\u{feff}set");
    }

    let body = SourceImage::document("puts ${a{b}; set x 1");
    let first_close = LexerConfig {
        braced_var: BracedVarStyle::FirstClose,
        ..config.nested()
    };
    let complete = segment_script_image_with_offset_and_config(&body, 0, first_close).unwrap();
    assert_eq!(complete.commands.len(), 2);
    assert!(complete.fatal_tail.is_none());

    let incomplete = segment_script_image_with_offset_and_config(&body, 0, config.nested())
        .unwrap()
        .into_editor_commands();
    assert!(incomplete[0].is_partial);
}
