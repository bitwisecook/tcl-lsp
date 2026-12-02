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

/// The `bibtex` package.  `bibtex::parse` is modelled separately

/// ([`bibtex_parse_spec`]) because its callback options carry command

/// prefixes.

const BIBTEX_CMDS: &[Row] = &[
    (
        "bibtex::wait",
        Arity::exact(1),
        &["bibtex::wait token"],
        "This command waits for the parser represented by the token to complete and then returns.",
    ),
    (
        "bibtex::destroy",
        Arity::exact(1),
        &["bibtex::destroy token"],
        "This command cleans up all internal state associated with the parser represented by the handle token, effectively.",
    ),
    (
        "bibtex::addStrings",
        Arity::exact(2),
        &["bibtex::addStrings token stringdict"],
        "This command adds the macro definitions stored in the dictionary stringdict to the parser represented by the.",
    ),
];

/// `bibtex::parse` — structured so its callback options carry command prefixes.

fn bibtex_parse_spec() -> CommandSpec {
    CommandSpec {
        name: "bibtex::parse",
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet::brief(
            "This is the general form of the command for parsing a bibliography.",
            &["bibtex::parse ?options? ?text?"],
            "tcllib bibtex package",
        )),
        options: BIBTEX_PARSE_OPTIONS,
        option_relations: BIBTEX_PARSE_RELATIONS,
        script_timing_resolver: Some(bibtex_parse_script_timing),
        tcllib_package: Some("bibtex"),
        required_package: Some("bibtex"),
        ..CommandSpec::DEFAULT
    }
}

/// Build (non-pure) command specs for a package from its table.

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

/// Options for `bibtex::parse`.  Every callback is dispatched through the one

/// `::bibtex::Callback token type args` proc (bibtex.tcl 265-272), which fires

/// `eval $cmd [linsert $args 0 $token]` — so each prefix is invoked with the

/// parser `token` first, then that callback's own payload words (verified vs

/// the default-callback signatures `AddRecord {token type key recdata}` /

/// `addStrings {token strings}` and re-run in tclsh).

const BIBTEX_PARSE_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        name: "-command",
        // `Callback $token {} $result` (bibtex.tcl 294) — batch mode: token +
        // the whole accumulated records list.
        value: OptionValue::deferred_command_prefix_n("prefix", AppendedArity::Exactly(2)),
        detail: "Batch callback invoked once at EOF with the token and the full record list.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-recordcommand",
        // `Callback $token record [Tidy $type] [string trim $key] [ParseBlock
        // $rest]` (395-396) — token, type, key, recdata.
        value: OptionValue::command_prefix_n("prefix", AppendedArity::Exactly(4)),
        detail: "Per-record callback invoked with token, entry type, key, and record data.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-preamblecommand",
        value: OptionValue::command_prefix_n("prefix", AppendedArity::Exactly(2)),
        detail: "Per-preamble callback invoked with token and the preamble text.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-stringcommand",
        value: OptionValue::command_prefix_n("prefix", AppendedArity::Exactly(2)),
        detail: "Per-@string callback invoked with token and the string macro(s).",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-commentcommand",
        value: OptionValue::command_prefix_n("prefix", AppendedArity::Exactly(2)),
        detail: "Per-comment callback invoked with token and the comment text.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-progresscommand",
        value: OptionValue::command_prefix_n("prefix", AppendedArity::Exactly(2)),
        detail: "Progress callback invoked with token and a percentage.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-channel",
        value: OptionValue::channel("chan"),
        detail: "Parse incrementally from this channel instead of a text string.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-casesensitivestrings",
        value: OptionValue::boolean(),
        detail: "Treat @string macro names case-sensitively.",
        ..OptionSpec::DEFAULT
    },
];

/// `bibtex::parse`'s option relations (E-R14).

///

/// `bibtex.tcl:196-211` computes `sax` as "any of the five `-TYPEcommand`

/// options is present" and `bg` as "`-command` is present", then raises

/// *"The options `-command` and `-TYPEcommand` exclude each other"* when

/// both hold.  That is five pairwise exclusions, one per SAX callback.

///

