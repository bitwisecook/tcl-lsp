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

//! Channels — `open`/`close`/`read`/`gets`/`puts`/`flush`/`eof`/
//! `seek`/`tell`/`fconfigure`/`fblocked`. C refs `tclIO.c`/`tclIOCmd.c`.
//!
//! `stdout`/`stderr` go through the host's [`StdIo`](tcl_platform::StdIo)
//! capability (so the browser routes them to a console import). File channels
//! (`open` → `fileN` ids backed by a buffered reader or a write/append handle)
//! still use `std::fs` directly. Channel configuration and conversion semantics
//! come from `tcl-cmd-core`; this adapter owns only handles and raw byte sinks.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Cursor, Read, Seek, Write};
use std::rc::Rc;

use tcl_cmd_core::channel::{
    channel_output_error, config_list, config_value, decode_input, encode_output_bytes,
    missing_channel_error, read_characters, resolve_open_access_mode, set_config_value,
    ChannelConfig, ChannelEncoding, OpenAccess, StandardChannelConfigs,
};
use tcl_cmd_core::CmdError;
use tcl_platform::SystemEncoding;
use tcl_syntax::value::ValueOps;

use crate::interp::{obj_bytes, Code, Interp};
use crate::obj::TclObj;

/// A seekable read source for a channel: a real file (native) or an in-memory
/// buffer (the host-filesystem read path used where there is no real filesystem,
/// e.g. the embedded-stdlib VFS on `wasm32-wasip1`). `BufReader<File>` and
/// `Cursor<Vec<u8>>` both satisfy it, so `read`/`gets`/`seek`/`tell` are uniform.
pub trait ReadSeek: BufRead + Seek {}
impl<T: BufRead + Seek> ReadSeek for T {}

/// One open channel: a buffered reader (read modes) and/or a writable handle.
/// A read-write file channel holds both over one shared file offset.
pub struct ChanState {
    reader: Option<Box<dyn ReadSeek>>,
    writer: Option<File>,
    eof: bool,
    config: ChannelConfig,
}

/// The interpreter's channel table (`fileN` → state) + id counter.
pub struct ChannelTable {
    map: BTreeMap<Vec<u8>, ChanState>,
    next: usize,
    standard: Rc<RefCell<StandardChannelConfigs>>,
    system_encoding: Rc<Cell<SystemEncoding>>,
    default_system_encoding: Rc<Cell<SystemEncoding>>,
    owns_process_state: bool,
}

impl ChannelTable {
    pub(crate) fn new(version: tcl_dialect::TclVersion, system: SystemEncoding) -> Self {
        Self {
            map: BTreeMap::new(),
            next: 0,
            standard: Rc::new(RefCell::new(StandardChannelConfigs::new(version, system))),
            system_encoding: Rc::new(Cell::new(system)),
            default_system_encoding: Rc::new(Cell::new(system)),
            owns_process_state: true,
        }
    }

    pub(crate) fn share_process_state_from(&mut self, parent: &Self) {
        self.standard = Rc::clone(&parent.standard);
        self.system_encoding = Rc::clone(&parent.system_encoding);
        self.default_system_encoding = Rc::clone(&parent.default_system_encoding);
        self.owns_process_state = false;
    }

    pub(crate) fn reset_process_state_if_owner(
        &self,
        version: tcl_dialect::TclVersion,
        system: SystemEncoding,
    ) {
        if self.owns_process_state {
            self.system_encoding.set(system);
            self.default_system_encoding.set(system);
            *self.standard.borrow_mut() = StandardChannelConfigs::new(version, system);
        }
    }

    pub(crate) fn reset_standard_channels_if_owner(&self, version: tcl_dialect::TclVersion) {
        if self.owns_process_state {
            *self.standard.borrow_mut() =
                StandardChannelConfigs::new(version, self.system_encoding.get());
        }
    }

    pub(crate) fn system_encoding(&self) -> SystemEncoding {
        self.system_encoding.get()
    }

    pub(crate) fn default_system_encoding(&self) -> SystemEncoding {
        self.default_system_encoding.get()
    }

    pub(crate) fn set_system_encoding(&self, encoding: SystemEncoding) {
        self.system_encoding.set(encoding);
    }

    pub(crate) fn names(&self) -> Vec<Vec<u8>> {
        self.map.keys().cloned().collect()
    }

    fn config(&self, id: &[u8]) -> Option<ChannelConfig> {
        if let Ok(name) = core::str::from_utf8(id) {
            if let Some(config) = self.standard.borrow().get(name) {
                return Some(config);
            }
        }
        self.map.get(id).map(|state| state.config)
    }

    fn set_config(&mut self, id: &[u8], config: ChannelConfig) -> bool {
        if let Ok(name) = core::str::from_utf8(id) {
            if self.standard.borrow_mut().set(name, config) {
                return true;
            }
        }
        let Some(state) = self.map.get_mut(id) else {
            return false;
        };
        state.config = config;
        true
    }

