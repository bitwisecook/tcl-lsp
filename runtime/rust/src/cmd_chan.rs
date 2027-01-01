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
use std::io::{BufRead, BufReader, Cursor, Seek, Write};
use std::rc::Rc;

use tcl_cmd_core::channel::input::{read_input, Extent, Input, InputState, InputValue};
use tcl_cmd_core::channel::{
    buffered_input, channel_input_error, channel_not_found, channel_output_error, close_side,
    config_list, config_value, encode_output_bytes, pending_mode, read_count,
    resolve_open_access_mode, set_config_value, truncation_error, truncation_length, ChannelConfig,
    ChannelDirection, OpenAccess, ReadCount, StandardChannelConfigs, StandardChannelSet,
};
use tcl_cmd_core::encoding::Encoding;
use tcl_platform::HostError;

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
    input: InputState,
    config: ChannelConfig,
}

/// The interpreter's channel table (`fileN` → state). `interp share` gives
/// another interpreter the same state, so the id counter is process state.
pub struct ChannelTable {
    map: BTreeMap<Vec<u8>, Rc<RefCell<ChanState>>>,
    next: Rc<Cell<usize>>,
    /// The standard channels this interpreter can name.
    open_standard: StandardChannelSet,
    standard: Rc<RefCell<StandardChannelConfigs>>,
    system_encoding: Rc<Cell<Encoding>>,
    owns_process_state: bool,
}

impl ChannelTable {
    pub(crate) fn new(version: tcl_dialect::TclVersion, system: Encoding) -> Self {
        Self {
            map: BTreeMap::new(),
            next: Rc::new(Cell::new(0)),
            open_standard: StandardChannelSet::ALL,
            standard: Rc::new(RefCell::new(StandardChannelConfigs::new(version, system))),
            system_encoding: Rc::new(Cell::new(system)),
            owns_process_state: true,
        }
    }

    pub(crate) fn share_process_state_from(&mut self, parent: &Self) {
        self.standard = Rc::clone(&parent.standard);
        self.next = Rc::clone(&parent.next);
        self.open_standard = parent.open_standard;
        self.system_encoding = Rc::clone(&parent.system_encoding);
        self.owns_process_state = false;
    }

    pub(crate) fn reset_process_state_if_owner(
        &self,
        version: tcl_dialect::TclVersion,
        system: Encoding,
    ) {
        if self.owns_process_state {
            self.system_encoding.set(system);
            *self.standard.borrow_mut() = StandardChannelConfigs::new(version, system);
        }
    }

    /// Take the defaults of `version`. `encodings` are the ones the old
    /// release and the new one start with; one that a script chose stays.
    pub(crate) fn follow_release_if_owner(
        &self,
        version: tcl_dialect::TclVersion,
        encodings: (Encoding, Encoding),
    ) {
        if self.owns_process_state {
            if self.system_encoding.get() == encodings.0 {
                self.system_encoding.set(encodings.1);
            }
            *self.standard.borrow_mut() =
                StandardChannelConfigs::new(version, self.system_encoding.get());
        }
    }

    pub(crate) fn system_encoding(&self) -> Encoding {
        self.system_encoding.get()
    }

    pub(crate) fn set_system_encoding(&self, version: tcl_dialect::TclVersion, encoding: Encoding) {
        self.system_encoding.set(encoding);
        self.standard.borrow_mut().follow_system(version, encoding);
    }

    /// Every channel the interpreter can name, the standard ones first.
    pub(crate) fn names(&self) -> Vec<Vec<u8>> {
        [&b"stdin"[..], b"stdout", b"stderr"]
            .into_iter()
            .filter(|&name| self.names_standard(name) && !self.map.contains_key(name))
            .map(<[u8]>::to_vec)
            .chain(self.map.keys().cloned())
            .collect()
    }

    /// Forget the standard channels, as `Tcl_MakeSafe` does.
    pub(crate) fn close_standard(&mut self) {
        self.open_standard = StandardChannelSet::NONE;
    }

