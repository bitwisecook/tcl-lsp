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

use tcl_cmd_core::channel::{ChannelDirection, buffered_input, negative_truncation};
use tcl_runtime_api::Completion;

use super::{Channel, channel_config, missing_channel, seek_offset_operand};
use crate::command::{BuiltinFn, completion_from_cmd_error, completion_from_tcl_error};
use crate::error::TclError;
use crate::expr::with_original_numeric_command;
use crate::interp::{Vm, ok};
use crate::value::Value;

/// The members in C's order. Those that need an event loop or stacked channels
/// report that they are missing.
const CHAN_MEMBERS: &[(&str, BuiltinFn)] = &[
    ("blocked", super::cmd_fblocked),
    ("close", super::cmd_close),
    ("configure", super::cmd_fconfigure),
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

const CHAN_SUBS: &[&str] = &[
    "blocked",
    "close",
    "configure",
    "copy",
    "create",
    "eof",
    "event",
    "flush",
    "gets",
    "isbinary",
    "names",
    "pending",
    "pipe",
    "pop",
    "postevent",
    "push",
    "puts",
    "read",
    "seek",
    "tell",
    "truncate",
];

fn implementation_namespace(vm: &Vm) -> Option<&'static str> {
    vm.actual_native_invocation_dialect()
        .ensemble_implementation_namespace(tcl_native_model::EnsembleImplementationFamily::Chan)
}

pub(super) fn register(vm: &mut Vm) {
    let Some(namespace) = implementation_namespace(vm) else {
        return;
    };
    let members = crate::environment::release_subcommands(
        vm.actual_native_execution_profile().name,
        "chan",
        CHAN_SUBS,
    );
    vm.register_stock_namespace_ensemble("chan", namespace, CHAN_MEMBERS, members);
}

pub(crate) fn refresh_profile(vm: &mut Vm) {
    let present = vm.stock_native_identity("chan").as_deref() == Some("chan");
    if present {
        for &(member, _) in CHAN_MEMBERS {
            let target = tcl_syntax::naming::rooted_member_key("::tcl::chan", member);
            let key = tcl_syntax::naming::unroot_rooted_key(&target).unwrap_or(&target);
            if vm.stock_native_identity(&target).as_deref() == Some(key) {
                vm.remove_registered_command(key);
            }
        }
    }
    if implementation_namespace(vm).is_some() {
        register(vm);
    } else if present {
        vm.remove_registered_command("chan");
        vm.retire_unused_stock_ensemble_namespace("chan");
    }
}

fn unsupported(vm: &mut Vm, member: &str) -> Completion<Value> {
    vm.cmd_error(tcl_cmd_core::CmdError::new(format!(
        "chan {member} is not supported by this runtime"
    )))
}

fn usage(vm: &mut Vm, operands: &str) -> Completion<Value> {
    crate::command::native_wrong_args(vm, &format!("chan {operands}"))
}

/// `chan isbinary channel`
fn cmd_isbinary(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [channel] = args else {
        return usage(vm, "isbinary channel");
    };
    let id = channel.to_str();
    match channel_config(vm, &id) {
        Some(config) => ok(Value::bool(config.is_binary())),
        None => missing_channel(vm, &id),
    }
}

/// `chan names ?pattern?`
fn cmd_names(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.len() > 1 {
        return usage(vm, "names ?pattern?");
    }
    crate::cmd_file::file_channels(vm, args)
}

/// `chan pending mode channel`
fn cmd_pending(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [mode, channel] = args else {
        return usage(vm, "pending mode channel");
    };
    let modes =
        tcl_native_model::native_index_lookup::NativeStaticIndexTable::supported_backend(&[
            "input", "output",
        ]);
    let input = match vm.native_index_operand_checked(mode, &modes, false, "mode") {
        Ok(index) => index == 0,
        Err(error) => return completion_from_cmd_error(vm, error),
    };
    let id = channel.to_str();
    let Some(config) = channel_config(vm, &id) else {
        return missing_channel(vm, &id);
    };
    let absent = if input {
        ChannelDirection::Output
    } else {
        ChannelDirection::Input
    };
    if config.direction == absent {
        return ok(Value::int(-1));
    }
    let pending = match vm.channel_mut(&id) {
        Some(Channel::Read { data, pos, .. }) => buffered_input(*pos as u64, data.len() as u64),
        _ => 0,
    };
    ok(Value::int(i64::try_from(pending).unwrap_or(i64::MAX)))
}

/// `chan truncate channel ?length?`
fn cmd_truncate(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (channel, length) = match args {
        [channel] => (channel, None),
        [channel, length] => (channel, Some(length)),
        _ => return usage(vm, "truncate channel ?length?"),
    };
    let id = channel.to_str();
    if channel_config(vm, &id).is_none() {
        return missing_channel(vm, &id);
    }
    let length = match length {
        None => None,
        Some(length) => {
            let read =
                with_original_numeric_command(vm, TclError::from_execution_failure, |vm, own| {
                    seek_offset_operand(vm, length, own)
                });
            match read.map(u64::try_from) {
                Ok(Ok(length)) => Some(length),
                Ok(Err(_)) => return vm.cmd_error(negative_truncation()),
                Err(error) => return completion_from_tcl_error(vm, error),
            }
        }
    };
    let truncated = match vm.channel_mut(&id) {
        Some(Channel::Write { file, config, .. })
            if config.direction != ChannelDirection::Input =>
        {
            length
                .map_or_else(|| file.stream_position(), Ok)
                .and_then(|length| file.set_len(length))
        }
        _ => Err(std::io::ErrorKind::InvalidInput.into()),
    };
    match truncated {
        Ok(()) => ok(Value::empty()),
        Err(error) => super::os_error(
            &format!("error during truncate on \"{id}\""),
            &error,
            vm.runtime_version(),
        ),
    }
}
