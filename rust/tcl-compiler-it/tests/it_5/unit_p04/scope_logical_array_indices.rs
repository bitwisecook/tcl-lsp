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

//! Moved from `tcl-compiler/src/analyser/scope/logical_array_indices.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::scope::LogicalArrayIndexKind;
use tcl_compiler::analyser::scope::LogicalVariableScopeAdvice;

use tcl_lexer::ExecutablePart;
use tcl_lexer::NativeWord;
use tcl_lexer::Span;

use tcl_compiler::analyser::Analyser;
use tcl_lexer::SourceImage;

#[test]
fn logical_array_indices_keep_actual_source_kinds_and_refuse_unowned_text() {
    crate::install_surfaces();
    let source =
        "set {arr($literal)} ONE; set arr(key) KEY; puts $arr($computed); puts {arr(UNOWNED)}";
    let mut analysis = Analyser::new().analyse(source, "tcl");
    let unowned = source.find("{arr(UNOWNED)}").unwrap();
    let unowned = Span::new(
        u32::try_from(unowned).unwrap(),
        u32::try_from(unowned + "{arr(UNOWNED)".len()).unwrap(),
    );
    let declaration = analysis.global_scope.variables.get_mut("arr").unwrap();
    declaration.array_indices.insert("INVENTED".to_owned());
    declaration.references.push(unowned);
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    let advice = analysis
        .logical_variable_scope_advice(&image, config, u32::try_from(source.len()).unwrap())
        .unwrap();
    let candidates = advice.array_index_candidates("arr");
    assert!(candidates.iter().any(|candidate| candidate.kind()
        == &LogicalArrayIndexKind::LiteralNameData("$literal".to_owned())));
    assert!(candidates.iter().any(|candidate| candidate.kind()
        == &LogicalArrayIndexKind::ComputedOriginalSyntax("$computed".to_owned())));
    assert!(
        candidates
            .iter()
            .all(|candidate| candidate.index() != "UNOWNED" && candidate.index() != "INVENTED")
    );
    assert!(
        analysis
            .logical_variable_scope_advice(&SourceImage::document(&format!("#{source}")), config, 0)
            .is_none()
    );
    let native = Analyser::new().analyse(source, "tcl9.1");
    assert!(
        native
            .logical_variable_scope_advice(&image, native.body_lexer_config.unwrap(), 0)
            .is_none()
    );
}
