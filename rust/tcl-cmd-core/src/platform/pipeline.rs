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

//! `TclCreatePipeline`'s reading of a command line: which words are commands,
//! which separate them, and which redirect their streams.

use std::rc::Rc;

use tcl_dialect::TclVersion;
use tcl_platform::{
    ErrorStream, HostError, Pipeline, PipelineCommand, Process, RedirectMode, Stream,
};

use super::{ChildChannels, ExecContext, with_reason};
use crate::channel::{ChannelDirection, EncodingProfile};
use crate::encoding::convert_to;
use crate::error::CmdError;
use crate::path::{native_name, translate};

const PIPE_SYNTAX: &str = "TCL OPERATION EXEC PIPESYNTAX";
const SYNTAX: &str = "TCL OPERATION EXEC SYNTAX";

/// Read `words` as a pipeline, opening the files it redirects to in the order
/// they are named, and return it with each command's program name.
///
/// A word that is a separator with more behind it (`|x`) stays a word, and
/// only a word that begins with none of `|`, `<`, `>` and `2` counts as the
/// command a separator needs, as in C. In 8.6.19 `|x` and `2x` count too.
pub(super) fn parse(
    process: &dyn Process,
    context: ExecContext<'_>,
    channels: &mut dyn ChildChannels,
    words: &[String],
) -> Result<(Pipeline, Vec<String>), CmdError> {
    let mut kept: Vec<&str> = Vec::new();
    let mut after_bar = 0;
    let mut needs_command = true;
    let operator_like_commands = context.release == TclVersion::V8_6;
    let mut input = None;
    let mut output = None;
    let mut error = ErrorStream::Captured;
    let mut rest = words;
    while let [word, following @ ..] = rest {
        rest = following;
        let mut target = Target {
            process,
            context,
            channels: &mut *channels,
            word,
            rest: &mut rest,
        };
        if let Some(bar) = word.strip_prefix('|')
            && (matches!(bar, "" | "&") || !operator_like_commands)
        {
            if matches!(bar, "" | "&") && (kept.len() == after_bar || following.is_empty()) {
                return Err(misused_bar());
            }
            kept.push(word);
            after_bar = kept.len();
            needs_command = true;
        } else if let Some(literal) = word.strip_prefix("<<") {
            let text = target.operand(literal, PIPE_SYNTAX)?;
            let data = target.context.external(text).map_err(|_| {
                with_reason(
                    "couldn't create input file for command",
                    &HostError::Posix("EILSEQ"),
                )
            })?;
            input = Some(Stream::Data(data));
        } else if let Some(spec) = word.strip_prefix('<') {
            input = Some(target.stream(spec, true, RedirectMode::Read)?);
        } else if let Some(spec) = word.strip_prefix('>') {
            let (spec, mode) = write_mode(spec);
            let (spec, both) = match spec.strip_prefix('&') {
                Some(spec) => (spec, true),
                None => (spec, false),
            };
            let stream = target.stream(spec, mode == RedirectMode::Write, mode)?;
            if both {
                error = ErrorStream::To(stream.clone());
            }
            output = Some(stream);
        } else if let Some(spec) = word.strip_prefix("2>") {
            let (spec, mode) = write_mode(spec);
            if mode == RedirectMode::Write && spec == "@1" {
                if !following.is_empty() {
                    return Err(CmdError::with_error_code(
                        format!("must specify \"{word}\" as last word in command"),
                        PIPE_SYNTAX,
                    ));
                }
                error = output.clone().map_or(ErrorStream::Output, ErrorStream::To);
            } else {
                let stream = target.stream(spec, mode == RedirectMode::Write, mode)?;
                error = ErrorStream::To(stream);
            }
        } else {
            kept.push(word);
            needs_command &= word.starts_with('2') && !operator_like_commands;
        }
    }
    if needs_command {
        return Err(misused_bar());
    }
    let (commands, programs) = commands(context, &kept)?;
    let pipeline = Pipeline {
        commands,
        input,
        output,
        error,
    };
    Ok((pipeline, programs))
}

