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

//! Moved from `tcl-compiler/src/analyser/scope/tests/logical_scope_advice.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use super::*;

#[test]
fn logical_cross_namespace_candidates_use_actual_namespace_owners() {
    fn erase_labels(scope: &mut Scope) {
        scope.name = "unrelated report".to_owned();
        for child in &mut scope.children {
            erase_labels(child);
        }
    }
    crate::install_surfaces();

    let source =
        "namespace eval N {set {a{b}c} ONE; namespace eval Nested {set value TWO}}\nputs $";
    let mut analysis = Analyser::new().analyse(source, "tcl");

    erase_labels(&mut analysis.global_scope);
    let image = tcl_lexer::SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    let advice = analysis
        .logical_variable_scope_advice(&image, config, u32::try_from(source.len()).unwrap())
        .unwrap();
    assert_eq!(
        advice.cross_namespace_variable_names(),
        vec!["::N::Nested::value", "::N::a{b}c"]
    );
    assert!(
        analysis
            .logical_variable_scope_advice(
                &tcl_lexer::SourceImage::document(&format!("#{source}")),
                config,
                0
            )
            .is_none()
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(
        missing
            .logical_variable_scope_advice(&image, config, 0)
            .is_none()
    );
    let mut unavailable = analysis.clone();
    unavailable.global_scope.children[0].naming_scope = None;
    let advice = unavailable
        .logical_variable_scope_advice(&image, config, u32::try_from(source.len()).unwrap())
        .unwrap();
    assert_eq!(
        advice.cross_namespace_variable_names(),
        [] as [std::string::String; 0]
    );
}
