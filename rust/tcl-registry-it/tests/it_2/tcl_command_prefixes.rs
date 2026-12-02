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

//! Tcl callback-prefix query tests.

use tcl_registry::{AppendedArity, ArgRole, registry::CommandRegistry};

#[test]
fn command_prefix_option_is_captured_but_never_a_body() {
    super::install_surfaces();
    // `lsort -command cmp {a b}` — the `-command` value is a CommandPrefix,
    // so it is captured under that role but never returned for a
    // Body query, i.e. a bareword prefix is not recursed as a script.
    let reg = CommandRegistry::build_default();
    let args = ["-command", "cmp", "{a b}"];
    assert!(
        reg.arg_indices_for_role("lsort", &args, ArgRole::Body)
            .is_empty(),
        "a command prefix must not be recursed as a body",
    );
    assert_eq!(
        reg.arg_indices_for_role("lsort", &args, ArgRole::CommandPrefix),
        vec![1],
        "the -command value should carry the CommandPrefix role",
    );
}

#[test]
fn command_prefixes_cover_core_callback_commands() {
    super::install_surfaces();
    // Ground-truthed vs real tclsh 8.6/9.0 (stable). Locks in the
    // coverage of trace / interp / tcllib callbacks.
    let reg = CommandRegistry::build_default();
    // `trace add variable v w cb` → cb(name1 name2 op) = 3.
    assert_eq!(
        reg.command_prefixes("trace", &["add", "variable", "v", "write", "cb"]),
        vec![(4, AppendedArity::Exactly(3))],
    );
    // `trace add command c ops cb` → cb(old new op) = 3.
    assert_eq!(
        reg.command_prefixes("trace", &["add", "command", "c", "rename", "cb"]),
        vec![(4, AppendedArity::Exactly(3))],
    );
    // Execution operations select exact callback contracts.
    assert_eq!(
        reg.command_prefixes("trace", &["add", "execution", "c", "enter", "cb"]),
        vec![(4, AppendedArity::Exactly(2))],
    );
    assert_eq!(
        reg.command_prefixes("trace", &["add", "execution", "c", "leave", "cb"]),
        vec![(4, AppendedArity::Exactly(4))],
    );
    assert_eq!(
        reg.command_prefixes("trace", &["add", "execution", "c", "enter leave", "cb"]),
        vec![(
            4,
            AppendedArity::OneOf(tcl_registry::AppendedAritySet::from_sorted_unique(&[2, 4]))
        )],
    );
    // Deprecated `trace variable v ops cb` → cb at index 3, 3 appended args.
    assert_eq!(
        reg.command_prefixes("trace", &["variable", "v", "write", "cb"]),
        vec![(3, AppendedArity::Exactly(3))],
    );
    // `interp alias {} a {} target x` (create form) → target at index 3,
    // variadic. The 2-arg query form has no target.
    assert_eq!(
        reg.command_prefixes("interp", &["alias", "{}", "a", "{}", "target"]),
        vec![(4, AppendedArity::Unknown)],
    );
    assert!(
        reg.command_prefixes("interp", &["alias", "{}", "a"])
            .is_empty(),
        "the interp-alias query form has no command prefix",
    );
    // tcllib: `struct::list filter seq cb` (1), `map seq cb` (1),
    // `fold seq init cb` (2).
    assert_eq!(
        reg.command_prefixes("struct::list", &["filter", "$s", "cb"]),
        vec![(2, AppendedArity::Exactly(1))],
    );
    assert_eq!(
        reg.command_prefixes("struct::list", &["fold", "$s", "0", "cb"]),
        vec![(3, AppendedArity::Exactly(2))],
    );
}