    /// Open `path` for `mode` (`r`/`w`/`a`/`r+`/`w+`/`a+`), returning the id.
    pub(crate) fn open(
        &mut self,
        path: &str,
        access: OpenAccess,
        version: tcl_dialect::TclVersion,
    ) -> std::io::Result<Vec<u8>> {
        let config = ChannelConfig::for_open_access(version, self.system_encoding.get(), access);
        let mut opts = OpenOptions::new();
        opts.read(access.is_readable())
            .write(access.is_writable())
            .append(access.appends())
            .truncate(access.truncates())
            .create(access.creates())
            .create_new(access.creates() && access.is_exclusive());
        let mut file = opts.open(path)?;
        // `Tcl_FSOpenFileChannel` starts an appending channel at the end.
        if access.appends() {
            file.seek(std::io::SeekFrom::End(0))?;
        }
        let reader: Option<Box<dyn ReadSeek>> = match (access.is_readable(), access.is_writable()) {
            (true, true) => Some(Box::new(BufReader::new(file.try_clone()?))),
            (true, false) => {
                return Ok(self.insert(ChanState {
                    reader: Some(Box::new(BufReader::new(file))),
                    writer: None,
                    eof: false,
                    config,
                }));
            }
            _ => None,
        };
        Ok(self.insert(ChanState {
            reader,
            writer: Some(file),
            eof: false,
            config,
        }))
    }

    /// Register an already-built channel state, returning its `fileN` id.
    fn insert(&mut self, state: ChanState) -> Vec<u8> {
        self.next += 1;
        let id = format!("file{}", self.next).into_bytes();
        self.map.insert(id.clone(), state);
        id
    }

    /// Register a read-only channel over an in-memory buffer (a file read whole
    /// from the host filesystem capability — the VFS read path).
    fn open_mem(
        &mut self,
        bytes: Vec<u8>,
        version: tcl_dialect::TclVersion,
        access: OpenAccess,
    ) -> Vec<u8> {
        self.insert(ChanState {
            reader: Some(Box::new(Cursor::new(bytes))),
            writer: None,
            eof: false,
            config: ChannelConfig::for_open_access(version, self.system_encoding.get(), access),
        })
    }
}

/// Register the channel commands.
pub fn install(interp: &mut Interp) {
    interp.register_stock_builtin(b"open", open_cmd);
    interp.register_stock_builtin(b"close", close_cmd);
    interp.register_stock_builtin(b"read", read_cmd);
    interp.register_stock_builtin(b"gets", gets_cmd);
    interp.register_stock_builtin(b"puts", puts_cmd);
    interp.register_stock_builtin(b"flush", flush_cmd);
    interp.register_stock_builtin(b"eof", eof_cmd);
    interp.register_stock_builtin(b"fconfigure", fconfigure_cmd);
    interp.register_stock_builtin(b"fblocked", fblocked_cmd);
    interp.register_stock_builtin(b"seek", seek_cmd);
    interp.register_stock_builtin(b"tell", tell_cmd);
    interp.register_stock_builtin(b"chan", chan_cmd);
}

/// `chan subcommand ?arg ...?` — the core channel ensemble. Its subcommand set
/// (and their order) is C's, so the "unknown or ambiguous subcommand" error and
/// unique-prefix resolution match (`chan pu` is ambiguous between `push`/`puts`).
/// The subcommands the embedded runtime backs forward to the corresponding
/// channel command (the resolved subcommand word sits in `argv[0]`, which those
/// handlers ignore); the event-driven / reflected / stacked-channel ones it does
/// not provide report that.
fn chan_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    const SUBS: &[&[u8]] = &[
        b"blocked",
        b"close",
        b"configure",
        b"copy",
        b"create",
        b"eof",
        b"event",
        b"flush",
        b"gets",
        b"isbinary",
        b"names",
        b"pending",
        b"pipe",
        b"pop",
        b"postevent",
        b"push",
        b"puts",
        b"read",
        b"seek",
        b"tell",
        b"truncate",
    ];
    if argv.len() < 2 {
        return interp.wrong_args(b"chan subcommand ?arg ...?");
    }
    let sub = obj_bytes(argv[1]);
    // `isbinary` is Tcl 9 and `pipe`/`pop`/`push` 8.6, so the table follows the
    // emulated release rather than pinning 9.0's for every pin.
    let names = crate::environment::release_subcommands(
        interp.native_ensemble_profile_name(),
        "chan",
        SUBS,
    );
    let Some(idx) = tcl_cmd_core::ensemble::resolve_subcommand(names, &sub, true) else {
        // The whole sentence, not just its enumeration, is the owner's.
        return interp.set_error(&tcl_cmd_core::ensemble::unknown_subcommand_message(
            names,
            &sub,
            true,
            b"::tcl::chan",
        ));
    };
    // `argv[1..]` is `subcommand args…`; each target reads its arguments from
    // `argv[1..]` and uses `argv[0]` (the subcommand word) only for error text.
    let rest = &argv[1..];
    match names[idx] {
        b"blocked" => fblocked_cmd(interp, rest),
        b"close" => close_cmd(interp, rest),
        b"configure" => fconfigure_cmd(interp, rest),
        b"eof" => eof_cmd(interp, rest),
        b"flush" => flush_cmd(interp, rest),
        b"gets" => gets_cmd(interp, rest),
        b"puts" => puts_cmd(interp, rest),
        b"read" => read_cmd(interp, rest),
        b"seek" => seek_cmd(interp, rest),
        b"tell" => tell_cmd(interp, rest),
        other => {
            let mut m = b"chan ".to_vec();
            m.extend_from_slice(other);
            m.extend_from_slice(b" is not supported under the WASM runtime");
            interp.set_error(&m)
        }
    }
}