    fn names_standard(&self, id: &[u8]) -> bool {
        core::str::from_utf8(id).is_ok_and(|name| self.open_standard.contains(name))
    }

    fn get(&self, id: &[u8]) -> Option<Rc<RefCell<ChanState>>> {
        self.map.get(id).cloned()
    }

    /// Whether the interpreter knows a channel called `id`.
    pub(crate) fn contains(&self, id: &[u8]) -> bool {
        self.names_standard(id) || self.map.contains_key(id)
    }

    /// Let this interpreter use the channel `from` knows as `id`.
    pub(crate) fn share_from(&mut self, from: &Self, id: &[u8]) {
        if let Some(state) = from.get(id) {
            self.map.insert(id.to_vec(), state);
        } else if let Ok(name) = core::str::from_utf8(id) {
            self.open_standard.insert(name);
        }
    }

    /// What closing `id` still has to write, when no other interpreter shares
    /// the channel.
    fn last_output(&self, id: &[u8]) -> Option<Vec<u8>> {
        let state = self.map.get(id)?;
        let ending = state.borrow().config.closing_output();
        (Rc::strong_count(state) == 1 && !ending.is_empty()).then_some(ending)
    }

    /// Drop this interpreter's hold on `id`; the last one closes a file.
    pub(crate) fn release(&mut self, id: &[u8]) -> bool {
        core::str::from_utf8(id).is_ok_and(|name| self.open_standard.remove(name))
            || self.map.remove(id).is_some()
    }

    pub(crate) fn config(&self, id: &[u8]) -> Option<ChannelConfig> {
        if self.names_standard(id) {
            let name = core::str::from_utf8(id).ok()?;
            return self.standard.borrow().get(name);
        }
        self.map.get(id).map(|state| state.borrow().config)
    }

    fn set_config(&mut self, id: &[u8], config: ChannelConfig) -> bool {
        if self.names_standard(id) {
            return core::str::from_utf8(id)
                .is_ok_and(|name| self.standard.borrow_mut().set(name, config));
        }
        let Some(state) = self.map.get(id) else {
            return false;
        };
        state.borrow_mut().config = config;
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
        #[cfg(not(target_arch = "wasm32"))]
        let mut file = tcl_host_native::open_file(&opts, path)?;
        #[cfg(target_arch = "wasm32")]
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
                    input: InputState::default(),
                    config,
                }));
            }
            _ => None,
        };
        Ok(self.insert(ChanState {
            reader,
            writer: Some(file),
            input: InputState::default(),
            config,
        }))
    }

    /// Register an already-built channel state, returning its `fileN` id.
    fn insert(&mut self, state: ChanState) -> Vec<u8> {
        self.next.set(self.next.get() + 1);
        let id = format!("file{}", self.next.get()).into_bytes();
        self.map.insert(id.clone(), Rc::new(RefCell::new(state)));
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
            input: InputState::default(),
            config: ChannelConfig::for_open_access(version, self.system_encoding.get(), access),
        })
    }
}

/// Register the channel commands.
pub fn install(interp: &mut Interp) {
    interp.register_builtin(b"open", open_cmd);
    interp.register_builtin(b"close", close_cmd);
    interp.register_builtin(b"read", read_cmd);
    interp.register_builtin(b"gets", gets_cmd);
    interp.register_builtin(b"puts", puts_cmd);
    interp.register_builtin(b"flush", flush_cmd);
    interp.register_builtin(b"eof", eof_cmd);
    interp.register_builtin(b"fconfigure", fconfigure_cmd);
    interp.register_builtin(b"fblocked", fblocked_cmd);
    interp.register_builtin(b"seek", seek_cmd);
    interp.register_builtin(b"tell", tell_cmd);
    install_ensemble(interp);
}

type Handler = fn(&mut Interp, &[*mut TclObj]) -> Code;

