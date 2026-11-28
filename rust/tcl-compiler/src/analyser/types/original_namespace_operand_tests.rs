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

use crate::analyser::Analyser;

#[test]
fn computed_namespace_values_have_identity_without_word_edit_geometry() {
    let source = r"set target ::n; namespace eval $target {}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let offset = u32::try_from(source.find("$target").unwrap()).unwrap();
    let references = analysis
        .namespace_refs
        .iter()
        .filter(|reference| reference.span.start() == offset)
        .collect::<Vec<_>>();
    assert_eq!(references.len(), 1, "one authentic namespace occurrence");
    let reference = references[0];
    let input = reference
        .original_name_input
        .as_ref()
        .expect("retained evaluated bytes");
    assert_eq!(input.bytes(), b"::n");
    assert!(input.original_word_key().is_none());
    assert!(reference.source_namespace.is_some());
    assert!(
        reference
            .original_extent_span(source, reference.source_namespace.as_ref().unwrap(), false)
            .is_none()
    );
    let child = analysis
        .global_scope
        .children
        .iter()
        .find(|scope| scope.name_span == Some(reference.span))
        .unwrap();
    assert_eq!(child.naming_scope, reference.source_namespace);
}
