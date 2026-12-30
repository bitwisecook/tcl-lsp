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
//! read-write ones included, hold an `std::fs::File`. A read-only command
//! pipeline (`open |cmd`) runs its command to completion and reads back its
//! output. The predefined `stdin`/`stdout`/`stderr` are not stored in the
//! channel table — they are handled by name: `stdout` follows the VM's
//! captured output, `stderr` the process stderr, and `stdin` reads the host's
//! standard input, blocking until a line or the end of input arrives.

mod ensemble;

use std::fs::OpenOptions;
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};

use tcl_cmd_core::CmdError;
use tcl_cmd_core::channel::{
    ChannelConfig, ChannelDirection, ChannelEncoding, ConfigOption, InputState,
    channel_output_error, config_list, config_value, decode_input, encode_output,
    half_close_refusal, is_standard_channel, missing_channel_error, read_characters, read_line,
    resolve_open_access_mode, set_config_value,
};
use tcl_runtime_api::Completion;

use crate::command::err_with_code;
use crate::error::TclError;
use crate::expr::{
    OriginalNumericCommandContext, original_numeric_command_ops, with_original_numeric_command,
};
use crate::interp::{Vm, err, ok};
use crate::value::Value;
use tcl_native_model::native_numeric_error::{
    NativeNumericCommandProtocol, NativeNumericCommandPurpose, NativeReadCountProtocol,
};

/// An open file channel.
pub(crate) enum Channel {
    /// A readable channel: whole-file contents with a byte cursor; `eof`
    /// once a read has met the end, as C reports it, not merely reached it.
    Read {
        data: Vec<u8>,
        pos: usize,
        eof: bool,
        input: InputState,
        config: ChannelConfig,
        path: Option<std::rc::Rc<[u8]>>,
        /// How a pipeline's command ended, reported when the channel closes.
        child: Option<ChildExit>,
    },
    /// A writable channel over the file itself, also readable in the read-write
    /// modes (`r+`, `w+`, `a+`, `RDWR`), whose reads and writes share the
    /// file offset.
    Write {
        file: std::fs::File,
        eof: bool,
        input: InputState,
        config: ChannelConfig,
        path: Option<std::rc::Rc<[u8]>>,
    },
}

/// A finished pipeline command's status and diagnostics.
pub(crate) struct ChildExit {
    pid: u32,
    exit: tcl_platform::ProcessExit,
    stderr: Vec<u8>,
}

impl Channel {
    fn config(&self) -> ChannelConfig {
        match self {
            Self::Read { config, .. } | Self::Write { config, .. } => *config,
        }
    }

    fn path(&self) -> Option<&std::rc::Rc<[u8]>> {
        match self {
            Self::Read { path, .. } | Self::Write { path, .. } => path.as_ref(),
        }
    }

    fn seek(&mut self, offset: i64, origin: usize) -> Result<(), std::io::Error> {
        match self {
            Self::Read {
                data,
                pos,
                eof,
                input,
                ..
            } => {
                let base = match origin {
                    1 => *pos as i128,
                    2 => data.len() as i128,
                    _ => 0,
                };
                let target = base + i128::from(offset);
                let target = usize::try_from(target)
                    .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
                *pos = target;
                *eof = false;
                *input = InputState::default();
                Ok(())
            }
            Self::Write {
                file, eof, input, ..
            } => {
                let target = match origin {
                    1 => std::io::SeekFrom::Current(offset),
                    2 => std::io::SeekFrom::End(offset),
                    _ => std::io::SeekFrom::Start(
                        u64::try_from(offset)
                            .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?,
                    ),
                };
                file.seek(target)?;
                *eof = false;
                *input = InputState::default();
                Ok(())
            }
        }
    }

    fn set_config(&mut self, replacement: ChannelConfig) {
        match self {
            Self::Read { config, .. } | Self::Write { config, .. } => *config = replacement,
        }
    }
}

pub(crate) fn register(vm: &mut Vm) {
    vm.register_stock_builtin("open", cmd_open);
    vm.register_stock_builtin("close", cmd_close);
    vm.register_stock_builtin("gets", cmd_gets);
    vm.register_stock_builtin("read", cmd_read);
    vm.register_stock_builtin("eof", cmd_eof);
    vm.register_stock_builtin("pid", cmd_pid);
    vm.register_stock_builtin("flush", cmd_flush);
    vm.register_stock_builtin("seek", cmd_seek);
    vm.register_stock_builtin("tell", cmd_tell);
    vm.register_stock_builtin("fconfigure", cmd_fconfigure);
    vm.register_stock_builtin("fblocked", cmd_fblocked);
    ensemble::register(vm);
}

pub(crate) use ensemble::refresh_profile;

/// `fblocked channel` — input here never blocks part way through a line.
fn cmd_fblocked(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [chan] = args else {
        return crate::command::native_wrong_arguments_message(
            vm,
            "wrong # args: should be \"fblocked channel\"",
        );
    };
    let id = chan.to_str();
    if has_channel(vm, &id) {
        ok(Value::int(0))
    } else {
        missing_channel(vm, &id)
    }
}

/// `open fileName ?access?` — supports the common access strings
/// (`r r+ w w+ a a+`) and read-only command pipelines (`|cmd`); writable
/// pipelines and serial ports are unsupported.
fn cmd_open(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    match with_original_numeric_command(vm, TclError::from_execution_failure, |vm, context| {
        cmd_open_in_original(vm, args, context)
    }) {
        Ok(completion) => completion,
        Err(error) => crate::command::completion_from_tcl_error(vm, error),
    }
}