/// The commands of the `chan` ensemble's members that have one here; the rest
/// report that they are missing.
const MEMBERS: &[(&str, Handler)] = &[
    ("blocked", fblocked_cmd),
    ("close", close_cmd),
    ("eof", eof_cmd),
    ("flush", flush_cmd),
    ("gets", gets_cmd),
    ("isbinary", isbinary_cmd),
    ("names", names_cmd),
    ("pending", pending_cmd),
    ("puts", puts_cmd),
    ("read", read_cmd),
    ("seek", seek_cmd),
    ("tell", tell_cmd),
    ("truncate", truncate_cmd),
];

fn install_ensemble(interp: &mut Interp) {
    for &(member, run) in MEMBERS {
        interp.register_builtin(format!("::tcl::chan::{member}").as_bytes(), run);
    }
    macro_rules! unsupported {
        ($($member:literal)*) => {$(
            interp.register_builtin(concat!("::tcl::chan::", $member).as_bytes(), |interp, _| {
                interp.set_error(
                    concat!("chan ", $member, " is not supported by this runtime").as_bytes(),
                )
            });
        )*};
    }
    unsupported!("copy" "create" "event" "pipe" "pop" "postevent" "push");
    let config = crate::ensemble::EnsembleConfig {
        ns: interp.ensure_global_namespace(b"::tcl::chan"),
        map: None,
        subcommands: None,
        prefixes: true,
        parameters: Vec::new(),
        unknown: Vec::new(),
    };
    interp.register_shipped_ensemble(b"chan", config, "chan");
}

/// The configuration of `id`, or the error that no channel has the name.
fn known_config(interp: &mut Interp, id: &[u8]) -> Result<ChannelConfig, Code> {
    let config = interp.channels.borrow().config(id);
    config.ok_or_else(|| no_channel(interp, id))
}

fn isbinary_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        return interp.wrong_args(b"chan isbinary channel");
    }
    match known_config(interp, &obj_bytes(argv[1])) {
        Ok(config) => {
            interp.set_result_bytes(if config.is_binary() { b"1" } else { b"0" });
            Code::Ok
        }
        Err(code) => code,
    }
}

fn names_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() > 2 {
        return interp.wrong_args(b"chan names ?pattern?");
    }
    crate::cmd_fs::channel_names(interp, argv.get(1).copied())
}

/// `chan pending mode channel`. Output is written at once, so none waits.
fn pending_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let &[_, mode, channel] = argv else {
        return interp.wrong_args(b"chan pending mode channelId");
    };
    let mode = match pending_mode(&String::from_utf8_lossy(&obj_bytes(mode))) {
        Ok(mode) => mode,
        Err(error) => return interp.report_cmd_error(error),
    };
    let id = obj_bytes(channel);
    let config = match known_config(interp, &id) {
        Ok(config) => config,
        Err(code) => return code,
    };
    let pending = if config.direction != mode && config.direction != ChannelDirection::Bidirectional
    {
        "-1".to_owned()
    } else if mode == ChannelDirection::Input {
        let state = interp.channels.borrow().get(&id);
        state
            .map_or(0, |state| state.borrow_mut().pending())
            .to_string()
    } else {
        "0".to_owned()
    };
    interp.set_result_bytes(pending.as_bytes());
    Code::Ok
}

/// `chan truncate channel ?length?`
fn truncate_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if !(2..=3).contains(&argv.len()) {
        return interp.wrong_args(b"chan truncate channelId ?length?");
    }
    let id = obj_bytes(argv[1]);
    if let Err(code) = known_config(interp, &id) {
        return code;
    }
    let length = match argv.get(2).map(|&word| crate::typed_value::wide_int(word)) {
        None => None,
        Some(Err(error)) => return interp.report_typed_error(&error),
        Some(Ok(length)) => match truncation_length(length) {
            Ok(length) => Some(length),
            Err(error) => return interp.report_cmd_error(error),
        },
    };
    let state = interp.channels.borrow().get(&id);
    let truncated = state.map_or(Err(HostError::Posix("EINVAL")), |state| {
        state.borrow_mut().truncate(length)
    });
    match truncated {
        Ok(()) => {
            interp.set_result_bytes(b"");
            Code::Ok
        }
        Err(error) => interp.report_cmd_error(truncation_error(
            &name_for_error(&id),
            &error,
            interp.runtime_version(),
        )),
    }
}

