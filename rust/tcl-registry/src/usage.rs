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
//! The command words an argument-count error prints: C's `Tcl_WrongNumArgs`
//! over the `TclInitRewriteEnsemble` record of the aliases, ensembles and
//! forwards a call went through.

use crate::shipped_ensembles::{shipped_ensemble_map, split_member_command};
use tcl_dialect::TclVersion;

const INTRODUCTION: &str = "wrong # args: should be \"";
const ALTERNATIVE: &str = "\" or \"";

/// Commands whose operands Tcl has worded in more than one way, each with the
/// release a wording starts at, and `file`'s, which the runtimes do not word.
const OPERANDS: &[(&str, &[(TclVersion, &str)])] = &[
    (
        "after",
        &[
            (TclVersion::V8_4, "option ?arg arg ...?"),
            (TclVersion::V8_6, "option ?arg ...?"),
        ],
    ),
    (
        "after cancel",
        &[
            (TclVersion::V8_4, "id|command"),
            (TclVersion::V9_1, "id|script ?script?"),
        ],
    ),
    (
        "after idle",
        &[
            (TclVersion::V8_4, "script script ..."),
            (TclVersion::V8_6, "script ?script ...?"),
        ],
    ),
    (
        "append",
        &[
            (TclVersion::V8_4, "varName ?value value ...?"),
            (TclVersion::V8_6, "varName ?value ...?"),
        ],
    ),
    (
        "apply",
        &[
            (TclVersion::V8_5, "lambdaExpr ?arg1 arg2 ...?"),
            (TclVersion::V8_6, "lambdaExpr ?arg ...?"),
        ],
    ),
    (
        "array",
        &[
            (TclVersion::V8_4, "option arrayName ?arg ...?"),
            (TclVersion::V8_6, "subcommand ?arg ...?"),
        ],
    ),
    (
        "binary",
        &[
            (TclVersion::V8_4, "option ?arg arg ...?"),
            (TclVersion::V8_6, "subcommand ?arg ...?"),
        ],
    ),
    (
        "binary format",
        &[
            (TclVersion::V8_4, "formatString ?arg arg ...?"),
            (TclVersion::V8_6, "formatString ?arg ...?"),
        ],
    ),
    (
        "binary scan",
        &[
            (TclVersion::V8_4, "value formatString ?varName varName ...?"),
            (TclVersion::V8_6, "value formatString ?varName ...?"),
        ],
    ),
    (
        "case",
        &[
            (
                TclVersion::V8_4,
                "string ?in? patList body ... ?default body?",
            ),
            (
                TclVersion::V8_6,
                "string ?in? ?pattern body ...? ?default body?",
            ),
        ],
    ),
    (
        "catch",
        &[
            (TclVersion::V8_4, "command ?varName?"),
            (TclVersion::V8_5, "script ?resultVarName? ?optionVarName?"),
        ],
    ),
    (
        "chan",
        &[
            (TclVersion::V8_5, "subcommand ?argument ...?"),
            (TclVersion::V8_6, "subcommand ?arg ...?"),
        ],
    ),
    (
        "chan pending",
        &[
            (TclVersion::V8_5, "mode channelId"),
            (TclVersion::V9_0, "mode channel"),
        ],
    ),
    (
        "chan truncate",
        &[
            (TclVersion::V8_5, "channelId ?length?"),
            (TclVersion::V9_0, "channel ?length?"),
        ],
    ),
    (
        "clock",
        &[
            (TclVersion::V8_4, "option ?arg ...?"),
            (TclVersion::V8_5, "subcommand ?argument ...?"),
            (TclVersion::V8_6, "subcommand ?arg ...?"),
        ],
    ),
    (
        "close",
        &[
            (TclVersion::V8_4, "channelId"),
            (TclVersion::V8_6, "channelId ?direction?"),
            (TclVersion::V9_0, "channel ?direction?"),
        ],
    ),
    (
        "dict",
        &[
            (TclVersion::V8_5, "subcommand ?argument ...?"),
            (TclVersion::V8_6, "subcommand ?arg ...?"),
        ],
    ),
    (
        "dict append",
        &[
            (TclVersion::V8_5, "varName key ?value ...?"),
            (TclVersion::V8_6, "dictVarName key ?value ...?"),
        ],
    ),
    (
        "dict filter",
        &[
            (TclVersion::V8_5, "dictionary filterType ..."),
            (TclVersion::V8_6, "dictionary filterType ?arg ...?"),
        ],
    ),
    (
        "dict for",
        &[
            (TclVersion::V8_5, "{keyVar valueVar} dictionary script"),
            (
                TclVersion::V8_6,
                "{keyVarName valueVarName} dictionary script",
            ),
        ],
    ),
    (
        "dict get",
        &[
            (TclVersion::V8_5, "dictionary ?key key ...?"),
            (TclVersion::V8_6, "dictionary ?key ...?"),
        ],
    ),
    (
        "dict incr",
        &[
            (TclVersion::V8_5, "varName key ?increment?"),
            (TclVersion::V8_6, "dictVarName key ?increment?"),
        ],
    ),
    (
        "dict lappend",
        &[
            (TclVersion::V8_5, "varName key ?value ...?"),
            (TclVersion::V8_6, "dictVarName key ?value ...?"),
        ],
    ),
    (
        "dict set",
        &[
            (TclVersion::V8_5, "varName key ?key ...? value"),
            (TclVersion::V8_6, "dictVarName key ?key ...? value"),
        ],
    ),
    (
        "dict unset",
        &[
            (TclVersion::V8_5, "varName key ?key ...?"),
            (TclVersion::V8_6, "dictVarName key ?key ...?"),
        ],
    ),
    (
        "dict update",
        &[
            (
                TclVersion::V8_5,
                "varName key varName ?key varName ...? script",
            ),
            (
                TclVersion::V8_6,
                "dictVarName key varName ?key varName ...? script",
            ),
        ],
    ),
    (
        "dict with",
        &[
            (TclVersion::V8_5, "dictVar ?key ...? script"),
            (TclVersion::V8_6, "dictVarName ?key ...? script"),
        ],
    ),
    (
        "encoding",
        &[
            (TclVersion::V8_4, "option ?arg ...?"),
            (TclVersion::V8_6, "subcommand ?arg ...?"),
        ],
    ),
    // C declares an empty argument name.
    ("encoding user", &[(TclVersion::V9_0, " ")]),
    (
        "eof",
        &[
            (TclVersion::V8_4, "channelId"),
            (TclVersion::V9_0, "channel"),
        ],
    ),
    (
        "exec",
        &[
            (TclVersion::V8_4, "?switches? arg ?arg ...?"),
            (TclVersion::V8_6, "?-option ...? arg ?arg ...?"),
        ],
    ),
    (
        "fblocked",
        &[
            (TclVersion::V8_4, "channelId"),
            (TclVersion::V9_0, "channel"),
        ],
    ),
    (
        "fconfigure",
        &[
            (
                TclVersion::V8_4,
                "channelId ?optionName? ?value? ?optionName value?...",
            ),
            (TclVersion::V8_6, "channelId ?-option value ...?"),
            (TclVersion::V9_0, "channel ?-option value ...?"),
        ],
    ),
    (
        "file",
        &[
            (TclVersion::V8_4, "option ?arg ...?"),
            (TclVersion::V8_6, "subcommand ?arg ...?"),
        ],
    ),
    ("file atime", &[(TclVersion::V8_4, "name ?time?")]),
    (
        "file attributes",
        &[
            (TclVersion::V8_4, "name ?option? ?value? ?option value ...?"),
            (TclVersion::V8_6, "name ?-option value ...?"),
        ],
    ),
    ("file channels", &[(TclVersion::V8_4, "?pattern?")]),
    (
        "file copy",
        &[
            (TclVersion::V8_4, "?options? source ?source ...? target"),
            (
                TclVersion::V8_6,
                "?-option value ...? source ?source ...? target",
            ),
        ],
    ),
    (
        "file delete",
        &[(TclVersion::V8_4, "?options? file ?file ...?")],
    ),
    ("file dirname", &[(TclVersion::V8_4, "name")]),
    ("file executable", &[(TclVersion::V8_4, "name")]),
    ("file exists", &[(TclVersion::V8_4, "name")]),
    ("file extension", &[(TclVersion::V8_4, "name")]),
    ("file home", &[(TclVersion::V9_0, "?user?")]),
    ("file isdirectory", &[(TclVersion::V8_4, "name")]),
    ("file isfile", &[(TclVersion::V8_4, "name")]),
    ("file join", &[(TclVersion::V8_4, "name ?name ...?")]),
    (
        "file link",
        &[(TclVersion::V8_4, "?-linktype? linkname ?target?")],
    ),
    (
        "file lstat",
        &[
            (TclVersion::V8_4, "name varName"),
            (TclVersion::V9_0, "name ?varName?"),
        ],
    ),
    ("file mkdir", &[(TclVersion::V8_4, "name ?name ...?")]),
    ("file mtime", &[(TclVersion::V8_4, "name ?time?")]),
    ("file nativename", &[(TclVersion::V8_4, "name")]),
    (
        "file normalize",
        &[(TclVersion::V8_4, "filename"), (TclVersion::V8_6, "name")],
    ),
    ("file owned", &[(TclVersion::V8_4, "name")]),
    ("file pathtype", &[(TclVersion::V8_4, "name")]),
    ("file readable", &[(TclVersion::V8_4, "name")]),
    ("file readlink", &[(TclVersion::V8_4, "name")]),
    (
        "file rename",
        &[
            (TclVersion::V8_4, "?options? source ?source ...? target"),
            (
                TclVersion::V8_6,
                "?-option value ...? source ?source ...? target",
            ),
        ],
    ),
    ("file rootname", &[(TclVersion::V8_4, "name")]),
    ("file separator", &[(TclVersion::V8_4, "?name?")]),
    ("file size", &[(TclVersion::V8_4, "name")]),
    ("file split", &[(TclVersion::V8_4, "name")]),
    (
        "file stat",
        &[
            (TclVersion::V8_4, "name varName"),
            (TclVersion::V9_0, "name ?varName?"),
        ],
    ),
    ("file system", &[(TclVersion::V8_4, "name")]),
    ("file tail", &[(TclVersion::V8_4, "name")]),
    ("file tempdir", &[(TclVersion::V9_0, "?template?")]),
    (
        "file tempfile",
        &[(TclVersion::V8_6, "?nameVar? ?template?")],
    ),
    ("file tildeexpand", &[(TclVersion::V9_0, "path")]),
    ("file type", &[(TclVersion::V8_4, "name")]),
    ("file volumes", &[(TclVersion::V8_4, "")]),
    ("file writable", &[(TclVersion::V8_4, "name")]),
    (
        "fileevent",
        &[
            (TclVersion::V8_4, "channelId event ?script?"),
            (TclVersion::V9_0, "channel event ?script?"),
        ],
    ),
    (
        "flush",
        &[
            (TclVersion::V8_4, "channelId"),
            (TclVersion::V9_0, "channel"),
        ],
    ),
    (
        "format",
        &[
            (TclVersion::V8_4, "formatString ?arg arg ...?"),
            (TclVersion::V8_6, "formatString ?arg ...?"),
        ],
    ),
    (
        "gets",
        &[
            (TclVersion::V8_4, "channelId ?varName?"),
            (TclVersion::V9_0, "channel ?varName?"),
        ],
    ),
    (
        "info",
        &[
            (TclVersion::V8_4, "option ?arg arg ...?"),
            (TclVersion::V8_5, "subcommand ?argument ...?"),
            (TclVersion::V8_6, "subcommand ?arg ...?"),
        ],
    ),
    (
        "info loaded",
        &[
            (TclVersion::V8_4, "?interp?"),
            (TclVersion::V9_0, "?interp? ?prefix?"),
        ],
    ),
    (
        "interp limit",
        &[
            (TclVersion::V8_5, "path limitType ?options?"),
            (TclVersion::V8_6, "path limitType ?-option value ...?"),
        ],
    ),
    (
        "interp share",
        &[
            (TclVersion::V8_4, "srcPath channelId destPath"),
            (TclVersion::V9_0, "srcPath channel destPath"),
        ],
    ),
    (
        "interp transfer",
        &[
            (TclVersion::V8_4, "srcPath channelId destPath"),
            (TclVersion::V9_0, "srcPath channel destPath"),
        ],
    ),
    (
        "lappend",
        &[
            (TclVersion::V8_4, "varName ?value value ...?"),
            (TclVersion::V8_6, "varName ?value ...?"),
        ],
    ),
    (
        "lassign",
        &[
            (TclVersion::V8_5, "list varName ?varName ...?"),
            (TclVersion::V8_6, "list ?varName ...?"),
        ],
    ),
    (
        "lindex",
        &[
            (TclVersion::V8_4, "list ?index...?"),
            (TclVersion::V8_6, "list ?index ...?"),
        ],
    ),
    (
        "linsert",
        &[
            (TclVersion::V8_4, "list index element ?element ...?"),
            (TclVersion::V8_6, "list index ?element ...?"),
        ],
    ),
    (
        "load",
        &[
            (TclVersion::V8_4, "fileName ?packageName? ?interp?"),
            (
                TclVersion::V8_6,
                "?-global? ?-lazy? ?--? fileName ?packageName? ?interp?",
            ),
            (
                TclVersion::V9_0,
                "?-global? ?-lazy? ?--? fileName ?prefix? ?interp?",
            ),
        ],
    ),
    (
        "lrepeat",
        &[
            (TclVersion::V8_5, "positiveCount value ?value ...?"),
            (TclVersion::V8_6, "count ?value ...?"),
        ],
    ),
    (
        "lreplace",
        &[
            (TclVersion::V8_4, "list first last ?element element ...?"),
            (TclVersion::V8_6, "list first last ?element ...?"),
        ],
    ),
    (
        "lsearch",
        &[
            (TclVersion::V8_4, "?options? list pattern"),
            (TclVersion::V8_6, "?-option value ...? list pattern"),
        ],
    ),
    (
        "lset",
        &[
            (TclVersion::V8_4, "listVar index ?index...? value"),
            (TclVersion::V8_5, "listVar ?index? ?index...? value"),
            (TclVersion::V8_6, "listVar ?index? ?index ...? value"),
        ],
    ),
    (
        "lsort",
        &[
            (TclVersion::V8_4, "?options? list"),
            (TclVersion::V8_6, "?-option value ...? list"),
        ],
    ),
    (
        "namespace upvar",
        &[
            (TclVersion::V8_5, "ns otherVar myVar ?otherVar myVar ...?"),
            (TclVersion::V8_6, "ns ?otherVar myVar ...?"),
        ],
    ),
    (
        "package",
        &[
            (TclVersion::V8_4, "option ?arg arg ...?"),
            (TclVersion::V8_6, "option ?arg ...?"),
        ],
    ),
    (
        "package present",
        &[
            (TclVersion::V8_4, "?-exact? package ?version?"),
            (TclVersion::V8_5, "?-exact? package ?requirement...?"),
            (TclVersion::V8_6, "?-exact? package ?requirement ...?"),
        ],
    ),
    (
        "package require",
        &[
            (TclVersion::V8_4, "?-exact? package ?version?"),
            (TclVersion::V8_5, "?-exact? package ?requirement...?"),
            (TclVersion::V8_6, "?-exact? package ?requirement ...?"),
        ],
    ),
    (
        "package vsatisfies",
        &[
            (TclVersion::V8_4, "version1 version2"),
            (TclVersion::V8_5, "version requirement requirement..."),
            (TclVersion::V8_6, "version ?requirement ...?"),
        ],
    ),
    (
        "pid",
        &[
            (TclVersion::V8_4, "?channelId?"),
            (TclVersion::V9_0, "?channel?"),
        ],
    ),
    (
        "puts",
        &[
            (TclVersion::V8_4, "?-nonewline? ?channelId? string"),
            (TclVersion::V9_0, "?-nonewline? ?channel? string"),
        ],
    ),
    (
        "read",
        &[
            (
                TclVersion::V8_4,
                "channelId ?numChars?\" or \"?-nonewline? channelId",
            ),
            (
                TclVersion::V9_0,
                "channel ?numChars?\" or \"?-nonewline? channel",
            ),
        ],
    ),
    (
        "regexp",
        &[
            (
                TclVersion::V8_4,
                "?switches? exp string ?matchVar? ?subMatchVar subMatchVar ...?",
            ),
            (
                TclVersion::V8_6,
                "?-option ...? exp string ?matchVar? ?subMatchVar ...?",
            ),
        ],
    ),
    (
        "regsub",
        &[
            (TclVersion::V8_4, "?switches? exp string subSpec ?varName?"),
            (
                TclVersion::V8_6,
                "?-option ...? exp string subSpec ?varName?",
            ),
        ],
    ),
    (
        "scan",
        &[
            (TclVersion::V8_4, "string format ?varName varName ...?"),
            (TclVersion::V8_6, "string format ?varName ...?"),
        ],
    ),
    (
        "seek",
        &[
            (TclVersion::V8_4, "channelId offset ?origin?"),
            (TclVersion::V9_0, "channel offset ?origin?"),
        ],
    ),
    (
        "socket",
        &[
            (
                TclVersion::V8_5,
                "?-myaddr addr? ?-myport myport? ?-async? host port\" or \"-server command ?-myaddr addr? port",
            ),
            (
                TclVersion::V9_0,
                "?-async? ?-myaddr addr? ?-myport myport? host port\" or \"-server command ?-backlog count? ?-myaddr addr? ?-reuseaddr boolean? ?-reuseport boolean? port",
            ),
        ],
    ),
    (
        "source",
        &[
            (TclVersion::V8_4, "fileName"),
            (TclVersion::V8_5, "?-encoding name? fileName"),
            (TclVersion::V9_0, "?-encoding encoding? fileName"),
        ],
    ),
    (
        "string",
        &[
            (TclVersion::V8_4, "option arg ?arg ...?"),
            (TclVersion::V8_5, "subcommand ?argument ...?"),
            (TclVersion::V8_6, "subcommand ?arg ...?"),
        ],
    ),
    (
        "subst",
        &[
            (
                TclVersion::V8_4,
                "?-nobackslashes? ?-nocommands? ?-novariables? string",
            ),
            (
                TclVersion::V9_1,
                "?-backslashes? ?-commands? ?-variables? ?-nobackslashes? ?-nocommands? ?-novariables? string",
            ),
        ],
    ),
    (
        "switch",
        &[
            (
                TclVersion::V8_4,
                "?switches? string pattern body ... ?default body?",
            ),
            (
                TclVersion::V8_6,
                "?-option ...? string ?pattern body ...? ?default body?",
            ),
        ],
    ),
    (
        "switch {}",
        &[
            (
                TclVersion::V8_4,
                "?switches? string {pattern body ... ?default body?}",
            ),
            (
                TclVersion::V8_6,
                "?-option ...? string {?pattern body ...? ?default body?}",
            ),
        ],
    ),
    (
        "tell",
        &[
            (TclVersion::V8_4, "channelId"),
            (TclVersion::V9_0, "channel"),
        ],
    ),
    (
        "trace",
        &[
            (TclVersion::V8_4, "option ?arg arg ...?"),
            (TclVersion::V8_6, "option ?arg ...?"),
        ],
    ),
    (
        "trace add",
        &[
            (TclVersion::V8_4, "type ?arg arg ...?"),
            (TclVersion::V8_6, "type ?arg ...?"),
        ],
    ),
    (
        "trace info",
        &[
            (TclVersion::V8_4, "type ?arg arg ...?"),
            (TclVersion::V8_5, "type name"),
        ],
    ),
    (
        "trace remove",
        &[
            (TclVersion::V8_4, "type ?arg arg ...?"),
            (TclVersion::V8_6, "type ?arg ...?"),
        ],
    ),
    (
        "unload",
        &[
            (
                TclVersion::V8_5,
                "?switches? fileName ?packageName? ?interp?",
            ),
            (
                TclVersion::V8_6,
                "?-switch ...? fileName ?packageName? ?interp?",
            ),
            (TclVersion::V9_0, "?-switch ...? fileName ?prefix? ?interp?"),
        ],
    ),
    (
        "zlib",
        &[
            (TclVersion::V8_6, "command arg ?...?"),
            (TclVersion::V9_0, "subcommand ?arg ...?"),
        ],
    ),
    // C passes an empty text here, not none, and so prints the space.
    ("tcl::InitAutoPath", &[(TclVersion::V9_1, " ")]),
];

