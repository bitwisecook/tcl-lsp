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

//! I/O channel commands: `open`, `close`, `gets`, `read`, `eof`, `flush`,
//! `seek`, `tell`, `fconfigure`, and channel-aware `puts`.
//!
//! Channels back onto the real filesystem (the test host). Read channels
//! preload the file contents (test inputs are small); writable channels,
//! read-write ones included, hold an `std::fs::File`. The predefined `stdin`/`stdout`/`stderr` are not
//! stored in the channel table — each interpreter keeps the set it can name,
//! and they are handled by name: `stdout` follows the
//! VM's captured output, `stderr` the process stderr, and `stdin` is always at
//! end-of-file (non-interactive).

use std::cell::RefCell;
use std::fs::OpenOptions;
use std::io::{BufReader, Cursor, Seek as _, SeekFrom, Write as _};
use std::rc::Rc;

use tcl_cmd_core::CmdError;
use tcl_cmd_core::channel::input::{Extent, Input, InputState, InputValue, read_input};
use tcl_cmd_core::channel::{
    ChannelConfig, channel_input_error, channel_not_found, channel_output_error, config_list,
    config_value, encode_text_output, resolve_open_access_mode, set_config_value,
};
use tcl_runtime_api::Completion;

use crate::command::{completion_from_cmd_error, completion_from_tcl_error, err_with_code};
use crate::interp::{Vm, err, ok};
use crate::value::Value;

/// An open file channel.
pub(crate) enum Channel {
    /// A readable channel: whole-file contents with a byte cursor.
    Read {
        data: Cursor<Vec<u8>>,
        input: InputState,
        config: ChannelConfig,
    },
    /// A writable channel over the file itself; `readable` for the read-write
    /// modes (`r+`, `w+`, `a+`, `RDWR`), whose reads and writes share the
    /// file offset.
    Write {
        file: std::fs::File,
        readable: bool,
        input: InputState,
        config: ChannelConfig,
    },
}

impl Channel {
    /// Read `extent`, or `None` when the channel is not open for reading.
    fn read(&mut self, extent: Extent) -> Option<std::io::Result<Input>> {
        match self {
            Self::Read {
                data,
                input,
                config,
            } => Some(read_input(data, input, *config, extent)),
            Self::Write {
                file,
                readable: true,
                input,
                config,
            } => {
                let mut reader = BufReader::new(file);
                let result = read_input(&mut reader, input, *config, extent);
                // Leave the shared file offset where the read ended.
                Some(result.and_then(|value| {
                    let end = reader.stream_position()?;
                    reader.seek(SeekFrom::Start(end)).map(|_| value)
                }))
            }
            Self::Write { .. } => None,
        }
    }

    const fn input_mut(&mut self) -> &mut InputState {
        match self {
            Self::Read { input, .. } | Self::Write { input, .. } => input,
        }
    }

    fn config(&self) -> ChannelConfig {
        match self {
            Self::Read { config, .. } | Self::Write { config, .. } => *config,
        }
    }

    fn set_config(&mut self, replacement: ChannelConfig) {
        match self {
            Self::Read { config, .. } | Self::Write { config, .. } => *config = replacement,
        }
    }
}

pub(crate) fn register(vm: &mut Vm) {
    vm.register("open", cmd_open);
    vm.register("pid", cmd_pid);
    vm.register("close", cmd_close);
    vm.register("gets", cmd_gets);
    vm.register("read", cmd_read);
    vm.register("eof", cmd_eof);
    vm.register("flush", cmd_flush);
    vm.register("seek", cmd_seek);
    vm.register("tell", cmd_tell);
    vm.register("fconfigure", cmd_fconfigure);
    vm.register("fblocked", cmd_fblocked);
}