impl ChanState {
    fn position(&mut self) -> std::io::Result<u64> {
        match (&mut self.reader, &mut self.writer) {
            (Some(reader), _) => reader.stream_position(),
            (None, Some(writer)) => writer.stream_position(),
            (None, None) => Ok(0),
        }
    }

    /// The bytes C's buffer would hold.
    fn pending(&mut self) -> u64 {
        let Some(reader) = self.reader.as_mut().filter(|_| self.input.filled) else {
            return 0;
        };
        let here = reader.stream_position();
        let total = here.and_then(|here| {
            let end = reader.seek(std::io::SeekFrom::End(0))?;
            reader.seek(std::io::SeekFrom::Start(here))?;
            Ok((here, end))
        });
        total.map_or(0, |(here, end)| buffered_input(here, end))
    }

    /// Cut the file at `length`, or where the channel stands.
    fn truncate(&mut self, length: Option<u64>) -> Result<(), HostError> {
        let here = length.map_or_else(|| self.position(), Ok);
        let Some(writer) = &self.writer else {
            return Err(HostError::Posix("EINVAL"));
        };
        here.and_then(|length| writer.set_len(length))
            .map_err(|error| HostError::Io(error.to_string()))
    }
}

fn no_channel(interp: &mut Interp, id: &[u8]) -> Code {
    interp.report_cmd_error(channel_not_found(&name_for_error(id)))
}

/// A channel operation's outcome, produced *inside* the `channels` borrow scope
/// and translated to a result/error *after* the borrow drops — the `RefMut`
/// guard holds a shared borrow of `interp`, so its methods can't be called while
/// the channel state is borrowed.
enum ChanOp {
    Bytes(Vec<u8>),
    NoChannel,
    WriteOnly,
    /// Bytes the channel's `strict` profile refuses.
    Invalid,
    Io(std::io::Error),
}

/// Translate a [`ChanOp`] into a completion code (the channel was addressed by
/// `id`), after the `channels` borrow has been released.
fn finish_chan(interp: &mut Interp, id: &[u8], op: ChanOp) -> Code {
    match op {
        ChanOp::Bytes(b) => {
            interp.set_result_bytes(&b);
            Code::Ok
        }
        ChanOp::NoChannel => no_channel(interp, id),
        ChanOp::WriteOnly => not_readable(interp, id),
        ChanOp::Invalid => interp.report_cmd_error(channel_input_error(&name_for_error(id))),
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
        Some(state) => state.borrow().reader.is_none(),
        None => id != b"stdin" && channels.names_standard(id),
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
    let host = interp.host();
    let opened = match tcl_cmd_core::path::file_to_open(&path, version, host.env()) {
        Ok(name) => {
            let name = String::from_utf8_lossy(&name);
            interp.channels.borrow_mut().open(&name, access, version)
        }
        Err(error) => return interp.report_cmd_error(error),
    };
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
                None => couldnt_open(interp, path_s, &HostError::NotFound),
            }
        }
        Err(e) => couldnt_open(interp, path_s, &host_error(&e)),
    }
}

fn couldnt_open(interp: &mut Interp, name: &str, error: &HostError) -> Code {
    let failure = tcl_cmd_core::files::open_failure(name, error, interp.runtime_version());
    interp.report_cmd_error(failure)
}

#[cfg(not(target_arch = "wasm32"))]
fn host_error(error: &std::io::Error) -> HostError {
    tcl_host_native::map_io(error)
}

