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

//! `glob` — return names of files that match patterns.

use tcl_dialect::model::Family;
use tcl_dialect::model::SpecSurface;
use tcl_dialect::surface;
use tcl_registry::prelude::*;

/// Tcl 8.6 (TIP 323, "Do Nothing Gracefully") made the pattern list itself
/// optional — `glob ?switches?` with zero patterns is syntactically legal
/// from 8.6 on (it simply matches nothing, subject to `-nocomplain`/the
/// Tcl 9.0 default change on the `-nocomplain` `OptionSpec` below). Tcl 8.4
/// and 8.5 still require at least one `pattern` word. The command's own
/// `arity` stays `Arity::any()` (the 8.6+ shape) rather than the stricter
/// 8.4/8.5 floor, so a legitimate 8.6+/9.x zero-pattern call is never
/// misflagged; these two forms carry the precise per-era synopsis instead.
const FORMS: &[FormSpec] = &[
    FormSpec {
        synopsis: "glob ?switches? ?pattern ...?",
        surface: Some(SpecSurface::TCL86_PLUS),
        ..FormSpec::DEFAULT
    },
    FormSpec {
        synopsis: "glob ?switches? pattern ?pattern ...?",
        surface: Some(surface![SpecSurface::core_in(
            Family::Tcl,
            &[("8.4", Some("8.6"))]
        )]),
        ..FormSpec::DEFAULT
    },
];

/// `-types`' value is a Tcl list combining two independently-matched
/// vocabularies (see the option's own `detail`): the Unix find-style kind
/// letters (`b`/`c`/`d`/`f`/`l`/`p`/`s`) are OR'ed together — a file need
/// only satisfy one, since a file has exactly one kind — while the
/// permission words (`r`/`w`/`x`/`readonly`/`hidden`) are AND'ed — a file
/// must satisfy every one given. A list value can't be checked against a
/// flat per-word enum, so this is completion/hover data only: `glob` has
/// no `closed_value_args`/closed `OptionArg` entry for this option, since a
/// legitimate multi-word list (e.g. `{d r}`) would otherwise be
/// misreported as an invalid value. Stable across 8.4–9.1 — every fetched
/// manpage documents the identical letter/word set. (The legacy macOS
/// type/creator-code third form is deliberately not itemised here — an
/// obsolete 4-char-or-`{macintosh ...}` shape that doesn't fit this flat
/// enum — and is version-gated separately, in prose, on the option's own
/// `detail`: two independent isolated fetches of the 8.4 manpage omit that
/// paragraph entirely, while 8.5, 8.6, 9.0, and 9.1 all carry it verbatim,
/// so it is documented there as a "from Tcl 8.5" fact, not a universal
/// one.)
const TYPES_VALUES: &[ArgValue] = &[
    ArgValue {
        value: "b",
        detail: "Block special file.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "c",
        detail: "Character special file.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "d",
        detail: "Directory.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "f",
        detail: "Plain file.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "l",
        detail: "Symbolic link.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "p",
        detail: "Named pipe (FIFO).",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "s",
        detail: "Socket.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "r",
        detail: "Permission form: readable by the current process.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "w",
        detail: "Permission form: writable by the current process.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "x",
        detail: "Permission form: executable by the current process.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "readonly",
        detail: "Permission form: the file is marked read-only.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "hidden",
        detail: "Permission form: a hidden file — a leading-dot name on Unix, or the OS hidden attribute on Windows.",
        ..ArgValue::DEFAULT
    },
];

const OPTION_RELATIONS: &[OptionRelation] = &[OptionRelation::conflict(&[
    OptionTerm::Option("-directory"),
    OptionTerm::Option("-path"),
])];

/// Locate every pattern in glob's tail after its declared option prefix.
///
/// The selected option grammar resolves abbreviations and value widths.
/// Unknown ordinary option values retain their slots; unavailable or unknown
/// option selectors and expanded cardinality leave the layout unavailable.
fn glob_arg_roles(
    args: tcl_registry::InvocationArguments<'_>,
    options: tcl_registry::resolved_invocation::InvocationOptions<'_, '_>,
) -> Option<Vec<(u8, ArgRole)>> {
    // naming.core.original-pattern-retained-context
    // docs/design/analysis/name-resolution-proofs/original-pattern-retained-context.md
    let count = args.exact_argv_len()?;
    if count > usize::from(u8::MAX) + 1 {
        return None;
    }
    let start = options.leading_word_count(args)?;
    Some(
        (start..count)
            .map(|index| (u8::try_from(index).expect("bounded argv"), ArgRole::Pattern))
            .collect(),
    )
}

