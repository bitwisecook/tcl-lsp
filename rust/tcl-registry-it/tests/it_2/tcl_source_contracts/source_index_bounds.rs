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

use tcl_registry::source_index_bounds::SourceIndexBounds;

#[test]
fn authored_index_bounds_keep_selected_operations_and_effective_count_axes() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let context = tcl_registry::model::ingress::static_context_for("tcl9.0");
    let registry = context.commands();
    for (head, args, operation, range) in [
        (
            "lindex",
            vec!["a b", "9"],
            SourceIndexBounds::ListIndex,
            0..2,
        ),
        (
            "lrange",
            vec!["a b", "8", "9"],
            SourceIndexBounds::ListRange,
            0..3,
        ),
        (
            "lreplace",
            vec!["a b", "8", "9", "x"],
            SourceIndexBounds::ListReplace,
            0..4,
        ),
        (
            "string",
            vec!["index", "abc", "9"],
            SourceIndexBounds::StringIndex,
            1..3,
        ),
        (
            "string",
            vec!["range", "abc", "8", "9"],
            SourceIndexBounds::StringRange,
            1..4,
        ),
        (
            "string",
            vec!["replace", "abc", "8", "9", "x"],
            SourceIndexBounds::StringReplace,
            1..5,
        ),
        (
            "string",
            vec!["insert", "abc", "-1", "x"],
            SourceIndexBounds::StringInsert,
            1..4,
        ),
    ] {
        let selected = tcl_registry::model::assembly::resolve_invocation_in_context(
            registry.facts(),
            Some(context.context()),
            head,
            &args,
        )
        .unwrap();
        let index = selected.authored_source_index_bounds().unwrap();
        assert_eq!(index.operation, operation, "{head} {args:?}");
        assert_eq!(index.arguments, range);
    }
    for (head, args) in [
        ("lindex", vec!["a b"]),
        ("string", vec!["length", "abc"]),
        ("string", vec!["index", "abc", "9", "extra"]),
    ] {
        assert!(
            tcl_registry::model::assembly::resolve_invocation_in_context(
                registry.facts(),
                Some(context.context()),
                head,
                &args
            )
            .unwrap()
            .authored_source_index_bounds()
            .is_none()
        );
    }
    let args = [
        tcl_registry::InvocationWord::Literal("a b"),
        tcl_registry::InvocationWord::Expanded,
    ];
    let words = tcl_registry::InvocationWords::structured(
        tcl_registry::InvocationWord::Literal("lindex"),
        &args,
    );
    assert!(
        registry
            .resolve_structured_invocation(words, Some(context.context().authoring_query()))
            .resolved()
            .unwrap()
            .authored_source_index_bounds()
            .is_none()
    );
}
