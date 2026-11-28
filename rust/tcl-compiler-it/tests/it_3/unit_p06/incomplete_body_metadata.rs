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

//! Moved from `tcl-compiler/src/command_binding/incomplete_body_metadata.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_lexer::LexerConfig;
use tcl_lexer::SourceImage;
use tcl_lexer::Span;
#[test]
fn incomplete_original_braced_body_owns_geometry_without_a_complete_word() {
    crate::install_surfaces();
    // Implementation contract: naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
    let source = "proc p {} {\n    puts [set x]\n    if {$flag} {puts x}\n";
    let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    let config = analysis.body_lexer_config.unwrap();
    let image = SourceImage::document(source);
    let registry = analysis.resolved_registry().unwrap();
    let realm = analysis.retained_command_realm().unwrap();
    let end = u32::try_from(source.len()).unwrap();
    let start = u32::try_from(source.find("{\n").unwrap() + 1).unwrap();
    assert_eq!(
        realm.original_incomplete_body_region_at(&image, config, end, registry),
        Some(Span::new(start, end))
    );
    assert!(
        realm
            .original_incomplete_body_region_at(
                &SourceImage::native(source.as_bytes()),
                config,
                end,
                registry,
            )
            .is_none()
    );
    let shadowed = "proc proc args {}; proc p {} {\n    puts x\n";
    let analysis = tcl_compiler::analyser::Analyser::new().analyse(shadowed, "tcl8.6");
    assert!(
        analysis
            .retained_command_realm()
            .unwrap()
            .original_incomplete_body_region_at(
                &SourceImage::document(shadowed),
                analysis.body_lexer_config.unwrap(),
                u32::try_from(shadowed.len()).unwrap(),
                analysis.resolved_registry().unwrap(),
            )
            .is_none()
    );
}
