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

//! The operands a `wrong # args` message names, as each release words them.
//!
//! Commands raise their usage in Tcl 9.1's words. [`release_usage`] gives the
//! words an earlier release prints for the same command.

use tcl_dialect::TclVersion::{self, V8_4, V8_5, V8_6, V9_1};

/// The wording of the releases up to and including the one it is paired with,
/// after any earlier entry. `%` stands for the command words of the message.
type Wordings = &'static [(TclVersion, &'static str)];

/// Command, its operands in Tcl 9.1's words, and the earlier wordings.
const OPERANDS: &[(&str, &str, Wordings)] = &[
    (
        "after",
        "option ?arg ...?",
        &[(V8_5, "option ?arg arg ...?")],
    ),
    (
        "append",
        "varName ?value ...?",
        &[(V8_5, "varName ?value value ...?")],
    ),
    (
        "apply",
        "lambdaExpr ?arg ...?",
        &[(V8_5, "lambdaExpr ?arg1 arg2 ...?")],
    ),
    (
        "binary",
        "subcommand ?arg ...?",
        &[(V8_5, "option ?arg arg ...?")],
    ),
    (
        "case",
        "string ?in? ?pattern body ...? ?default body?",
        &[(V8_5, "string ?in? patList body ... ?default body?")],
    ),
    (
        "chan",
        "subcommand ?arg ...?",
        &[(V8_5, "subcommand ?argument ...?")],
    ),
    ("chan", "mode channel", &[(V8_6, "mode channelId")]),
    ("chan", "channel ?length?", &[(V8_6, "channelId ?length?")]),
    (
        "clock",
        "subcommand ?arg ...?",
        &[(V8_5, "subcommand ?argument ...?")],
    ),
    ("clock", "?-switch?", &[(V8_5, "?option?")]),
    (
        "clock",
        "clockval|now ?-format string? ?-gmt boolean? ?-locale LOCALE? ?-timezone ZONE?",
        &[(
            V8_6,
            "clockval ?-format string? ?-gmt boolean? ?-locale LOCALE? ?-timezone ZONE?",
        )],
    ),
    (
        "close",
        "channel ?direction?",
        &[(V8_5, "channelId"), (V8_6, "channelId ?direction?")],
    ),
    ("dict", "remove dictionary ?key ...?", &[]),
    (
        "dict",
        "dictionary ?key ...?",
        &[(V8_5, "dictionary ?key key ...?")],
    ),
    (
        "dict",
        "dictVarName key ?key ...? value",
        &[(V8_5, "varName key ?key ...? value")],
    ),
    (
        "dict",
        "dictVarName key ?key ...?",
        &[(V8_5, "varName key ?key ...?")],
    ),
    (
        "dict",
        "dictVarName key ?increment?",
        &[(V8_5, "varName key ?increment?")],
    ),
    (
        "dict",
        "dictVarName key ?value ...?",
        &[(V8_5, "varName key ?value ...?")],
    ),
    (
        "dict",
        "dictVarName ?key ...? script",
        &[(V8_5, "dictVar ?key ...? script")],
    ),
    (
        "dict",
        "{keyVarName valueVarName} dictionary script",
        &[(V8_5, "{keyVar valueVar} dictionary script")],
    ),
    (
        "dict",
        "dictVarName key varName ?key varName ...? script",
        &[(V8_5, "varName key varName ?key varName ...? script")],
    ),
    (
        "dict",
        "dictionary filterType ?arg ...?",
        &[(V8_5, "dictionary filterType ...")],
    ),
    (
        "dict",
        "dictionary script {keyVarName valueVarName} filterScript",
        &[(V8_5, "dictionary script {keyVar valueVar} filterScript")],
    ),
    (
        "encoding",
        "subcommand ?arg ...?",
        &[(V8_5, "option ?arg ...?")],
    ),
    ("eof", "channel", &[(V8_6, "channelId")]),
    ("fblocked", "channel", &[(V8_6, "channelId")]),
    (
        "fconfigure",
        "channel ?-option value ...?",
        &[
            (V8_5, "channelId ?optionName? ?value? ?optionName value?..."),
            (V8_6, "channelId ?-option value ...?"),
        ],
    ),
    (
        "fileevent",
        "channel event ?script?",
        &[(V8_6, "channelId event ?script?")],
    ),
    ("flush", "channel", &[(V8_6, "channelId")]),
    (
        "format",
        "formatString ?arg ...?",
        &[(V8_5, "formatString ?arg arg ...?")],
    ),
    (
        "gets",
        "channel ?varName?",
        &[(V8_6, "channelId ?varName?")],
    ),
    ("info", "?interp? ?prefix?", &[(V8_6, "?interp?")]),
    (
        "interp",
        "childPath childCmd ?parentPath parentCmd? ?arg ...?",
        &[
            (V8_5, "slavePath slaveCmd ?masterPath masterCmd? ?args ..?"),
            (V8_6, "slavePath slaveCmd ?masterPath masterCmd? ?arg ...?"),
        ],
    ),
    (
        "interp",
        "path ?-namespace ns? ?-global? ?--? cmd ?arg ..?",
        &[(V8_4, "path ?-global? ?--? cmd ?arg ..?")],
    ),
    (
        "interp",
        "path limitType ?-option value ...?",
        &[(V8_5, "path limitType ?options?")],
    ),
    (
        "interp",
        "srcPath channel destPath",
        &[(V8_6, "srcPath channelId destPath")],
    ),
    (
        "lappend",
        "varName ?value ...?",
        &[(V8_5, "varName ?value value ...?")],
    ),
    (
        "linsert",
        "list index ?element ...?",
        &[(V8_5, "list index element ?element ...?")],
    ),
    (
        "lreplace",
        "list first last ?element ...?",
        &[(V8_5, "list first last ?element element ...?")],
    ),
    (
        "lsearch",
        "?-option value ...? list pattern",
        &[(V8_5, "?options? list pattern")],
    ),
    (
        "lset",
        "listVar ?index? ?index ...? value",
        &[
            (V8_4, "listVar index ?index...? value"),
            (V8_5, "listVar ?index? ?index...? value"),
        ],
    ),
    (
        "lsort",
        "?-option value ...? list",
        &[(V8_5, "?options? list")],
    ),
    ("namespace", "exists namespace", &[(V9_1, "exists name")]),
    (
        "namespace",
        "parent ?namespace?",
        &[(V9_1, "parent ?name?")],
    ),
    (
        "namespace",
        "cmdname ?-option value ...? ?arg ...?",
        &[(V8_5, "cmdname ?opt? ?value? ...")],
    ),
    (
        "oo::define",
        "target ?arg ...?",
        &[(V8_6, "className arg ?arg ...?")],
    ),
    (
        "oo::objdefine",
        "target ?arg ...?",
        &[(V8_6, "objectName arg ?arg ...?")],
    ),
    (
        "package",
        "option ?arg ...?",
        &[(V8_5, "option ?arg arg ...?")],
    ),
    ("pid", "?channel?", &[(V8_6, "?channelId?")]),
    (
        "puts",
        "?-nonewline? ?channel? string",
        &[(V8_6, "?-nonewline? ?channelId? string")],
    ),
    (
        "read",
        "channel ?numChars?\" or \"read ?-nonewline? channel",
        &[
            (V8_6, "channelId ?numChars?\" or \"% ?-nonewline? channelId"),
            (V9_1, "channel ?numChars?\" or \"% ?-nonewline? channel"),
        ],
    ),
    (
        "regexp",
        "?-option ...? exp string ?matchVar? ?subMatchVar ...?",
        &[(
            V8_5,
            "?switches? exp string ?matchVar? ?subMatchVar subMatchVar ...?",
        )],
    ),
    (
        "regsub",
        "?-option ...? exp string subSpec ?varName?",
        &[(V8_5, "?switches? exp string subSpec ?varName?")],
    ),
    (
        "scan",
        "string format ?varName ...?",
        &[(V8_5, "string format ?varName varName ...?")],
    ),
    (
        "seek",
        "channel offset ?origin?",
        &[(V8_6, "channelId offset ?origin?")],
    ),
    ("tell", "channel", &[(V8_6, "channelId")]),
    (
        "trace",
        "option ?arg ...?",
        &[(V8_5, "option ?arg arg ...?")],
    ),
    ("trace", "type ?arg ...?", &[(V8_5, "type ?arg arg ...?")]),
    ("trace", "type name", &[(V8_4, "type ?arg arg ...?")]),
    (
        "zlib",
        "subcommand ?arg ...?",
        &[(V8_6, "command arg ?...?")],
    ),
];