#[cfg(target_arch = "wasm32")]
fn host_error(error: &std::io::Error) -> HostError {
    use std::io::ErrorKind;
    match error.kind() {
        ErrorKind::NotFound => HostError::NotFound,
        ErrorKind::PermissionDenied => HostError::Permission,
        _ => HostError::Io(error.to_string()),
    }
}

fn close_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let sided = argv.len() == 3 && interp.runtime_version() >= tcl_dialect::TclVersion::V8_6;
    if argv.len() != 2 && !sided {
        return interp.wrong_args(b"close channelId");
    }
    let id = obj_bytes(argv[1]);
    if let Some(&side) = argv.get(2) {
        let config = match known_config(interp, &id) {
            Ok(config) => config,
            Err(code) => return code,
        };
        let side = String::from_utf8_lossy(&obj_bytes(side)).into_owned();
        if let Err(error) = close_side(&side, config.direction, false) {
            return interp.report_cmd_error(error);
        }
    }
    if let Some(ending) = {
        let channels = interp.channels.borrow();
        channels.last_output(&id)
    } {
        let _ = write_channel(interp, &id, &ending);
    }
    let known = interp.channels.borrow_mut().release(&id);
    if known {
        interp.set_result_bytes(b"");
        Code::Ok
    } else {
        no_channel(interp, &id)
    }
}

fn read_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    // read ?-nonewline? channelId   |   read channelId ?numChars?
    if !matches!(argv.len(), 2 | 3) {
        return interp.wrong_args(b"read channelId ?numChars?");
    }
    let (mut nonewline, id_idx) =
        if argv.get(1).map(|&a| obj_bytes(a)) == Some(b"-nonewline".to_vec()) {
            (true, 2)
        } else {
            (false, 1)
        };
    let Some(&id_obj) = argv.get(id_idx) else {
        return interp.wrong_args(b"read channelId ?numChars?");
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
        Some(&word) => {
            let word = String::from_utf8_lossy(&obj_bytes(word)).into_owned();
            match read_count(&word, interp.runtime_version()) {
                Ok(ReadCount::Characters(count)) => Some(count),
                Ok(ReadCount::NoNewline) => {
                    nonewline = true;
                    None
                }
                Err(error) => return interp.report_cmd_error(error),
            }
        }
    };
    let extent = nchars.map_or(Extent::All, Extent::Characters);
    let mut value = match read_channel(interp, &id, extent) {
        Ok(value) => value.unwrap_or_else(|| InputValue::Bytes(Vec::new())),
        Err(code) => return code,
    };
    if nonewline {
        value.drop_newline();
    }
    let value = input_object(&value);
    interp.set_result(value);
    Code::Ok
}

/// Read `extent` from the open channel `id`; `None` at the end of the file.
fn read_channel(
    interp: &mut Interp,
    id: &[u8],
    extent: Extent,
) -> Result<Option<InputValue>, Code> {
    let state = interp.channels.borrow().get(id);
    let read = match state.as_deref().map(RefCell::borrow_mut).as_deref_mut() {
        None => ChanOp::NoChannel,
        Some(ChanState { reader: None, .. }) => ChanOp::WriteOnly,
        Some(ChanState {
            reader: Some(reader),
            input,
            config,
            ..
        }) => match read_input(&mut **reader, input, *config, extent) {
            Ok(Input::Value(value)) => return Ok(Some(value)),
            Ok(Input::End) => return Ok(None),
            Ok(Input::Invalid) => ChanOp::Invalid,
            Err(error) => ChanOp::Io(error),
        },
    };
    Err(finish_chan(interp, id, read))
}

/// A fresh object for what a channel gave.
fn input_object(input: &InputValue) -> *mut TclObj {
    match input {
        InputValue::Bytes(bytes) => crate::bytearray::new_byte_array(bytes),
        InputValue::Text(text) => crate::obj::new_string_typed(text.as_bytes()),
    }
}

