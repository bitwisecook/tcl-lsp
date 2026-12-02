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

#[test]
fn nested_named_invocation_retains_only_written_selectors() {
    static LOOKUP: NativeCompilerImplementationLookup = NativeCompilerImplementationLookup {
        ensemble: "::tcl::binary::encode",
        member: "hex",
        slot: "::tcl::binary::encode::hex",
        command: "binary",
        prepended: &["encode", "hex"],
    };
    for (_head, args, from) in [
        ("binary", vec!["encode", "hex", "DATA"], 2),
        ("::tcl::binary::encode", vec!["hex", "DATA"], 1),
        ("::tcl::binary::encode::hex", vec!["DATA"], 0),
    ] {
        let shapes = vec![NativeCompilationWordShape::Literal; args.len()];
        assert!(matches!(
            named_ensemble_grammar(&LOOKUP, TclVersion::V8_6, crate::Arity::exact(1),
                NamedCompilerOperandView::OriginalArguments { selectors_retained: from }, &shapes, TclVersion::V8_6),
            NativeCompilationSelection::NamedInvocation { arguments_from, .. } if arguments_from == from
        ));
        assert_eq!(
            named_ensemble_grammar(
                &LOOKUP,
                TclVersion::V8_6,
                crate::Arity::exact(1),
                NamedCompilerOperandView::OriginalArguments {
                    selectors_retained: from
                },
                &shapes,
                TclVersion::V8_5
            ),
            NativeCompilationSelection::Generic
        );
        assert_eq!(
            named_ensemble_grammar(
                &LOOKUP,
                TclVersion::V8_6,
                crate::Arity::exact(1),
                NamedCompilerOperandView::OriginalArguments {
                    selectors_retained: from
                },
                &shapes[..shapes.len() - 1],
                TclVersion::V8_6
            ),
            NativeCompilationSelection::Generic
        );
    }
}