/// The plain command each of these `chan` subcommands shares its usage with.
const CHANNEL_COMMANDS: &[(&str, &str)] = &[
    ("blocked", "fblocked"),
    ("close", "close"),
    ("configure", "fconfigure"),
    ("eof", "eof"),
    ("event", "fileevent"),
    ("flush", "flush"),
    ("gets", "gets"),
    ("puts", "puts"),
    ("read", "read"),
    ("seek", "seek"),
    ("tell", "tell"),
];

/// How `release` words the operands of `command`, where that has changed.
fn operands_at(command: &str, release: TclVersion) -> Option<Vec<String>> {
    let command = command
        .strip_prefix("chan ")
        .and_then(|member| {
            CHANNEL_COMMANDS
                .iter()
                .find(|(name, _)| *name == member)
                .map(|(_, plain)| *plain)
        })
        .unwrap_or(command);
    let (_, wordings) = OPERANDS.iter().find(|(name, _)| *name == command)?;
    let (_, operands) = wordings.iter().rev().find(|(since, _)| release >= *since)?;
    Some(operands.split(ALTERNATIVE).map(str::to_owned).collect())
}

/// The words a redirected call started with, and how many of the words the
/// target sees took their place.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Rewrite {
    removed: Vec<String>,
    inserted: usize,
}