fn gets_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 || argv.len() > 3 {
        return interp.wrong_args(b"gets channelId ?varName?");
    }
    let id = obj_bytes(argv[1]);
    if is_write_only(&interp.channels.borrow(), &id) {
        return not_readable(interp, &id);
    }
    let line = match read_channel(interp, &id, Extent::Line) {
        Ok(line) => line,
        Err(code) => return code,
    };
    let length = line
        .as_ref()
        .map_or(-1, |line| line.char_len(interp.runtime_version()) as i64);
    let value = input_object(&line.unwrap_or_else(|| InputValue::Bytes(Vec::new())));
    let Some(&var) = argv.get(2) else {
        interp.set_result(value);
        return Code::Ok;
    };
    // `gets chan var` stores the line and gives its length, or -1 at the end.
    let var = obj_bytes(var);
    if let Some(c) = interp.const_write_check(&var) {
        crate::interp::drop_fresh(value);
        return c;
    }
    if let Err(e) = interp.var_set_named(&var, value) {
        crate::interp::drop_fresh(value);
        return crate::builtins::var_error(interp, &var, e);
    }
    interp.set_result_bytes(length.to_string().as_bytes());
    Code::Ok
}

/// What became of a write to a channel.
enum RawWrite {
    Done(std::io::Result<()>),
    NotWritable,
    NoChannel,
}

/// Write encoded `bytes` to the channel `chan`.
fn write_channel(interp: &mut Interp, chan: &[u8], bytes: &[u8]) -> RawWrite {
    match chan {
        b"stdout" => {
            write_std(interp, bytes, false);
            RawWrite::Done(Ok(()))
        }
        b"stderr" => {
            write_std(interp, bytes, true);
            RawWrite::Done(Ok(()))
        }
        _ => {
            let chan_state = interp.channels.borrow().get(chan);
            let mut chan_state = chan_state.as_deref().map(RefCell::borrow_mut);
            match chan_state.as_deref_mut() {
                Some(state) => match state.writer.as_mut() {
                    Some(writer) => {
                        // A read-write channel's reader may have buffered past
                        // the logical offset; seeking it there drops the
                        // read-ahead, so the write lands where Tcl's would.
                        let synced = state.reader.as_mut().map_or(Ok(0), |reader| {
                            let at = reader.stream_position()?;
                            reader.seek(std::io::SeekFrom::Start(at))
                        });
                        RawWrite::Done(synced.and_then(|_| writer.write_all(bytes)))
                    }
                    None => RawWrite::NotWritable,
                },
                None => RawWrite::NoChannel,
            }
        }
    }
}

