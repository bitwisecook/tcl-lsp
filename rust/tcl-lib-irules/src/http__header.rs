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

//! `HTTP::header` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

/// What a getter subcommand touches: it reads the header storage and writes
/// nothing; only the `mutator` subcommands write it.
const HEADER_READ: &[SideEffect] = &[SideEffect {
    target: SideEffectTarget::HttpHeader,
    reads: true,
    writes: false,
    connection_side: ConnectionSide::Both,
    ..SideEffect::DEFAULT
}];

const HEADER_WRITE: &[SideEffect] = &[SideEffect {
    target: SideEffectTarget::HttpHeader,
    writes: true,
    connection_side: ConnectionSide::Both,
    ..SideEffect::DEFAULT
}];

const HEADER_GETTER: CommandForm = CommandForm {
    name: "getter",
    arity: Arity::exact(1),
    side_effects: Some(tcl_registry::knowledge::Knowledge::Partial(HEADER_READ)),
    ..CommandForm::DEFAULT
};

const HEADER_SETTER: CommandForm = CommandForm {
    name: "setter",
    arity: Arity::exact(2),
    mutator: Some(true),
    header_write: Some(tcl_registry::forms::HeaderWrite {
        name: 0,
        value: 1,
        returns_empty: true,
    }),
    side_effects: Some(tcl_registry::knowledge::Knowledge::Partial(HEADER_WRITE)),
    ..CommandForm::DEFAULT
};