fn cmd_open_in_original(
    vm: &mut Vm,
    args: &[Value],
    context: OriginalNumericCommandContext<'_>,
) -> Result<Completion<Value>, TclError> {
    let (name, mode) = match args {
        [n] => (
            channel_operand(vm, n, context)?.to_string(),
            "r".to_string(),
        ),
        [n, m] => (
            channel_operand(vm, n, context)?.to_string(),
            channel_operand(vm, m, context)?.to_string(),
        ),
        // The permissions argument is accepted but ignored (umask applies).
        [n, m, _perm] => (
            channel_operand(vm, n, context)?.to_string(),
            channel_operand(vm, m, context)?.to_string(),
        ),
        _ => {
            return Ok(crate::command::native_wrong_arguments_message(
                vm,
                "wrong # args: should be \"open fileName ?access? ?permissions?\"",
            ));
        }
    };
    let m = mode.trim();
    let version = vm.runtime_version();
    let access = match resolve_open_access_mode(version, m) {
        Ok(access) => access,
        Err(error) => return Ok(vm.cmd_error(error)),
    };
    let config = ChannelConfig::for_open_access(version, vm.system_encoding(), access);
    if let Some(pipeline) = tcl_syntax::pipeline::open_pipeline_script(name.as_bytes()) {
        if access.is_writable() {
            return Ok(err("writable command pipelines are not supported"));
        }
        let pipeline = String::from_utf8_lossy(pipeline).into_owned();
        return Ok(open_pipeline(vm, &pipeline, config));
    }

    context
        .current(vm)
        .map_err(TclError::from_execution_failure)?;
    let path: std::rc::Rc<[u8]> = std::rc::Rc::from(name.as_bytes());
    Ok(if access.is_readable() && !access.is_writable() {
        match std::fs::read(&name) {
            Ok(data) => {
                context
                    .current(vm)
                    .map_err(TclError::from_execution_failure)?;
                let id = vm.add_channel(Channel::Read {
                    data,
                    pos: 0,
                    eof: false,
                    input: InputState::default(),
                    config,
                    path: Some(std::rc::Rc::clone(&path)),
                    child: None,
                });
                ok(Value::string(id))
            }
            Err(e) => os_error(&format!("couldn't open \"{name}\""), &e, version),
        }
    } else {
        let mut opts = OpenOptions::new();
        opts.read(access.is_readable())
            .write(access.is_writable())
            .append(access.appends())
            .truncate(access.truncates())
            .create(access.creates())
            .create_new(access.creates() && access.is_exclusive());
        // Nobody may remove or rename an open file.
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut opts, 0x3);
        // `Tcl_FSOpenFileChannel` starts an appending channel at the end.
        let opened = opts.open(&name).and_then(|mut file| {
            if access.appends() {
                file.seek(SeekFrom::End(0))?;
            }
            Ok(file)
        });
        match opened {
            Ok(file) => {
                context
                    .current(vm)
                    .map_err(TclError::from_execution_failure)?;
                let id = vm.add_channel(Channel::Write {
                    file,
                    eof: false,
                    input: InputState::default(),
                    config,
                    path: Some(path),
                });
                ok(Value::string(id))
            }
            Err(e) => os_error(&format!("couldn't open \"{name}\""), &e, version),
        }
    })
}

/// Opens the new file `name` for reading and writing, as `file tempfile` does.
pub(crate) fn open_temporary(vm: &mut Vm, name: &str) -> Result<String, tcl_platform::HostError> {
    let version = vm.runtime_version();
    let access = resolve_open_access_mode(version, "r+").expect("`r+` is an access mode");
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(name)
        .map_err(|error| tcl_platform::HostError::from_io(&error))?;
    Ok(vm.add_channel(Channel::Write {
        file,
        eof: false,
        input: InputState::default(),
        config: ChannelConfig::for_open_access(version, vm.system_encoding(), access),
        path: Some(std::rc::Rc::from(name.as_bytes())),
    }))
}

/// `Tcl_PosixError` for a failed channel call: `<context>: <message>` with
/// `-errorcode {POSIX <ID> <message>}`.
pub(crate) fn os_error(
    context: &str,
    error: &std::io::Error,
    release: tcl_dialect::TclVersion,
) -> Completion<Value> {
    host_error(context, &tcl_platform::HostError::from_io(error), release)
}

/// [`os_error`] for a failure the host reports as a [`tcl_platform::HostError`].
fn host_error(
    context: &str,
    error: &tcl_platform::HostError,
    release: tcl_dialect::TclVersion,
) -> Completion<Value> {
    let error = CmdError::host(context, error, release);
    match error.error_code_bytes() {
        Some(code) => err_with_code(error.message_bytes(), code),
        None => err(error.message_bytes()),
    }
}

/// Run a read-only pipeline's command to completion and open a channel over
/// its standard output; its exit status and standard error wait for `close`.
fn open_pipeline(vm: &mut Vm, pipeline: &str, config: ChannelConfig) -> Completion<Value> {
    let words = match Value::string(pipeline).as_list() {
        Ok(words) => words
            .iter()
            .map(|w| w.to_str().to_string())
            .collect::<Vec<_>>(),
        Err(error) => return crate::command::completion_from_tcl_error(vm, error),
    };
    let Some(program) = words.first() else {
        return err("illegal use of | or |& in command");
    };
    let host = vm.host_rc();
    let Some(process) = host.process() else {
        return err(
            "command pipelines are not available: this platform provides no subprocess support",
        );
    };
    let argv: Vec<&str> = words.iter().map(String::as_str).collect();
    let output = match process.run(&argv, tcl_platform::StderrMode::Capture) {
        Ok(output) => output,
        Err(e) => return err(format!("couldn't execute \"{program}\": {e}")),
    };
    let id = vm.add_channel(Channel::Read {
        data: output.stdout,
        pos: 0,
        eof: false,
        input: InputState::default(),
        config,
        path: None,
        child: Some(ChildExit {
            pid: output.pid,
            exit: output.exit,
            stderr: output.stderr,
        }),
    });
    ok(Value::string(id))
}

