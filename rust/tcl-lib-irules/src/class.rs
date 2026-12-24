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

//! `class` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

/// The command's subcommands.
const SUBCOMMANDS: &[SubCommand] = &[
    SubCommand {
        name: "match",
        source_configuration_reference: Some(
            SourceConfigurationReferenceLayout::DataGroupComparison,
        ),
        arity: Arity::at_least(0),
        detail: "Match an item against a data group.",
        synopsis: "class match ?options? ?--? <item> <operator> <class>",
        options: const {
            &[
                OptionSpec {
                    name: "-all",
                    value: OptionValue::flag(),
                    detail: "Return all matches.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-value",
                    value: OptionValue::flag(),
                    detail: "Return value instead of name.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-name",
                    value: OptionValue::flag(),
                    detail: "Return name.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-index",
                    value: OptionValue::flag(),
                    detail: "Return index.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-element",
                    value: OptionValue::flag(),
                    detail: "Return full element.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-nocase",
                    value: OptionValue::flag(),
                    detail: "Case-insensitive comparison.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "--",
                    value: OptionValue::flag(),
                    detail: "",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
            ]
        },
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "search",
        source_configuration_reference: Some(
            SourceConfigurationReferenceLayout::DataGroupSearchComparison,
        ),
        arity: Arity::at_least(0),
        detail: "Search a data group for an item.",
        synopsis: "class search ?options? ?--? <class> <operator> <item>",
        options: const {
            &[
                OptionSpec {
                    name: "-all",
                    value: OptionValue::flag(),
                    detail: "Return all matches.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-value",
                    value: OptionValue::flag(),
                    detail: "Return value instead of name.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-name",
                    value: OptionValue::flag(),
                    detail: "Return name.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-index",
                    value: OptionValue::flag(),
                    detail: "Return index.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-element",
                    value: OptionValue::flag(),
                    detail: "Return full element.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-nocase",
                    value: OptionValue::flag(),
                    detail: "Case-insensitive comparison.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "--",
                    value: OptionValue::flag(),
                    detail: "",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
            ]
        },
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "lookup",
        source_configuration_reference: Some(SourceConfigurationReferenceLayout::DataGroupLookup),
        arity: Arity::exact(2),
        detail: "Return the value paired with a name.",
        synopsis: "class lookup <name> <class>",
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "element",
        arity: Arity::exact(2),
        detail: "Return an element by index.",
        synopsis: "class element ?-value|-name? ?--? <index> <class>",
        options: const {
            &[
                OptionSpec {
                    name: "-value",
                    value: OptionValue::flag(),
                    detail: "Return value instead of name.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-name",
                    value: OptionValue::flag(),
                    detail: "Return name.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "--",
                    value: OptionValue::flag(),
                    detail: "",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
            ]
        },
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "type",
        arity: Arity::exact(1),
        detail: "Return the data type of a data group.",
        synopsis: "class type <class>",
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "exists",
        arity: Arity::exact(1),
        detail: "Check if a data group exists.",
        synopsis: "class exists <class>",
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "size",
        arity: Arity::exact(1),
        detail: "Return the number of elements.",
        synopsis: "class size <class>",
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "names",
        arity: Arity::new(1, 2),
        detail: "Return list of data group names.",
        synopsis: "class names ?-nocase? ?-list? ?--? <class> ?pattern?",
        options: const {
            &[
                OptionSpec {
                    name: "-nocase",
                    value: OptionValue::flag(),
                    detail: "Case-insensitive comparison.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-list",
                    value: OptionValue::flag(),
                    detail: "Return value always as a list.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "--",
                    value: OptionValue::flag(),
                    detail: "",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
            ]
        },
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "get",
        arity: Arity::new(1, 2),
        detail: "Return all elements as a list.",
        synopsis: "class get ?-nocase? ?-list? ?--? <class> ?pattern?",
        options: const {
            &[
                OptionSpec {
                    name: "-nocase",
                    value: OptionValue::flag(),
                    detail: "Case-insensitive comparison.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-list",
                    value: OptionValue::flag(),
                    detail: "Return value always as a list.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "--",
                    value: OptionValue::flag(),
                    detail: "",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
            ]
        },
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "startsearch",
        arity: Arity::exact(1),
        detail: "Begin iterating over a data group.",
        synopsis: "class startsearch <class>",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "nextelement",
        arity: Arity::exact(2),
        detail: "Get next element during iteration.",
        synopsis: "class nextelement ?options? ?--? <class> <search_id>",
        options: const {
            &[
                OptionSpec {
                    name: "-index",
                    value: OptionValue::flag(),
                    detail: "Return index instead of element.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-value",
                    value: OptionValue::flag(),
                    detail: "Return value instead of name.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-element",
                    value: OptionValue::flag(),
                    detail: "Return name and value as one element.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-list",
                    value: OptionValue::flag(),
                    detail: "Always return a list.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-name",
                    value: OptionValue::flag(),
                    detail: "Return name.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "--",
                    value: OptionValue::flag(),
                    detail: "",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
            ]
        },
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "anymore",
        arity: Arity::exact(2),
        detail: "Check if more elements remain.",
        synopsis: "class anymore <class> <search_id>",
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "donesearch",
        arity: Arity::exact(2),
        detail: "End a data group iteration.",
        synopsis: "class donesearch <class> <search_id>",
        ..SubCommand::DEFAULT
    },
];

pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "class",
        traits: Traits::DIAGRAM_ACTION,
        surface: Some(SpecSurface::IRULES),
        prefix_matching: PrefixMatching::Strict,
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Advanced access of classes.",
            synopsis: &[
                "class 'match' (((CLASS_SEARCH_OPTION) ('-all'))#)? ('--')? ITEM CLASS_OPERATOR CLASS_OBJ",
                "class match attempts to match the provided <item> to an element in <class> by applying the <operator> to the <item>.",
                "class match [HTTP::uri] ends_with image_class",
            ],
            snippet: "The class command, implemented in v10.0.0, allows you to query data groups and data group properties.\n\nThese commands work for both internal (defined in the bigip.conf) and external (custom file) data groups. Internal data groups were not able to make use of the name/value pairing with the := separator until version 10.1. As of 10.1 all classes support the name/value pairing.\n\nThe class command deprecates the findclass and matchclass commands as it offers better functionality and performance than the older commands.",
            source: "https://clouddocs.f5.com/api/irules/class.html",
            examples: "when LB_FAILED {\n      HTTP::respond 200 content [b64decode [class element -value 0 img]] \"Content-Type\" \"image/png\"\n   }",
            return_value: "",
        }),
        forms: &[FormSpec {
            synopsis: "class <subcommand> ?options? ?--? args...",
            ..FormSpec::DEFAULT
        }],
        options: const {
            &[
                OptionSpec {
                    name: "-all",
                    value: OptionValue::flag(),
                    detail: "Return all matches.",
                    ..OptionSpec::DEFAULT
                },
                OptionSpec {
                    name: "-value",
                    value: OptionValue::flag(),
                    detail: "Return value instead of name.",
                    ..OptionSpec::DEFAULT
                },
                OptionSpec {
                    name: "-name",
                    value: OptionValue::flag(),
                    detail: "Return name.",
                    ..OptionSpec::DEFAULT
                },
                OptionSpec {
                    name: "-index",
                    value: OptionValue::flag(),
                    detail: "Return index.",
                    ..OptionSpec::DEFAULT
                },
                OptionSpec {
                    name: "-element",
                    value: OptionValue::flag(),
                    detail: "Return full element.",
                    ..OptionSpec::DEFAULT
                },
                OptionSpec {
                    name: "-nocase",
                    value: OptionValue::flag(),
                    detail: "Case-insensitive comparison.",
                    ..OptionSpec::DEFAULT
                },
                OptionSpec {
                    name: "-list",
                    value: OptionValue::flag(),
                    detail: "Return value always as a list.",
                    ..OptionSpec::DEFAULT
                },
            ]
        },
        subcommands: SUBCOMMANDS,
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::DataGroup,
            reads: true,
            connection_side: ConnectionSide::Global,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}