/// Whether the channel named `id` in `interp` is a standard one, or `None`
/// where there is no such channel.
pub(crate) fn standard_channel(interp: &Interp, id: &[u8]) -> Option<bool> {
    let channels = interp.channels.borrow();
    channels.config(id)?;
    Some(!channels.map.contains_key(id))
}

fn no_channel(interp: &mut Interp, id: &[u8]) -> Code {
    interp.report_cmd_error(missing_channel_error(id))
}

/// A channel operation's outcome, produced *inside* the `channels` borrow scope
/// and translated to a result/error *after* the borrow drops — the `RefMut`
/// guard holds a shared borrow of `interp`, so its methods can't be called while
/// the channel state is borrowed.
enum ChanOp {
    Bytes(Vec<u8>),
    NoChannel,
    WriteOnly,
    Io(std::io::Error),
}

/// The string read `bytes` are under channel `id`'s `-encoding`. Jim's
/// channels convert nothing.
fn channel_text(interp: &Interp, id: &[u8], bytes: Vec<u8>) -> Result<Vec<u8>, CmdError> {
    let config = interp.channels.borrow().config(id);
    match config {
        Some(config) if !is_jim(interp) => decode_input(
            &String::from_utf8_lossy(id),
            &bytes,
            config,
            interp.runtime_version(),
        )
        .map(String::into_bytes),
        _ => Ok(bytes),
    }
}

fn is_jim(interp: &Interp) -> bool {
    interp
        .native_invocation_dialect()
        .native_jim_enum_protocol()
        .is_some()
}

/// Whether channel `id` gives each byte as the character of its number.
fn reads_bytes(interp: &Interp, id: &[u8]) -> bool {
    !is_jim(interp)
        && interp.channels.borrow().config(id).is_some_and(|config| {
            matches!(
                config.encoding,
                ChannelEncoding::Iso88591 | ChannelEncoding::Tcl8Binary
            )
        })
}

/// Translate a [`ChanOp`] into a completion code (the channel was addressed by
/// `id`), after the `channels` borrow has been released.
fn finish_chan(interp: &mut Interp, id: &[u8], op: ChanOp) -> Code {
    match op {
        ChanOp::Bytes(b) if reads_bytes(interp, id) => interp.set_result_byte_array(&b),
        ChanOp::Bytes(b) => match channel_text(interp, id, b) {
            Ok(text) => {
                interp.set_result_bytes(&text);
                Code::Ok
            }
            Err(error) => interp.report_cmd_error(error),
        },
        ChanOp::NoChannel => no_channel(interp, id),
        ChanOp::WriteOnly => not_readable(interp, id),
        ChanOp::Io(e) => io_error(interp, &e),
    }
}

/// `channel "…" wasn't opened for reading` — C's refusal (no `-errorcode`) to
/// read a channel without `TCL_READABLE`.
fn not_readable(interp: &mut Interp, id: &[u8]) -> Code {
    let mut m = b"channel \"".to_vec();
    m.extend_from_slice(id);
    m.extend_from_slice(b"\" wasn't opened for reading");
    interp.set_error(&m)
}

/// Whether `id` names a channel opened only for writing (a write-only file or
/// `stdout`/`stderr`).
fn is_write_only(channels: &ChannelTable, id: &[u8]) -> bool {
    match channels.map.get(id) {
        Some(state) => state.reader.is_none(),
        None => matches!(id, b"stdout" | b"stderr"),
    }
}

fn io_error(interp: &mut Interp, e: &std::io::Error) -> Code {
    use std::io::ErrorKind;
    interp.set_error(match e.kind() {
        ErrorKind::NotFound => b"no such file or directory",
        ErrorKind::PermissionDenied => b"permission denied",
        _ => b"I/O error",
    })
}