/// An argument-count error, kept apart from its text so that each command the
/// call went through can put its own words in front.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArityError {
    /// The words of the call the message counts.
    called: Vec<String>,
    /// What follows them, once for each `" or "` form.
    operands: Vec<String>,
    rewrite: Option<Rewrite>,
}

impl ArityError {
    /// The error of a call whose message prints `called` and then `operands`,
    /// text that is not quoted.
    #[must_use]
    pub fn new(called: Vec<String>, operands: &str) -> Self {
        Self {
            called,
            operands: vec![operands.to_owned()],
            rewrite: None,
        }
    }

    /// Read the message of the builtin `canonical`, called as `words`. `None`
    /// when the message is not that command's own argument-count error.
    #[must_use]
    pub fn of_builtin(
        message: &str,
        canonical: &str,
        words: &[String],
        release: TclVersion,
    ) -> Option<Self> {
        let usage = message.strip_prefix(INTRODUCTION)?.strip_suffix('"')?;
        let canonical = canonical.trim_start_matches("::");
        let (invoked, arguments) = words.split_first()?;
        let member = split_member_command(canonical);
        if prints_fixed_words(usage, release) {
            return Some(Self::new(Vec::new(), usage));
        }
        let command = member.map_or_else(
            || canonical.to_owned(),
            |(ensemble, member)| format!("{ensemble} {member}"),
        );
        // A `chan` subcommand may report the error of the command it shares.
        let shared = CHANNEL_COMMANDS.iter().find(|(name, plain)| {
            after_words(usage, plain).is_some()
                && (canonical == "chan" || member == Some(("chan", *name)))
        });
        let mut forms = usage
            .split(ALTERNATIVE)
            .map(|form| match shared {
                Some((_, plain)) => after_words(form, plain),
                None => after_words(form, &command).or_else(|| after_words(form, invoked)),
            })
            .collect::<Option<Vec<_>>>()?;
        let mut error = Self {
            called: vec![invoked.clone()],
            operands: Vec::new(),
            rewrite: None,
        };
        if let Some((name, _)) = shared.filter(|_| member.is_none()) {
            error.called.push((*name).to_owned());
        }
        // The subcommand words C's own handlers count as part of the call.
        let mut depth = 0;
        while let Some(word) = arguments
            .get(depth)
            .filter(|_| shared.is_none())
            .and_then(|argument| shared_subcommand(&forms, argument))
            .filter(|word| is_subcommand(canonical, depth, word))
            .map(str::to_owned)
        {
            for form in &mut forms {
                *form = form[word.len()..].trim_start();
            }
            error.called.push(word);
            depth += 1;
        }
        let named = match error.called.as_slice() {
            // Its patterns as one list.
            [_] if command == "switch" && forms[0].contains('{') => Some("switch {}".to_owned()),
            [_] => Some(command),
            [_, member] => Some(format!("{canonical} {member}")),
            _ => None,
        };
        error.operands = named
            .and_then(|command| operands_at(&command, release))
            .unwrap_or_else(|| forms.into_iter().map(str::to_owned).collect());
        // This runtime's builtin is C's ensemble and its member in one.
        if member.is_none()
            && error.called.len() > 1
            && let Some(map) = shipped_ensemble_map(canonical, release)
            && let Some((_, target)) = map.iter().find(|(name, _)| *name == error.called[1])
        {
            let removed = error.called.drain(..2).collect();
            error.called.insert(0, (*target).to_owned());
            error.rewrite = Some(Rewrite {
                removed,
                inserted: 1,
            });
        }
        Some(error)
    }