/// Command spec for `glob`.
#[allow(clippy::too_many_lines)] // keep each option's Tcl-version contract beside its descriptor
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "glob",
        // tclsh 8.4 to 9.1: finishes normally or raises an error.
        completion: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::completion::CompletionDescriptor::NORMAL_OR_ERROR,
        ),
        // Native compileProc registration: pinned C Tcl 8.4.20–9.1.0 tclBasic.c.
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("glob"),
        // `Some(SpecSurface::ALL_TCL)`, deliberately: `glob` is banned in F5
        // iRules (the TMM sandbox has no real filesystem), and that exclusion
        // is now modelled by this explicit surface — `ALL_TCL` does NOT carry
        // an iRules row, so `glob` simply is simply absent under iRules; there
        // is no disable list. iRules availability is fully explicit per spec
        // now: a command resolves under iRules iff its own surface carries an
        // iRules row. `tests/dialect_profile.rs`'s
        // `irules_banned_commands_lack_the_irules_bit` asserts exactly this:
        // every banned name must lack an iRules row, so adding it to this
        // field would silently break that contract. Every other modelled
        // dialect (Expect, Tk, the EDA vendor consoles, F5 iApps, F5 tmsh,
        // incr Tcl) hosts a real filesystem-backed Tcl and carries `glob`
        // unrestricted (its `ALL_TCL` surface intersects the Tcl release in
        // each of those masks).
        surface: Some(SpecSurface::ALL_TCL),
        traits: Traits::BYTE_COMPILED | Traits::SAFE_INTERP_HIDDEN,
        // 8.4/8.5 require at least one `pattern` word; Tcl 8.6+ (TIP 323)
        // accepts zero. `Arity` has no per-dialect gate of its own, so this
        // takes the 8.6+ (and both 9.x) shape — the majority of, and
        // currently-developed, supported dialects — rather than
        // misflagging a legitimate modern zero-pattern call; the exact
        // per-era requirement is documented precisely on `FORMS` above.
        arity: Arity::any(),
        arity_windows: const {
            &[tcl_registry::arity::ArityWindow {
                lifecycle: tcl_registry::lifecycle::Lifecycle::UNSPECIFIED.retired_from("8.6"),
                arity: Arity::at_least(1),
            }]
        },
        pattern_type: Some(PatternType::FilesystemGlob),
        arg_role_layout_resolver: Some(glob_arg_roles),
        arg_role_resolver_roles: &[ArgRole::Pattern],
        return_type: Some(TclType::List),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::FileIo,
            reads: true,
            ..SideEffect::DEFAULT
        }]),
        options: const {
            &[
                OptionSpec {
                    name: "-directory",
                    value: OptionValue::value("dir"),
                    detail: "Search for files matching the patterns starting in the given directory, so a directory name containing glob-sensitive characters need not be quoted. Cannot be combined with -path.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-join",
                    value: OptionValue::flag(),
                    detail: "Join the pattern arguments, after option processing, into a single pattern using directory separators, instead of matching each pattern independently.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-nocomplain",
                    value: OptionValue::flag(),
                    detail: "Return an empty list instead of raising an error when no files match. In Tcl 8.4 through 8.6 this switch is required to avoid that error; from Tcl 9.0 (TIP 637) an empty result is never an error by default, so the switch is still accepted but has no effect.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-path",
                    value: OptionValue::value("pathPrefix"),
                    detail: "Search for files whose name begins with the given path prefix and whose remainder matches the patterns — useful for finding files that share a root name but differ in extension. Cannot be combined with -directory.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-tails",
                    value: OptionValue::flag(),
                    detail: "Return only the part of each matched name that follows the last directory named by -directory or -path, instead of the full path.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-types",
                    value: OptionValue::Takes(OptionArg {
                        values: TYPES_VALUES,
                        closed: false,
                        hint: "typeList",
                        ..OptionArg::DEFAULT
                    }),
                    detail: "Filter matches against typeList, a Tcl list combining two vocabularies: Unix find-style kind letters (b/c/d/f/l/p/s), of which a match need satisfy only one, and permission words (r/w/x/readonly/hidden), of which a match must satisfy all. From Tcl 8.5, legacy macOS type/creator codes are also accepted.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "--",
                    value: OptionValue::flag(),
                    detail: "Marks the end of switches. The argument following this one will be treated as a pattern even if it starts with -.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
            ]
        },
        option_relations: OPTION_RELATIONS,
        hover: Some(HoverSnippet {
            summary: "Return names of files that match patterns.",
            synopsis: &[
                "glob ?switches? ?pattern ...?",
                "glob ?switches? pattern ?pattern ...?",
            ],
            snippet: "Performs file name globbing similar to csh or bash, matching each pattern against names that actually exist and returning the union of matches as a list; no order is guaranteed, so pipe the result through lsort if a sorted list is needed.\n\n-directory and -path anchor the search elsewhere without needing to quote glob-sensitive characters in the anchor itself, and are mutually exclusive. -types filters the match set: kind letters (b/c/d/f/l/p/s) are OR'ed together, while permission words (r/w/x/readonly/hidden) must all be satisfied. On Unix a leading '.' in a name (or right after '/') is only matched by an explicit '.' or -types hidden.\n\nIn Tcl 8.4 and 8.5 at least one pattern is required; Tcl 8.6 (TIP 323) made the pattern list itself optional too. Without -nocomplain, a call whose result would be empty is an error in Tcl 8.4 through 8.6; from Tcl 9.0 (TIP 637) an empty result is never an error, so -nocomplain is still accepted but has no effect.",
            source: "Tcl glob(n)",
            examples: "glob *.tcl\nglob -directory [file home] *.tcl\nglob -nocomplain -types d *\nglob -types {f r} *.log",
            return_value: "A list of the matching file names, in no particular order.",
        }),
        forms: FORMS,
        ..CommandSpec::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_declares_directory_path_conflict() {
        let glob = spec();
        assert_eq!(glob.option_relations.len(), 1);
        assert_eq!(
            glob.option_relations[0].describe(),
            "option_conflict {-directory -path}"
        );
    }
}