fn open_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 || argv.len() > 4 {
        return interp.wrong_args(b"open fileName ?access? ?permissions?");
    }
    let path = obj_bytes(argv[1]);
    let mode = argv
        .get(2)
        .map(|&a| obj_bytes(a))
        .unwrap_or_else(|| b"r".to_vec());
    let Ok(path_s) = core::str::from_utf8(&path) else {
        return interp.set_error(b"invalid file name");
    };
    let mode_string = String::from_utf8_lossy(&mode);
    let version = interp.runtime_version();
    let access = match resolve_open_access_mode(version, &mode_string) {
        Ok(access) => access,
        Err(error) => return interp.report_cmd_error(error),
    };
    let opened = interp.channels.borrow_mut().open(path_s, access, version);
    match opened {
        Ok(id) => {
            interp.set_result_bytes(&id);
            Code::Ok
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // No real file. On a host with no native filesystem (wasm), the file
            // may live in the host filesystem capability (the embedded-stdlib
            // VFS). For read modes, read it whole and back the channel with that
            // buffer. Native is unaffected — `std::fs` succeeded there, or the
            // file genuinely does not exist (the VFS read then fails too).
            let read_only = access.is_readable() && !access.is_writable();
            let vfs_bytes = if read_only {
                interp
                    .host()
                    .filesystem()
                    .and_then(|fs| fs.read(path_s).ok())
            } else {
                None
            };
            match vfs_bytes {
                Some(bytes) => {
                    let id = interp
                        .channels
                        .borrow_mut()
                        .open_mem(bytes, version, access);
                    interp.set_result_bytes(&id);
                    Code::Ok
                }
                None => {
                    let mut m = b"couldn't open \"".to_vec();
                    m.extend_from_slice(&path);
                    m.extend_from_slice(b"\": no such file or directory");
                    interp.set_error(&m)
                }
            }
        }
        Err(e) => io_error(interp, &e),
    }
}

fn close_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        return interp.wrong_args(b"close channel ?direction?");
    }
    let id = obj_bytes(argv[1]);
    let removed = interp.channels.borrow_mut().map.remove(&id);
    if let Some(mut st) = removed {
        if let Some(w) = st.writer.as_mut() {
            let _ = w.flush();
        }
        interp.set_result_bytes(b"");
        Code::Ok
    } else {
        no_channel(interp, &id)
    }
}

fn read_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    // read ?-nonewline? channelId   |   read channelId ?numChars?
    let (nonewline, id_idx) = if argv.get(1).map(|&a| obj_bytes(a)) == Some(b"-nonewline".to_vec())
    {
        (true, 2)
    } else {
        (false, 1)
    };
    let Some(&id_obj) = argv.get(id_idx) else {
        return interp.wrong_args(b"read channel ?numChars?\" or \"read ?-nonewline? channel");
    };
    let id = obj_bytes(id_obj);
    // C finds a readable channel before reading the count; a missing or
    // write-only one is reported below.
    if is_write_only(&interp.channels.borrow(), &id) {
        return not_readable(interp, &id);
    }
    let readable = interp.channels.borrow().map.contains_key(&id);
    let nchars = match argv.get(id_idx + 1).filter(|_| readable) {
        None => None,
        Some(&a) => match crate::typed_value::wide_int(a).map(usize::try_from) {
            Ok(Ok(n)) => Some(n),
            _ => {
                let mut m = b"expected non-negative integer but got \"".to_vec();
                m.extend_from_slice(&obj_bytes(a));
                m.push(b'"');
                return interp.error_with_code(&m, b"TCL VALUE NUMBER");
            }
        },
    };
    let version = interp.runtime_version();
    let op = {
        let mut channels = interp.channels.borrow_mut();
        match channels.map.get_mut(&id) {
            None => ChanOp::NoChannel,
            Some(st) => match st.reader.as_mut() {
                None => ChanOp::WriteOnly,
                Some(reader) => {
                    let read = |limit: usize| {
                        let mut bytes = Vec::new();
                        reader
                            .take(limit as u64)
                            .read_to_end(&mut bytes)
                            .map(|_| bytes)
                    };
                    let count = nchars.unwrap_or(usize::MAX);
                    match read_characters(count, st.config, version, read) {
                        Err(e) => ChanOp::Io(e),
                        Ok((mut buf, ended)) => {
                            st.eof = ended;
                            if nonewline && buf.last() == Some(&b'\n') {
                                buf.pop();
                            }
                            ChanOp::Bytes(buf)
                        }
                    }
                }
            },
        }
    };
    finish_chan(interp, &id, op)
}