    /// The call was made by a command that replaced the words `removed` with
    /// `inserted` words of its own.
    #[must_use]
    pub fn redirected(mut self, mut removed: Vec<String>, mut inserted: usize) -> Self {
        if let Some(inner) = self.rewrite.take() {
            if inserted < inner.removed.len() {
                removed.extend_from_slice(&inner.removed[inserted..]);
                inserted = inner.inserted;
            } else {
                inserted = inserted + inner.inserted - inner.removed.len();
            }
        }
        self.rewrite = Some(Rewrite { removed, inserted });
        self
    }

    /// The call as made by the member's own command name, where its ensemble
    /// was compiled away.
    #[must_use]
    pub fn of_member_itself(mut self) -> Self {
        self.rewrite = None;
        self
    }

    /// The message as `release` words it.
    #[must_use]
    pub fn message(&self, release: TclVersion) -> String {
        let words: Vec<&String> = match &self.rewrite {
            Some(rewrite) if rewrite.inserted <= self.called.len() => rewrite
                .removed
                .iter()
                .chain(&self.called[rewrite.inserted..])
                .collect(),
            _ => self.called.iter().collect(),
        };
        let command = words
            .into_iter()
            .enumerate()
            .map(|(index, word)| {
                // The first word is quoted from 9.0 and the others from 8.5.
                let quoted =
                    release >= TclVersion::V9_0 || (release > TclVersion::V8_4 && index > 0);
                if quoted {
                    tcl_syntax::list::list_element(word)
                } else {
                    word.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        let forms: Vec<String> = self
            .operands
            .iter()
            .map(|operands| {
                let space =
                    if operands.is_empty() || operands.starts_with(' ') || command.is_empty() {
                        ""
                    } else {
                        " "
                    };
                format!("{command}{space}{operands}")
            })
            .collect();
        format!("{INTRODUCTION}{}\"", forms.join(ALTERNATIVE))
    }
}

/// Whether a call was written with a fixed command name in a script that Tcl
/// compiles, and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompiledCall {
    /// Evaluated directly, or its command name was computed.
    No,
    /// Compiled outside a procedure.
    InScript,
    /// Compiled as part of a procedure.
    InProcedure,
}

/// Whether the argument-count error of the builtin `canonical` prints its own
/// name however it was called. Tcl 8.4's compile procedures raise theirs as
/// fixed text; `foreach` and `lappend` have one only within a procedure.
#[must_use]
pub fn names_itself_compiled(canonical: &str, call: CompiledCall, release: TclVersion) -> bool {
    release == TclVersion::V8_4
        && match canonical.trim_start_matches("::") {
            "append" | "break" | "catch" | "continue" | "expr" | "for" | "incr" | "llength"
            | "set" | "while" => call != CompiledCall::No,
            "foreach" | "lappend" => call == CompiledCall::InProcedure,
            _ => false,
        }
}

/// Whether an argument-count error of `ensemble`, called with the `words` words
/// `member …` in a script Tcl compiles, comes from its member's command under
/// that command's own name. `TclCompileEnsemble` leaves only `array default` to
/// run with a count the member refuses, as its option decides between two and
/// three.
#[must_use]
pub fn runs_member_compiled(
    ensemble: &str,
    (member, words): (&str, usize),
    release: TclVersion,
) -> bool {
    release >= TclVersion::V9_0
        && ensemble.trim_start_matches("::") == "array"
        && member.len() > 1
        && "default".starts_with(member)
        && matches!(words, 3 | 4)
}

/// The operands of a command with subcommands, called without one.
#[must_use]
pub const fn subcommand_operands(release: TclVersion) -> &'static str {
    match release {
        TclVersion::V8_5 => "subcommand ?argument ...?",
        _ => "subcommand ?arg ...?",
    }
}

/// How `release` prints a procedure's `args` parameter.
#[must_use]
pub const fn procedure_rest(release: TclVersion) -> &'static str {
    match release {
        TclVersion::V8_4 => "args",
        TclVersion::V8_5 => "...",
        _ => "?arg ...?",
    }
}

