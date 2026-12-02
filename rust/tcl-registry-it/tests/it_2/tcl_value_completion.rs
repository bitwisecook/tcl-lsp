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

//! Installed completion-route contract.

use tcl_dialect::TclVersion;
use tcl_registry::InvocationArguments;
use tcl_registry::InvocationWord::Literal as L;
use tcl_registry::completion::CompletionCode;
use tcl_registry::value_transfer::completion::ReturnDecoding;
use tcl_syntax::number::NumberSyntax;

#[test]
fn registry_return_routes_keep_release_grammar_and_numerals_independent() {
    use tcl_registry::completion_route::{
        InvocationCompletionRoute as Route, ReturnCompletionRoute,
    };
    super::install_surfaces();

    // naming.completion.return-option-pair-grammar
    // docs/design/analysis/name-resolution-proofs/completion-return-option-pair-grammar.md
    // Actual Registry consumer contracts under explicit mixed carriers.
    // These source advice queries prove no Native entry or object state.
    let values = [L("-options"), L("-code ok -level 0"), L("RESULT")];
    for (name, version, numbers, expected) in [
        (
            "tcl9.0",
            TclVersion::V9_0,
            NumberSyntax::Tcl84,
            Route::Tcl(CompletionCode::Ok),
        ),
        (
            "tcl8.4",
            TclVersion::V8_4,
            NumberSyntax::Tcl90,
            Route::Tcl(CompletionCode::Error),
        ),
    ] {
        let registry = tcl_registry::model::ingress::static_context_for(name).commands();
        let mut dialect = tcl_native_model::InvocationDialect::for_version(version);
        dialect.numbers = numbers;
        let arguments = InvocationArguments::structured(&values).with_dialect(dialect);
        assert_eq!(
            registry.invocation_completion_route("return", arguments, None),
            Some(expected),
        );
        assert_eq!(
            matches!(
                registry.return_completion(arguments),
                ReturnDecoding::Completes(_)
            ),
            version != TclVersion::V8_4,
        );
    }
    let values = [L("-code"), L("-4294967295"), L("RESULT")];
    for (name, version, numbers, expected) in [
        (
            "tcl9.0",
            TclVersion::V9_0,
            NumberSyntax::Tcl85,
            Route::Tcl(CompletionCode::Error),
        ),
        (
            "tcl8.6",
            TclVersion::V8_6,
            NumberSyntax::Tcl90,
            Route::Return(ReturnCompletionRoute {
                eventual_code: CompletionCode::Error,
                remaining_level: 1,
            }),
        ),
    ] {
        let registry = tcl_registry::model::ingress::static_context_for(name).commands();
        let mut dialect = tcl_native_model::InvocationDialect::for_version(version);
        dialect.numbers = numbers;
        let arguments = InvocationArguments::structured(&values).with_dialect(dialect);
        assert_eq!(
            registry.invocation_completion_route("return", arguments, None),
            Some(expected),
        );
    }
}