fn gets_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 || argv.len() > 3 {
        return interp.wrong_args(b"gets channel ?varName?");
    }
    let id = obj_bytes(argv[1]);
    if is_write_only(&interp.channels.borrow(), &id) {
        return not_readable(interp, &id);
    }
    // Read the line inside the borrow scope; `n == usize::MAX` flags EOF/no-line.
    enum Gets {
        Line(Vec<u8>, usize),
        NoChannel,
        WriteOnly,
        Io(std::io::Error),
    }
    let g = {
        let mut channels = interp.channels.borrow_mut();
        match channels.map.get_mut(&id) {
            None => Gets::NoChannel,
            Some(st) => match st.reader.as_mut() {
                None => Gets::WriteOnly,
                Some(reader) => {
                    let mut line = Vec::new();
                    match reader.read_until(b'\n', &mut line) {
                        Err(e) => Gets::Io(e),
                        Ok(n) => {
                            // A last line with no newline also meets the end.
                            if line.last() != Some(&b'\n') {
                                st.eof = true;
                            }
                            if line.last() == Some(&b'\n') {
                                line.pop();
                                if line.last() == Some(&b'\r') {
                                    line.pop();
                                }
                            }
                            Gets::Line(line, n)
                        }
                    }
                }
            },
        }
    };
    let (line, n) = match g {
        Gets::NoChannel => return no_channel(interp, &id),
        Gets::WriteOnly => return not_readable(interp, &id),
        Gets::Io(e) => return io_error(interp, &e),
        Gets::Line(line, n) => match channel_text(interp, &id, line) {
            Ok(line) => (line, n),
            Err(error) => return interp.report_cmd_error(error),
        },
    };
    if argv.len() == 3 {
        // gets chan var → set var to the line, return its length (or -1 at EOF).
        let var = obj_bytes(argv[2]);
        if let Some(c) = interp.const_write_check(&var) {
            return c;
        }
        let o = crate::interp::new_string(&line);
        let characters = ValueOps::native_char_len(interp, &o).unwrap_or(line.len());
        if let Err(e) = interp.var_set(&var, o) {
            crate::interp::drop_fresh(o);
            return crate::builtins::var_error(interp, &var, e);
        }
        let len = if n == 0 { -1 } else { characters as i64 };
        interp.set_result_bytes(len.to_string().as_bytes());
    } else {
        interp.set_result_bytes(&line);
    }
    Code::Ok
}

/// `puts ?-nonewline? ?channelId? string` — to stdout/stderr or a file channel.
pub(crate) fn puts_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let usage = b"puts ?-nonewline? ?channel? string";
    let mut rest = &argv[1..];
    let mut newline = true;
    if let Some(&first) = rest.first() {
        let nonewline = if interp
            .native_invocation_dialect()
            .native_jim_enum_protocol()
            .is_some()
        {
            const FLAG: &[&str] = &["-nonewline"];
            let table =
                tcl_native_model::native_index_lookup::NativeStaticIndexTable::supported_backend(
                    FLAG,
                );
            match interp.native_jim_compare_immediate(first, &table, 0) {
                Ok(matched) => matched,
                Err(error) => return interp.report_cmd_error(error.into()),
            }
        } else {
            obj_bytes(first) == b"-nonewline"
        };
        if nonewline {
            newline = false;
            rest = &rest[1..];
        }
    }
    let (chan, string) = match rest {
        [s] => (b"stdout".to_vec(), obj_bytes(*s)),
        [ch, s] => (obj_bytes(*ch), obj_bytes(*s)),
        _ => return interp.wrong_args(usage),
    };
    let config = interp.channels.borrow().config(&chan);
    let Some(config) = config else {
        return no_channel(interp, &chan);
    };
    if chan == b"stdin" {
        return interp.set_error(b"channel \"stdin\" wasn't opened for writing");
    }
    let encoded = encode_output_bytes(&string, newline, config, interp.runtime_version());
    enum RawWrite {
        Done(std::io::Result<()>),
        NotWritable,
        NoChannel,
    }
    let write_result = match chan.as_slice() {
        b"stdout" => {
            write_std(interp, &encoded.bytes, false);
            RawWrite::Done(Ok(()))
        }
        b"stderr" => {
            write_std(interp, &encoded.bytes, true);
            RawWrite::Done(Ok(()))
        }
        _ => {
            let mut channels = interp.channels.borrow_mut();
            match channels.map.get_mut(&chan) {
                Some(state) => match state.writer.as_mut() {
                    Some(writer) => {
                        // A read-write channel's reader may have buffered past
                        // the logical offset; seeking it there drops the
                        // read-ahead, so the write lands where Tcl's would.
                        let synced = state.reader.as_mut().map_or(Ok(0), |reader| {
                            let at = reader.stream_position()?;
                            reader.seek(std::io::SeekFrom::Start(at))
                        });
                        RawWrite::Done(synced.and_then(|_| writer.write_all(&encoded.bytes)))
                    }
                    None => RawWrite::NotWritable,
                },
                None => RawWrite::NoChannel,
            }
        }
    };
    let write_result = match write_result {
        RawWrite::Done(result) => result,
        RawWrite::NotWritable => {
            return interp.set_error(
                format!(
                    "channel \"{}\" wasn't opened for writing",
                    String::from_utf8_lossy(&chan)
                )
                .as_bytes(),
            );
        }
        RawWrite::NoChannel => return no_channel(interp, &chan),
    };
    if write_result.is_err() {
        return interp.set_error(b"error writing to channel");
    }
    if let Some(error) = encoded.error {
        return interp.report_cmd_error(channel_output_error(&name_for_error(&chan), error));
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

fn name_for_error(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `puts` to a standard sink (`stdout`/`stderr`) via the host's StdIo capability.
/// Infallible at this layer — a console sink swallows write errors (the prior
/// `std::io::stdout()` path's `EPIPE` was likewise effectively unobserved).
fn write_std(interp: &Interp, bytes: &[u8], err: bool) {
    let host = interp.host();
    let stdio = host.stdio();
    if err {
        stdio.write_stderr(bytes);
    } else {
        stdio.write_stdout(bytes);
    }
}

fn flush_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        return interp.wrong_args(b"flush channel");
    }
    let id = obj_bytes(argv[1]);
    match id.as_slice() {
        b"stdout" => interp.host().stdio().flush_stdout(),
        b"stderr" => interp.host().stdio().flush_stderr(),
        _ => {
            let found = {
                let mut channels = interp.channels.borrow_mut();
                match channels.map.get_mut(&id) {
                    Some(st) => {
                        if let Some(w) = st.writer.as_mut() {
                            let _ = w.flush();
                        }
                        true
                    }
                    None => false,
                }
            };
            if !found {
                return no_channel(interp, &id);
            }
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

fn eof_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        return interp.wrong_args(b"eof channel");
    }
    let id = obj_bytes(argv[1]);
    let eof = interp.channels.borrow().map.get(&id).map(|st| st.eof);
    match eof {
        Some(eof) => {
            interp.set_result_bytes(if eof { b"1" } else { b"0" });
            Code::Ok
        }
        None => no_channel(interp, &id),
    }
}

/// `fconfigure channelId ?option ?value? ...?` — the registry resolves the
/// dialect-specific option surface and the shared command owner applies it.
fn fconfigure_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        return interp.wrong_args(b"fconfigure channel ?-option value ...?");
    }
    let id = obj_bytes(argv[1]);
    let Some(mut config) = interp.channels.borrow().config(&id) else {
        return no_channel(interp, &id);
    };
    let version = interp.runtime_version();
    let name = String::from_utf8_lossy(&id);
    match &argv[2..] {
        [] => {
            interp.set_result_bytes(config_list(version, &name, config).as_bytes());
            Code::Ok
        }
        [option] => {
            let word = obj_bytes(*option);
            let word = String::from_utf8_lossy(&word);
            match tcl_registry::resolve_fconfigure_option(interp.dialect_profile(), &word) {
                Ok(option) => {
                    interp.set_result_bytes(config_value(option, &name, config).as_bytes());
                    Code::Ok
                }
                Err(error) => interp.report_cmd_error(error),
            }
        }
        pairs if pairs.len() % 2 == 0 => {
            for pair in pairs.chunks_exact(2) {
                let option_word = obj_bytes(pair[0]);
                let option_word = String::from_utf8_lossy(&option_word);
                let option = match tcl_registry::resolve_fconfigure_option(
                    interp.dialect_profile(),
                    &option_word,
                ) {
                    Ok(option) => option,
                    Err(error) => return interp.report_cmd_error(error),
                };
                let value = obj_bytes(pair[1]);
                let value = String::from_utf8_lossy(&value);
                let configured = set_config_value(version, &mut config, option, &value);
                let _ = interp.channels.borrow_mut().set_config(&id, config);
                if let Err(error) = configured {
                    return interp.report_cmd_error(error);
                }
            }
            interp.set_result_bytes(b"");
            Code::Ok
        }
        _ => interp.wrong_args(b"fconfigure channel ?-option value ...?"),
    }
}

