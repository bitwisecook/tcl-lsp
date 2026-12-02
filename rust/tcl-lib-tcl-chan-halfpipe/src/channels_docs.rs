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

/// `tcl::chan::halfpipe` — structured so its callback options carry command

/// prefixes.

fn halfpipe_spec() -> CommandSpec {
    CommandSpec {
        name: "tcl::chan::halfpipe",
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet::brief(
            "This command creates a halfpipe channel and configures it with the callbacks to run when the channel is closed.",
            &["tcl::chan::halfpipe ?-write-command cmd? ?-empty-command cmd? ?-close-command cmd?"],
            "tcllib virtchannel package",
        )),
        options: HALFPIPE_OPTIONS,
        tcllib_package: Some("tcl::chan::halfpipe"),
        required_package: Some("tcl::chan::halfpipe"),
        ..CommandSpec::DEFAULT
    }
}

/// Options for `tcl::chan::halfpipe`.  All three fire through the one

/// `method Call {o args} { uplevel #0 [list {*}$options($o) {*}$args] }`

/// (halfpipe.tcl 189-192), the clean `[list {*}prefix {*}args]` idiom, so the

/// appended-word count equals the number of args passed at each call site.

/// There is no `-read-command`.

const HALFPIPE_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        name: "-write-command",
        // `my Call -write-command $c $bytes` (115) → channel handle + bytes.
        value: OptionValue::deferred_command_prefix_n("prefix", AppendedArity::Exactly(2)),
        detail: "Invoked on a write with the channel handle and the written bytes.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-empty-command",
        // `my Call -empty-command $channel` (184) → channel handle only.
        value: OptionValue::deferred_command_prefix_n("prefix", AppendedArity::Exactly(1)),
        detail: "Invoked when the buffer drains, with the channel handle.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-close-command",
        // `my Call -close-command $c` (51) → channel handle only.
        value: OptionValue::deferred_command_prefix_n("prefix", AppendedArity::Exactly(1)),
        detail: "Invoked when the channel is closed, with the channel handle.",
        ..OptionSpec::DEFAULT
    },
];

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.push(halfpipe_spec());
    specs
}
