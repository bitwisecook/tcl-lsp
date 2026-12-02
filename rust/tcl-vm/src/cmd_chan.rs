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
//! preload the file contents (test inputs are small), and a read-only command
//! pipeline (`open |cmd`) runs to completion and preloads its output; writable
//! channels, read-write ones included, hold an `std::fs::File`. The predefined
//! `stdin`/`stdout`/`stderr` are not stored in the channel table — they are
//! handled by name: `stdout` follows the VM's captured output, `stderr` the
//! process stderr, and `stdin` reads the host's standard input on demand.

use std::fs::OpenOptions;
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};

use tcl_cmd_core::CmdError;
use tcl_cmd_core::channel::{
    ChannelConfig, channel_output_error, config_list, config_value, encode_output,
    is_standard_channel, resolve_open_access_mode, set_config_value,
};
use tcl_platform::{ExecOutput, HostError};
use tcl_runtime_api::Completion;

use crate::command::{completion_from_tcl_error, err_with_code};
use crate::interp::{Vm, err, ok};
use crate::value::Value;

/// Buffered input with a byte cursor and C's end-of-file flag, which is set
/// only once a read wanted more than the source had.
#[derive(Default)]
pub(crate) struct ReadBuf {
    data: Vec<u8>,
    pos: usize,
    eof: bool,
    /// Consumed bytes are dropped (standard input); a preloaded buffer keeps
    /// them for `seek`.
    streaming: bool,
}

/// Where a [`ReadBuf`] gets more bytes: appends to the vector and returns how
/// many arrived, `0` at end-of-file.
type Refill<'a> = &'a mut dyn FnMut(&mut Vec<u8>) -> Result<usize, HostError>;

impl ReadBuf {
    fn preloaded(data: Vec<u8>) -> Self {
        Self {
            data,
            ..Self::default()
        }
    }

    pub(crate) fn streaming() -> Self {
        Self {
            streaming: true,
            ..Self::default()
        }
    }

    fn refill(&mut self, more: Refill<'_>) -> Result<bool, HostError> {
        if self.streaming && self.pos > 0 {
            self.data.drain(..self.pos);
            self.pos = 0;
        }
        let read = more(&mut self.data)?;
        self.eof = read == 0;
        Ok(read > 0)
    }

    /// The next line, its newline kept only when `keep_newline`; `None` when
    /// the source is exhausted.
    fn line(&mut self, more: Refill<'_>, keep_newline: bool) -> Result<Option<Vec<u8>>, HostError> {
        let mut scanned = self.pos;
        loop {
            if let Some(i) = self.data[scanned..].iter().position(|&b| b == b'\n') {
                let end = scanned + i;
                let line = self.data[self.pos..end + usize::from(keep_newline)].to_vec();
                self.pos = end + 1;
                return Ok(Some(line));
            }
            scanned = self.data.len() - self.pos;
            if !self.refill(more)? {
                let line = self.data[self.pos..].to_vec();
                self.pos = self.data.len();
                return Ok((!line.is_empty()).then_some(line));
            }
            scanned += self.pos;
        }
    }

    /// Up to `count` bytes (everything left for `None`).
    fn take(&mut self, count: Option<usize>, more: Refill<'_>) -> Result<Vec<u8>, HostError> {
        while count.is_none_or(|n| self.data.len() - self.pos < n) {
            if !self.refill(more)? {
                break;
            }
        }
        let end = count.map_or(self.data.len(), |n| (self.pos + n).min(self.data.len()));
        let bytes = self.data[self.pos..end].to_vec();
        self.pos = end;
        Ok(bytes)
    }
}

