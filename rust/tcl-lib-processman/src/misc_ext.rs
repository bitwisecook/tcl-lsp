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

use tcl_registry::prelude::*;

/// Output formatters, each provided by its own package.

const BENCH__OUT_CMDS: &[Row] = &[];

/// (package, command-table) pairs.

const GROUPS: &[(&str, &[Row])] = &[("processman", PROCESSMAN_CMDS)];

/// Normalisers, each provided by its own package.

const PAGE__UTIL__NORM_CMDS: &[Row] = &[];

/// Reflected channel support packages, each named after its command.

const TCL__CHAN_CMDS: &[Row] = &[];

/// `processman::onexit id cmd` — arranges to run `cmd` when process `id`

/// terminates.  Source (processman.tcl 178/256) fires it as a bare

/// `eval $cmd` with **nothing** appended: `cmd` is a deferred Tcl *script*, not

/// a command prefix (so it is deliberately NOT a `command_prefixes` entry).

/// Modelled with `ArgRole::Body` + `BodyKind::Structural` — the same shape as

/// `tcltest::loadscript` — so a literal `{…}` script records its inner calls

/// (references / W123 / call-graph) while SSA does not bind its vars to the

/// caller's frame (the eval happens later, in `::processman::events`).

fn processman_onexit_spec() -> CommandSpec {
    CommandSpec {
        name: "processman::onexit",
        arity: Arity::exact(2),
        hover: Some(HoverSnippet::brief(
            "Arrange to execute the script cmd when this program detects that process id has terminated.",
            &["processman::onexit id cmd"],
            "tcllib processman package",
        )),
        tcllib_package: Some("processman"),
        required_package: Some("processman"),
        arg_roles: &[(1, ArgRole::Body)],
        body_kind: BodyKind::Structural,
        // `DEFERS_BODY` — the fact the doc comment above already states, now
        // said in data: the eval happens later, in `::processman::events`.
        // tclsh 8.6.16 / 9.0.4, byte-identical: `proc p {} {
        // processman::onexit x {error stop}; set ::reached 1 }` sets
        // `::reached`.
        traits: Traits::DEFERS_BODY,
        ..CommandSpec::DEFAULT
    }
}

/// Build command specs for a package from its table.

fn rows(pkg: &'static str, table: &'static [Row]) -> Vec<CommandSpec> {
    table
        .iter()
        .map(|&(name, arity, synopsis, summary)| CommandSpec {
            name,
            arity,
            hover: Some(HoverSnippet::brief(summary, synopsis, "tcllib package")),
            tcllib_package: Some(pkg),
            required_package: Some(pkg),
            ..CommandSpec::DEFAULT
        })
        .collect()
}

/// The `processman` package.

const PROCESSMAN_CMDS: &[Row] = &[
    (
        "processman::find_exe",
        Arity::exact(1),
        &["processman::find_exe name"],
        "Locate an executable by the name of name in the system path.",
    ),
    (
        "processman::kill",
        Arity::exact(1),
        &["processman::kill id"],
        "Kill a child process id.",
    ),
    (
        "processman::kill_all",
        Arity::exact(0),
        &["processman::kill_all"],
        "Kill all processes spawned by this program.",
    ),
    (
        "processman::killexe",
        Arity::exact(1),
        &["processman::killexe name"],
        "Kill a process identified by the executable.",
    ),
    // `processman::onexit` is modelled separately ([`processman_onexit_spec`]):
    // its `cmd` is a deferred *script*, not a command prefix.
    (
        "processman::priority",
        Arity::exact(2),
        &["processman::priority id level"],
        "Mark process id with the priorty level.",
    ),
    (
        "processman::process_list",
        Arity::exact(0),
        &["processman::process_list"],
        "Return a list of processes that have been triggered by this program, as well as a boolean flag to indicate if the",
    ),
    (
        "processman::spawn",
        Arity::at_least(3),
        &["processman::spawn id cmd args"],
        "Start a child process, identified by id.",
    ),
];

/// A row in a package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

pub fn specs() -> Vec<CommandSpec> {
    let specs: Vec<CommandSpec> = GROUPS
        .iter()
        .flat_map(|&(pkg, table)| rows(pkg, table))
        .chain(
            [BENCH__OUT_CMDS, PAGE__UTIL__NORM_CMDS, TCL__CHAN_CMDS]
                .into_iter()
                .flat_map(|table| table.iter())
                .flat_map(|row| rows(row.0, std::slice::from_ref(row))),
        )
        // The `html` package uses the richer [`HtmlRow`] table (per-command
        // return type, purity, and introducing release) rather than the shared
        // 4-tuple [`Row`], so it is appended separately.
        .chain(std::iter::once(processman_onexit_spec()))
        .collect();

    specs
}