/// The three rows after them capture relations a plain option-conflict list

/// cannot express: an option's relation to a positional argument, and a

/// one-directional requirement.  All three are the same site,

/// `bibtex.tcl:213-241`:

///

/// - `-channel` present ⇒ *"Option -channel and text exclude each other"*, an

///   exclusion between an option and a **positional argument**;

/// - no `-channel` ⇒ *"Option -command and text exclude each other"*, i.e.

///   `-command` **requires** `-channel`;

/// - no `-channel` and no text ⇒ *"Neither -channel nor text specified"*, an

///   unconditional **requires-one-of** over an option and an argument.

const BIBTEX_PARSE_RELATIONS: &[OptionRelation] = &[
    OptionRelation::conflict(&[
        OptionTerm::Option("-command"),
        OptionTerm::Option("-recordcommand"),
    ]),
    OptionRelation::conflict(&[
        OptionTerm::Option("-command"),
        OptionTerm::Option("-preamblecommand"),
    ]),
    OptionRelation::conflict(&[
        OptionTerm::Option("-command"),
        OptionTerm::Option("-stringcommand"),
    ]),
    OptionRelation::conflict(&[
        OptionTerm::Option("-command"),
        OptionTerm::Option("-commentcommand"),
    ]),
    OptionRelation::conflict(&[
        OptionTerm::Option("-command"),
        OptionTerm::Option("-progresscommand"),
    ]),
    OptionRelation {
        kind: RelationKind::Requires,
        subject: Some(OptionTerm::Option("-command")),
        terms: &[OptionTerm::Option("-channel")],
        message: Some(
            "Option -command and text exclude each other: bibtex::parse -command \
             is the channel-completion callback and needs -channel",
        ),
        ..OptionRelation::DEFAULT
    },
    OptionRelation {
        kind: RelationKind::Forbids,
        subject: Some(OptionTerm::Option("-channel")),
        terms: &[OptionTerm::Argument(0)],
        message: Some("Option -channel and text exclude each other"),
        ..OptionRelation::DEFAULT
    },
    OptionRelation {
        kind: RelationKind::RequiresOneOf,
        subject: None,
        terms: &[OptionTerm::Option("-channel"), OptionTerm::Argument(0)],
        message: Some("Neither -channel nor text specified"),
        ..OptionRelation::DEFAULT
    },
];

/// A row in a package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

/// Resolve the phase of `bibtex::parse` callbacks from its input mode.

///

/// `-command` is the completion callback and is only valid with `-channel`,

/// hence always deferred. The SAX-style callbacks run inline for an in-memory

/// text argument, but `-channel` makes the parser install a `fileevent` and

/// return a token before any of them run.

fn bibtex_parse_script_timing(
    args: tcl_registry::InvocationArguments<'_>,
) -> Vec<(u8, ScriptTiming)> {
    let Some(count) = args.exact_argv_len() else {
        return Vec::new();
    };
    let mut channel_mode = false;
    let mut callbacks = Vec::new();
    let mut index = 0usize;
    while index + 1 < count {
        let Some(option) = args.literal_at(index) else {
            return Vec::new();
        };
        if option == "-channel" {
            channel_mode = true;
        } else if matches!(
            option,
            "-command"
                | "-recordcommand"
                | "-preamblecommand"
                | "-stringcommand"
                | "-commentcommand"
                | "-progresscommand"
        ) {
            callbacks.push((index + 1, option == "-command"));
        } else if !matches!(option, "-casesensitivestrings") {
            // Options precede the optional in-memory text. Stop at that text
            // (or an unknown switch) so a literal callback value/text named
            // `-channel` cannot accidentally select background semantics.
            break;
        }
        index += 2;
    }

    callbacks
        .into_iter()
        .filter_map(|(position, completion_callback)| {
            let timing = if completion_callback || channel_mode {
                ScriptTiming::Deferred
            } else {
                ScriptTiming::SameInvocation
            };
            u8::try_from(position)
                .ok()
                .map(|position| (position, timing))
        })
        .collect()
}

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(rows("bibtex", BIBTEX_CMDS));
    specs.push(bibtex_parse_spec());
    specs
}