/// Read standard input through the host, keeping the buffer on the VM so every
/// interpreter shares it.
fn with_stdin<T>(
    vm: &mut Vm,
    op: impl FnOnce(&mut ReadBuf, Refill<'_>) -> Result<T, HostError>,
) -> Result<T, HostError> {
    let host = vm.host_rc();
    let mut more = |data: &mut Vec<u8>| {
        let mut chunk = [0u8; 4096];
        let read = host.stdio().read_stdin(&mut chunk)?;
        data.extend_from_slice(&chunk[..read]);
        Ok(read)
    };
    op(&mut vm.stdin, &mut more)
}

/// The next line of standard input, newline included — how `Tcl_Main` reads a
/// piped script, sharing the buffer with the script's own `gets stdin`.
pub(crate) fn stdin_script_line(vm: &mut Vm) -> Option<String> {
    with_stdin(vm, |buf, more| buf.line(more, true))
        .ok()
        .flatten()
        .map(|line| String::from_utf8_lossy(&line).into_owned())
}

/// An open file channel.
pub(crate) enum Channel {
    /// A readable channel: whole-file contents, or a finished pipeline's
    /// output together with how the pipeline ended (reported by `close`).
    Read {
        buf: ReadBuf,
        pipeline: Option<ExecOutput>,
        config: ChannelConfig,
    },
    /// A writable channel over the file itself; `readable` for the read-write
    /// modes (`r+`, `w+`, `a+`, `RDWR`), whose reads and writes share the
    /// file offset.
    Write {
        file: std::fs::File,
        readable: bool,
        eof: bool,
        config: ChannelConfig,
    },
}

impl Channel {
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
    vm.register("close", cmd_close);
    vm.register("gets", cmd_gets);
    vm.register("read", cmd_read);
    vm.register("eof", cmd_eof);
    vm.register("flush", cmd_flush);
    vm.register("seek", cmd_seek);
    vm.register("tell", cmd_tell);
    vm.register("fconfigure", cmd_fconfigure);
    vm.register("fblocked", |_vm, _args| ok(Value::int(0)));
}

/// `open fileName ?access?` — supports the common access strings
/// (`r r+ w w+ a a+`) and read-only single-command pipelines (`|cmd ?arg …?`).
/// Writable pipelines, redirections and serial ports are unsupported.
fn cmd_open(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (name, mode) = match args {
        [n] => (n.to_str().to_string(), "r".to_string()),
        [n, m] => (n.to_str().to_string(), m.to_str().to_string()),
        // The permissions argument is accepted but ignored (umask applies).
        [n, m, _perm] => (n.to_str().to_string(), m.to_str().to_string()),
        _ => return err("wrong # args: should be \"open fileName ?access? ?permissions?\""),
    };
    let m = mode.trim();
    let version = vm.runtime_version();
    let access = match resolve_open_access_mode(version, m) {
        Ok(access) => access,
        Err(error) => return vm.cmd_error(error),
    };
    let config = ChannelConfig::for_open_access(version, vm.system_encoding(), access);

    if let Some(pipeline) = name.strip_prefix('|') {
        if access.is_writable() {
            return err("command pipelines open for writing are not supported");
        }
        return open_pipeline(vm, pipeline, config);
    }

    if access.is_readable() && !access.is_writable() {
        match std::fs::read(&name) {
            Ok(data) => {
                let id = vm.add_channel(Channel::Read {
                    buf: ReadBuf::preloaded(data),
                    pipeline: None,
                    config,
                });
                ok(Value::string(id))
            }
            Err(e) => err(format!("couldn't open \"{name}\": {}", io_reason(&e))),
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
                    eof: false,
                    config,
                });
                ok(Value::string(id))
            }
            Err(e) => err(format!("couldn't open \"{name}\": {}", io_reason(&e))),
        }
    }
}

/// Run a read-only pipeline to completion; its output becomes the channel's
/// contents and its exit status and stderr wait for `close`.
fn open_pipeline(vm: &mut Vm, pipeline: &str, config: ChannelConfig) -> Completion<Value> {
    let words = match Value::string(pipeline).as_list() {
        Ok(words) => words
            .iter()
            .map(|w| w.to_str().to_string())
            .collect::<Vec<_>>(),
        Err(error) => return completion_from_tcl_error(error),
    };
    if words
        .iter()
        .any(|w| w == "|" || w == "|&" || w.starts_with(['<', '>']) || w.starts_with("2>"))
    {
        return err("command pipeline stages and redirections are not supported");
    }
    let Some(program) = words.first() else {
        return err("illegal use of | or |& in command");
    };
    let host = vm.host_rc();
    let Some(process) = host.process() else {
        return err(
            "command pipelines are not available: this platform provides no subprocess support",
        );
    };
    let args: Vec<&str> = words.iter().map(String::as_str).collect();
    match process.run_with_stdin(&args) {
        Ok(mut output) => {
            let data = std::mem::take(&mut output.stdout);
            let id = vm.add_channel(Channel::Read {
                buf: ReadBuf::preloaded(data),
                pipeline: Some(output),
                config,
            });
            ok(Value::string(id))
        }
        Err(error) => err(format!(
            "couldn't execute \"{program}\": {}",
            error.reason()
        )),
    }
}