/// `close`'s report on a pipeline's command, as `TclCleanupChildren` makes
/// it: its standard error, else the exit's failure message, with the exit's
/// error code either way.
fn child_exit_completion(child: &ChildExit) -> Completion<Value> {
    let (failure, code) = tcl_cmd_core::platform::child_failure(child.pid, child.exit);
    let message = if child.stderr.is_empty() {
        match failure {
            Some(failure) => failure.into_bytes(),
            None => return ok(Value::empty()),
        }
    } else {
        let mut text = child.stderr.clone();
        if text.last() == Some(&b'\n') {
            text.pop();
        }
        text
    };
    match code {
        Some(code) => crate::command::err_with_code(message, code),
        None => err(String::from_utf8_lossy(&message).into_owned()),
    }
}

fn cmd_close(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (chan, direction) = match args {
        [chan] => (chan, None),
        [chan, direction] if vm.runtime_version() >= tcl_dialect::TclVersion::V8_6 => {
            (chan, Some(direction))
        }
        _ => {
            return crate::command::native_wrong_arguments_message(
                vm,
                "wrong # args: should be \"close channel ?direction?\"",
            );
        }
    };
    let id = chan.to_str();
    if let Some(direction) = direction
        && let Err(refusal) = close_one_side(vm, &id, direction)
    {
        return refusal;
    }
    if is_std(&id) {
        return ok(Value::empty());
    }
    match vm.remove_channel(&id) {
        Some(Channel::Read {
            child: Some(child), ..
        }) => child_exit_completion(&child),
        Some(Channel::Write {
            mut file, config, ..
        }) => match config.output_end.map(|end| file.write_all(&[end])) {
            Some(Err(e)) => {
                let release = vm.runtime_version();
                os_error("error closing", &e, release)
            }
            _ => ok(Value::empty()),
        },
        Some(_) => ok(Value::empty()),
        None => missing_channel(vm, &id),
    }
}

/// A new `-eofchar` may let a channel at its end read on.
fn forget_end(vm: &mut Vm, id: &str) {
    match vm.channel_mut(id) {
        Some(Channel::Read { eof, .. } | Channel::Write { eof, .. }) => *eof = false,
        None => vm.stdin_eof = vm.stdin_eof && id != "stdin",
    }
}

/// Check that `close id direction` names the one side channel `id` has. A file
/// open both ways has no half-close, which C refuses with an empty message.
fn close_one_side(vm: &mut Vm, id: &str, direction: &Value) -> Result<(), Completion<Value>> {
    const SIDES: &[&str] = &["read", "write"];
    let Some(config) = channel_config(vm, id) else {
        return Err(missing_channel(vm, id));
    };
    let table =
        tcl_native_model::native_index_lookup::NativeStaticIndexTable::supported_backend(SIDES);
    let side = vm
        .native_index_operand_checked(direction, &table, false, "direction")
        .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?;
    let absent = [ChannelDirection::Output, ChannelDirection::Input][side];
    if config.direction == absent {
        return Err(vm.cmd_error(half_close_refusal(SIDES[side])));
    }
    if config.direction == ChannelDirection::Bidirectional {
        return Err(vm.cmd_error(CmdError::new("")));
    }
    Ok(())
}

/// `channel "…" wasn't opened for reading` — C's refusal (no `-errorcode`).
fn not_readable(id: &str) -> Completion<Value> {
    err(format!("channel \"{id}\" wasn't opened for reading"))
}

impl Channel {
    /// Read through `translate`, which takes the channel's untranslated bytes
    /// from the function it is given, and note whether it met the end.
    fn read_translated<T>(
        &mut self,
        translate: impl FnOnce(
            ChannelConfig,
            &mut InputState,
            &mut dyn FnMut(&mut Vec<u8>, usize) -> std::io::Result<usize>,
        ) -> std::io::Result<(T, bool)>,
    ) -> std::io::Result<T> {
        match self {
            Self::Read {
                data,
                pos,
                eof,
                input,
                config,
                ..
            } => {
                let (result, ended) = translate(*config, input, &mut |out, limit| {
                    let rest = data.get(*pos..).unwrap_or_default();
                    let chunk = &rest[..limit.min(rest.len())];
                    out.extend_from_slice(chunk);
                    *pos += chunk.len();
                    Ok(chunk.len())
                })?;
                *pos -= input.rewind();
                *eof = ended;
                Ok(result)
            }
            Self::Write {
                file,
                eof,
                input,
                config,
                ..
            } => {
                let reached = translate(*config, input, &mut |out, limit| {
                    (&mut *file).take(limit as u64).read_to_end(out)
                });
                // Reads and writes share the file's offset, so what was read
                // ahead goes back.
                let ahead = i64::try_from(input.rewind()).unwrap_or(i64::MAX);
                if ahead > 0 {
                    file.seek(SeekFrom::Current(-ahead))?;
                }
                let (result, ended) = reached?;
                *eof = ended;
                Ok(result)
            }
        }
    }
}

/// Append up to `limit` bytes of the host's standard input to `out`.
fn read_stdin(vm: &Vm, out: &mut Vec<u8>, limit: usize) -> Result<usize, tcl_platform::HostError> {
    let limit = (limit != usize::MAX).then_some(limit);
    vm.host().stdio().read_stdin(out, limit)
}