/// `open fileName ?access?` — supports the common access strings
/// (`r r+ w w+ a a+`). Pipes (`|cmd`) and serial ports are unsupported.
fn cmd_open(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (name, mode) = match args {
        [n] => (n.to_str().to_string(), "r".to_string()),
        [n, m] => (n.to_str().to_string(), m.to_str().to_string()),
        // The permissions argument is accepted but ignored (umask applies).
        [n, m, _perm] => (n.to_str().to_string(), m.to_str().to_string()),
        _ => return err("wrong # args: should be \"open fileName ?access? ?permissions?\""),
    };
    if name.starts_with('|') {
        return err("command pipelines are not supported");
    }
    let m = mode.trim();
    let version = vm.runtime_version();
    let access = match resolve_open_access_mode(version, m) {
        Ok(access) => access,
        Err(error) => return vm.cmd_error(error),
    };
    let config = ChannelConfig::for_open_access(version, vm.system_encoding(), access);

    if access.is_readable() && !access.is_writable() {
        match std::fs::read(&name) {
            Ok(data) => {
                let id = vm.add_channel(Channel::Read {
                    data: Cursor::new(data),
                    input: InputState::default(),
                    config,
                });
                ok(Value::string(id))
            }
            Err(e) => couldnt_open(vm, &name, &e),
        }
    } else {
        let mut opts = OpenOptions::new();
        opts.read(access.is_readable())
            .write(access.is_writable())
            .append(access.appends())
            .truncate(access.truncates())
            .create(access.creates())
            .create_new(access.creates() && access.is_exclusive());
        // `Tcl_FSOpenFileChannel` starts an appending channel at the end.
        let opened = opts.open(&name).and_then(|mut file| {
            if access.appends() {
                file.seek(SeekFrom::End(0))?;
            }
            Ok(file)
        });
        match opened {
            Ok(file) => {
                let id = vm.add_channel(Channel::Write {
                    file,
                    readable: access.is_readable(),
                    input: InputState::default(),
                    config,
                });
                ok(Value::string(id))
            }
            Err(e) => couldnt_open(vm, &name, &e),
        }
    }
}

/// Open the file `file tempfile` made at `path`, storing the path in
/// `variable`. With no variable the script never learns the name, and the
/// file goes when the channel closes.
pub(crate) fn open_temporary(vm: &mut Vm, path: &str, variable: Option<&str>) -> Completion<Value> {
    let file = match OpenOptions::new().read(true).write(true).open(path) {
        Ok(file) => file,
        Err(e) => return err(format!("can't create temporary file: {}", io_reason(&e))),
    };
    if variable.is_none() {
        let _ = std::fs::remove_file(path);
    }
    let version = vm.runtime_version();
    let access = resolve_open_access_mode(version, "w+").expect("a mode of every release");
    let id = vm.add_channel(Channel::Write {
        file,
        readable: true,
        input: InputState::default(),
        config: ChannelConfig::for_open_access(version, vm.system_encoding(), access),
    });
    if let Some(variable) = variable
        && let Err(error) = vm.store_var_result(variable, Value::string(path))
    {
        vm.remove_channel(&id);
        return error;
    }
    ok(Value::string(id))
}

/// `couldn't open "name": reason`, with the POSIX error code the failure names.
fn couldnt_open(vm: &Vm, name: &str, error: &std::io::Error) -> Completion<Value> {
    use std::io::ErrorKind;
    let since_9 = vm.runtime_version() >= tcl_dialect::TclVersion::V9_0;
    let (errno, reason) = match error.kind() {
        ErrorKind::NotFound => ("ENOENT", "no such file or directory"),
        ErrorKind::PermissionDenied => ("EACCES", "permission denied"),
        ErrorKind::NotADirectory => ("ENOTDIR", "not a directory"),
        ErrorKind::IsADirectory if since_9 => ("EISDIR", "is a directory"),
        ErrorKind::IsADirectory => ("EISDIR", "illegal operation on a directory"),
        ErrorKind::AlreadyExists if since_9 => ("EEXIST", "file exists"),
        ErrorKind::AlreadyExists => ("EEXIST", "file already exists"),
        _ => {
            return err(format!("couldn't open \"{name}\": {}", io_reason(error)));
        }
    };
    err_with_code(
        format!("couldn't open \"{name}\": {reason}"),
        &tcl_syntax::list::join_list(["POSIX", errno, reason]),
    )
}

fn io_reason(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "no such file or directory".to_string(),
        std::io::ErrorKind::PermissionDenied => "permission denied".to_string(),
        _ => e.to_string(),
    }
}

/// What closing `id` still has to write: the closing sequence of its encoding,
/// when no other interpreter shares the channel.
fn last_output(vm: &Vm, id: &str) -> Option<Vec<u8>> {
    let channel = vm.channel(id)?;
    // One hold is the table's, the other this one.
    let sole = Rc::strong_count(&channel) == 2;
    let ending = channel.borrow().config().finish_output();
    (sole && !ending.is_empty()).then_some(ending)
}

fn cmd_close(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [chan] = args else {
        return err("wrong # args: should be \"close channelId\"");
    };
    let id = chan.to_str();
    if let Some(ending) = last_output(vm, &id)
        && let Err(error) = write_channel(vm, &id, &ending)
    {
        vm.remove_channel(&id);
        return vm.cmd_error(error);
    }
    if vm.remove_channel(&id) {
        ok(Value::empty())
    } else {
        completion_from_cmd_error(channel_not_found(&id))
    }
}