/// `close`'s verdict on a finished pipeline: C reports its stderr text as the
/// error, else a non-zero exit as `child process exited abnormally`.
fn close_pipeline(output: &ExecOutput) -> Completion<Value> {
    let code =
        (output.status != 0).then(|| format!("CHILDSTATUS {} {}", output.pid, output.status));
    let mut stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if stderr.ends_with('\n') {
        stderr.pop();
    }
    let message = if !output.stderr.is_empty() {
        stderr
    } else if code.is_some() {
        "child process exited abnormally".to_string()
    } else {
        return ok(Value::empty());
    };
    match code {
        Some(code) => err_with_code(message, &code),
        None => err(message),
    }
}

fn io_reason(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "no such file or directory".to_string(),
        std::io::ErrorKind::PermissionDenied => "permission denied".to_string(),
        _ => e.to_string(),
    }
}

fn cmd_close(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [chan] = args else {
        return err("wrong # args: should be \"close channelId\"");
    };
    let id = chan.to_str();
    if is_std(&id) {
        return ok(Value::empty());
    }
    match vm.remove_channel(&id) {
        Some(Channel::Read {
            pipeline: Some(output),
            ..
        }) => close_pipeline(&output),
        Some(_) => ok(Value::empty()),
        None => err(format!("can not find channel named \"{id}\"")),
    }
}

/// `channel "…" wasn't opened for reading` — C's refusal (no `-errorcode`).
fn not_readable(id: &str) -> Completion<Value> {
    err(format!("channel \"{id}\" wasn't opened for reading"))
}

/// Read up to `limit` bytes (all of them for `None`) from a read-write
/// channel's file, noting when the read met the end.
fn read_file(
    file: &mut std::fs::File,
    eof: &mut bool,
    limit: Option<usize>,
) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    if let Some(n) = limit {
        let read = (&mut *file).take(n as u64).read_to_end(&mut bytes)?;
        *eof = read < n;
    } else {
        file.read_to_end(&mut bytes)?;
        *eof = true;
    }
    Ok(bytes)
}