/// `gets channelId ?varName?` — read one line (without the trailing newline).
/// With `varName`, store the line and return its length (`-1` at end-of-file);
/// without, return the line.
fn cmd_gets(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (id, var) = match args {
        [c] => (c.to_str().to_string(), None),
        [c, v] => (c.to_str().to_string(), Some(v.to_str().to_string())),
        _ => {
            return crate::command::native_wrong_arguments_message(
                vm,
                "wrong # args: should be \"gets channel ?varName?\"",
            );
        }
    };
    if id == "stdout" || id == "stderr" {
        return not_readable(&id);
    }
    let release = vm.runtime_version();
    let config = channel_config(vm, &id);
    let line = if id == "stdin" {
        let config = config
            .unwrap_or_else(|| ChannelConfig::standard(release, vm.system_encoding(), "stdin"));
        let mut input = std::mem::take(&mut vm.stdin_input);
        let reached = read_line(config, &mut input, false, |out, limit| {
            read_stdin(vm, out, limit)
        });
        vm.stdin_input = input;
        match reached {
            Ok((line, ended)) => {
                vm.stdin_eof = ended;
                line
            }
            Err(e) => return host_error(&format!("error reading \"{id}\""), &e, release),
        }
    } else {
        match vm.channel_mut(&id) {
            Some(channel) if channel.config().direction == ChannelDirection::Output => {
                return not_readable(&id);
            }
            Some(channel) => {
                match channel
                    .read_translated(|config, input, read| read_line(config, input, true, read))
                {
                    Ok(line) => line,
                    Err(e) => return os_error(&format!("error reading \"{id}\""), &e, release),
                }
            }
            None => return missing_channel(vm, &id),
        }
    };
    let line = line.map(|bytes| channel_text(&id, &bytes, config, release));
    let line = match line.transpose() {
        Ok(line) => line,
        Err(error) => return crate::command::completion_from_cmd_error(vm, error),
    };
    match (var, line) {
        (Some(name), Some(s)) => {
            let bytes = s.len();
            let line = Value::string(s);
            let n = tcl_syntax::value::ValueOps::native_char_len(vm, &line).unwrap_or(bytes);
            if let Err(c) = vm.set_var(&name, line) {
                return c;
            }
            ok(Value::int(i64::try_from(n).unwrap_or(i64::MAX)))
        }
        (Some(name), None) => {
            if let Err(c) = vm.set_var(&name, Value::string("")) {
                return c;
            }
            ok(Value::int(-1))
        }
        (None, Some(s)) => ok(Value::string(s)),
        (None, None) => ok(Value::string("")),
    }
}

/// `read ?-nonewline? channelId` (or `read channelId ?numChars?`) — read the
/// remaining contents (or `numChars` bytes).
fn cmd_read(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    match with_original_numeric_command(vm, TclError::from_execution_failure, |vm, original| {
        cmd_read_in_original(vm, args, original)
    }) {
        Ok(completion) => completion,
        Err(error) => crate::command::completion_from_tcl_error(vm, error),
    }
}

fn channel_operand(
    vm: &mut Vm,
    value: &Value,
    context: OriginalNumericCommandContext<'_>,
) -> Result<std::rc::Rc<str>, TclError> {
    context
        .current(vm)
        .map_err(TclError::from_execution_failure)?;
    let reached = if context.authored.is_some() {
        value.try_to_str().map_err(TclError::from)
    } else {
        vm.native_name_operand_bytes_checked(value)
            .and_then(|bytes| {
                tcl_syntax::raw_string::RawString::from_bytes(bytes)
                    .unicode()
                    .map_err(Into::into)
            })
            .map_err(|error| crate::command::completion_option_failure(vm, error))
    };
    context
        .current(vm)
        .map_err(TclError::from_execution_failure)?;
    reached
}

fn native_read_leading_option(
    original: &crate::interp::native_numeric_ops::OriginalNumericOps<'_>,
    selected: NativeNumericCommandProtocol,
    value: &Value,
    policy: NativeReadCountProtocol,
    string: &impl Fn() -> Result<std::rc::Rc<[u8]>, CmdError>,
) -> Result<Option<(Option<i64>, bool)>, CmdError> {
    if matches!(
        policy,
        NativeReadCountProtocol::LeadingDigitOrSuffix | NativeReadCountProtocol::JimAio
    ) {
        let spelling = string()?;
        let spelling = tcl_core_types::c_string_extent(&spelling);
        if policy == NativeReadCountProtocol::LeadingDigitOrSuffix
            && !spelling.first().is_some_and(u8::is_ascii_digit)
        {
            if spelling == b"nonewline" {
                return Ok(Some((None, true)));
            }
            let mut message = b"bad argument \"".to_vec();
            message.extend_from_slice(spelling);
            message.extend_from_slice(b"\": should be \"nonewline\"");
            return Err(CmdError::with_error_code_bytes(message, b"NONE".to_vec()));
        }
        if policy == NativeReadCountProtocol::JimAio && spelling.first() == Some(&b'-') {
            let options = selected.read_leading_options().ok_or(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "read leading option purpose",
                ),
            )?;
            let index = original.with_vm_for_value(value, |vm| {
                vm.native_static_option_index_checked(value, options, true, "option")
            })?;
            return Ok(Some((
                None,
                selected.read_option_suppresses_newline(index).ok_or(
                    tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                        "read leading option selection",
                    ),
                )?,
            )));
        }
    }
    Ok(None)
}