/// `channel "…" wasn't opened for reading` — C's refusal (no `-errorcode`).
fn not_readable(id: &str) -> Completion<Value> {
    err(format!("channel \"{id}\" wasn't opened for reading"))
}

/// Read `extent` from the open channel `id`; `None` at the end of the file.
fn read_channel(
    vm: &Vm,
    id: &str,
    extent: Extent,
) -> Result<Option<InputValue>, Completion<Value>> {
    let Some(channel) = vm.channel(id) else {
        return Err(completion_from_cmd_error(channel_not_found(id)));
    };
    let read = channel.borrow_mut().read(extent);
    match read {
        None => Err(not_readable(id)),
        Some(Ok(Input::Value(value))) => Ok(Some(value)),
        Some(Ok(Input::End)) => Ok(None),
        Some(Ok(Input::Invalid)) => Err(completion_from_cmd_error(channel_input_error(id))),
        Some(Err(error)) => Err(err(format!(
            "error reading \"{id}\": {}",
            io_reason(&error)
        ))),
    }
}

fn input_value(input: InputValue) -> Value {
    match input {
        InputValue::Bytes(bytes) => Value::byte_array(&bytes),
        InputValue::Text(text) => Value::text(text),
    }
}

/// `gets channelId ?varName?` — read one line (without the trailing newline).
/// With `varName`, store the line and return its length (`-1` at end-of-file);
/// without, return the line.
fn cmd_gets(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (id, var) = match args {
        [c] => (c.to_str().to_string(), None),
        [c, v] => (c.to_str().to_string(), Some(v.to_str().to_string())),
        _ => return err("wrong # args: should be \"gets channelId ?varName?\""),
    };
    if id != "stdin" && vm.std_channels.contains(&id) {
        return not_readable(&id);
    }
    // stdin is non-interactive: immediate EOF.
    let line = if vm.std_channels.contains(&id) {
        None
    } else {
        match read_channel(vm, &id, Extent::Line) {
            Ok(line) => line,
            Err(completion) => return completion,
        }
    };
    let length = line.as_ref().map_or(-1, |line| {
        i64::try_from(line.char_len(vm.runtime_version())).unwrap_or(i64::MAX)
    });
    let line = line.map_or_else(Value::empty, input_value);
    match var {
        None => ok(line),
        Some(name) => match vm.set_var(&name, line) {
            Ok(()) => ok(Value::int(length)),
            Err(completion) => completion,
        },
    }
}

/// `read ?-nonewline? channelId` (or `read channelId ?numChars?`) — read the
/// remaining contents (or `numChars` characters).
fn cmd_read(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let mut nonewline = false;
    let mut rest = args;
    if let Some(first) = rest.first()
        && &*first.to_str() == "-nonewline"
    {
        nonewline = true;
        rest = &rest[1..];
    }
    let (id, count) = match rest {
        [c] => (c.to_str().to_string(), None),
        [c, n] => (c.to_str().to_string(), Some(n)),
        _ => return err("wrong # args: should be \"read channelId ?numChars?\""),
    };
    // C finds a readable channel before reading the count.
    let readable = match vm.channel(&id).as_deref().map(RefCell::borrow).as_deref() {
        Some(Channel::Read { .. } | Channel::Write { readable: true, .. }) => true,
        Some(Channel::Write { .. }) => false,
        None if vm.std_channels.contains(&id) => id == "stdin",
        None => return completion_from_cmd_error(channel_not_found(&id)),
    };
    if !readable {
        return not_readable(&id);
    }
    let count = match count {
        None => None,
        Some(n) => match n.as_int().ok().and_then(|n| usize::try_from(n).ok()) {
            Some(n) => Some(n),
            None => {
                return err_with_code(
                    format!("expected non-negative integer but got \"{}\"", n.to_str()),
                    "TCL VALUE NUMBER",
                );
            }
        },
    };
    if vm.std_channels.contains(&id) {
        return ok(Value::empty());
    }
    let extent = count.map_or(Extent::All, Extent::Characters);
    let mut value = match read_channel(vm, &id, extent) {
        Ok(value) => value.unwrap_or_else(|| InputValue::Bytes(Vec::new())),
        Err(completion) => return completion,
    };
    if nonewline {
        value.drop_newline();
    }
    ok(input_value(value))
}

