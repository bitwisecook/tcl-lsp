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

//! `join` — join list elements into a string.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "join list ?joinString?",
    ..FormSpec::DEFAULT
}];

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "join",
        // tclsh 8.6/9.0: completes normally or with an error, including
        // through variable traces and reflected channel handlers.
        completion: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::completion::CompletionDescriptor::exact(&[
                tcl_registry::completion::CompletionCode::Ok,
                tcl_registry::completion::CompletionCode::Error,
            ]),
        ),
        // Native compileProc registration: pinned C Tcl 8.4.20–9.1.0 tclBasic.c.
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        native_result: Some(
            tcl_registry::native_result::NativeResultContract::StringJoin { list_at: 0 },
        ),
        runtime_backing: RuntimeBacking::shipped("join"),
        // `Some(SpecSurface::ALL_TCL_AND_IRULES)` is deliberate, not an
        // oversight: `join` is a pure list-manipulation command — none of the
        // filesystem/process/interp surface (`open`, `exec`, `file`, `glob`,
        // `namespace`, …) that iRules bans — so it carries an iRules row
        // explicitly and resolves under the bare `IRULES` mask, rather than
        // being one of the sandbox-banned commands whose group is a bare
        // `ALL_TCL` (no iRules row). None of the irules/, expect/, tk/, itcl/,
        // iapps/, or eda_*/ command packs declares an override or an extra
        // form for it, so it resolves identically everywhere.
        surface: Some(SpecSurface::ALL_TCL_AND_IRULES),
        byte_array_effect: ByteArrayEffect::Coerces,
        const_fold: Some(tcl_cmd_core::literal_value::fold_join),
        traits: Traits::FRAMELESS_RUNTIME | Traits::CSE_CANDIDATE,
        // `join list ?joinString?` — synopsis, argument defaults, and
        // documented behaviour are byte-for-byte identical across the
        // join.n manual page in Tcl 8.4, 8.5, 8.6, 9.0, and 9.1: no option
        // or form was ever added, removed, or had its default changed.
        arity: Arity::new(1, 2),
        return_type: Some(TclType::String),
        arg_types: &[(
            0,
            ArgTypeHint {
                expected: Some(TclType::List),
                shimmers: true,
                transparent_from: &[],
            },
        )],
        hover: Some(HoverSnippet {
            summary: "Create a string by joining together list elements.",
            synopsis: &["join list ?joinString?"],
            snippet: "list must be a valid Tcl list; an invalid list raises an error. joinString is inserted between each adjacent pair of elements and defaults to a single space when omitted. Each element contributes only its own string value, so a nested sublist element is not itself re-joined — a list nested two levels deep is flattened by exactly one level, not recursively, as shown in the second example below.",
            source: "Tcl join(n)",
            examples: "join {1 2 3 4 5} \", \"\njoin {1 {2 3} 4 {5 {6 7} 8}}",
            return_value: "A string formed by joining the elements of list together, with joinString (a single space by default) between each adjacent pair.",
        }),
        forms: FORMS,
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
        ),
        ..CommandSpec::CLOSED_REFERENTIALLY_TRANSPARENT
    }
}
