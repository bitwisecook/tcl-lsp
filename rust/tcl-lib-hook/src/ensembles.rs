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

/// The `hook` ensemble command.

fn hook_spec() -> CommandSpec {
    CommandSpec {
        name: "hook",
        arity: Arity::at_least(1),
        subcommands: HOOK_SUBS,
        hover: Some(HoverSnippet::brief(
            "Publish/subscribe hook points between decoupled components.",
            &["hook subcommand ?arg ...?"],
            "tcllib hook package",
        )),
        tcllib_package: Some("hook"),
        required_package: Some("hook"),
        ..CommandSpec::DEFAULT
    }
}

/// The `hook` ensemble's sub-commands.

const HOOK_SUBS: &[SubCommand] = &[
    SubCommand {
        name: "bind",
        arity: Arity::at_least(0),
        detail: "This subcommand is used to create, update, delete, and query hook bindings.",
        synopsis: "hook bind ?subject? ?hook? ?observer? ?binding?",
        command_prefix_resolver: Some(hook_bind_command_prefixes),
        script_timing_resolver: Some(hook_bind_script_timing),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "call",
        arity: Arity::at_least(2),
        detail: "This command is called when the named subject wishes to call the named hook.",
        synopsis: "hook call subject hook",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "forget",
        arity: Arity::exact(1),
        detail: "This command deletes any existing bindings in which the named object appears as either the subject or the observer.",
        synopsis: "hook forget object",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "cget",
        arity: Arity::exact(1),
        detail: "This command returns the value of one of the hook command's configuration options.",
        synopsis: "hook cget option",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "configure",
        arity: Arity::at_least(1),
        detail: "This command sets the value of one or more of the hook command's configuration options: If the value of this option",
        synopsis: "hook configure option value ...",
        ..SubCommand::DEFAULT
    },
];

/// `hook bind subject hook observer binding` (hook.tcl 97-137) sets `binding`

/// — a command prefix fired via `uplevel #0 [list {*}$binding {*}$args]` when

/// the hook is called, so the appended count is whatever the matching

/// `hook call subject hook ?arg…?` passes ⇒ `Unknown`.  The 1/2/3-arg forms

/// are query variants (and an empty 4th arg is a delete), so only the full

/// four-word set form names a callback.

fn hook_bind_command_prefixes(args: CommandPrefixArguments<'_>) -> Vec<(u8, AppendedArity)> {
    if args.len() == 4 {
        vec![(3, AppendedArity::Unknown)]
    } else {
        Vec::new()
    }
}

fn hook_bind_script_timing(args: tcl_registry::InvocationArguments<'_>) -> Vec<(u8, ScriptTiming)> {
    let Some(count) = args.exact_argv_len() else {
        return Vec::new();
    };
    (count == 4)
        .then_some((3, ScriptTiming::Deferred))
        .into_iter()
        .collect()
}

pub fn specs() -> Vec<CommandSpec> {
    let specs = vec![hook_spec()];
    specs
}