fn quiet_native_read_count(
    original: &crate::interp::native_numeric_ops::OriginalNumericOps<'_>,
    selected: NativeNumericCommandProtocol,
    value: &Value,
    string: &impl Fn() -> Result<std::rc::Rc<[u8]>, CmdError>,
) -> Result<(Option<i64>, bool), CmdError> {
    match original.probe(value, selected.getter_kind())? {
        Ok(tcl_syntax::scalar_getter::NativeScalarGetterValue::Wide(count)) if count >= 0 => {
            Ok((Some(count), false))
        }
        Ok(tcl_syntax::scalar_getter::NativeScalarGetterValue::Wide(_)) | Err(_) => {
            let spelling = string()?;
            let error = selected.negative_read_error(&spelling).ok_or(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "nonnegative read diagnostic",
                ),
            )?;
            Err(CmdError::with_error_code_bytes(
                error.message,
                error.error_code,
            ))
        }
        Ok(_) => Err(
            tcl_syntax::value::ValueError::CommandProtocolUnavailable("read Wide output").into(),
        ),
    }
}

fn native_read_count_operand(
    original: &crate::interp::native_numeric_ops::OriginalNumericOps<'_>,
    selected: NativeNumericCommandProtocol,
    value: &Value,
) -> Result<(Option<i64>, bool), CmdError> {
    let policy =
        selected
            .read_count()
            .ok_or(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                "read count purpose",
            ))?;
    let string = || {
        original.string(
            value,
            original
                .dialect()
                .native_string_protocol()
                .ok_or(tcl_syntax::value::ValueError::ScalarNumericInputUnavailable)?,
        )
    };
    if let Some(option) = native_read_leading_option(original, selected, value, policy, &string)? {
        return Ok(option);
    }
    if policy == NativeReadCountProtocol::QuietNonnegativeWide {
        return quiet_native_read_count(original, selected, value, &string);
    }
    let reached = original.getter(value, selected.getter_kind());
    original.current_for_value(value)?;
    match reached {
        Ok(tcl_syntax::scalar_getter::NativeScalarGetterValue::Wide(count))
            if count >= 0 || policy == NativeReadCountProtocol::LeadingDigitOrSuffix =>
        {
            Ok((Some(count), false))
        }
        Err(error)
            if error.native_access_refusal().is_some()
                || error.native_execution_refusal().is_some() =>
        {
            Err(error)
        }
        Err(error) if policy == NativeReadCountProtocol::IntOrSuffix => {
            if tcl_core_types::c_string_extent(&string()?) == b"nonewline" {
                drop(error);
                original.current_for_value(value)?;
                Ok((None, true))
            } else {
                Err(error)
            }
        }
        Err(error) if policy == NativeReadCountProtocol::NonnegativeIntOrSuffix => {
            drop(error);
            original.current_for_value(value)?;
            let spelling = string()?;
            if tcl_core_types::c_string_extent(&spelling) == b"nonewline" {
                return Ok((None, true));
            }
            let error = selected.negative_read_error(&spelling).ok_or(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "nonnegative read diagnostic",
                ),
            )?;
            Err(CmdError::with_error_code_bytes(
                error.message,
                error.error_code,
            ))
        }
        Ok(tcl_syntax::scalar_getter::NativeScalarGetterValue::Wide(_)) => {
            let spelling = string()?;
            if policy == NativeReadCountProtocol::NonnegativeIntOrSuffix
                && tcl_core_types::c_string_extent(&spelling) == b"nonewline"
            {
                return Ok((None, true));
            }
            let error = selected.negative_read_error(&spelling).ok_or(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "nonnegative read diagnostic",
                ),
            )?;
            Err(CmdError::with_error_code_bytes(
                error.message,
                error.error_code,
            ))
        }
        Err(error) => Err(error),
        Ok(_) => Err(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
            "read integer output",
        )
        .into()),
    }
}

fn read_count_operand(
    vm: &mut Vm,
    value: &Value,
    context: OriginalNumericCommandContext<'_>,
) -> Result<(Option<i64>, bool), TclError> {
    if let Some(authored) = context.authored {
        let reached = value.as_int_with_stages(Some(authored));
        context
            .current(vm)
            .map_err(TclError::from_execution_failure)?;
        let count = reached?;
        if count < 0 {
            return Err(TclError::new("expected non-negative read count"));
        }
        return Ok((Some(count), false));
    }
    let reached = original_numeric_command_ops(
        vm,
        context,
        NativeNumericCommandPurpose::ReadCount,
        |original, selected| native_read_count_operand(original, selected, value),
    );
    context
        .current(vm)
        .map_err(TclError::from_execution_failure)?;
    reached.map_err(|error| crate::command::completion_option_failure(vm, error))
}

fn cmd_read_in_original(
    vm: &mut Vm,
    args: &[Value],
    context: OriginalNumericCommandContext<'_>,
) -> Result<Completion<Value>, TclError> {
    let mut nonewline = false;
    let mut rest = args;
    if let Some(first) = rest.first()
        && channel_operand(vm, first, context)?.as_ref() == "-nonewline"
    {
        nonewline = true;
        rest = &rest[1..];
    }
    let (channel, count) = match rest {
        [channel] => (channel, None),
        [channel, count] if !nonewline => (channel, Some(count)),
        _ => {
            return Ok(crate::command::native_wrong_arguments_message(
                vm,
                "wrong # args: should be \"read channel ?numChars?\" or \"read ?-nonewline? channel\"",
            ));
        }
    };
    let id = channel_operand(vm, channel, context)?.to_string();
    // C finds a readable channel before reading the count.
    if !is_std(&id) {
        match vm.channel(&id) {
            Some(channel) if channel.config().direction != ChannelDirection::Output => {}
            Some(_) => return Ok(not_readable(&id)),
            None => return Ok(missing_channel(vm, &id)),
        }
    } else if id != "stdin" {
        return Ok(not_readable(&id));
    }
    let release = vm.runtime_version();
    let config = channel_config(vm, &id).unwrap_or_else(|| {
        ChannelConfig::file(
            release,
            vm.system_encoding(),
            tcl_cmd_core::channel::ChannelDirection::Input,
        )
    });
    let count = if let Some(value) = count {
        let (count, suffix) = read_count_operand(vm, value, context)?;
        nonewline |= suffix;
        count
    } else {
        None
    };
    context
        .current(vm)
        .map_err(TclError::from_execution_failure)?;
    let count = count.and_then(|count| usize::try_from(count).ok());
    if is_std(&id) {
        let mut input = std::mem::take(&mut vm.stdin_input);
        let reached = read_characters(count, config, release, &mut input, |out, limit| {
            read_stdin(vm, out, limit)
        });
        vm.stdin_input = input;
        let (bytes, ended) = match reached {
            Ok(reached) => reached,
            Err(e) => {
                return Ok(host_error(&format!("error reading \"{id}\""), &e, release));
            }
        };
        vm.stdin_eof = ended;
        return Ok(read_result(vm, &id, &bytes, nonewline, config));
    }
    let Some(channel) = vm.channel_mut(&id) else {
        return Ok(missing_channel(vm, &id));
    };
    let bytes = match channel
        .read_translated(|config, input, read| read_characters(count, config, release, input, read))
    {
        Ok(bytes) => bytes,
        Err(e) => return Ok(os_error(&format!("error reading \"{id}\""), &e, release)),
    };
    Ok(read_result(vm, &id, &bytes, nonewline, config))
}

