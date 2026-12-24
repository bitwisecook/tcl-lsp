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

use tcl_registry::definer::{ManufacturerMethod, MemberVisibility};
use tcl_registry::prelude::*;

/// `events.tcl` declares `constructor {}`, so further arguments are an error.
const CLASS_METHODS: &[SubCommand] = &[
    SubCommand {
        name: "create",
        arity: Arity::exact(1),
        detail: "Create an instance with the given command name.",
        synopsis: "create objectName",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "new",
        arity: Arity::exact(0),
        detail: "Create an instance with a generated command name.",
        synopsis: "new",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "destroy",
        arity: Arity::exact(0),
        detail: "Destroy the class and its instances.",
        synopsis: "destroy",
        ..SubCommand::DEFAULT
    },
];

const MANUFACTURERS: &[ManufacturerMethod] = &[
    ManufacturerMethod {
        keyword: "create",
        visibility: MemberVisibility::Exported,
        names_instance_at: Some(1),
        definition_body_at: None,
        constructor_args_from: 2,
    },
    ManufacturerMethod {
        keyword: "new",
        visibility: MemberVisibility::Exported,
        names_instance_at: None,
        definition_body_at: None,
        constructor_args_from: 1,
    },
];

const INSTANCE_METHODS: &[SubCommand] = &[
    SubCommand {
        name: "finalize",
        arity: Arity::exact(1),
        detail: "Stop posting events and destroy the instance.",
        synopsis: "finalize thechannel",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "watch",
        arity: Arity::exact(2),
        detail: "Record the events the IO system is interested in.",
        synopsis: "watch thechannel eventmask",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "allow",
        arity: Arity::at_least(0),
        detail: "Mark the named events as able to occur.",
        synopsis: "allow ?eventname ...?",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "disallow",
        arity: Arity::at_least(0),
        detail: "Mark the named events as unable to occur.",
        synopsis: "disallow ?eventname ...?",
        ..SubCommand::DEFAULT
    },
];

static CLASS: ObjectClassSpec = ObjectClassSpec {
    class_name: "tcl::chan::events",
    instance_methods: INSTANCE_METHODS,
    superclasses: &["tcl::chan::core"],
    allow_unknown_methods: false,
    method_prefix_matching: PrefixMatching::Strict,
};

/// `tcl::chan::events` is a `TclOO` class that a handler instantiates or inherits from.
pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: CLASS.class_name,
        arity: Arity::at_least(1),
        subcommands: CLASS_METHODS,
        manufacturer_methods: MANUFACTURERS,
        object_class: Some(&CLASS),
        hover: Some(HoverSnippet::brief(
            "TclOO base class for channel handlers that post events.",
            &[
                "tcl::chan::events create objectName",
                "tcl::chan::events new",
            ],
            "tcllib package",
        )),
        tcllib_package: Some(CLASS.class_name),
        required_package: Some(CLASS.class_name),
        ..CommandSpec::DEFAULT
    }]
}