fn cmd_pid(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let words: Vec<_> = args.iter().map(Value::to_str).collect();
    let known = |name: &str| vm.std_channels.contains(name) || vm.channel(name).is_some();
    match tcl_cmd_core::channel::process_id(vm.host(), &words, vm.runtime_version(), known) {
        Ok(id) => ok(Value::string(id)),
        Err(error) => vm.cmd_error(error),
    }
}

fn cmd_eof(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [chan] = args else {
        return err("wrong # args: should be \"eof channelId\"");
    };
    let id = chan.to_str();
    if vm.std_channels.contains(&id) {
        return ok(Value::bool(&*id == "stdin"));
    }
    match vm.channel(&id) {
        Some(channel) => ok(Value::bool(channel.borrow_mut().input_mut().eof)),
        None => completion_from_cmd_error(channel_not_found(&id)),
    }
}

fn cmd_flush(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [chan] = args else {
        return err("wrong # args: should be \"flush channelId\"");
    };
    let id = chan.to_str();
    if vm.std_channels.contains(&id) {
        return ok(Value::empty());
    }
    match vm
        .channel(&id)
        .as_deref()
        .map(RefCell::borrow_mut)
        .as_deref_mut()
    {
        Some(Channel::Write { file, .. }) => {
            let _ = file.flush();
            ok(Value::empty())
        }
        Some(Channel::Read { .. }) => ok(Value::empty()),
        None => completion_from_cmd_error(channel_not_found(&id)),
    }
}

fn cmd_fblocked(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [chan] = args else {
        return err("wrong # args: should be \"fblocked channelId\"");
    };
    let id = chan.to_str();
    if channel_config(vm, &id).is_none() {
        return completion_from_cmd_error(channel_not_found(&id));
    }
    ok(Value::int(0))
}

fn cmd_tell(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [chan] = args else {
        return err("wrong # args: should be \"tell channelId\"");
    };
    let id = chan.to_str();
    match vm
        .channel(&id)
        .as_deref()
        .map(RefCell::borrow_mut)
        .as_deref_mut()
    {
        Some(Channel::Read { data, .. }) => ok(Value::int(
            i64::try_from(data.position()).unwrap_or(i64::MAX),
        )),
        Some(Channel::Write { file, .. }) => ok(Value::int(
            file.stream_position()
                .map_or(-1, |pos| i64::try_from(pos).unwrap_or(i64::MAX)),
        )),
        None if vm.std_channels.contains(&id) => ok(Value::int(-1)),
        None => completion_from_cmd_error(channel_not_found(&id)),
    }
}

/// `seek`'s origin word, in C table order (`originOptions[]`, `tclIOCmd.c`):
/// `Tcl_GetIndexFromObj(…, "origin", 0)`, so `s`/`c`/`e` abbreviate and the
/// empty word — a prefix of all three — is `ambiguous origin ""`.
const SEEK_ORIGINS: tcl_cmd_core::prefix::OptionTable<'static> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("origin", &["start", "current", "end"]);

fn cmd_seek(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (id, offset, origin) = match args {
        [c, o] => (c.to_str().to_string(), o, None),
        [c, o, w] => (c.to_str().to_string(), o, Some(w)),
        _ => return err("wrong # args: should be \"seek channelId offset ?origin?\""),
    };
    // C finds the channel, then reads the offset wide, then the origin.
    if vm.channel(&id).is_none() && !vm.std_channels.contains(&id) {
        return completion_from_cmd_error(channel_not_found(&id));
    }
    let offset = match offset.as_int() {
        Ok(offset) => offset,
        Err(error) => return completion_from_tcl_error(error),
    };
    let origin = match origin.map(|w| SEEK_ORIGINS.index_of_str(&w.to_str())) {
        None => 0,
        Some(Ok(index)) => index,
        Some(Err(error)) => return vm.cmd_error(error),
    };
    if let Some(channel) = vm.channel(&id) {
        let mut channel = channel.borrow_mut();
        let from = match origin {
            1 => SeekFrom::Current(offset),
            2 => SeekFrom::End(offset),
            _ => SeekFrom::Start(u64::try_from(offset).unwrap_or(0)),
        };
        let moved = match &mut *channel {
            Channel::Read { data, .. } => data.seek(from),
            Channel::Write { file, .. } => file.seek(from),
        };
        if let Err(e) = moved {
            return err(format!("error during seek on \"{id}\": {}", io_reason(&e)));
        }
        *channel.input_mut() = InputState::default();
    }
    ok(Value::empty())
}