/// `puts ?-nonewline? ?channelId? string` — to stdout/stderr or a file channel.
pub(crate) fn puts_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let usage = b"puts ?-nonewline? ?channelId? string";
    let mut rest = &argv[1..];
    let mut newline = true;
    if rest.first().map(|&a| obj_bytes(a)) == Some(b"-nonewline".to_vec()) {
        newline = false;
        rest = &rest[1..];
    }
    let (chan, string) = match rest {
        [s] => (b"stdout".to_vec(), obj_bytes(*s)),
        [ch, s] => (obj_bytes(*ch), obj_bytes(*s)),
        _ => return interp.wrong_args(usage),
    };
    let config = interp.channels.borrow().config(&chan);
    let Some(mut config) = config else {
        return no_channel(interp, &chan);
    };
    if chan == b"stdin" {
        return interp.set_error(b"channel \"stdin\" wasn't opened for writing");
    }
    let before = config.output;
    let encoded = encode_output_bytes(&string, newline, &mut config);
    if config.output != before {
        let _ = interp.channels.borrow_mut().set_config(&chan, config);
    }
    let write_result = match write_channel(interp, &chan, &encoded.bytes) {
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
        return interp.wrong_args(b"flush channelId");
    }
    let id = obj_bytes(argv[1]);
    match id.as_slice() {
        _ if !interp.channels.borrow().contains(&id) => return no_channel(interp, &id),
        b"stdout" => interp.host().stdio().flush_stdout(),
        b"stderr" => interp.host().stdio().flush_stderr(),
        _ => {
            let found = {
                let chan_state = interp.channels.borrow().get(&id);
                let mut chan_state = chan_state.as_deref().map(RefCell::borrow_mut);
                match chan_state.as_deref_mut() {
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
        return interp.wrong_args(b"eof channelId");
    }
    let id = obj_bytes(argv[1]);
    let eof = interp
        .channels
        .borrow()
        .map
        .get(&id)
        .map(|st| st.borrow().input.eof)
        .or_else(|| {
            interp
                .channels
                .borrow()
                .names_standard(&id)
                .then_some(id == b"stdin")
        });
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
        return interp.wrong_args(b"fconfigure channelId ?-option value ...?");
    }
    let id = obj_bytes(argv[1]);
    let Some(mut config) = interp.channels.borrow().config(&id) else {
        return no_channel(interp, &id);
    };
    let version = interp.runtime_version();
    match &argv[2..] {
        [] => {
            interp.set_result_bytes(config_list(version, config).as_bytes());
            Code::Ok
        }
        [option] => {
            let word = obj_bytes(*option);
            let word = String::from_utf8_lossy(&word);
            match tcl_registry::commands::tcl::resolve_fconfigure_option(
                interp.dialect_profile(),
                &word,
            ) {
                Ok(option) => {
                    interp.set_result_bytes(config_value(option, config).as_bytes());
                    Code::Ok
                }
                Err(error) => interp.report_cmd_error(error),
            }
        }
        pairs if pairs.len() % 2 == 0 => {
            for pair in pairs.chunks_exact(2) {
                let option_word = obj_bytes(pair[0]);
                let option_word = String::from_utf8_lossy(&option_word);
                let option = match tcl_registry::commands::tcl::resolve_fconfigure_option(
                    interp.dialect_profile(),
                    &option_word,
                ) {
                    Ok(option) => option,
                    Err(error) => return interp.report_cmd_error(error),
                };
                let value = obj_bytes(pair[1]);
                let value = String::from_utf8_lossy(&value);
                let before = config;
                let configured = set_config_value(version, &mut config, option, &value);
                let ending = before.superseded_by(config);
                if !ending.is_empty() {
                    let _ = write_channel(interp, &id, &ending);
                }
                if configured.is_ok() {
                    if let Some(state) = interp.channels.borrow().get(&id) {
                        state.borrow_mut().input.reconfigure(option, before, config);
                    }
                }
                let _ = interp.channels.borrow_mut().set_config(&id, config);
                if let Err(error) = configured {
                    return interp.report_cmd_error(error);
                }
            }
            interp.set_result_bytes(b"");
            Code::Ok
        }
        _ => interp.wrong_args(b"fconfigure channelId ?-option value ...?"),
    }
}

fn fblocked_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        return interp.wrong_args(b"fblocked channelId");
    }
    let id = obj_bytes(argv[1]);
    if !interp.channels.borrow().contains(&id) {
        return no_channel(interp, &id);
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
        return interp.wrong_args(b"seek channelId offset ?origin?");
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
        Some(&a) => match SEEK_ORIGINS.index_of_cmd(&obj_bytes(a)) {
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
        let chan_state = interp.channels.borrow().get(&id);
        let mut chan_state = chan_state.as_deref().map(RefCell::borrow_mut);
        match chan_state.as_deref_mut() {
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
                        st.input = InputState::default();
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
        return interp.wrong_args(b"tell channelId");
    }
    let id = obj_bytes(argv[1]);
    let pos = {
        let chan_state = interp.channels.borrow().get(&id);
        let mut chan_state = chan_state.as_deref().map(RefCell::borrow_mut);
        match chan_state.as_deref_mut() {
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
            b"chan pipe is not supported by this runtime"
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
