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

//! The `chan` ensemble over the channel commands, and the members that have no
//! command of their own.

use std::io::Seek as _;

use tcl_cmd_core::CmdError;
use tcl_cmd_core::channel::{
    ChannelDirection, buffered_input, channel_not_found, pending_mode, truncation_error,
    truncation_length,
};
use tcl_platform::HostError;
use tcl_runtime_api::Completion;

use super::{Channel, channel_config};
use crate::command::{BuiltinFn, completion_from_cmd_error, completion_from_tcl_error};
use crate::interp::{Vm, err, ok};
use crate::value::Value;

const MEMBERS: &[(&str, BuiltinFn)] = &[
    ("blocked", super::cmd_fblocked),
    ("close", super::cmd_close),
    ("copy", |vm, _| unsupported(vm, "copy")),
    ("create", |vm, _| unsupported(vm, "create")),
    ("eof", super::cmd_eof),
    ("event", |vm, _| unsupported(vm, "event")),
    ("flush", super::cmd_flush),
    ("gets", super::cmd_gets),
    ("isbinary", cmd_isbinary),
    ("names", cmd_names),
    ("pending", cmd_pending),
    ("pipe", |vm, _| unsupported(vm, "pipe")),
    ("pop", |vm, _| unsupported(vm, "pop")),
    ("postevent", |vm, _| unsupported(vm, "postevent")),
    ("push", |vm, _| unsupported(vm, "push")),
    ("puts", crate::command::cmd_puts),
    ("read", super::cmd_read),
    ("seek", super::cmd_seek),
    ("tell", super::cmd_tell),
    ("truncate", cmd_truncate),
];

pub(super) fn register(vm: &mut Vm) {
    vm.register("chan", cmd_chan);
    for &(member, run) in MEMBERS {
        vm.register(&format!("::tcl::chan::{member}"), run);
    }
}

/// `chan subcommand ?arg ...?` runs the commands of the release's own map.
fn cmd_chan(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let name = vm.invoked_name().unwrap_or("chan").to_owned();
    match crate::cmd_ensemble::shipped_token(vm, "chan", "chan") {
        Some(token) => vm.dispatch_ensemble(&name, &token, args, Vec::new()),
        None => err(format!("invalid command name \"{name}\"")),
    }
}

fn unsupported(vm: &Vm, member: &str) -> Completion<Value> {
    vm.cmd_error(CmdError::new(format!(
        "chan {member} is not supported by this runtime"
    )))
}

fn cmd_isbinary(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [channel] = args else {
        return err("wrong # args: should be \"chan isbinary channel\"");
    };
    let id = channel.to_str();
    channel_config(vm, &id).map_or_else(
        || completion_from_cmd_error(channel_not_found(&id)),
        |config| ok(Value::bool(config.is_binary())),
    )
}

fn cmd_names(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    match args {
        [] => ok(vm.channel_names(None)),
        [pattern] => ok(vm.channel_names(Some(&pattern.to_str()))),
        _ => err("wrong # args: should be \"chan names ?pattern?\""),
    }
}

/// `chan pending mode channel`. Output is written at once, so none waits.
fn cmd_pending(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [mode, channel] = args else {
        return err("wrong # args: should be \"chan pending mode channelId\"");
    };
    let mode = match pending_mode(&mode.to_str()) {
        Ok(mode) => mode,
        Err(error) => return vm.cmd_error(error),
    };
    let id = channel.to_str();
    let Some(config) = channel_config(vm, &id) else {
        return completion_from_cmd_error(channel_not_found(&id));
    };
    if config.direction != mode && config.direction != ChannelDirection::Bidirectional {
        return ok(Value::int(-1));
    }
    let pending = match vm.channel(&id) {
        Some(channel) if mode == ChannelDirection::Input => channel.borrow_mut().pending(),
        None if &*id == "stdin" => vm.standard_input.borrow().source.waiting() as u64,
        _ => 0,
    };
    ok(Value::int(i64::try_from(pending).unwrap_or(i64::MAX)))
}

/// `chan truncate channel ?length?`
fn cmd_truncate(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (channel, length) = match args {
        [channel] => (channel, None),
        [channel, length] => (channel, Some(length)),
        _ => return err("wrong # args: should be \"chan truncate channelId ?length?\""),
    };
    let id = channel.to_str();
    if channel_config(vm, &id).is_none() {
        return completion_from_cmd_error(channel_not_found(&id));
    }
    let length = match length.map(Value::as_int) {
        None => None,
        Some(Err(error)) => return completion_from_tcl_error(error),
        Some(Ok(length)) => match truncation_length(length) {
            Ok(length) => Some(length),
            Err(error) => return vm.cmd_error(error),
        },
    };
    let truncated = vm
        .channel(&id)
        .map_or(Err(HostError::Posix("EINVAL")), |channel| {
            channel.borrow_mut().truncate(length)
        });
    match truncated {
        Ok(()) => ok(Value::empty()),
        Err(error) => vm.cmd_error(truncation_error(&id, &error, vm.runtime_version())),
    }
}

impl Channel {
    /// The bytes C's buffer would hold.
    fn pending(&mut self) -> u64 {
        if !self.input_mut().filled {
            return 0;
        }
        match self {
            Self::Pipe { pipe, .. } => pipe
                .output
                .as_ref()
                .map_or(0, |output| output.waiting() as u64),
            Self::Read { data, .. } => {
                let total = u64::try_from(data.get_ref().len()).unwrap_or(u64::MAX);
                buffered_input(data.position(), total)
            }
            Self::Write { file, .. } => match (file.stream_position(), file.metadata()) {
                (Ok(position), Ok(metadata)) => buffered_input(position, metadata.len()),
                _ => 0,
            },
        }
    }

    /// Cut the file at `length`, or where the channel stands.
    fn truncate(&mut self, length: Option<u64>) -> Result<(), HostError> {
        let Self::Write { file, .. } = self else {
            return Err(HostError::Posix("EINVAL"));
        };
        length
            .map_or_else(|| file.stream_position(), Ok)
            .and_then(|length| file.set_len(length))
            .map_err(|error| HostError::Io(error.to_string()))
    }
}