fn fblocked_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        return interp.wrong_args(b"fblocked channel");
    }
    interp.set_result_bytes(b"0");
    Code::Ok
}

/// `seek`'s origin word, in C table order (`originOptions[]`, `tclIOCmd.c`):
/// `Tcl_GetIndexFromObj(…, "origin", 0)`, so `s`/`c`/`e` abbreviate, the empty
/// word — a prefix of all three — is `ambiguous origin ""`, and the offending
/// word is quoted in the message.
const SEEK_ORIGINS: tcl_cmd_core::prefix::OptionTable<'static, &[u8]> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("origin", &[b"start", b"current", b"end"]);

fn seek_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    use std::io::SeekFrom;
    if argv.len() < 3 || argv.len() > 4 {
        return interp.wrong_args(b"seek channel offset ?origin?");
    }
    let id = obj_bytes(argv[1]);
    // C finds the channel before reading the offset as a wide integer; a
    // missing channel is reported below.
    let offset = if interp.channels.borrow().map.contains_key(&id) {
        match crate::typed_value::wide_int(argv[2]) {
            Ok(offset) => offset,
            Err(error) => return interp.report_typed_error(&error),
        }
    } else {
        0
    };
    let origin = match argv.get(3) {
        None => 0,
        Some(&a) => match interp.native_index_operand(
            a,
            &tcl_native_model::native_index_lookup::NativeStaticIndexTable::supported_backend_bytes(
                SEEK_ORIGINS.names(),
            ),
            false,
            "origin",
        ) {
            Ok(i) => i,
            Err(error) => return interp.report_cmd_error(error),
        },
    };
    let from = match origin {
        1 => SeekFrom::Current(offset),
        2 => SeekFrom::End(offset),
        _ => SeekFrom::Start(offset.max(0) as u64),
    };
    let op = {
        let mut channels = interp.channels.borrow_mut();
        match channels.map.get_mut(&id) {
            None => ChanOp::NoChannel,
            Some(st) => {
                let r = if let Some(rd) = st.reader.as_mut() {
                    rd.seek(from)
                } else if let Some(w) = st.writer.as_mut() {
                    w.seek(from)
                } else {
                    Ok(0)
                };
                match r {
                    Ok(_) => {
                        st.eof = false;
                        ChanOp::Bytes(Vec::new())
                    }
                    Err(e) => ChanOp::Io(e),
                }
            }
        }
    };
    finish_chan(interp, &id, op)
}