/// `read`'s result for the `bytes` channel `id` gave.
fn read_result(
    vm: &mut Vm,
    id: &str,
    mut bytes: &[u8],
    nonewline: bool,
    config: ChannelConfig,
) -> Completion<Value> {
    if nonewline {
        bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    }
    if matches!(
        config.encoding,
        ChannelEncoding::Iso88591 | ChannelEncoding::Tcl8Binary
    ) {
        return ok(crate::cmd_binary::bytes_to_value(vm, bytes));
    }
    match decode_input(id, bytes, config, vm.runtime_version()) {
        Ok(text) => ok(Value::string(text)),
        Err(error) => crate::command::completion_from_cmd_error(vm, error),
    }
}

fn cmd_eof(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [chan] = args else {
        return crate::command::native_wrong_arguments_message(
            vm,
            "wrong # args: should be \"eof channel\"",
        );
    };
    let id = chan.to_str();
    if is_std(&id) {
        return ok(Value::bool(&*id == "stdin" && vm.stdin_eof));
    }
    match vm.channel_mut(&id) {
        Some(Channel::Read { eof, .. } | Channel::Write { eof, .. }) => ok(Value::bool(*eof)),
        None => missing_channel(vm, &id),
    }
}

fn cmd_pid(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let chan = match args {
        [] => return ok(Value::int(i64::from(std::process::id()))),
        [chan] => chan.to_str(),
        _ => {
            let usage = tcl_cmd_core::channel::pid_usage(vm.runtime_version());
            return crate::command::native_wrong_arguments_message(
                vm,
                format!("wrong # args: should be \"{usage}\""),
            );
        }
    };
    if is_std(&chan) {
        return ok(Value::empty());
    }
    match vm.channel_mut(&chan) {
        Some(Channel::Read {
            child: Some(child), ..
        }) => ok(Value::string(child.pid.to_string())),
        Some(_) => ok(Value::empty()),
        None => missing_channel(vm, &chan),
    }
}

fn cmd_flush(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [chan] = args else {
        return crate::command::native_wrong_arguments_message(
            vm,
            "wrong # args: should be \"flush channel\"",
        );
    };
    let id = chan.to_str();
    if is_std(&id) {
        return ok(Value::empty());
    }
    match vm.channel_mut(&id) {
        Some(Channel::Write { file, .. }) => {
            let _ = file.flush();
            ok(Value::empty())
        }
        Some(Channel::Read { .. }) => ok(Value::empty()),
        None => missing_channel(vm, &id),
    }
}

fn cmd_tell(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [chan] = args else {
        return crate::command::native_wrong_arguments_message(
            vm,
            "wrong # args: should be \"tell channel\"",
        );
    };
    let id = chan.to_str();
    match vm.channel_mut(&id) {
        Some(Channel::Read { pos, .. }) => ok(Value::int(i64::try_from(*pos).unwrap_or(i64::MAX))),
        Some(Channel::Write { file, .. }) => ok(Value::int(
            file.stream_position()
                .map_or(-1, |pos| i64::try_from(pos).unwrap_or(i64::MAX)),
        )),
        None if is_std(&id) => ok(Value::int(-1)),
        None => missing_channel(vm, &id),
    }
}

/// `seek`'s origin word, in C table order (`originOptions[]`, `tclIOCmd.c`):
/// `Tcl_GetIndexFromObj(…, "origin", 0)`, so `s`/`c`/`e` abbreviate and the
/// empty word — a prefix of all three — is `ambiguous origin ""`.
const SEEK_ORIGINS: tcl_cmd_core::prefix::OptionTable<'static> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("origin", &["start", "current", "end"]);

fn cmd_seek(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    match with_original_numeric_command(vm, TclError::from_execution_failure, |vm, original| {
        cmd_seek_in_original(vm, args, original)
    }) {
        Ok(completion) => completion,
        Err(error) => crate::command::completion_from_tcl_error(vm, error),
    }
}

