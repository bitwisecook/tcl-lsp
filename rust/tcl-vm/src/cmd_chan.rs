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
//! `seek`, `tell`, `fconfigure`, channel-aware `puts`, and the `chan` ensemble.
//!
//! Channels back onto the real filesystem (the test host). Read channels
//! preload the file contents (test inputs are small); writable channels,
//! read-write ones included, hold an `std::fs::File`. The predefined `stdin`/`stdout`/`stderr` are not
//! stored in the channel table — each interpreter keeps the set it can name,
//! and they are handled by name: `stdout` follows the
//! VM's captured output, `stderr` the process stderr, and `stdin` reads what the
//! embedder gives ([`Vm::set_input`]).

mod ensemble;
mod pipe;

use std::cell::RefCell;
use std::fs::OpenOptions;
use std::io::{BufReader, Cursor, Seek as _, SeekFrom, Write as _};
use std::rc::Rc;

use tcl_cmd_core::CmdError;
use tcl_cmd_core::channel::input::{Extent, Input, InputState, InputValue, read_input};
use tcl_cmd_core::channel::source::{InputSource, Replay};
use tcl_cmd_core::channel::{
    ChannelConfig, ChannelDirection, ReadCount, SideClose, channel_input_error, channel_not_found,
    channel_output_error, close_side, config_list, config_value, encode_text_output, read_count,
    resolve_open_access_mode, set_config_value,
};
use tcl_cmd_core::platform::{
    ChildChannels, ExecContext, channel_not_opened, close_pipeline, open_pipeline, with_reason,
};
use tcl_dialect::TclVersion;
use tcl_host_native::{native_path, open_file};
use tcl_platform::{Host, Stream};
use tcl_runtime_api::Completion;

use crate::command::{completion_from_cmd_error, completion_from_tcl_error};
use crate::interp::{Vm, err, ok};
use crate::value::Value;
use pipe::Pipe;

/// The `stdin` channel, whose configuration is with the other standard ones.
#[derive(Default)]
pub(crate) struct StandardInput {
    source: Replay<InputSource>,
    input: InputState,
}

impl StandardInput {
    pub(crate) fn new(source: InputSource) -> Self {
        Self {
            source: Replay::new(source),
            input: InputState::default(),
        }
    }
}

