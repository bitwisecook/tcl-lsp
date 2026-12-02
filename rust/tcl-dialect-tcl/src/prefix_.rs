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

//! `tcl::prefix` — prefix-matching helpers (added Tcl 8.6, TIP 265).
//!
//! Unlike its sibling ensemble `tcl::mathop` (fully registered in
//! `mathop.rs`/`mathop_generated.rs`), this ensemble's `CommandSpec` lives
//! here rather than beside `rust/tcl-vm/src/cmd_prefix.rs`, which registers
//! and fully implements it for the VM: without it, hover/completion/
//! signature-help have nothing to show — a call like `tcl::prefix match
//! -message switch $candidates $name` (the exact idiom `argparse.tcl` uses
//! to resolve an abbreviated switch name) draws no false diagnostic (no
//! `CommandSpec` means no arity/unknown-command check either), but also no
//! documentation.

use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

/// `tclIndexObj.c` `prefixImplMap`, pinned C Tcl 8.6.18–9.1.0: `all` and
/// `longest` register `TclCompileBasic2ArgCmd`, `match`
/// `TclCompileBasicMin2ArgCmd`. tclsh 8.6 and 9.0 compile
/// `tcl::prefix all {a b} a` to `push ::tcl::prefix::all; push {a b}; push a;
/// invokeStk1 3`.
macro_rules! named_prefix_compiler {
    ($member:literal, $arity:expr $(,)?) => {
        tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NamedEnsembleInvocation {
                lookup: &tcl_registry::native_compilation::NativeCompilerImplementationLookup {
                    ensemble: "::tcl::prefix",
                    member: $member,
                    slot: concat!("::tcl::prefix::", $member),
                    command: "tcl::prefix",
                    prepended: &[$member],
                },
                implementation_from: tcl_dialect::TclVersion::V8_6,
                hook_from: tcl_dialect::TclVersion::V8_6,
                arity: $arity,
                later_arity: None,
            },
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }
    };
}

static SUBCOMMANDS: &[SubCommand] = &[
    SubCommand {
        name: "all",
        native_compilation: Some(named_prefix_compiler!("all", Arity::exact(2))),
        arity: Arity::exact(2),
        detail: "Return every element of table that begins with string.",
        synopsis: "tcl::prefix all table string",
        return_type: Some(TclType::List),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "longest",
        native_compilation: Some(named_prefix_compiler!("longest", Arity::exact(2))),
        arity: Arity::exact(2),
        detail: "Return the longest common prefix of every element of table that begins with string.",
        synopsis: "tcl::prefix longest table string",
        return_type: Some(TclType::String),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "match",
        native_compilation: Some(named_prefix_compiler!("match", Arity::at_least(2))),
        // Positional arity is `table string` only (2); the `-exact`/
        // `-message`/`-error` leading options (and the value word each of
        // the latter two consumes) are skipped by the generic
        // leading-option scan `check_simple_arity` already runs against
        // `options` below — not counted here, mirroring `interp create`'s
        // identical `-safe`/`--` precedent.
        arity: Arity::exact(2).with_positionals(),
        reserved_trailing_words: 2,
        detail: "Resolve string to the unique element of table it is an unambiguous prefix of.",
        synopsis: "tcl::prefix match ?-exact? ?-message string? ?-error options? table string",
        return_type: Some(TclType::String),
        options: const {
            &[
                OptionSpec {
                    name: "-exact",
                    value: OptionValue::flag(),
                    detail: "Disable prefix matching — string must exactly equal a table element.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-message",
                    value: OptionValue::value("string"),
                    detail: "Replace \"option\" in the generated error message with this text.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-error",
                    value: OptionValue::value("options"),
                    detail: "Control error handling: {} returns \"\" on no match instead of erroring.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
            ]
        },
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
        ),
        ..SubCommand::DEFAULT
    },
];

/// Command spec for the `tcl::prefix` ensemble.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "tcl::prefix",
        pack_source_sandbox_helper: true,
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::HookFrom(
                tcl_dialect::TclVersion::V8_6,
            ),
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("tcl::prefix"),
        traits: Traits::NOT_PROC_FACTORY,
        // Added in Tcl 8.6 (TIP 265).
        surface: Some(SpecSurface::TCL86_PLUS),
        arity: Arity::at_least(1),
        subcommands: SUBCOMMANDS,
        hover: Some(HoverSnippet {
            summary: "Prefix-matching utility commands.",
            synopsis: &[
                "tcl::prefix match ?-exact? ?-message string? ?-error options? table string",
                "tcl::prefix all table string",
                "tcl::prefix longest table string",
            ],
            snippet: "Resolves an abbreviated string against a table of allowed values, the same matching C Tcl uses internally to resolve abbreviated subcommand/option names.",
            source: "Tcl man page prefix.n",
            examples: "",
            return_value: "",
        }),
        ..CommandSpec::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_arity_ignores_leading_options() {
        // TN — the exact real-world call shape this finding was mined from
        // (`argparse.tcl`'s `tcl::prefix match -message switch $candidates
        // $name`) must not false-fire E002/E003: 2 positional args
        // (candidates, name) after the `-message switch` option pair is
        // skipped.
        let sub = SUBCOMMANDS.iter().find(|s| s.name == "match").unwrap();
        assert_eq!(
            sub.leading_option_word_count(&["-message", "switch", "$candidates", "$name"]),
            2
        );
    }

    #[test]
    fn bare_ensemble_requires_a_subcommand() {
        assert_eq!(
            spec().arity.min,
            1,
            "tcl::prefix alone must require a subcommand (E001)"
        );
    }
}