fn seek_offset_operand(
    vm: &mut Vm,
    value: &Value,
    context: OriginalNumericCommandContext<'_>,
) -> Result<i64, TclError> {
    if let Some(authored) = context.authored {
        let reached = value.as_int_with_stages(Some(authored));
        context
            .current(vm)
            .map_err(TclError::from_execution_failure)?;
        return reached;
    }
    let reached = original_numeric_command_ops(
        vm,
        context,
        NativeNumericCommandPurpose::SeekOffset,
        |original, selected| match original.getter(value, selected.getter_kind())? {
            tcl_syntax::scalar_getter::NativeScalarGetterValue::Wide(offset) => Ok(offset),
            _ => Err(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable("seek Wide output")
                    .into(),
            ),
        },
    );
    context
        .current(vm)
        .map_err(TclError::from_execution_failure)?;
    reached.map_err(|error| crate::command::completion_option_failure(vm, error))
}

fn seek_origin_operand(
    vm: &mut Vm,
    value: &Value,
    context: OriginalNumericCommandContext<'_>,
    id: &str,
    selected: Option<NativeNumericCommandProtocol>,
) -> Result<usize, TclError> {
    let reached = if selected.is_some_and(NativeNumericCommandProtocol::seek_origin_is_exact) {
        let spelling = channel_operand(vm, value, context)?;
        match spelling.as_ref() {
            "start" => Ok(0),
            "current" => Ok(1),
            "end" => Ok(2),
            _ => Err(CmdError::wrong_args_bytes(
                format!("{id} seek offset ?start|current|end").as_bytes(),
            )),
        }
    } else {
        vm.native_index_operand_checked(
            value,
            &tcl_native_model::native_index_lookup::NativeStaticIndexTable::supported_backend(
                SEEK_ORIGINS.names(),
            ),
            false,
            "origin",
        )
    };
    context
        .current(vm)
        .map_err(TclError::from_execution_failure)?;
    reached.map_err(|error| crate::command::completion_option_failure(vm, error))
}

fn cmd_seek_in_original(
    vm: &mut Vm,
    args: &[Value],
    context: OriginalNumericCommandContext<'_>,
) -> Result<Completion<Value>, TclError> {
    let (channel, offset, origin) = match args {
        [channel, offset] => (channel, offset, None),
        [channel, offset, origin] => (channel, offset, Some(origin)),
        _ => {
            return Ok(crate::command::native_wrong_arguments_message(
                vm,
                "wrong # args: should be \"seek channel offset ?origin?\"",
            ));
        }
    };
    let id = channel_operand(vm, channel, context)?.to_string();
    if vm.channel(&id).is_none() {
        return Ok(missing_channel(vm, &id));
    }
    let selected = if context.authored.is_none() {
        Some(
            vm.native_invocation_dialect()
                .native_numeric_command_protocol(NativeNumericCommandPurpose::SeekOffset)
                .ok_or(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "seek offset purpose",
                ))?,
        )
    } else {
        None
    };
    let origin_first = selected.is_some_and(NativeNumericCommandProtocol::seek_origin_first);
    let early_origin = if origin_first {
        origin
            .map(|value| seek_origin_operand(vm, value, context, &id, selected))
            .transpose()?
            .unwrap_or(0)
    } else {
        0
    };
    let offset = seek_offset_operand(vm, offset, context)?;
    let origin = if origin_first {
        early_origin
    } else {
        origin
            .map(|value| seek_origin_operand(vm, value, context, &id, selected))
            .transpose()?
            .unwrap_or(0)
    };
    context
        .current(vm)
        .map_err(TclError::from_execution_failure)?;
    let channel =
        vm.channel_mut(&id)
            .ok_or(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                "selected seek channel",
            ))?;
    match channel.seek(offset, origin) {
        Ok(()) => Ok(ok(Value::empty())),
        Err(error) => {
            let path = channel.path().map(std::rc::Rc::clone);
            let selected =
                selected.ok_or(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "authored seek backend error",
                ))?;
            let error = (error.kind() == std::io::ErrorKind::InvalidInput)
                .then(|| selected.negative_seek_error(id.as_bytes(), path.as_deref()))
                .flatten()
                .ok_or(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "seek backend diagnostic",
                ))?;
            context
                .current(vm)
                .map_err(TclError::from_execution_failure)?;
            Err(crate::command::completion_option_failure(
                vm,
                CmdError::with_error_code_bytes(error.message, error.error_code),
            ))
        }
    }
}
/// `fconfigure channelId ?option ?value?? ...` — retain the options that
/// affect byte output; conventional non-output options remain accepted.
fn cmd_fconfigure(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((chan, rest)) = args.split_first() else {
        return crate::command::native_wrong_arguments_message(
            vm,
            "wrong # args: should be \"fconfigure channel ?-option value ...?\"",
        );
    };
    let id = chan.to_str().to_string();
    let Some(mut config) = channel_config(vm, &id) else {
        return missing_channel(vm, &id);
    };
    let version = vm.runtime_version();
    match rest {
        [] => ok(Value::string(config_list(version, &id, config))),
        [opt] => {
            let option = match tcl_registry::resolve_fconfigure_option(
                vm.dialect_profile(),
                &opt.to_str(),
            ) {
                Ok(option) => option,
                Err(error) => return vm.cmd_error(error),
            };
            ok(Value::string(config_value(version, option, &id, config)))
        }
        values if values.len() % 2 == 0 => {
            for pair in values.as_chunks::<2>().0 {
                let option = match tcl_registry::resolve_fconfigure_option(
                    vm.dialect_profile(),
                    &pair[0].to_str(),
                ) {
                    Ok(option) => option,
                    Err(error) => return vm.cmd_error(error),
                };
                let value = pair[1].to_str();
                if option == ConfigOption::Blocking
                    && tcl_syntax::boolean::parse_boolean_strict(&value).is_none()
                {
                    let description = match version {
                        tcl_dialect::TclVersion::V8_4 => format!("\"{value}\""),
                        tcl_dialect::TclVersion::V8_5 | tcl_dialect::TclVersion::V8_6 => {
                            let end = value.floor_char_boundary(50);
                            format!("\"{}\"", &value[..end])
                        }
                        _ => tcl_syntax::list::describe_bad_value(&value),
                    };
                    return vm.cmd_error(CmdError::with_error_code(
                        format!("expected boolean value but got {description}"),
                        "TCL VALUE BOOLEAN",
                    ));
                }
                let configured = set_config_value(version, &mut config, option, &value);
                // Tcl preserves any direction changed before a later
                // direction of the same translation value reports an error.
                set_channel_config(vm, &id, config);
                if let Err(error) = configured {
                    return vm.cmd_error(error);
                }
                if option == ConfigOption::EofChar {
                    forget_end(vm, &id);
                }
            }
            ok(Value::empty())
        }
        _ => crate::command::native_wrong_arguments_message(
            vm,
            "wrong # args: should be \"fconfigure channel ?-option value ...?\"",
        ),
    }
}