/// The next line a script on `stdin` has, with its line end.
pub(crate) fn script_line(vm: &Vm) -> Option<String> {
    let line = match read_channel(vm, "stdin", Extent::Line) {
        Ok(Some(InputValue::Text(text))) => text.to_unicode().to_string(),
        Ok(Some(InputValue::Bytes(bytes))) => bytes.iter().copied().map(char::from).collect(),
        Ok(None) | Err(_) => return None,
    };
    Some(line + "\n")
}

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
    /// A command pipeline.
    Pipe {
        pipe: Pipe,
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
            Self::Pipe {
                pipe,
                input,
                config,
            } => {
                let output = pipe.output.as_mut()?.forget();
                Some(read_input(output, input, *config, extent))
            }
            Self::Write { .. } => None,
        }
    }

    const fn input_mut(&mut self) -> &mut InputState {
        match self {
            Self::Read { input, .. } | Self::Write { input, .. } | Self::Pipe { input, .. } => {
                input
            }
        }
    }

    fn config(&self) -> ChannelConfig {
        match self {
            Self::Read { config, .. } | Self::Write { config, .. } | Self::Pipe { config, .. } => {
                *config
            }
        }
    }

    fn set_config(&mut self, replacement: ChannelConfig) {
        match self {
            Self::Read { config, .. } | Self::Write { config, .. } | Self::Pipe { config, .. } => {
                *config = replacement;
            }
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
    ensemble::register(vm);
}

/// `open fileName ?access?` — supports the common access strings
/// (`r r+ w w+ a a+`). `|cmd` opens a command pipeline; serial ports are
/// unsupported.
fn cmd_open(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (name, mode) = match args {
        [n] => (n.to_str().to_string(), "r".to_string()),
        [n, m] => (n.to_str().to_string(), m.to_str().to_string()),
        // The permissions argument is accepted but ignored (umask applies).
        [n, m, _perm] => (n.to_str().to_string(), m.to_str().to_string()),
        _ => return err("wrong # args: should be \"open fileName ?access? ?permissions?\""),
    };
    let pipeline: Option<Vec<String>> = match name.strip_prefix('|') {
        Some(command) => match Value::string(command).as_list() {
            Ok(words) => Some(words.iter().map(|word| word.to_str().to_string()).collect()),
            Err(error) => return completion_from_tcl_error(error),
        },
        None => None,
    };
    let m = mode.trim();
    let version = vm.runtime_version();
    let access = match resolve_open_access_mode(version, m) {
        Ok(access) => access,
        Err(error) => return vm.cmd_error(error),
    };
    let config = ChannelConfig::for_open_access(version, vm.system_encoding(), access);
    if let Some(words) = pipeline {
        return open_pipe(vm, &words, config);
    }

    let host = vm.host_rc();
    let path = match tcl_cmd_core::path::file_to_open(name.as_bytes(), version, host.env()) {
        Ok(path) => String::from_utf8_lossy(&path).into_owned(),
        Err(error) => return vm.cmd_error(error),
    };
    if access.is_readable() && !access.is_writable() {
        match std::fs::read(native_path(&path)) {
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
        let opened = open_file(&opts, &path).and_then(|mut file| {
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

fn open_pipe(vm: &mut Vm, words: &[String], config: ChannelConfig) -> Completion<Value> {
    let host = vm.host_rc();
    let context = exec_context(vm, &*host);
    match open_pipeline(vm, context, words, config.direction) {
        Ok(channel) => {
            let id = vm.add_channel(Channel::Pipe {
                pipe: Pipe::new(channel),
                input: InputState::default(),
                config,
            });
            ok(Value::string(id))
        }
        Err(error) => vm.cmd_error(error),
    }
}

/// What the shared `exec` and `open` bodies need of this interpreter.
pub(crate) fn exec_context<'a>(vm: &Vm, host: &'a dyn Host) -> ExecContext<'a> {
    ExecContext {
        host,
        release: vm.runtime_version(),
        encoding: vm.system_encoding(),
    }
}

/// Open the file `file tempfile` made at `path`, storing the path in
/// `variable`. With no variable the script never learns the name, and the
/// file goes when the channel closes.
pub(crate) fn open_temporary(vm: &mut Vm, path: &str, variable: Option<&str>) -> Completion<Value> {
    let file = match open_file(OpenOptions::new().read(true).write(true), path) {
        Ok(file) => file,
        Err(e) => return err(format!("can't create temporary file: {}", io_reason(&e))),
    };
    if variable.is_none() {
        let _ = std::fs::remove_file(native_path(path));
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

fn couldnt_open(vm: &Vm, name: &str, error: &std::io::Error) -> Completion<Value> {
    completion_from_cmd_error(tcl_cmd_core::files::open_failure(
        name,
        &tcl_host_native::map_io(error),
        vm.runtime_version(),
    ))
}

fn io_reason(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "no such file or directory".to_string(),
        std::io::ErrorKind::PermissionDenied => "permission denied".to_string(),
        _ => e.to_string(),
    }
}

/// Whether no other interpreter shares `channel`: one hold is the table's, the
/// other the caller's.
fn is_sole(channel: &Rc<RefCell<Channel>>) -> bool {
    Rc::strong_count(channel) == 2
}

/// What closing `id` still has to write, when no other interpreter shares the channel.
fn last_output(vm: &Vm, id: &str) -> Option<Vec<u8>> {
    let channel = vm.channel(id)?;
    let ending = channel.borrow().config().closing_output();
    (is_sole(&channel) && !ending.is_empty()).then_some(ending)
}

/// End the pipeline of `id`, if it is one nobody else shares.
fn end_pipeline(vm: &Vm, id: &str) -> Result<(), CmdError> {
    let Some(channel) = vm.channel(id).filter(is_sole) else {
        return Ok(());
    };
    let finished = match &mut *channel.borrow_mut() {
        Channel::Pipe { pipe, .. } => pipe.finish(),
        _ => None,
    };
    match finished {
        None => Ok(()),
        Some(Ok(output)) => close_pipeline(&output, exec_context(vm, vm.host())),
        Some(Err(error)) => Err(error.into()),
    }
}

/// Close one side of the pipeline `id`, which stays open for `left`.
fn half_close(vm: &mut Vm, id: &str, left: ChannelDirection) -> Result<(), CmdError> {
    if left == ChannelDirection::Input
        && let Some(ending) = last_output(vm, id)
    {
        write_channel(vm, id, &ending)?;
    }
    if let Some(channel) = vm.channel(id)
        && let Channel::Pipe { pipe, config, .. } = &mut *channel.borrow_mut()
    {
        match left {
            ChannelDirection::Input => pipe.input = None,
            _ => pipe.output = None,
        }
        config.direction = left;
    }
    Ok(())
}

fn cmd_close(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (chan, side) = match args {
        [chan] => (chan, None),
        [chan, side] if vm.runtime_version() >= TclVersion::V8_6 => (chan, Some(side)),
        _ => return err("wrong # args: should be \"close channelId\""),
    };
    let id = chan.to_str();
    if let Some(side) = side {
        let Some(config) = channel_config(vm, &id) else {
            return completion_from_cmd_error(channel_not_found(&id));
        };
        let pipeline = vm
            .channel(&id)
            .is_some_and(|channel| matches!(*channel.borrow(), Channel::Pipe { .. }));
        match close_side(&side.to_str(), config.direction, pipeline) {
            Ok(SideClose::Channel) => {}
            Ok(SideClose::Leaves(left)) => {
                return match half_close(vm, &id, left) {
                    Ok(()) => ok(Value::empty()),
                    Err(error) => vm.cmd_error(error),
                };
            }
            Err(error) => return vm.cmd_error(error),
        }
    }
    if let Some(ending) = last_output(vm, &id)
        && let Err(error) = write_channel(vm, &id, &ending)
    {
        vm.remove_channel(&id);
        return vm.cmd_error(error);
    }
    let ended = end_pipeline(vm, &id);
    if vm.remove_channel(&id) {
        match ended {
            Ok(()) => ok(Value::empty()),
            Err(error) => vm.cmd_error(error),
        }
    } else {
        completion_from_cmd_error(channel_not_found(&id))
    }
}

/// C's refusal (no `-errorcode`) to write to a channel that has no write side.
fn not_writable(id: &str) -> CmdError {
    CmdError::new(format!("channel \"{id}\" wasn't opened for writing"))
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
    let read = if vm.std_channels.contains(id) {
        let config = channel_config(vm, id).filter(|_| id == "stdin");
        config.map(|config| {
            let StandardInput { source, input } = &mut *vm.standard_input.borrow_mut();
            read_input(source.forget(), input, config, extent)
        })
    } else {
        let Some(channel) = vm.channel(id) else {
            return Err(completion_from_cmd_error(channel_not_found(id)));
        };
        channel.borrow_mut().read(extent)
    };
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
    let line = match read_channel(vm, &id, Extent::Line) {
        Ok(line) => line,
        Err(completion) => return completion,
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
    let usage = "wrong # args: should be \"read channelId ?numChars?\"";
    if !matches!(args.len(), 1 | 2) {
        return err(usage);
    }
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
        _ => return err(usage),
    };
    // C finds a readable channel before reading the count.
    let readable = match vm.channel(&id).as_deref().map(RefCell::borrow).as_deref() {
        Some(Channel::Read { .. } | Channel::Write { readable: true, .. }) => true,
        Some(Channel::Pipe { config, .. }) => config.direction != ChannelDirection::Output,
        Some(Channel::Write { .. }) => false,
        None if vm.std_channels.contains(&id) => id == "stdin",
        None => return completion_from_cmd_error(channel_not_found(&id)),
    };
    if !readable {
        return not_readable(&id);
    }
    let count = match count.map(|word| read_count(&word.to_str(), vm.runtime_version())) {
        None => None,
        Some(Ok(ReadCount::Characters(count))) => Some(count),
        Some(Ok(ReadCount::NoNewline)) => {
            nonewline = true;
            None
        }
        Some(Err(error)) => return vm.cmd_error(error),
    };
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
    let children = |name: &str| {
        if vm.std_channels.contains(name) {
            return Some(Vec::new());
        }
        Some(match &*vm.channel(name)?.borrow() {
            Channel::Pipe { pipe, .. } => pipe.pids.clone(),
            _ => Vec::new(),
        })
    };
    match tcl_cmd_core::channel::process_id(vm.host(), &words, vm.runtime_version(), children) {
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
        return ok(Value::bool(
            &*id == "stdin" && vm.standard_input.borrow().input.eof,
        ));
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
    if let Some(config) = channel_config(vm, &id)
        && config.direction == ChannelDirection::Input
    {
        return err(format!("channel \"{id}\" wasn't opened for writing"));
    }
    if vm.std_channels.contains(&id) {
        return if &*id == "stdin" {
            completion_from_cmd_error(not_writable(&id))
        } else {
            ok(Value::empty())
        };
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
        Some(Channel::Pipe { pipe, .. }) if pipe.input.is_some() => ok(Value::empty()),
        Some(Channel::Read { .. } | Channel::Pipe { .. }) => {
            completion_from_cmd_error(not_writable(&id))
        }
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
        Some(Channel::Pipe { .. }) => ok(Value::int(-1)),
        None if vm.std_channels.contains(&id) => {
            let position = match &*id {
                "stdin" => vm.standard_input.borrow_mut().source.position().ok(),
                _ => None,
            };
            ok(Value::int(position.map_or(-1, |position| {
                i64::try_from(position).unwrap_or(i64::MAX)
            })))
        }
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
    let from = match origin {
        1 => SeekFrom::Current(offset),
        2 => SeekFrom::End(offset),
        _ => SeekFrom::Start(u64::try_from(offset).unwrap_or(0)),
    };
    if id == "stdin" {
        let mut stdin = vm.standard_input.borrow_mut();
        stdin.input = InputState::default();
        let moved = stdin.source.move_to(from);
        drop(stdin);
        if let Err(error) = moved {
            return vm.cmd_error(seek_error(&id, &error, vm.runtime_version()));
        }
    } else if let Some(channel) = vm.channel(&id) {
        let mut channel = channel.borrow_mut();
        let moved = match &mut *channel {
            Channel::Read { data, .. } => data.seek(from),
            Channel::Write { file, .. } => file.seek(from),
            Channel::Pipe { .. } => {
                return vm.cmd_error(CmdError::with_error_code(
                    format!("error during seek on \"{id}\": invalid argument"),
                    "POSIX EINVAL {invalid argument}",
                ));
            }
        };
        if let Err(e) = moved {
            return err(format!("error during seek on \"{id}\": {}", io_reason(&e)));
        }
        *channel.input_mut() = InputState::default();
    }
    ok(Value::empty())
}

fn seek_error(id: &str, error: &std::io::Error, version: TclVersion) -> CmdError {
    let text = format!("error during seek on \"{id}\"");
    let error = tcl_host_native::map_io(error);
    if version < TclVersion::V9_0 && error.errno() == Some("ESPIPE") {
        return CmdError::with_error_code(
            format!("{text}: invalid seek"),
            "POSIX ESPIPE {invalid seek}",
        );
    }
    with_reason(&text, &error)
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
        [] => ok(Value::string(config_list(version, config))),
        [opt] => {
            let option = match tcl_registry::commands::tcl::resolve_fconfigure_option(
                vm.dialect_profile(),
                &opt.to_str(),
            ) {
                Ok(option) => option,
                Err(error) => return vm.cmd_error(error),
            };
            ok(Value::string(config_value(option, config)))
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
                if configured.is_ok() {
                    if let Some(channel) = vm.channel(&id) {
                        let mut channel = channel.borrow_mut();
                        channel.input_mut().reconfigure(option, before, config);
                    } else if id == "stdin" {
                        let mut stdin = vm.standard_input.borrow_mut();
                        stdin.input.reconfigure(option, before, config);
                    }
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
        return Err(not_writable(id));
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
            Some(Channel::Pipe {
                pipe: Pipe {
                    input: Some(input), ..
                },
                ..
            }) => input
                .write_all(bytes)
                .map_err(|error| write_error(id, &error))?,
            Some(Channel::Read { .. } | Channel::Pipe { .. }) => {
                return Err(not_writable(id));
            }
            None => {
                return Err(channel_not_found(id));
            }
        },
    }
    Ok(())
}

impl ChildChannels for Vm {
    fn child_stream(
        &mut self,
        name: &str,
        direction: ChannelDirection,
    ) -> Result<Stream, CmdError> {
        let reads = direction == ChannelDirection::Input;
        if self.std_channels.contains(name) {
            return match (name, reads) {
                ("stdin", true) => Ok(Stream::Stdin),
                ("stdout", false) => Ok(Stream::Stdout),
                ("stderr", false) => Ok(Stream::Stderr),
                // C names its own standard channels `file0` to `file2`.
                ("stdin", false) => Err(channel_not_opened("file0", direction)),
                ("stdout", true) => Err(channel_not_opened("file1", direction)),
                _ => Err(channel_not_opened("file2", direction)),
            };
        }
        let channel = self.channel(name).ok_or_else(|| channel_not_found(name))?;
        let clone = |file: &std::fs::File| {
            file.try_clone()
                .map(|file| Stream::File(Rc::new(file)))
                .map_err(|error| CmdError::new(io_reason(&error)))
        };
        match &mut *channel.borrow_mut() {
            Channel::Read { data, config, .. } if reads => {
                Ok(Stream::Data(unread_by_buffer(data, config.buffer_size)))
            }
            Channel::Write { file, readable, .. } if !reads || *readable => clone(file),
            Channel::Pipe { pipe, .. } => match (&pipe.output, &pipe.input) {
                (Some(output), _) if reads => clone(output.source()),
                (_, Some(input)) if !reads => clone(input),
                _ => Err(channel_not_opened(name, direction)),
            },
            _ => Err(channel_not_opened(name, direction)),
        }
    }
}

/// Take what a child finds in the file behind a channel: everything the
/// channel's own reads have not taken into its buffer, which keeps the rest.
fn unread_by_buffer(data: &mut Cursor<Vec<u8>>, buffer_size: u64) -> Vec<u8> {
    let position = data.position();
    let buffered = position.next_multiple_of(buffer_size.max(1));
    let start = usize::try_from(buffered)
        .unwrap_or(usize::MAX)
        .min(data.get_ref().len());
    let unread = data.get_ref()[start..].to_vec();
    if buffered == position {
        data.set_position(position + unread.len() as u64);
    } else {
        data.get_mut().truncate(start);
    }
    unread
}

fn write_error(id: &str, error: &std::io::Error) -> CmdError {
    with_reason(
        &format!("error writing \"{id}\""),
        &tcl_host_native::map_io(error),
    )
}