/// The commands between the bars of `words`, and their program names.
fn commands(
    context: ExecContext<'_>,
    words: &[&str],
) -> Result<(Vec<PipelineCommand>, Vec<String>), CmdError> {
    let mut commands = Vec::new();
    let mut programs = Vec::new();
    for part in words.split_inclusive(|word| matches!(*word, "|" | "|&")) {
        let (command, joins_error) = match part {
            [command @ .., bar @ ("|" | "|&")] => (command, *bar == "|&"),
            command => (command, false),
        };
        let [program, arguments @ ..] = command else {
            return Err(misused_bar());
        };
        let program = native_name(program.as_bytes(), context.release, context.host.env())?;
        let program = String::from_utf8_lossy(&program).into_owned();
        commands.push(PipelineCommand {
            words: std::iter::once(program.as_str())
                .chain(arguments.iter().copied())
                .map(|word| context.external(word))
                .collect::<Result<_, _>>()?,
            joins_error,
        });
        programs.push(program);
    }
    Ok((commands, programs))
}

fn misused_bar() -> CmdError {
    CmdError::with_error_code("illegal use of | or |& in command", PIPE_SYNTAX)
}

/// What follows the first `>`, and whether a second one asks to append.
fn write_mode(spec: &str) -> (&str, RedirectMode) {
    match spec.strip_prefix('>') {
        Some(spec) => (spec, RedirectMode::Append),
        None => (spec, RedirectMode::Write),
    }
}

impl ExecContext<'_> {
    /// `text` in the system encoding, which 9.0 refuses to approximate. On
    /// Windows a program takes its words as characters.
    fn external(self, text: &str) -> Result<Vec<u8>, CmdError> {
        if cfg!(windows) {
            return Ok(text.as_bytes().to_vec());
        }
        let profile = if self.release >= TclVersion::V9_0 {
            EncodingProfile::Strict
        } else {
            EncodingProfile::Tcl8
        };
        let converted = convert_to(text, self.encoding, self.release, profile);
        match converted.failure {
            Some(failure) => Err(failure.error),
            None => Ok(converted.value),
        }
    }
}

/// A redirection's operand: the rest of its own word, or the next one.
struct Target<'a, 'w, 'c> {
    process: &'a dyn Process,
    context: ExecContext<'c>,
    channels: &'a mut dyn ChildChannels,
    word: &'w str,
    rest: &'a mut &'w [String],
}

impl<'w> Target<'_, 'w, '_> {
    fn operand(&mut self, spec: &'w str, code: &str) -> Result<&'w str, CmdError> {
        if !spec.is_empty() {
            return Ok(spec);
        }
        let Some((next, rest)) = self.rest.split_first() else {
            return Err(CmdError::with_error_code(
                format!("can't specify \"{}\" as last word in command", self.word),
                code,
            ));
        };
        *self.rest = rest;
        Ok(next)
    }

    /// `FileForRedirect`: a file, or with `@` where that is allowed a channel.
    fn stream(
        &mut self,
        spec: &'w str,
        takes_channel: bool,
        mode: RedirectMode,
    ) -> Result<Stream, CmdError> {
        let reads = mode == RedirectMode::Read;
        if takes_channel && let Some(name) = spec.strip_prefix('@') {
            let name = self.operand(name, SYNTAX)?;
            let direction = if reads {
                ChannelDirection::Input
            } else {
                ChannelDirection::Output
            };
            return self.channels.child_stream(name, direction);
        }
        let name = self.operand(spec, SYNTAX)?;
        let env = self.context.host.env();
        let path = translate(name.as_bytes(), self.context.release, env)?;
        self.process
            .open(&String::from_utf8_lossy(&path), mode)
            .map(|file| Stream::File(Rc::new(file)))
            .map_err(|error| {
                let verb = if reads { "read" } else { "write" };
                with_reason(&format!("couldn't {verb} file \"{name}\""), &error)
            })
    }
}