/// The text `bytes` read from channel `id` are; UTF-8 where it has no
/// configuration of its own.
fn channel_text(
    id: &str,
    bytes: &[u8],
    config: Option<ChannelConfig>,
    version: tcl_dialect::TclVersion,
) -> Result<String, CmdError> {
    match config {
        Some(config) => decode_input(id, bytes, config, version),
        None => Ok(String::from_utf8_lossy(bytes).into_owned()),
    }
}

fn missing_channel(vm: &mut Vm, id: &str) -> Completion<Value> {
    vm.cmd_error(missing_channel_error(id.as_bytes()))
}

/// Whether interpreter `vm` has a channel named `id`.
pub(crate) fn has_channel(vm: &Vm, id: &str) -> bool {
    channel_config(vm, id).is_some()
}

fn channel_config(vm: &Vm, id: &str) -> Option<ChannelConfig> {
    if is_std(id) {
        vm.standard_channels.borrow().get(id)
    } else {
        vm.channel(id).map(Channel::config)
    }
}

fn set_channel_config(vm: &mut Vm, id: &str, config: ChannelConfig) {
    if is_std(id) {
        let _ = vm.standard_channels.borrow_mut().set(id, config);
    } else if let Some(channel) = vm.channel_mut(id) {
        channel.set_config(config);
    }
}

/// True for a predefined standard channel name.
pub(crate) fn is_std(id: &str) -> bool {
    is_standard_channel(id)
}

/// Write `text` (optionally with a trailing newline) to channel `id`. Used by
/// `puts`. Standard channels follow the VM's output / process stderr.
pub(crate) fn chan_puts(vm: &mut Vm, id: &str, text: &str, newline: bool) -> Result<(), CmdError> {
    if id == "stdin" {
        return Err(CmdError::new("channel \"stdin\" wasn't opened for writing"));
    }
    let Some(config) = channel_config(vm, id) else {
        return Err(missing_channel_error(id.as_bytes()));
    };
    let encoded = encode_output(text, newline, config, vm.runtime_version());
    let release = vm.runtime_version();
    match id {
        "stdout" => vm
            .write_output_bytes(&encoded.bytes)
            .map_err(|error| write_error(id, &error, release))?,
        "stderr" => {
            vm.host().stdio().write_stderr(&encoded.bytes);
            vm.host().stdio().flush_stderr();
        }
        _ => match vm.channel_mut(id) {
            Some(Channel::Write { file, config, .. })
                if config.direction != ChannelDirection::Input =>
            {
                file.write_all(&encoded.bytes)
                    .map_err(|error| write_error(id, &error, release))?;
            }
            Some(_) => {
                return Err(CmdError::new(format!(
                    "channel \"{id}\" wasn't opened for writing"
                )));
            }
            None => {
                return Err(missing_channel_error(id.as_bytes()));
            }
        },
    }
    if let Some(error) = encoded.error {
        return Err(channel_output_error(id, error));
    }
    Ok(())
}

fn write_error(id: &str, error: &std::io::Error, release: tcl_dialect::TclVersion) -> CmdError {
    CmdError::host(
        format!("error writing \"{id}\""),
        &tcl_platform::HostError::from_io(error),
        release,
    )
}

#[cfg(test)]
mod original_channel_position_tests {
    use super::*;

    #[test]
    fn original_channel_negative_target_refuses_before_position_and_retains_opened_path() {
        // naming.numeric.io-debug-public-conversion-and-side-effect-order
        // docs/design/analysis/name-resolution-proofs/numeric-io-debug-public-conversion-and-side-effect-order.md
        // Read backend state only; no external worker or platform error chronology.
        let version = tcl_dialect::TclVersion::V8_6;
        let access = resolve_open_access_mode(version, "r").unwrap();
        let config =
            ChannelConfig::for_open_access(version, tcl_platform::SystemEncoding::Utf8, access);
        let mut channel = Channel::Read {
            data: b"abcdef".to_vec(),
            pos: 3,
            eof: false,
            input: InputState::default(),
            config,
            path: Some(std::rc::Rc::from(b"original-opened-path".as_slice())),
            child: None,
        };
        let rejected = channel.seek(-1, 0).unwrap_err();
        assert_eq!(rejected.kind(), std::io::ErrorKind::InvalidInput);
        let Channel::Read { pos, .. } = &channel else {
            unreachable!()
        };
        assert_eq!(*pos, 3);
        assert_eq!(channel.path().unwrap().as_ref(), b"original-opened-path");
        channel.seek(-1, 1).unwrap();
        let Channel::Read { pos, .. } = &channel else {
            unreachable!()
        };
        assert_eq!(*pos, 2);
        channel.seek(2, 2).unwrap();
        let Channel::Read { pos, .. } = &channel else {
            unreachable!()
        };
        assert_eq!(*pos, 8);
    }
}