/// Read one line (its newline consumed, not returned) from a read-write
/// channel's file; `None` when the file was already at its end.
fn read_file_line(file: &mut std::fs::File, eof: &mut bool) -> std::io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        if file.read(&mut byte)? == 0 {
            *eof = true;
            return Ok((!line.is_empty()).then_some(line));
        }
        if byte[0] == b'\n' {
            return Ok(Some(line));
        }
        line.push(byte[0]);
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
    if id == "stdout" || id == "stderr" {
        return not_readable(&id);
    }
    let line = if id == "stdin" {
        with_stdin(vm, |buf, more| buf.line(more, false)).map_err(|e| e.reason())
    } else {
        match vm.channel_mut(&id) {
            Some(Channel::Read { buf, .. }) => {
                buf.line(&mut |_| Ok(0), false).map_err(|e| e.reason())
            }
            Some(Channel::Write {
                file,
                readable: true,
                eof,
                ..
            }) => read_file_line(file, eof).map_err(|e| io_reason(&e)),
            Some(Channel::Write { .. }) => return not_readable(&id),
            None => return err(format!("can not find channel named \"{id}\"")),
        }
    };
    let line = match line {
        Ok(line) => line,
        Err(reason) => return err(format!("error reading \"{id}\": {reason}")),
    };
    // Strip a trailing CR for CRLF inputs.
    let line = line.map(|mut bytes| {
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
        String::from_utf8_lossy(&bytes).into_owned()
    });
    match (var, line) {
        (Some(name), Some(s)) => {
            let n = s.chars().count();
            if let Err(c) = vm.set_var(&name, Value::string(s)) {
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
    let readable = match vm.channel(&id) {
        Some(Channel::Read { .. } | Channel::Write { readable: true, .. }) => true,
        Some(Channel::Write { .. }) => false,
        None if id == "stdin" => true,
        None if is_std(&id) => false,
        None => return err(format!("can not find channel named \"{id}\"")),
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
    let bytes = if id == "stdin" {
        with_stdin(vm, |buf, more| buf.take(count, more)).map_err(|e| e.reason())
    } else {
        match vm.channel_mut(&id) {
            Some(Channel::Read { buf, .. }) => {
                buf.take(count, &mut |_| Ok(0)).map_err(|e| e.reason())
            }
            Some(Channel::Write { file, eof, .. }) => {
                read_file(file, eof, count).map_err(|e| io_reason(&e))
            }
            None => Ok(Vec::new()),
        }
    };
    let bytes = match bytes {
        Ok(bytes) => bytes,
        Err(reason) => return err(format!("error reading \"{id}\": {reason}")),
    };
    let mut bytes = &bytes[..];
    if nonewline && bytes.last() == Some(&b'\n') {
        bytes = &bytes[..bytes.len() - 1];
    }
    ok(Value::string(String::from_utf8_lossy(bytes).into_owned()))
}

fn cmd_eof(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [chan] = args else {
        return err("wrong # args: should be \"eof channelId\"");
    };
    let id = chan.to_str();
    if &*id == "stdin" {
        return ok(Value::bool(vm.stdin.eof));
    }
    if is_std(&id) {
        return ok(Value::bool(false));
    }
    match vm.channel_mut(&id) {
        Some(Channel::Read { buf, .. }) => ok(Value::bool(buf.eof)),
        Some(Channel::Write { eof, .. }) => ok(Value::bool(*eof)),
        None => err(format!("can not find channel named \"{id}\"")),
    }
}

fn cmd_flush(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [chan] = args else {
        return err("wrong # args: should be \"flush channelId\"");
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
        None => err(format!("can not find channel named \"{id}\"")),
    }
}

fn cmd_tell(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [chan] = args else {
        return err("wrong # args: should be \"tell channelId\"");
    };
    let id = chan.to_str();
    match vm.channel_mut(&id) {
        Some(Channel::Read { buf, .. }) => {
            ok(Value::int(i64::try_from(buf.pos).unwrap_or(i64::MAX)))
        }
        Some(Channel::Write { file, .. }) => ok(Value::int(
            file.stream_position()
                .map_or(-1, |pos| i64::try_from(pos).unwrap_or(i64::MAX)),
        )),
        None => ok(Value::int(-1)),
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
    if vm.channel(&id).is_none() && !is_std(&id) {
        return err(format!("can not find channel named \"{id}\""));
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
    match vm.channel_mut(&id) {
        Some(Channel::Read { buf, .. }) => {
            let base = match origin {
                1 => i64::try_from(buf.pos).unwrap_or(0),
                2 => i64::try_from(buf.data.len()).unwrap_or(0),
                _ => 0,
            };
            let np = base
                .saturating_add(offset)
                .clamp(0, i64::try_from(buf.data.len()).unwrap_or(i64::MAX));
            buf.pos = usize::try_from(np).unwrap_or(0);
            buf.eof = false;
        }
        Some(Channel::Write { file, eof, .. }) => {
            let from = match origin {
                1 => SeekFrom::Current(offset),
                2 => SeekFrom::End(offset),
                _ => SeekFrom::Start(u64::try_from(offset).unwrap_or(0)),
            };
            if let Err(e) = file.seek(from) {
                return err(format!("error during seek on \"{id}\": {}", io_reason(&e)));
            }
            *eof = false;
        }
        None => {}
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
        return err(format!("can not find channel named \"{id}\""));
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
                let configured = set_config_value(version, &mut config, option, &pair[1].to_str());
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
        return Err(CmdError::new(format!(
            "can not find channel named \"{id}\""
        )));
    };
    let encoded = encode_output(text, newline, config);
    match id {
        "stdout" => vm
            .write_output_bytes(&encoded.bytes)
            .map_err(|error| write_error(id, &error))?,
        "stderr" => {
            vm.host().stdio().write_stderr(&encoded.bytes);
            vm.host().stdio().flush_stderr();
        }
        _ => match vm.channel_mut(id) {
            Some(Channel::Write { file, .. }) => file
                .write_all(&encoded.bytes)
                .map_err(|error| write_error(id, &error))?,
            Some(Channel::Read { .. }) => {
                return Err(CmdError::new(format!(
                    "channel \"{id}\" wasn't opened for writing"
                )));
            }
            None => {
                return Err(CmdError::new(format!(
                    "can not find channel named \"{id}\""
                )));
            }
        },
    }
    if let Some(error) = encoded.error {
        return Err(channel_output_error(id, error));
    }
    Ok(())
}

fn write_error(id: &str, error: &std::io::Error) -> CmdError {
    CmdError::new(format!("error writing \"{id}\": {error}"))
}