/// The command's subcommands.
const SUBCOMMANDS: &[SubCommand] = &[
    SubCommand {
        name: "at",
        arity: Arity::exact(1),
        detail: "Get header name by index.",
        synopsis: "HTTP::header at <index>",
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(HEADER_READ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "count",
        arity: Arity::new(0, 1),
        detail: "Count headers.",
        synopsis: "HTTP::header count ?<name>?",
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(HEADER_READ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "exists",
        arity: Arity::exact(1),
        detail: "Check if header exists.",
        synopsis: "HTTP::header exists <name>",
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(HEADER_READ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "insert",
        arity: Arity::at_least(2),
        detail: "Insert header/value pair.",
        synopsis: "HTTP::header insert <name> <value>",
        mutator: true,
        subcommand_forms: &[CommandForm {
            name: "insert",
            arity: Arity::at_least(2),
            header_write: Some(tcl_registry::forms::HeaderWrite {
                name: 0,
                value: 1,
                returns_empty: false,
            }),
            ..HEADER_SETTER
        }],
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "insert_modssl_fields",
        arity: Arity::new(2, 3),
        detail: "Insert mod_ssl-compatible client IP/port headers.",
        synopsis: "HTTP::header insert_modssl_fields <addr port | addr addr addr | port port port>",
        mutator: true,
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "is_keepalive",
        arity: Arity::exact(0),
        detail: "Check if connection is keep-alive.",
        synopsis: "HTTP::header is_keepalive",
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(HEADER_READ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "is_redirect",
        arity: Arity::exact(0),
        detail: "Check if response is a redirect.",
        synopsis: "HTTP::header is_redirect",
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(HEADER_READ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "lws",
        arity: Arity::exact(0),
        detail: "Returns 1 if a header with linear white space was encountered.",
        synopsis: "HTTP::header lws",
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(HEADER_READ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "names",
        arity: Arity::exact(0),
        detail: "List all header names.",
        synopsis: "HTTP::header names",
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(HEADER_READ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "remove",
        arity: Arity::exact(1),
        detail: "Remove named header.",
        synopsis: "HTTP::header remove <name>",
        mutator: true,
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    // Over HTTP/1, `replace` also takes undocumented start-line pseudo-header names that no read subcommand
    // sees (BIG-IP 21.1.0.1, `evidence/bigip/questions/http-header-pseudo-names.md`).
    SubCommand {
        name: "replace",
        arity: Arity::new(1, 2),
        detail: "Replace header value. Undocumented (BIG-IP 21.1, HTTP/1): the pseudo-names `:M` (method), `:U` (URI) and `:V` (version, given as `HTTP/1.x`) rewrite the request line, and `:S` (status code) rewrites the response status line. On the other side they fail with `ERR_NOT_SUPPORTED`. They are write-only: `value`, `exists`, `count` and `names` never see them.",
        synopsis: "HTTP::header replace <name> ?<string>?",
        mutator: true,
        subcommand_forms: &[CommandForm {
            name: "replace",
            arity: Arity::new(1, 2),
            header_write: Some(tcl_registry::forms::HeaderWrite {
                name: 0,
                value: 1,
                returns_empty: false,
            }),
            ..HEADER_SETTER
        }],
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "sanitize",
        arity: Arity::at_least(1),
        detail: "Remove headers not in the allow list.",
        synopsis: "HTTP::header sanitize <name-list>",
        mutator: true,
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "value",
        traits: Traits::READS_HTTP_HEADER_VALUE,
        arity: Arity::new(1, 2),
        // With two arguments this is the setter, whatever the first word looks like: `value -all <name>` sets a header
        // named `-all` and sends it (BIG-IP 21.1.0.1, `evidence/tcl/bigip-bq-http-header-dash-all-value-dash-all-S.md`).
        detail: "Read the last header value or set the header. There is no `-all` option: with two arguments this is the setter, so `value -all <name>` sets and sends a header named `-all`.",
        synopsis: "HTTP::header value <name> ?value?",
        subcommand_forms: &[
            CommandForm {
                successful_handler: Some(
                    tcl_registry::native_compilation::SuccessfulHandlerSpec::Leaf,
                ),
                ..HEADER_GETTER
            },
            HEADER_SETTER,
        ],
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "values",
        // As for `value`, this reads only the host HTTP header storage domain.
        successful_handler: Some(tcl_registry::native_compilation::SuccessfulHandlerSpec::Leaf),
        arity: Arity::exact(1),
        detail: "Get all values for header.",
        synopsis: "HTTP::header values <name>",
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(HEADER_READ),
        ..SubCommand::DEFAULT
    },
];

pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "HTTP::header",
        traits: Traits::CSE_CANDIDATE.union(Traits::DIAGRAM_ACTION),
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(1),
        prefix_matching: PrefixMatching::Strict,
        allow_unknown_subcommands: true,
        command_forms: &[HEADER_GETTER, HEADER_SETTER],
        options: const {
            &[OptionSpec {
                name: "-noupdate",
                value: OptionValue::flag(),
                detail: "Do not propagate the header mutation to subsequent BIG-IP filters.",
                surface: None,
                aliases: &[],
                lifecycle: Lifecycle::UNSPECIFIED,
                min_abbrev: None,
                effect: None,
            }]
        },
        hover: Some(HoverSnippet {
            summary: "Inspect or mutate HTTP headers in an iRule event.",
            synopsis: &[
                "HTTP::header <name> ?value?",
                "HTTP::header <subcommand> ?arg ...?",
            ],
            snippet: "Use an exact subcommand or supply a header name. A header name alone reads the last value. A name followed by a value writes the header. Undocumented (measured on BIG-IP 21.1, HTTP/1): `HTTP::header replace` with `:M`, `:U` or `:V` rewrites the request method, URI or version, and with `:S` the response status code; these names are write-only.",
            source: "https://clouddocs.f5.com/api/irules/HTTP__header.html",
            examples: "",
            return_value: "",
        }),
        excluded_events: &["RULE_INIT"],
        event_requires: Some(EventRequires {
            client_side: false,
            server_side: false,
            transport: Some("tcp"),
            profiles: &["FASTHTTP", "HTTP"],
            also_in: &["MR_EGRESS", "MR_INGRESS", "SERVER_CONNECTED"],
            flow: false,
        }),
        forms: &[
            FormSpec {
                synopsis: "HTTP::header <name> ?value?",
                ..FormSpec::DEFAULT
            },
            FormSpec {
                synopsis: "HTTP::header <subcommand> ?arg ...?",
                ..FormSpec::DEFAULT
            },
        ],
        subcommands: SUBCOMMANDS,
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::HttpHeader,
            reads: true,
            writes: true,
            connection_side: ConnectionSide::Both,
            ..SideEffect::DEFAULT
        }]),
        taint_source: Some(TaintColour::TAINTED),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..CommandSpec::DEFAULT
    }
}
