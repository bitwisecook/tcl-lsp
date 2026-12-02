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

static STRUCT_GRAPH_CLASS: ObjectClassSpec = ObjectClassSpec {
    class_name: "struct::graph",
    instance_methods: STRUCT_GRAPH_METHODS,
    superclasses: &[],
    // Only `walk` is modelled for its callback; every other method
    // (`node insert`, `arc …`, `get`, …) passes through unflagged.
    allow_unknown_methods: true,
    method_prefix_matching: PrefixMatching::Strict,
};

/// Like [`creator`] but binds the created object command to an

/// [`ObjectClassSpec`] whose instance methods carry command-prefix callbacks.

/// `struct::graph name` / `struct::tree name` name the new object command

/// positionally (index 0 — the `?name?`), so `creates_instance_at` types it and

/// a later `name walk … -command cb` resolves the callback through the class.

fn object_creator(
    name: &'static str,
    synopsis: &'static [&'static str],
    summary: &'static str,
    class: &'static ObjectClassSpec,
) -> CommandSpec {
    CommandSpec {
        creates_instance_at: Some(0),
        object_class: Some(class),
        ..creator(name, synopsis, summary)
    }
}

const STRUCT_GRAPH_METHODS: &[SubCommand] = &[SubCommand {
    name: "walk",
    arity: Arity::at_least(1),
    detail: "Walk the graph from node, invoking -command at each visited node.",
    synopsis: "graphName walk node ?-dir forward|backward? ?-order pre|post|both? ?-type bfs|dfs? -command cmd",
    options: STRUCT_GRAPH_WALK_OPTIONS,
    option_prefix_words: 1,
    ..SubCommand::DEFAULT
}];

/// A `struct::*` container creator command.  The package name is the command

/// name (matching the `struct::list` / `struct::queue` convention).

fn creator(
    name: &'static str,
    synopsis: &'static [&'static str],
    summary: &'static str,
) -> CommandSpec {
    CommandSpec {
        name,
        arity: Arity::any(),
        // Successful creation returns the object's command handle.
        return_type: Some(TclType::Object),
        hover: Some(HoverSnippet::brief(
            summary,
            synopsis,
            "tcllib struct package",
        )),
        tcllib_package: Some(name),
        required_package: Some(name),
        ..CommandSpec::DEFAULT
    }
}

/// `struct::graph` instance `walk node … -command cmd` (`graph_tcl.tcl` `_walk`,

/// 2675).  At each visited node it runs `lappend cmdcpy <enter|leave> $name

/// $node; uplevel 1 $cmdcpy`, appending three words — the action keyword, the

/// graph name, and the node — so `-command` is a prefix of `Exactly(3)`.

const STRUCT_GRAPH_WALK_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        name: "-dir",
        value: OptionValue::value("forward|backward"),
        detail: "Walk direction: forward (default) or backward.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-order",
        value: OptionValue::value("pre|post|both"),
        detail: "Visit order: pre (default), post, or both.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-type",
        value: OptionValue::value("bfs|dfs"),
        detail: "Traversal type: dfs (default) or bfs.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-command",
        value: OptionValue::command_prefix_n("prefix", AppendedArity::Exactly(3)),
        detail: "Command prefix invoked at each node with (action graphName node) appended.",
        ..OptionSpec::DEFAULT
    },
];

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(vec![object_creator(
        "struct::graph",
        &["struct::graph ?name? ?=|:=|as|deserialize source?"],
        "Create a directed-graph object command.",
        &STRUCT_GRAPH_CLASS,
    )]);
    specs
}