fn tell_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        return interp.wrong_args(b"tell channel");
    }
    let id = obj_bytes(argv[1]);
    let pos = {
        let mut channels = interp.channels.borrow_mut();
        match channels.map.get_mut(&id) {
            None => None,
            Some(st) => Some(if let Some(rd) = st.reader.as_mut() {
                rd.stream_position().unwrap_or(0)
            } else if let Some(w) = st.writer.as_mut() {
                w.stream_position().unwrap_or(0)
            } else {
                0
            }),
        }
    };
    match pos {
        Some(pos) => {
            interp.set_result_bytes(pos.to_string().as_bytes());
            Code::Ok
        }
        None => no_channel(interp, &id),
    }
}

#[cfg(test)]
mod tests {
    use crate::interp::{Code, Interp};

    fn ok(i: &mut Interp, src: &[u8]) -> Vec<u8> {
        assert_eq!(
            i.eval_str(src),
            Code::Ok,
            "eval {:?}",
            String::from_utf8_lossy(src)
        );
        i.result_bytes()
    }

    #[test]
    fn chan_ensemble_forwards_and_reports() {
        let mut i = Interp::new();
        let path = std::env::temp_dir().join(format!("tclrt_chan_ens_{}.txt", std::process::id()));
        let p = path.display();
        // Supported subcommands forward to the channel commands.
        ok(&mut i, format!("set f [open {p} w]").as_bytes());
        ok(&mut i, b"chan puts $f {via chan}");
        ok(&mut i, b"chan close $f");
        ok(&mut i, format!("set f [open {p} r]").as_bytes());
        assert_eq!(ok(&mut i, b"chan gets $f"), b"via chan");
        assert_eq!(ok(&mut i, b"chan eof $f"), b"0");
        ok(&mut i, b"chan close $f");
        // Unknown subcommand → the full C error + subcommand list.
        assert_eq!(i.eval_str(b"chan badcmd"), Code::Error);
        assert!(
            i.result_bytes().starts_with(
                b"unknown or ambiguous subcommand \"badcmd\": must be blocked, close,"
            ),
            "{:?}",
            String::from_utf8_lossy(&i.result_bytes())
        );
        // `pu` is an ambiguous prefix (push / puts).
        assert_eq!(i.eval_str(b"chan pu"), Code::Error);
        assert!(i
            .result_bytes()
            .starts_with(b"unknown or ambiguous subcommand \"pu\""));
        // A recognised-but-unbacked subcommand reports rather than mis-dispatching.
        assert_eq!(i.eval_str(b"chan pipe"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            b"chan pipe is not supported under the WASM runtime"
        );
        assert_eq!(i.eval_str(b"chan"), Code::Error);
        let _ = std::fs::remove_file(&path);
    }

    /// `seek`'s origin word is a `Tcl_GetIndexFromObj(…,
    /// "origin", 0)` table (`originOptions[]`, `tclIOCmd.c`); C quotes the
    /// offending word in the message (`bad origin "x": must be …`),
    /// abbreviates `s`/`c`/`e`, and words the empty origin — a prefix of all
    /// three — `ambiguous`.
    ///
    /// tclsh 8.6.16 / 9.0.4:
    ///   seek $f 0 x  -> bad origin "x": must be start, current, or end
    ///   seek $f 0 {} -> ambiguous origin "": must be start, current, or end
    ///   seek $f 0 e; tell $f -> the file size
    ///   chan seek $f 0 x -> bad origin "x": must be start, current, or end
    #[test]
    fn seek_origin_resolves_like_tcl_get_index_from_obj() {
        const MUST: &str = "must be start, current, or end";
        let mut i = Interp::new();
        let path = std::env::temp_dir().join(format!("tclrt_seek_{}.txt", std::process::id()));
        let p = path.display();
        ok(&mut i, format!("set f [open {p} w]").as_bytes());
        ok(&mut i, b"puts -nonewline $f abcdef");
        ok(&mut i, b"close $f");
        ok(&mut i, format!("set f [open {p} r]").as_bytes());
        assert_eq!(i.eval_str(b"seek $f 0 x"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            format!("bad origin \"x\": {MUST}").as_bytes()
        );
        assert_eq!(i.eval_str(b"seek $f 0 {}"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            format!("ambiguous origin \"\": {MUST}").as_bytes()
        );
        assert_eq!(i.eval_str(b"chan seek $f 0 x"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            format!("bad origin \"x\": {MUST}").as_bytes()
        );
        // Abbreviations resolve.
        ok(&mut i, b"seek $f 0 e");
        assert_eq!(ok(&mut i, b"tell $f"), b"6");
        ok(&mut i, b"seek $f 2 s");
        assert_eq!(ok(&mut i, b"tell $f"), b"2");
        ok(&mut i, b"seek $f 1 c");
        assert_eq!(ok(&mut i, b"tell $f"), b"3");
        ok(&mut i, b"close $f");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn open_write_read_gets_eof() {
        let mut i = Interp::new();
        let path = std::env::temp_dir().join(format!("tclrt_chan_{}.txt", std::process::id()));
        let p = path.display();
        ok(&mut i, format!("set f [open {p} w]").as_bytes());
        ok(&mut i, b"puts $f {line one}");
        ok(&mut i, b"puts -nonewline $f partial");
        ok(&mut i, b"close $f");
        // read back: gets the first line, then read the rest.
        ok(&mut i, format!("set f [open {p} r]").as_bytes());
        assert_eq!(ok(&mut i, b"gets $f"), b"line one");
        assert_eq!(ok(&mut i, b"eof $f"), b"0");
        assert_eq!(ok(&mut i, b"read $f"), b"partial");
        assert_eq!(ok(&mut i, b"eof $f"), b"1");
        ok(&mut i, b"close $f");
        // gets with a var returns the line length (or -1 at eof).
        ok(&mut i, format!("set f [open {p} r]").as_bytes());
        assert_eq!(ok(&mut i, b"gets $f line"), b"8");
        assert_eq!(ok(&mut i, b"set line"), b"line one");
        assert_eq!(ok(&mut i, b"gets $f line"), b"7"); // "partial"
        assert_eq!(ok(&mut i, b"gets $f line"), b"-1"); // eof
        ok(&mut i, b"close $f");
        std::fs::remove_file(&path).ok();
    }

    /// `r+`, `w+`, `a+` and the `RDWR` access lists both read and write one
    /// shared offset (tclsh 8.6.18/9.0.4/9.1.0 agree on every result here).
    #[test]
    fn read_write_modes_read_and_write() {
        let mut i = Interp::new();
        let path = std::env::temp_dir().join(format!("tclrt_chan_rw_{}.txt", std::process::id()));
        let p = path.display();
        let cases: &[(&str, &str, &[u8])] = &[
            ("w", "puts -nonewline $f hello; set r {}", b""),
            (
                "r+",
                "set r [read $f 2]; puts -nonewline $f XY; seek $f 0; append r | [read $f]",
                b"he|heXYo",
            ),
            (
                "r+",
                "puts -nonewline $f AB; seek $f 0; set r [read $f]",
                b"ABXYo",
            ),
            (
                "w+",
                "puts -nonewline $f new; seek $f 0; set r [read $f]",
                b"new",
            ),
            (
                "a+",
                "puts -nonewline $f +tail; seek $f 0; set r [read $f]",
                b"new+tail",
            ),
            ("a+", "set r [list [tell $f] [read $f]]", b"8 {}"),
            (
                "RDWR",
                "set r [read $f 3]; puts -nonewline $f Q; seek $f 0; append r | [read $f]",
                b"new|newQtail",
            ),
            (
                "{RDWR TRUNC}",
                "puts -nonewline $f zz; seek $f 0; set r [read $f]",
                b"zz",
            ),
            (
                "{RDWR APPEND}",
                "puts -nonewline $f +a; seek $f 0; set r [read $f]",
                b"zz+a",
            ),
            (
                "r+",
                "set r [list [gets $f] [eof $f]]; puts $f more; seek $f 0; lappend r [read $f]",
                b"zz+a 1 {zz+amore\n}",
            ),
            (
                "w+",
                "puts $f line1; puts $f line2; seek $f 0; set r [list [gets $f] [gets $f] [gets $f] [eof $f]]",
                b"line1 line2 {} 1",
            ),
            (
                "r+",
                "set r [gets $f]; puts -nonewline $f X; seek $f 0; append r | [read $f]",
                b"line1|line1\nXine2\n",
            ),
        ];
        for &(mode, body, expected) in cases {
            let script = format!("set f [open {p} {mode}]; {body}; close $f; set r");
            assert_eq!(ok(&mut i, script.as_bytes()), expected, "{mode}: {body}");
        }
        let script = format!(
            "set f [open {p} WRONLY]; set r [catch {{gets $f}} m]; close $f; list $r $m $f"
        );
        let got = String::from_utf8(ok(&mut i, script.as_bytes())).unwrap();
        let id = got.rsplit(' ').next().unwrap();
        assert_eq!(
            got,
            format!("1 {{channel \"{id}\" wasn't opened for reading}} {id}")
        );
        assert_eq!(i.eval_str(b"read stdout"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            b"channel \"stdout\" wasn't opened for reading"
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn unknown_channel_errors() {
        let mut i = Interp::new();
        assert_eq!(i.eval_str(b"gets nosuchchan"), Code::Error);
        assert_eq!(i.eval_str(b"close bogus"), Code::Error);
    }
}
