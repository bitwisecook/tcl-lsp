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

//! `::tcl::registry`: the Windows registry.
//!
//! New in the Tcl 9.1 core (`win/tclWinReg.c`), and there only on Windows. Up to
//! 9.0 the same command came as `registry` from a loadable package; in 9.1
//! `package require registry` makes that name an alias of this one. It is not in
//! a safe interpreter. Both spellings are registered, as for
//! `corotype`. An option may stand before the subcommand, so there is no table
//! of subcommands that would read it as an unknown one.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

const FORMS: &[FormSpec] = &[
    FormSpec {
        synopsis: "::tcl::registry ?-32bit|-64bit? broadcast keyName ?-timeout milliseconds?",
        ..FormSpec::DEFAULT
    },
    FormSpec {
        synopsis: "::tcl::registry ?-32bit|-64bit? delete keyName ?valueName?",
        ..FormSpec::DEFAULT
    },
    FormSpec {
        synopsis: "::tcl::registry ?-32bit|-64bit? get keyName valueName",
        ..FormSpec::DEFAULT
    },
    FormSpec {
        synopsis: "::tcl::registry ?-32bit|-64bit? keys keyName ?pattern?",
        ..FormSpec::DEFAULT
    },
    FormSpec {
        synopsis: "::tcl::registry ?-32bit|-64bit? set keyName ?valueName data ?type??",
        ..FormSpec::DEFAULT
    },
    FormSpec {
        synopsis: "::tcl::registry ?-32bit|-64bit? type keyName valueName",
        ..FormSpec::DEFAULT
    },
    FormSpec {
        synopsis: "::tcl::registry ?-32bit|-64bit? values keyName ?pattern?",
        ..FormSpec::DEFAULT
    },
];

const SIDE_EFFECTS: &[SideEffect] = &[SideEffect {
    target: SideEffectTarget::Unknown,
    reads: true,
    writes: true,
    ..SideEffect::DEFAULT
}];

fn make_spec(name: &'static str) -> CommandSpec {
    CommandSpec {
        name,
        runtime_backing: RuntimeBacking::shipped(name),
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        surface: Some(SpecSurface::TCL91),
        arity: Arity::at_least(2),
        return_type: Some(TclType::String),
        side_effects: tcl_registry::knowledge::Knowledge::declared(SIDE_EFFECTS),
        forms: FORMS,
        hover: Some(HoverSnippet {
            summary: "Read and change the Windows registry (Tcl 9.1, on Windows only).",
            synopsis: &[
                "::tcl::registry ?-32bit|-64bit? broadcast keyName ?-timeout milliseconds?",
                "::tcl::registry ?-32bit|-64bit? delete keyName ?valueName?",
                "::tcl::registry ?-32bit|-64bit? get keyName valueName",
                "::tcl::registry ?-32bit|-64bit? keys keyName ?pattern?",
                "::tcl::registry ?-32bit|-64bit? set keyName ?valueName data ?type??",
                "::tcl::registry ?-32bit|-64bit? type keyName valueName",
                "::tcl::registry ?-32bit|-64bit? values keyName ?pattern?",
            ],
            snippet: "A keyName is \\\\hostname\\rootname\\keypath, rootname\\keypath or rootname, where rootname is HKEY_LOCAL_MACHINE, HKEY_USERS, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_CURRENT_CONFIG, HKEY_PERFORMANCE_DATA or HKEY_DYN_DATA. set makes a missing key and those above it. delete removes a key with everything below it, and does nothing where the key is not there. The types are none, sz, expand_sz, binary, dword, dword_big_endian, link, multi_sz and resource_list, and set takes sz when given none. broadcast tells every window that the settings called keyName changed. The option -32bit or -64bit picks that view of the registry on a 64-bit Windows. The command exists only on Windows; package require registry makes registry an alias of it, the name it had up to Tcl 9.0.",
            source: "Tcl registry(n)",
            examples: "package require registry\nset key {HKEY_CURRENT_USER\\Software\\Example}\nregistry set $key Limit 10 dword\nputs [registry get $key Limit]   ;# 10\nputs [registry type $key Limit]  ;# dword\nregistry delete $key",
            return_value: "The data for get, a list for keys, values and broadcast, a type name for type, and an empty string for set and delete.",
        }),
        ..CommandSpec::DEFAULT
    }
}

/// Command spec for the namespace-relative form `tcl::registry`.
pub fn spec() -> CommandSpec {
    make_spec("tcl::registry")
}

/// Command spec for the fully-qualified form `::tcl::registry`.
pub fn spec_qualified() -> CommandSpec {
    make_spec("::tcl::registry")
}