/// `fconfigure channelId ?option ?value?? ...` — retain the options that
/// affect byte output; conventional non-output options remain accepted.
fn cmd_fconfigure(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((chan, rest)) = args.split_first() else {
        return err("wrong # args: should be \"fconfigure channelId ?-option value ...?\"");
    };
    let id = chan.to_str().to_string();
    let Some(mut config) = channel_config(vm, &id) else {
        return completion_from_cmd_error(channel_not_found(&id));
    };
    let version = vm.runtime_version();
    match rest {
        [] => ok(Value::string(config_list(version, &id, config))),
        [opt] => {
            let option = match tcl_registry::commands::tcl::resolve_fconfigure_option(
                vm.dialect_profile(),
                &opt.to_str(),
            ) {
                Ok(option) => option,
                Err(error) => return vm.cmd_error(error),
            };
            ok(Value::string(config_value(option, &id, config)))
        }
        values if values.len() % 2 == 0 => {
            for pair in values.as_chunks::<2>().0 {
                let option = match tcl_registry::commands::tcl::resolve_fconfigure_option(
                    vm.dialect_profile(),
                    &pair[0].to_str(),
                ) {
                    Ok(option) => option,
                    Err(error) => return vm.cmd_error(error),
                };
                let before = config;
                let configured = set_config_value(version, &mut config, option, &pair[1].to_str());
                let ending = before.superseded_by(config);
                if !ending.is_empty()
                    && let Err(error) = write_channel(vm, &id, &ending)
                {
                    return vm.cmd_error(error);
                }
                if config.encoding != before.encoding
                    && let Some(channel) = vm.channel(&id)
                {
                    channel.borrow_mut().input_mut().change_encoding();
                }
                // Tcl preserves any direction changed before a later
                // direction of the same translation value reports an error.
                set_channel_config(vm, &id, config);
                if let Err(error) = configured {
                    return vm.cmd_error(error);
                }
            }
            ok(Value::empty())
        }
        _ => err("wrong # args: should be \"fconfigure channelId ?-option value ...?\""),
    }
}

fn channel_config(vm: &Vm, id: &str) -> Option<ChannelConfig> {
    if vm.std_channels.contains(id) {
        vm.standard_channels.borrow().get(id)
    } else {
        vm.channel(id).map(|channel| channel.borrow().config())
    }
}

fn set_channel_config(vm: &mut Vm, id: &str, config: ChannelConfig) {
    if vm.std_channels.contains(id) {
        let _ = vm.standard_channels.borrow_mut().set(id, config);
    } else if let Some(channel) = vm.channel(id) {
        channel.borrow_mut().set_config(config);
    }
}

/// Write `text` (optionally with a trailing newline) to channel `id`. Used by
/// `puts`. Standard channels follow the VM's output / process stderr.
pub(crate) fn chan_puts(
    vm: &mut Vm,
    id: &str,
    text: &tcl_syntax::text::TclText,
    newline: bool,
) -> Result<(), CmdError> {
    let Some(mut config) = channel_config(vm, id) else {
        return Err(channel_not_found(id));
    };
    if id == "stdin" {
        return Err(CmdError::new("channel \"stdin\" wasn't opened for writing"));
    }
    let before = config.output;
    let encoded = encode_text_output(text, newline, &mut config);
    if config.output != before {
        set_channel_config(vm, id, config);
    }
    write_channel(vm, id, &encoded.bytes)?;
    if let Some(error) = encoded.error {
        return Err(channel_output_error(id, error));
    }
    Ok(())
}

/// Write encoded `bytes` to channel `id`.
fn write_channel(vm: &mut Vm, id: &str, bytes: &[u8]) -> Result<(), CmdError> {
    match id {
        "stdout" => vm
            .write_output_bytes(bytes)
            .map_err(|error| write_error(id, &error))?,
        "stderr" => {
            vm.host().stdio().write_stderr(bytes);
            vm.host().stdio().flush_stderr();
        }
        _ => match vm
            .channel(id)
            .as_deref()
            .map(RefCell::borrow_mut)
            .as_deref_mut()
        {
            Some(Channel::Write { file, .. }) => file
                .write_all(bytes)
                .map_err(|error| write_error(id, &error))?,
            Some(Channel::Read { .. }) => {
                return Err(CmdError::new(format!(
                    "channel \"{id}\" wasn't opened for writing"
                )));
            }
            None => {
                return Err(channel_not_found(id));
            }
        },
    }
    Ok(())
}

fn write_error(id: &str, error: &std::io::Error) -> CmdError {
    CmdError::new(format!("error writing \"{id}\": {error}"))
}