#[test]
fn command_prefixes_cover_deferred_core_commands() {
    super::install_surfaces();
    // Version-gated / resolver-driven callback tails wired in the deferred
    // pass. Ground-truthed vs tclsh 9.0 (all are 8.7/9.0-era surfaces).
    let reg = CommandRegistry::build_default();

    // `regsub -command re str cmdPrefix ?var?` (TIP 463, 9.0): with
    // `-command` the subSpec slot is a prefix called per match with the
    // whole match + capture groups appended (variadic ⇒ AtLeast(1)). The
    // slot index tracks the leading-switch shift.
    assert_eq!(
        reg.command_prefixes("regsub", &["-command", "re", "s", "cb"]),
        vec![(3, AppendedArity::AtLeast(1))],
    );
    assert_eq!(
        reg.command_prefixes("regsub", &["-all", "-command", "re", "s", "cb"]),
        vec![(4, AppendedArity::AtLeast(1))],
    );
    // `-c` is NOT an abbreviation of `-command`: regsub's switch table
    // resolves with Tcl_GetIndexFromObj(..., TCL_EXACT, ...), confirmed
    // live (tclsh 8.6.14: `regsub -c {a} aaa X y` -> `bad option "-c"`)
    // and against the real `Tcl_RegsubObjCmd` C source. Only the exact
    // spelling `-command` enables command-prefix mode.
    assert_eq!(
        reg.command_prefixes("regsub", &["-c", "re", "s", "cb"]),
        Vec::new(),
    );
    // Without `-command`, subSpec is a replacement template, not a prefix.
    assert!(
        reg.command_prefixes("regsub", &["re", "s", "template"])
            .is_empty(),
        "plain regsub subSpec is not a command prefix",
    );
    // `--` terminates switches, so a following `-command`-looking word is a
    // pattern, not the flag.
    assert!(
        reg.command_prefixes("regsub", &["--", "-command", "s", "template"])
            .is_empty(),
        "`--` disables -command detection",
    );

    // `namespace unknown handler` → handler(cmd ?arg...?) = AtLeast(1). The
    // zero-arg query form carries no prefix.
    assert_eq!(
        reg.command_prefixes("namespace", &["unknown", "handler"]),
        vec![(1, AppendedArity::AtLeast(1))],
    );
    assert!(
        reg.command_prefixes("namespace", &["unknown"]).is_empty(),
        "the namespace-unknown query form has no command prefix",
    );

    // `package unknown handler` → handler(name requirement ?requirement
    // ...?) = AtLeast(2): verified empirically on tclsh 8.6.14 that Tcl
    // always appends the package name *plus* at least one requirement
    // word, synthesising a "0-" placeholder when `package require` was
    // given none itself — never just the bare name, so AtLeast(2), not
    // AtLeast(1) (see the fuller note on `package_.rs`'s `unknown`
    // subcommand).
    assert_eq!(
        reg.command_prefixes("package", &["unknown", "handler"]),
        vec![(1, AppendedArity::AtLeast(2))],
    );
    assert!(
        reg.command_prefixes("package", &["unknown"]).is_empty(),
        "the package-unknown query form has no command prefix",
    );

    // `coroinject coroName command ?arg...?` — per the Tcl 9.0/9.1
    // coroutine(n) manpage, exactly two more words are appended when the
    // injected command runs: the name of the command that suspended the
    // coroutine (yield or yieldto) and its current resumption value.
    assert_eq!(
        reg.command_prefixes("coroinject", &["myCoro", "cb", "x"]),
        vec![(1, AppendedArity::Exactly(2))],
    );
    // `coroprobe coroName command ?arg...?` runs command immediately
    // inside the suspended coroutine (not deferred through a yield/
    // yieldto resumption), so no fixed extra-argument count is
    // documented -- it stays a reference-only prefix (Unknown).
    assert_eq!(
        reg.command_prefixes("coroprobe", &["myCoro", "cb"]),
        vec![(1, AppendedArity::Unknown)],
    );

    // Required reflected-channel and transform methods append exactly two
    // or three words. Optional methods have independently selected signatures.
    assert_eq!(
        reg.command_prefixes("chan", &["create", "rw", "handler"]),
        vec![(
            2,
            AppendedArity::OneOf(tcl_registry::AppendedAritySet::from_sorted_unique(&[2, 3]))
        )],
    );
    assert_eq!(
        reg.command_prefixes("chan", &["push", "$ch", "xform"]),
        vec![(
            2,
            AppendedArity::OneOf(tcl_registry::AppendedAritySet::from_sorted_unique(&[2, 3]))
        )],
    );
}