/// The `clock` commands that print their documented name however they are
/// called: `clock format` and `clock scan` always, the others from 9.0.
fn prints_fixed_words(usage: &str, release: TclVersion) -> bool {
    let Some(member) = usage.strip_prefix("clock ") else {
        return false;
    };
    let word = member.split(' ').next();
    word != Some("subcommand")
        && (release >= TclVersion::V9_0
            || (release > TclVersion::V8_4 && matches!(word, Some("format" | "scan"))))
}

/// `usage` after the leading words `command`.
fn after_words<'a>(usage: &'a str, command: &str) -> Option<&'a str> {
    let rest = usage.strip_prefix(command)?;
    if rest.is_empty() {
        Some(rest)
    } else {
        rest.strip_prefix(' ')
    }
}

/// The next word of every form, where `argument` abbreviates it.
fn shared_subcommand<'a>(forms: &[&'a str], argument: &str) -> Option<&'a str> {
    let word = forms.first()?.split(' ').next()?;
    (!argument.is_empty()
        && word.starts_with(argument)
        && forms
            .iter()
            .all(|form| form.split(' ').next() == Some(word)))
    .then_some(word)
}

/// Whether `word` is a fixed word of `command`'s syntax rather than the name
/// of an operand.
fn is_subcommand(command: &str, depth: usize, word: &str) -> bool {
    let Some(spec) = crate::registry::core_spec(command) else {
        return false;
    };
    if depth == 0 {
        spec.subcommand(word).is_some()
    } else {
        // `trace add variable`, `namespace ensemble create`.
        depth == 1 && word.bytes().all(|byte| byte.is_ascii_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_owned).collect()
    }

    fn error(message: &str, canonical: &str, call: &str, release: TclVersion) -> ArityError {
        ArityError::of_builtin(
            &format!("{INTRODUCTION}{message}\""),
            canonical,
            &words(call),
            release,
        )
        .expect("the command's own message")
    }

    fn usage(error: &ArityError, release: TclVersion) -> String {
        let message = error.message(release);
        message[INTRODUCTION.len()..message.len() - 1].to_owned()
    }

    #[test]
    fn a_renamed_command_prints_its_new_name() {
        let release = TclVersion::V8_6;
        let read = "read channelId ?numChars?\" or \"read ?-nonewline? channelId";
        assert_eq!(
            usage(&error(read, "read", "r", release), release),
            "r channelId ?numChars?\" or \"r ?-nonewline? channelId"
        );
        let string = error("string length string", "string", "s2 len", release);
        assert_eq!(usage(&string, release), "s2 length string");
    }

    #[test]
    fn an_empty_text_leaves_its_space() {
        let release = TclVersion::V9_1;
        let command = "tcl::InitAutoPath";
        assert_eq!(
            usage(
                &error(command, command, "::tcl::InitAutoPath a", release),
                release
            ),
            "::tcl::InitAutoPath "
        );
    }

    #[test]
    fn a_command_prints_only_its_own_errors() {
        let message = format!("{INTRODUCTION}string length string\"");
        let call = words("eval x");
        assert_eq!(
            ArityError::of_builtin(&message, "eval", &call, TclVersion::V9_0),
            None
        );
    }

    #[test]
    fn redirections_compose_as_tcl_records_them() {
        let release = TclVersion::V9_0;
        // interp alias {} qi {} string index abc
        let index = error(
            "string index string charIndex",
            "string",
            "string index abc",
            release,
        )
        .redirected(words("qi"), 3);
        assert_eq!(
            usage(&index, release),
            "::tcl::string::index string charIndex"
        );
        // interp alias {} qr {} namespace eval
        let eval = error(
            "namespace eval name arg ?arg...?",
            "namespace",
            "namespace eval",
            release,
        )
        .redirected(words("qr"), 2);
        assert_eq!(usage(&eval, release), "qr name arg ?arg...?");
        // An ensemble over an ensemble member, behind an alias.
        let nested = error("string length string", "string", "::string length", release)
            .redirected(words("m1 st"), 1)
            .redirected(words("am"), 1);
        assert_eq!(usage(&nested, release), "am st length string");
    }

    #[test]
    fn inserted_words_fill_a_procedures_parameters() {
        let release = TclVersion::V8_6;
        let call = ArityError::new(words("a x y"), "").redirected(words("eb"), 2);
        assert_eq!(usage(&call, release), "eb y");
        let odd = ArityError::new(words("oo"), "").redirected(vec!["a b".to_owned()], 1);
        assert_eq!(usage(&odd, release), "a b");
        assert_eq!(usage(&odd, TclVersion::V9_0), "{a b}");
    }
}
