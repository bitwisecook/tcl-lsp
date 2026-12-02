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

/// The `debug` ensemble command.

fn debug_spec() -> CommandSpec {
    CommandSpec {
        name: "debug",
        arity: Arity::at_least(1),
        subcommands: DEBUG_SUBS,
        hover: Some(HoverSnippet::brief(
            "Conditional, tag-scoped debug narration.",
            &["debug subcommand ?arg ...?"],
            "tcllib debug package",
        )),
        tcllib_package: Some("debug"),
        required_package: Some("debug"),
        ..CommandSpec::DEFAULT
    }
}

/// The `debug` ensemble's sub-commands.

const DEBUG_SUBS: &[SubCommand] = &[
    SubCommand {
        name: "2array",
        arity: Arity::exact(0),
        detail: "This method returns a dictionary mapping the names of all debug tags currently known to the package to their state ",
        synopsis: "debug 2array",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "define",
        arity: Arity::exact(1),
        detail: "This method registers the named tag with the package.",
        synopsis: "debug define tag",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "header",
        arity: Arity::exact(1),
        detail: "This method defines a global substable Tcl script which provides a text printed before each line of output.",
        synopsis: "debug header text",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "level",
        arity: Arity::at_least(1),
        detail: "This method sets the detail-level for the tag, and the channel fd to write the tags narration into.",
        synopsis: "debug level tag",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "names",
        arity: Arity::exact(0),
        detail: "This method returns a list containing the names of all debug tags currently known to the package.",
        synopsis: "debug names",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "off",
        arity: Arity::exact(1),
        detail: "This method registers the named tag with the package and sets it inactive.",
        synopsis: "debug off tag",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "on",
        arity: Arity::exact(1),
        detail: "This method registers the named tag with the package, as active.",
        synopsis: "debug on tag",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "parray",
        arity: Arity::exact(1),
        detail: "This is a convenience method formatting the named array like the builtin command parray, except it returns the resu",
        synopsis: "debug parray arrayvarname",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "pdict",
        arity: Arity::exact(1),
        detail: "This is a convenience method formatting the dictionary similarly to how the builtin command parray does for array, ",
        synopsis: "debug pdict dict",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "hexl",
        arity: Arity::at_least(1),
        detail: "This is a convenience method formatting arbitrary data into a hex-dump and returns the resulting string.",
        synopsis: "debug hexl data",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "nl",
        arity: Arity::exact(0),
        detail: "This is a convenience method to insert a linefeed character (ASCII 0x0a) into a debug message.",
        synopsis: "debug nl",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "tab",
        arity: Arity::exact(0),
        detail: "This is a convenience method to insert a TAB character (ASCII 0x09) into a debug message.",
        synopsis: "debug tab",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "prefix",
        arity: Arity::at_least(1),
        detail: "This method is similar to the method header above, in that it defines substable Tcl script which provides more text",
        synopsis: "debug prefix tag",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "setting",
        arity: Arity::at_least(2),
        detail: "This method is a multi-tag variant of method level above, with the functionality of methods on, and off also folded",
        synopsis: "debug setting (tag level) ...",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "suffix",
        arity: Arity::at_least(1),
        detail: "This method is similar to the method trailer below, in that it defines substable Tcl script which provides more tex",
        synopsis: "debug suffix tag",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "trailer",
        arity: Arity::exact(1),
        detail: "This method defines a global substable Tcl script which provides a text printed after each line of output (before t",
        synopsis: "debug trailer text",
        ..SubCommand::DEFAULT
    },
];

pub fn specs() -> Vec<CommandSpec> {
    let specs = vec![debug_spec()];
    specs
}