/// The channel commands `chan` runs, and the member that runs each.
const CHAN_MEMBERS: &[(&str, &str)] = &[
    ("close", "close"),
    ("eof", "eof"),
    ("fblocked", "blocked"),
    ("fconfigure", "configure"),
    ("flush", "flush"),
    ("gets", "gets"),
    ("puts", "puts"),
    ("read", "read"),
    ("seek", "seek"),
    ("tell", "tell"),
];

/// `message`, a `wrong # args` error of the builtin registered as `identity`,
/// in the words of `version`, or `None` where it stands as it is.
#[must_use]
pub fn release_usage(version: TclVersion, identity: &str, message: &[u8]) -> Option<Vec<u8>> {
    const LEAD: &[u8] = b"wrong # args: should be \"";
    let usage = message.strip_prefix(LEAD)?.strip_suffix(b"\"")?;
    let identity = identity.trim_start_matches(':');
    let command = identity
        .strip_prefix("tcl::")
        .and_then(|rest| rest.split_once("::"))
        .map_or(identity, |(command, _)| command);
    let word = usage.split(|&byte| byte == b' ').next()?;
    let member = CHAN_MEMBERS
        .iter()
        .find(|(name, _)| command == "chan" && name.as_bytes() == word);
    let command = member.map_or(command, |(name, _)| name);
    let render = |header: &[u8], operands: &str| {
        let header = member.map_or_else(
            || header.to_vec(),
            |(_, member)| format!("chan {member}").into_bytes(),
        );
        let mut rendered = [LEAD, &header, b" "].concat();
        for byte in operands.bytes() {
            if byte == b'%' {
                rendered.extend_from_slice(&header);
            } else {
                rendered.push(byte);
            }
        }
        rendered.push(b'"');
        rendered
    };
    for (name, operands, wordings) in OPERANDS {
        if *name != command {
            continue;
        }
        let Some(header) = usage
            .strip_suffix(operands.as_bytes())
            .and_then(|header| header.strip_suffix(b" "))
        else {
            continue;
        };
        let operands = wordings
            .iter()
            .find(|(last, _)| version <= *last)
            .map_or(*operands, |(_, operands)| operands);
        return Some(render(header, operands));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(version: TclVersion, identity: &str, usage: &str) -> Option<String> {
        release_usage(
            version,
            identity,
            format!("wrong # args: should be \"{usage}\"").as_bytes(),
        )
        .map(|message| String::from_utf8(message).unwrap())
    }

    #[test]
    fn each_release_words_its_own_operands() {
        let lset = "lset listVar ?index? ?index ...? value";
        let expected = |operands: &str| Some(format!("wrong # args: should be \"{operands}\""));
        assert_eq!(
            usage(V8_4, "lset", lset),
            expected("lset listVar index ?index...? value")
        );
        assert_eq!(
            usage(V8_5, "lset", lset),
            expected("lset listVar ?index? ?index...? value")
        );
        assert_eq!(usage(V8_6, "lset", lset), expected(lset));
        assert_eq!(usage(V8_4, "llength", "llength list"), None);
    }

    #[test]
    fn a_renamed_or_mapped_command_keeps_its_header() {
        let expected = Some("wrong # args: should be \"d g dictionary ?key key ...?\"".to_owned());
        assert_eq!(usage(V8_5, "dict", "d g dictionary ?key ...?"), expected);
        assert_eq!(
            usage(V8_5, "::tcl::dict::get", "d g dictionary ?key ...?"),
            expected
        );
    }

    #[test]
    fn chan_names_its_member_in_both_forms_of_read() {
        let read = "read channel ?numChars?\" or \"read ?-nonewline? channel";
        assert_eq!(
            usage(V8_6, "chan", read).unwrap(),
            "wrong # args: should be \"chan read channelId ?numChars?\" or \
             \"chan read ?-nonewline? channelId\""
        );
        assert_eq!(
            usage(
                TclVersion::V9_1,
                "chan",
                "fconfigure channel ?-option value ...?"
            )
            .unwrap(),
            "wrong # args: should be \"chan configure channel ?-option value ...?\""
        );
    }
}
