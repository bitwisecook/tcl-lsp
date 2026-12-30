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

//! The platform (host-capability) seam.
//!
//! The clean boundary between *what a Tcl command computes* (portable, in
//! `tcl-cmd-core`) and *what the host environment can do* (per-target). This
//! crate defines host traits, capability types and pure path spelling. It makes
//! no syscalls and remains a dependency-free, `wasm32`-clean leaf.
//!
//! # The capability model
//!
//! The native TclVM/runtime can do things WASM+WASI cannot — subprocess,
//! sockets, threads, full `stat`. Rather than force every host to implement
//! everything, a [`Host`] exposes:
//!
//! - **mandatory** facilities ([`Clock`], [`StdIo`], [`Env`]) as `&dyn`, and
//! - **conditional** facilities ([`Filesystem`], [`Sockets`], [`Process`]) as
//!   `Option<&dyn>`.
//!
//! A platform that lacks a facility returns `None`; the shared command body in
//! `tcl-cmd-core` then produces the faithful Tcl error (`HostError::Unsupported`
//! → e.g. `exec` "not supported"). The trait surface is uniform across builds;
//! the impls are `#[cfg]`-selected per target, so a browser build need carry no
//! process-spawn code at all.

/// Lossless URI spelling for paths and components.
pub mod file_uri;
pub mod integer_formatter;
pub mod native_list_sort;
pub mod numeric_environment;
pub mod posix;
pub mod registry;
/// The time-zone type [`Clock`] speaks, re-exported so hosts need no jiff
/// dependency of their own to implement it.
pub use jiff::tz::TimeZone;

pub use integer_formatter::{
    NativeIntegerFormatter, NativeIntegerFormatterBuild, NativeIntegerFormatterUnavailable,
    NativeIntegerKind,
};
pub use native_list_sort::{NativeListSortFailure, NativeListSortingEnvironment};
pub use numeric_environment::{
    CheckedNumericEnvironment, DoubleNumericConversion, NativeCIntegerAbi, NumericEnvironment,
    NumericEnvironmentUnavailable, NumericErrorState, SignedNumericConversion,
    UnsignedNumericConversion,
};

/// What a host environment can do. A uniform query over the [`Host`] regardless
/// of build; the conditional accessors ([`Host::filesystem`] etc.) still gate
/// actual use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities(u32);

impl Capabilities {
    /// Whole-file and directory access ([`Filesystem`]).
    pub const FILESYSTEM: Self = Self(1 << 0);
    /// Stream sockets ([`Sockets`]).
    pub const SOCKETS: Self = Self(1 << 1);
    /// Subprocess execution ([`Process`]).
    pub const PROCESS: Self = Self(1 << 2);
    /// OS threads.
    pub const THREADS: Self = Self(1 << 3);

    /// The empty capability set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Whether every capability in `other` is present.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// The union of two capability sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl core::ops::BitOr for Capabilities {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

/// A host operation failure. Maps to the faithful Tcl error in `tcl-cmd-core`;
/// [`HostError::reason`] renders the POSIX-style reason clause Tcl appends after
/// `couldn't open "…": `.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostError {
    /// The host does not provide this facility at all (e.g. `exec` under WASI).
    Unsupported,
    /// No such file or directory.
    NotFound,
    /// Permission denied.
    Permission,
    /// The target already exists.
    AlreadyExists,
    /// A non-blocking operation would block.
    WouldBlock,
    /// Any other errno the host reported.
    Posix(posix::Posix),
    /// Any other I/O error, with a rendered reason string.
    Io(String),
}

impl HostError {
    /// The POSIX-style reason clause (the text Tcl puts after the `: `), e.g.
    /// `no such file or directory`.
    #[must_use]
    pub fn reason(&self) -> String {
        self.reason_in(posix::Table::LATEST)
    }

    /// [`HostError::reason`] as the release that reads `table` words it.
    #[must_use]
    pub fn reason_in(&self, table: posix::Table) -> String {
        match self {
            HostError::Unsupported => "operation not supported".to_string(),
            HostError::Io(msg) => msg.clone(),
            _ => self
                .posix()
                .map_or_else(String::new, |p| p.message(table).into_owned()),
        }
    }

    /// The host error a failed I/O call stands for, its errno kept.
    #[must_use]
    pub fn from_io(error: &std::io::Error) -> Self {
        let Some(posix) = posix::Posix::from_io(error) else {
            return HostError::Io(error.to_string());
        };
        match posix.name() {
            Some("ENOENT") => HostError::NotFound,
            Some("EACCES") => HostError::Permission,
            Some("EEXIST") => HostError::AlreadyExists,
            Some("EAGAIN") => HostError::WouldBlock,
            _ => HostError::Posix(posix),
        }
    }

    /// The errno `Tcl_PosixError` reports for this failure, when it has one.
    #[must_use]
    pub fn posix(&self) -> Option<posix::Posix> {
        let id = match self {
            HostError::NotFound => "ENOENT",
            HostError::Permission => "EACCES",
            HostError::AlreadyExists => "EEXIST",
            HostError::WouldBlock => "EAGAIN",
            HostError::Posix(posix) => return Some(posix.clone()),
            HostError::Unsupported | HostError::Io(_) => return None,
        };
        posix::Posix::named(id)
    }
}

impl core::fmt::Display for HostError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.reason())
    }
}

impl std::error::Error for HostError {}

/// Metadata about a filesystem entry (`file stat` / `file exists` / `file type`
/// backing).
// A handful of independent kind/permission flags mirroring `stat`; an enum would
// fight the fact that they are orthogonal queries (`file type` vs `-types x`).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metadata {
    /// Whether the entry is a directory.
    pub is_dir: bool,
    /// Whether the entry is a regular file.
    pub is_file: bool,
    /// Whether the entry is itself a symbolic link. Only ever `true` from
    /// [`Filesystem::symlink_metadata`] (the non-following stat); the following
    /// [`Filesystem::metadata`] resolves the link, so it reports the target's
    /// kind with `is_symlink == false`.
    pub is_symlink: bool,
    /// Whether the entry is executable (`file executable`, `glob -types x`).
    /// Best-effort: a native host reads the Unix execute bits; a restricted host
    /// (WASI, browser) that cannot tell may report `false` or `true` uniformly.
    pub executable: bool,
    /// Length in bytes.
    pub len: u64,
    /// Last-modified time, seconds since the Unix epoch.
    pub mtime_secs: i64,
    /// POSIX stat identity and mode fields when the host exposes them.
    pub dev: u64,
    pub ino: u64,
    pub nlink: u64,
    pub uid: u64,
    pub gid: u64,
    pub mode: u32,
    pub blocks: u64,
    pub blksize: u64,
    pub atime_secs: i64,
    pub ctime_secs: i64,
}

/// How a finished subprocess ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessExit {
    /// It exited with this status.
    Exited(i32),
    /// A signal killed it: the signal's symbolic name (`SIGKILL`), or
    /// `unknown signal` for a number the host cannot name.
    Signaled(&'static str),
}

/// Where a subprocess's standard error goes ([`Process::run`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StderrMode {
    /// Captured into [`ExecOutput::stderr`].
    Capture,
    /// Passed through to the host process's own standard error.
    Inherit,
}

/// The output of a finished subprocess ([`Process::run`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecOutput {
    /// The subprocess's process id.
    pub pid: u32,
    /// How it ended.
    pub exit: ProcessExit,
    /// Captured standard output.
    pub stdout: Vec<u8>,
    /// Captured standard error; empty under [`StderrMode::Inherit`].
    pub stderr: Vec<u8>,
}

/// The small, host-owned system-encoding vocabulary currently implemented by
/// the Rust runtimes.
///
/// Tcl initialises standard and newly-opened channels from the platform's
/// locale-dependent system encoding.  Keeping that fact on [`Host`] prevents
/// command adapters from each interpreting `LC_ALL`/`LC_CTYPE`/`LANG` and lets
/// browser/WASI hosts choose their deterministic UTF-8 default explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SystemEncoding {
    /// UTF-8 (`utf-8` in Tcl's encoding catalogue).
    Utf8,
    /// ISO-8859-1 (`iso8859-1`), Tcl's byte-for-byte Tcl 9 binary-channel
    /// encoding and the Unix `C`/`POSIX` locale default.
    Iso88591,
    /// Identity conversion: native String bytes are left unchanged.
    Identity,
    /// Seven-bit ASCII.
    Ascii,
    /// Native-endian UTF-16 (`unicode` in Tcl's encoding catalogue).
    Unicode,
    /// The single-byte table of this name in the release's catalogue.
    Table(&'static str),
}

impl SystemEncoding {
    /// Canonical Tcl encoding name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Iso88591 => "iso8859-1",
            Self::Identity => "identity",
            Self::Ascii => "ascii",
            Self::Unicode => "unicode",
            Self::Table(name) => name,
        }
    }
}

/// Independently supplied encoding catalogue for names beyond implemented codecs.
/// The exact C-string extent is supplied without Unicode or case rewriting.
pub trait EncodingCatalogue {
    /// Resolve an original name. `None` means an actual catalogue miss;
    /// `Err` means this host cannot establish that lookup result.
    ///
    /// # Errors
    /// Returns unavailable when the actual catalogue cannot decide the key.
    fn lookup(&self, name: &[u8]) -> Result<Option<SystemEncoding>, EncodingCatalogueUnavailable>;
}

/// The actual host catalogue cannot establish a requested lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncodingCatalogueUnavailable;

/// An actually opened source file, independent of its encoding-name lookup.
/// The owned handle remains attached to the same file through read and close.
pub trait SourceFile {
    /// Read remaining bytes after the caller selects its encoding configuration.
    ///
    /// # Errors
    /// Returns the actual selected handle's read failure.
    fn read_all(&mut self) -> Result<Vec<u8>, HostError>;

    /// Consume and retire the reached handle on both success and failure paths.
    ///
    /// # Errors
    /// Returns an actual close failure when the supplied backend reports one.
    fn close(self: Box<Self>) -> Result<(), HostError> {
        Ok(())
    }
}

/// A filesystem's access check under its current process or guest identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileAccess {
    Read,
    Write,
    Execute,
}

/// What stopped [`Filesystem::copy`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CopyFailure {
    /// The entry in the way: in the source, or in the copy.
    pub path: String,
    pub error: HostError,
}

/// Whole-file and directory access. Streaming channels (the per-fd table,
/// buffering, encoding) layer on top separately; this is the stateless
/// surface the path/`glob`/`file` commands need.
pub trait Filesystem {
    /// Whether `path` exists.
    fn exists(&self, path: &str) -> bool;
    /// Access available to this filesystem's guest. Portable filesystems
    /// model read and write access to existing entries, and expose executable
    /// state in their metadata. Identity-aware hosts override this primitive.
    fn allows_access(&self, path: &str, access: FileAccess) -> bool {
        self.metadata(path).is_ok_and(|entry| match access {
            FileAccess::Read | FileAccess::Write => true,
            FileAccess::Execute => entry.executable,
        })
    }
    /// Metadata for `path`, following symlinks (so a link reports its target's
    /// kind). Backs `file stat`/`size`/`isdirectory`/`isfile`.
    fn metadata(&self, path: &str) -> Result<Metadata, HostError>;
    /// Metadata for `path` *without* following a final symlink (so a link
    /// reports `is_symlink`, not its target). Backs `file type`/`lstat` and
    /// `glob -types l`. Defaults to [`metadata`](Filesystem::metadata) for a
    /// host with no symlink notion (e.g. a flat in-memory VFS).
    fn symlink_metadata(&self, path: &str) -> Result<Metadata, HostError> {
        self.metadata(path)
    }
    /// Read an entire file.
    fn read(&self, path: &str) -> Result<Vec<u8>, HostError>;
    /// Read exact native path bytes. Hosts without a native byte-path door
    /// accept a checked Unicode path or report `Unsupported` without repair.
    fn read_bytes(&self, path: &[u8]) -> Result<Vec<u8>, HostError> {
        let path = core::str::from_utf8(path).map_err(|_| HostError::Unsupported)?;
        self.read(path)
    }
    /// Open an original byte path without reading its file contents.
    /// Source can select encoding after successful open and before the first read.
    /// A whole-file-only backend cannot donate these separate stages.
    ///
    /// # Errors
    /// Returns actual open failure, or `Unsupported` when no owned staged handle exists.
    fn open_source_bytes(&self, _path: &[u8]) -> Result<Box<dyn SourceFile>, HostError> {
        Err(HostError::Unsupported)
    }
    /// Convert selected native filename units into this backend's external bytes.
    /// The caller decodes its counted extent with the shared selected native-unit
    /// worker and supplies the actual system encoding reached at conversion.
    /// UTF-8, ISO-8859-1 and identity use the core worker; other codecs require
    /// this independent capability, without borrowing the script's encoding.
    ///
    /// # Errors
    /// Returns `Unsupported` when no actual filename converter is available.
    fn source_filename_bytes(
        &self,
        _units: &[u32],
        _encoding: SystemEncoding,
    ) -> Result<Vec<u8>, HostError> {
        Err(HostError::Unsupported)
    }
    /// Write (creating/truncating) an entire file.
    fn write(&self, path: &str, data: &[u8]) -> Result<(), HostError>;
    /// The entry names (not full paths) directly under `path`.
    fn read_dir(&self, path: &str) -> Result<Vec<String>, HostError>;
    /// Create `path` and any missing parents.
    fn create_dir_all(&self, path: &str) -> Result<(), HostError>;
    /// Create exactly one directory. Unlike [`Self::create_dir_all`], a
    /// missing parent is an error; this is the primitive Tcl's `file tempdir`
    /// needs when a template supplies its containing directory.
    fn create_dir(&self, path: &str) -> Result<(), HostError> {
        self.create_dir_all(path)
    }
    /// Remove `path` (a file, or a directory when `recursive`).
    fn remove(&self, path: &str, recursive: bool) -> Result<(), HostError>;
    /// Rename an entry without following a final symlink, replacing what
    /// `target` names where the host can (`rename(2)`).
    fn rename(&self, _source: &str, _target: &str) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }
    /// Copy an entry with its permissions and times: a directory with all that
    /// it holds to a `target` that is not there, and anything else over what
    /// `target` names. A symlink is copied as a link.
    ///
    /// # Errors
    ///
    /// The first entry that could not be read or made, and why.
    fn copy(&self, _source: &str, target: &str) -> Result<(), CopyFailure> {
        Err(CopyFailure {
            path: target.to_owned(),
            error: HostError::Unsupported,
        })
    }
    /// Create an empty file, or a directory, that only its owner can use. An
    /// existing `path` is an error.
    fn create_private(&self, path: &str, directory: bool) -> Result<(), HostError> {
        if self.exists(path) {
            return Err(HostError::AlreadyExists);
        }
        if directory {
            self.create_dir(path)
        } else {
            self.write(path, &[])
        }
    }
    /// Set the permission bits of `path` (`chmod`).
    fn set_permissions(&self, _path: &str, _mode: u32) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }
    /// Set the owner or the group of `path` (`chown`), leaving a `None` alone.
    fn set_owner(
        &self,
        _path: &str,
        _owner: Option<u32>,
        _group: Option<u32>,
    ) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }
    /// Read the target of a symbolic link without following it.
    fn readlink(&self, _path: &str) -> Result<String, HostError> {
        Err(HostError::Unsupported)
    }
    /// The absolute name of the existing `path` with every link followed and
    /// each element spelt as its directory has it, separated by `/`
    /// (`realpath`).
    ///
    /// # Errors
    ///
    /// `Unsupported` where the host has no links, so that names can be resolved
    /// as text; else why `path` cannot be reached.
    fn canonical(&self, _path: &str) -> Result<String, HostError> {
        Err(HostError::Unsupported)
    }
    /// The last element of the existing `path`, as its directory spells it, a
    /// link not followed. `None` where names match only as they are written.
    fn stored_name(&self, _path: &str) -> Option<String> {
        None
    }
    /// Whether `path` is an entry its attributes hide, whatever its name.
    fn is_hidden(&self, _path: &str) -> bool {
        false
    }
    /// The attribute bits Windows keeps for `path`, a link not followed.
    ///
    /// # Errors
    ///
    /// `Unsupported` where files have none, else why they cannot be read.
    fn attribute_bits(&self, _path: &str) -> Result<u32, HostError> {
        Err(HostError::Unsupported)
    }
    /// Sets the bits that [`Self::attribute_bits`] reads.
    ///
    /// # Errors
    ///
    /// Why they cannot be set.
    fn set_attribute_bits(&self, _path: &str, _bits: u32) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }
    /// The last element of the existing `path` in the 8.3 form Windows keeps
    /// beside a longer name.
    fn short_name(&self, _path: &str) -> Option<String> {
        None
    }
    /// Whether the user of this program owns `path`. `None` where the entry's
    /// `uid` tells.
    fn is_owned(&self, _path: &str) -> Option<bool> {
        None
    }
    /// What the system calls the kind of filesystem that the absolute `path` is
    /// on. `None` where Tcl does not ask.
    fn volume_kind(&self, _path: &str) -> Option<String> {
        None
    }
    /// The volumes there are: on Unix the root directory.
    fn volumes(&self) -> Vec<String> {
        vec!["/".to_owned()]
    }
    /// Create a symbolic or hard link. Hosts without link support report
    /// `Unsupported` rather than emulating links by copying bytes.
    fn link(&self, _link: &str, _target: &str, _hard: bool) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }
    /// Update access and modification times, in Unix epoch seconds.
    fn set_times(
        &self,
        _path: &str,
        _atime_secs: Option<i64>,
        _mtime_secs: Option<i64>,
    ) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }
}

/// The wall and monotonic clock (`clock seconds`/`milliseconds`). Mandatory —
/// every host can report time (the browser via a host import).
pub trait Clock {
    /// Seconds since the Unix epoch.
    fn now_secs(&self) -> i64;
    /// Milliseconds since the Unix epoch.
    fn now_millis(&self) -> i128;
    /// Microseconds since the Unix epoch (`clock microseconds`/`clock clicks`).
    /// Defaults to millisecond precision; a host with finer resolution overrides.
    fn now_micros(&self) -> i128 {
        self.now_millis() * 1000
    }
    /// Monotonic microseconds from an arbitrary origin (`clock monotonic`).
    /// Defaults to the wall clock for a host without a monotonic source.
    fn monotonic_micros(&self) -> i128 {
        self.now_micros()
    }
    /// The local time zone, behind `clock format`/`scan`/`add` without `-gmt`
    /// or `-timezone`. Defaults to UTC, so a host with no zone of its own (a
    /// sandbox, a bare browser) keeps local time equal to UTC.
    fn local_time_zone(&self) -> TimeZone {
        TimeZone::UTC
    }
    /// The zone an IANA identifier names (`clock … -timezone :Europe/Paris`),
    /// from jiff's database: the system zoneinfo, or the bundled copy on
    /// targets without one.
    fn time_zone(&self, name: &str) -> Option<TimeZone> {
        TimeZone::get(name).ok()
    }
}

/// Standard output/error sinks (`puts`). Mandatory — the browser routes these to
/// a host console import.
pub trait StdIo {
    /// Write bytes to standard output.
    fn write_stdout(&self, bytes: &[u8]);
    /// Write bytes to standard error.
    fn write_stderr(&self, bytes: &[u8]);
    /// Flush buffered standard output (`flush stdout`). Defaults to a no-op for
    /// a host that writes synchronously (the browser console).
    fn flush_stdout(&self) {}
    /// Flush buffered standard error (`flush stderr`). Defaults to a no-op.
    fn flush_stderr(&self) {}
    /// Append one line of standard input, through its newline, to `out`,
    /// returning the bytes read (`0` at the end of input). Defaults to a host
    /// with no input, always at its end.
    fn read_stdin_line(&self, _out: &mut Vec<u8>) -> Result<usize, HostError> {
        Ok(0)
    }
    /// Append up to `limit` bytes of standard input (all of it for `None`) to
    /// `out`, blocking until they arrive or the input ends; returns the bytes
    /// read. Defaults to a host with no input.
    fn read_stdin(&self, _out: &mut Vec<u8>, _limit: Option<usize>) -> Result<usize, HostError> {
        Ok(0)
    }
}

/// Current native environment bytes, independently supplied by the host.
pub trait NativeEnvironmentBytes {
    /// Look up an exact key in the current host view. Native C string callers
    /// select their input extent before lookup; None means an absent entry.
    fn get_bytes(&self, key: &[u8]) -> Option<Vec<u8>>;
}

/// Environment variables and the working directory (`env`, `pwd`, `cd`).
/// Mandatory — virtualised on the browser.
pub trait Env {
    /// An actual byte environment view. Absence grants no empty-value fallback.
    fn native_environment_bytes(&self) -> Option<&dyn NativeEnvironmentBytes> {
        None
    }

    /// The value of environment variable `key`.
    fn get(&self, key: &str) -> Option<String>;
    /// Set environment variable `key` to `val`.
    fn set(&self, key: &str, val: &str);
    /// Remove environment variable `key` (`unsetenv`).
    fn unset(&self, key: &str);
    /// All environment variables.
    fn vars(&self) -> Vec<(String, String)>;
    /// The current working directory (`pwd`).
    fn cwd(&self) -> Result<String, HostError>;
    /// Change the working directory (`cd`).
    fn chdir(&self, path: &str) -> Result<(), HostError>;
    /// The path of the running executable (`info nameofexecutable`,
    /// `Tcl_GetNameOfExecutable`). `None` on a host with no such notion (the
    /// browser, and WASI where there is no host-process path).
    fn current_exe(&self) -> Option<String> {
        None
    }
    /// The home directory of the user named `user` (`getpwnam`'s `pw_dir`):
    /// `None` where the host knows no such user, or names no users at all
    /// (the browser, WASI).
    fn user_home(&self, _user: &str) -> Option<String> {
        None
    }
    /// The name of the user with this id (`getpwuid`).
    fn user_name(&self, _id: u64) -> Option<String> {
        None
    }
    /// The id of the user with this name (`getpwnam`).
    fn user_id(&self, _name: &str) -> Option<u32> {
        None
    }
    /// The name of the group with this id (`getgrgid`).
    fn group_name(&self, _id: u64) -> Option<String> {
        None
    }
    /// The id of the group with this name (`getgrnam`).
    fn group_id(&self, _name: &str) -> Option<u32> {
        None
    }
    /// The user this process acts as (`geteuid`), where the host has users.
    fn effective_user(&self) -> Option<u64> {
        None
    }
}

/// Stream sockets (`socket`). Conditional — absent under WASI preview 1 and in
/// the browser (where only a host-mediated `WebSocket` is available). The method
/// surface lands with the channel layer; the marker trait reserves the seam.
pub trait Sockets {}

/// Subprocess execution (`exec`, `open |pipe`). Conditional — absent on every
/// WASM target. A host without it makes [`Host::process`] return `None`.
pub trait Process {
    /// Run `args[0]` with `args[1..]`, capturing standard output (and standard
    /// error under [`StderrMode::Capture`]) to completion.
    fn run(&self, args: &[&str], stderr: StderrMode) -> Result<ExecOutput, HostError>;
}

/// The host environment a Tcl runtime executes in: the aggregate of the
/// capabilities above.
///
/// Mandatory facilities are always present (`&dyn`); conditional ones are
/// `Option<&dyn>` so a restricted host (WASI, browser) reports absence rather
/// than panicking. [`Host::capabilities`] is the uniform up-front query.
pub trait Host {
    /// The capability set this host provides.
    fn capabilities(&self) -> Capabilities;

    /// The clock (always present).
    fn clock(&self) -> &dyn Clock;
    /// Standard output/error (always present).
    fn stdio(&self) -> &dyn StdIo;
    /// Environment + working directory (always present).
    fn env(&self) -> &dyn Env;

    /// Independently supplied C thread numeric state and conversion effects.
    /// Restricted hosts can omit it; absence is not a range-free baseline.
    fn numeric_environment(&self) -> Option<&dyn NumericEnvironment> {
        None
    }

    /// Independently supplied local C list sorting producer.
    /// Absence supplies no replacement algorithm or comparator chronology.
    fn native_list_sorting_environment(&self) -> Option<&dyn NativeListSortingEnvironment> {
        None
    }

    /// Explicitly installed, independently verified native integer updater.
    fn native_integer_formatter(&self) -> Option<&dyn NativeIntegerFormatter> {
        None
    }

    /// Locale/platform encoding used for standard and newly-opened channels.
    /// Restricted hosts have no process locale and therefore keep UTF-8.
    fn system_encoding(&self) -> SystemEncoding {
        SystemEncoding::Utf8
    }

    /// Actual encoding catalogue beyond the runtime's implemented codecs.
    /// Absence cannot establish a guest unknown-encoding result.
    fn encoding_catalogue(&self) -> Option<&dyn EncodingCatalogue> {
        None
    }

    /// The filesystem, or `None` on a host without one (e.g. a no-VFS browser).
    fn filesystem(&self) -> Option<&dyn Filesystem> {
        None
    }
    /// Stream sockets, or `None` (WASI p1, browser).
    fn sockets(&self) -> Option<&dyn Sockets> {
        None
    }
    /// Subprocess execution, or `None` (every WASM target).
    fn process(&self) -> Option<&dyn Process> {
        None
    }
    /// The Windows registry, or `None` on every other system.
    fn registry(&self) -> Option<&dyn registry::Registry> {
        None
    }
}

/// Canonical bootstrap schema for the predefined `tcl_platform` array.
///
/// The two interpreters supply the few host- and engine-dependent values via
/// [`Values`], then install every [`entries`] row.  Keeping the key set, its
/// portable defaults, and the safe-interpreter scrub policy in this leaf crate
/// prevents a runtime from silently acquiring a different platform surface.
pub mod bootstrap {
    use super::{Host, backend};

    pub mod library;

    /// Compose Tcl's library search path from already-parsed path lists.
    /// Existing entries retain their order and multiplicity; additions are unique.
    #[must_use]
    pub fn auto_path(
        existing: Option<Vec<Vec<u8>>>,
        environment_paths: &[Vec<u8>],
        installation_paths: &[Vec<u8>],
        package_paths: &[Vec<u8>],
        safe: bool,
    ) -> Vec<Vec<u8>> {
        if safe {
            return existing.unwrap_or_default();
        }
        let mut paths = existing.unwrap_or_else(|| {
            let mut paths = Vec::new();
            append_unique_paths(&mut paths, environment_paths);
            paths
        });
        append_unique_paths(&mut paths, installation_paths);
        append_unique_paths(&mut paths, package_paths);
        paths
    }

    fn append_unique_paths(paths: &mut Vec<Vec<u8>>, additions: &[Vec<u8>]) {
        for path in additions {
            if !paths.contains(path) {
                paths.push(path.clone());
            }
        }
    }

    /// Arrays whose complete contents come from the selected host bootstrap.
    pub const HOST_ARRAYS: &[&str] = &["tcl_platform", "env"];

    /// Scalars and path variables invalidated when the selected host changes.
    ///
    /// `tcl_library` and `auto_path` are reinstalled from the new snapshot;
    /// the other two are populated by `init.tcl` and must not retain an old
    /// host's library search path.
    pub const HOST_PATH_GLOBALS: &[&str] = &[
        "tcl_library",
        "auto_path",
        "tclDefaultLibrary",
        "tcl_pkgPath",
    ];

    /// Shared-library suffix exposed by `info sharedlibextension`.
    pub const SHARED_LIBRARY_EXTENSION: &str = if cfg!(windows) {
        ".dll"
    } else if cfg!(target_vendor = "apple") {
        ".dylib"
    } else {
        ".so"
    };

    /// The operating system as `tcl_platform` names it.
    const OS: &str = if cfg!(windows) {
        "Windows NT"
    } else if cfg!(target_vendor = "apple") {
        "Darwin"
    } else {
        "Linux"
    };

    /// The version of every Windows that Rust programs run on; empty elsewhere.
    const OS_VERSION: &str = if cfg!(windows) { "10.0" } else { "" };

    /// The processor as the operating system names it, where that differs from
    /// the target's name.
    const MACHINE: &str = {
        let windows = cfg!(windows);
        if windows && cfg!(target_arch = "x86_64") {
            "amd64"
        } else if windows && cfg!(target_arch = "x86") {
            "intel"
        } else if cfg!(target_arch = "aarch64") && (windows || cfg!(target_vendor = "apple")) {
            "arm64"
        } else {
            std::env::consts::ARCH
        }
    };

    const PLATFORM: &str = if cfg!(windows) { "windows" } else { "unix" };
    const PATH_SEPARATOR: &str = if cfg!(windows) { ";" } else { ":" };
    /// The bytes of a C `long`.
    const WORD_SIZE: &str = if cfg!(windows) { "4" } else { "8" };

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum ValueSource {
        Literal(&'static str),
        OsVersion,
        Machine,
        User,
        Runtime,
        RuntimeVersion,
        Wasm,
        Wasi,
        WasiVersion,
        Ebpf,
    }

    /// Engine-provided values for the non-constant platform facts.
    ///
    /// Providers intentionally remain strings: Tcl exposes every
    /// `tcl_platform` element as a string and a restricted host may only know
    /// the empty value for a fact such as the operating-system release.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Values<'a> {
        pub os_version: &'a str,
        pub machine: &'a str,
        pub user: &'a str,
        pub runtime: &'a str,
        pub runtime_version: &'a str,
        pub wasm: &'a str,
        pub wasi: &'a str,
        pub wasi_version: &'a str,
        pub ebpf: &'a str,
    }

    /// Owned host-derived values installed into a fresh or rebound interpreter.
    ///
    /// Both native engines consume this snapshot.  Host environment reads,
    /// backend override selection, platform values, and library-path selection
    /// therefore happen once, before either engine clears its old globals.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Snapshot {
        platform: Vec<(&'static str, String)>,
        environment: Vec<(String, String)>,
        tcl_library: String,
    }

    impl Snapshot {
        /// Canonical `tcl_platform` element/value pairs.
        #[must_use]
        pub fn platform(&self) -> &[(&'static str, String)] {
            &self.platform
        }

        /// The selected host's complete Unicode environment view.
        #[must_use]
        pub fn environment(&self) -> &[(String, String)] {
            &self.environment
        }

        /// The selected host's Tcl script-library directory.
        #[must_use]
        pub fn tcl_library(&self) -> &str {
            &self.tcl_library
        }
    }

    /// One canonical `tcl_platform` element and its safe-interpreter policy.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Entry {
        name: &'static str,
        source: ValueSource,
        scrub_in_safe: bool,
    }

    impl Entry {
        const fn new(name: &'static str, source: ValueSource, scrub_in_safe: bool) -> Self {
            Self {
                name,
                source,
                scrub_in_safe,
            }
        }

        /// The array-element name.
        #[must_use]
        pub const fn name(self) -> &'static str {
            self.name
        }

        /// Resolve this element for an interpreter's supplied values.
        #[must_use]
        pub fn value<'a>(self, values: &'a Values<'a>) -> &'a str {
            match self.source {
                ValueSource::Literal(value) => value,
                ValueSource::OsVersion => values.os_version,
                ValueSource::Machine => values.machine,
                ValueSource::User => values.user,
                ValueSource::Runtime => values.runtime,
                ValueSource::RuntimeVersion => values.runtime_version,
                ValueSource::Wasm => values.wasm,
                ValueSource::Wasi => values.wasi,
                ValueSource::WasiVersion => values.wasi_version,
                ValueSource::Ebpf => values.ebpf,
            }
        }

        /// Whether `Tcl_MakeSafe` must remove this host-revealing element.
        #[must_use]
        pub const fn scrub_in_safe(self) -> bool {
            self.scrub_in_safe
        }
    }

    const ENTRIES: &[Entry] = &[
        Entry::new("platform", ValueSource::Literal(PLATFORM), false),
        Entry::new("os", ValueSource::Literal(OS), true),
        Entry::new("osVersion", ValueSource::OsVersion, true),
        Entry::new("machine", ValueSource::Machine, true),
        Entry::new("byteOrder", ValueSource::Literal("littleEndian"), false),
        Entry::new("wordSize", ValueSource::Literal(WORD_SIZE), false),
        Entry::new("pointerSize", ValueSource::Literal("8"), false),
        Entry::new("pathSeparator", ValueSource::Literal(PATH_SEPARATOR), false),
        Entry::new("engine", ValueSource::Literal("Tcl"), false),
        // Tcl itself keeps `threaded` in a safe child.  It reports build
        // capability rather than host identity; an embedder may change it to
        // `1` after bootstrap when it installs thread support.
        Entry::new("threaded", ValueSource::Literal("0"), false),
        Entry::new("user", ValueSource::User, true),
        Entry::new(backend::key::RUNTIME, ValueSource::Runtime, true),
        Entry::new(
            backend::key::RUNTIME_VERSION,
            ValueSource::RuntimeVersion,
            true,
        ),
        Entry::new(backend::key::WASM, ValueSource::Wasm, true),
        Entry::new(backend::key::WASI, ValueSource::Wasi, true),
        Entry::new(backend::key::WASI_VERSION, ValueSource::WasiVersion, true),
        Entry::new(backend::key::EBPF, ValueSource::Ebpf, true),
    ];

    /// The complete platform array schema, in deterministic installation order.
    #[must_use]
    pub fn entries() -> &'static [Entry] {
        ENTRIES
    }

    /// Where a release reads `tcl_platform(user)`. A host without users always
    /// answers from the environment.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum UserSource {
        /// `USER`, else `LOGNAME` (Tcl 8.4).
        Environment,
        /// The name of the process's user (Tcl 8.5 and later).
        Account,
    }

    /// Capture every host-derived bootstrap value for one interpreter engine.
    #[must_use]
    pub fn snapshot(
        host: &dyn Host,
        runtime: &str,
        runtime_version: &str,
        user: UserSource,
    ) -> Snapshot {
        match snapshot_checked(host, runtime, runtime_version, user, || {
            Ok::<_, std::convert::Infallible>(())
        }) {
            Ok(snapshot) => snapshot,
            Err(never) => match never {},
        }
    }

    /// Capture bootstrap values while checking the caller's original context
    /// before and after each reached Host callback. A check grants no Host
    /// capability or variable publication authority.
    pub fn snapshot_checked<E>(
        host: &dyn Host,
        runtime: &str,
        runtime_version: &str,
        user: UserSource,
        mut check: impl FnMut() -> Result<(), E>,
    ) -> Result<Snapshot, E> {
        use backend::key;

        let get = |name: &str, check: &mut dyn FnMut() -> Result<(), E>| {
            check()?;
            let environment = host.env();
            check()?;
            let value = environment.get(name);
            check()?;
            Ok(value)
        };
        let mut detected = |name: &str, compiled: &str| -> Result<String, E> {
            let value = match backend::override_env_var(name) {
                Some(variable) => get(variable, &mut check)?,
                None => None,
            };
            Ok(value
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| compiled.to_string()))
        };
        let webassembly_level = detected(key::WASM, backend::compiled_wasm_spec())?;
        let interface_level = detected(key::WASI, backend::compiled_wasi_spec())?;
        let interface_host = detected(key::WASI_VERSION, backend::compiled_wasi_host())?;
        let bpf_level = detected(key::EBPF, backend::compiled_ebpf_spec())?;
        let user = user_name(host, user, &mut check, get)?;
        let values = Values {
            os_version: OS_VERSION,
            machine: MACHINE,
            user: &user,
            runtime,
            runtime_version,
            wasm: &webassembly_level,
            wasi: &interface_level,
            wasi_version: &interface_host,
            ebpf: &bpf_level,
        };
        let platform = entries()
            .iter()
            .copied()
            .map(|entry| (entry.name(), entry.value(&values).to_string()))
            .collect();
        check()?;
        let host_environment = host.env();
        check()?;
        let mut environment = host_environment.vars();
        check()?;
        environment.sort_unstable();
        let tcl_library = get("TCL_LIBRARY", &mut check)?.unwrap_or_default();
        Ok(Snapshot {
            platform,
            environment,
            tcl_library,
        })
    }

    fn user_name<E>(
        host: &dyn Host,
        source: UserSource,
        check: &mut dyn FnMut() -> Result<(), E>,
        get: impl Fn(&str, &mut dyn FnMut() -> Result<(), E>) -> Result<Option<String>, E>,
    ) -> Result<String, E> {
        if source == UserSource::Account {
            check()?;
            let id = host.env().effective_user();
            check()?;
            if let Some(id) = id {
                let name = host.env().user_name(id);
                check()?;
                return Ok(name.unwrap_or_default());
            }
        }
        let variables: &[&str] = match source {
            UserSource::Environment => &["USER", "LOGNAME"],
            UserSource::Account => &["USER", "USERNAME"],
        };
        for &variable in variables {
            if let Some(user) = get(variable, check)? {
                return Ok(user);
            }
        }
        Ok(String::new())
    }

    /// Keys removed when an interpreter becomes safe, derived from [`entries`].
    pub fn safe_scrub_keys() -> impl Iterator<Item = &'static str> {
        ENTRIES
            .iter()
            .copied()
            .filter(|entry| entry.scrub_in_safe())
            .map(Entry::name)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        const VALUES: Values<'static> = Values {
            os_version: "kernel",
            machine: "machine",
            user: "user",
            runtime: "runtime",
            runtime_version: "runtime-version",
            wasm: "wasm",
            wasi: "wasi",
            wasi_version: "wasi-version",
            ebpf: "ebpf",
        };

        #[test]
        fn schema_has_unique_expected_keys_and_provider_values() {
            let names = entries()
                .iter()
                .map(|entry| entry.name())
                .collect::<Vec<_>>();
            assert_eq!(
                names,
                [
                    "platform",
                    "os",
                    "osVersion",
                    "machine",
                    "byteOrder",
                    "wordSize",
                    "pointerSize",
                    "pathSeparator",
                    "engine",
                    "threaded",
                    "user",
                    "runtime",
                    "runtimeVersion",
                    "wasm",
                    "wasi",
                    "wasiVersion",
                    "ebpf",
                ]
            );
            let mut unique = names.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), names.len());

            for (name, expected) in [
                ("osVersion", VALUES.os_version),
                ("machine", VALUES.machine),
                ("user", VALUES.user),
                ("runtime", VALUES.runtime),
                ("runtimeVersion", VALUES.runtime_version),
                ("wasm", VALUES.wasm),
                ("wasi", VALUES.wasi),
                ("wasiVersion", VALUES.wasi_version),
                ("ebpf", VALUES.ebpf),
            ] {
                let entry = entries()
                    .iter()
                    .find(|entry| entry.name() == name)
                    .expect("provider-backed platform key");
                assert_eq!(entry.value(&VALUES), expected);
            }
        }

        #[test]
        fn safe_scrub_is_derived_from_the_schema() {
            let scrubbed = safe_scrub_keys().collect::<Vec<_>>();
            assert_eq!(
                scrubbed,
                [
                    "os",
                    "osVersion",
                    "machine",
                    "user",
                    "runtime",
                    "runtimeVersion",
                    "wasm",
                    "wasi",
                    "wasiVersion",
                    "ebpf",
                ]
            );
            for portable in [
                "platform",
                "byteOrder",
                "wordSize",
                "pointerSize",
                "pathSeparator",
                "engine",
                "threaded",
            ] {
                assert!(!scrubbed.contains(&portable));
            }
        }
    }
}

/// Backend introspection for the `tcl_platform` keys the test-suite
/// backend-constraint overlay reads to decide which upstream tcltest tests a
/// given build can run.
///
/// The compiled-in values below are detected from the build's `cfg`, so they
/// describe *this* binary truthfully. A runtime publishes them under the
/// canonical [`Key`] names after the standard `tcl_platform` fields; it may
/// override any one from its environment seam first (e.g. `TCL_EBPF_SPEC`), so
/// a native binary can be asked to evaluate the skip lists as if it were a
/// different backend — the only way to reason about the eBPF target, which
/// cannot host a full interpreter at all.
///
/// Schema (all string-valued; an empty string means "not this target"):
///
/// | key              | meaning                                              |
/// |------------------|------------------------------------------------------|
/// | `runtime`        | interpreter implementation: `bytecode`/`treewalk`/`ebpf` |
/// | `runtimeVersion` | that implementation's host (crate) version           |
/// | `wasm`           | wasm spec version when a wasm build, else empty      |
/// | `wasi`           | WASI spec version when a WASI build, else empty      |
/// | `wasiVersion`    | WASI host/preview identifier, else empty            |
/// | `ebpf`           | eBPF target version when an eBPF build, else empty  |
pub mod backend {
    /// Canonical `tcl_platform` key names, so every runtime publishes one schema.
    pub mod key {
        /// Interpreter implementation kind (`bytecode`/`treewalk`/`ebpf`).
        pub const RUNTIME: &str = "runtime";
        /// The implementation's host (crate) version.
        pub const RUNTIME_VERSION: &str = "runtimeVersion";
        /// wasm spec version (empty when not a wasm build).
        pub const WASM: &str = "wasm";
        /// WASI spec version (empty when not a WASI build).
        pub const WASI: &str = "wasi";
        /// WASI host/preview identifier (empty when not a WASI build).
        pub const WASI_VERSION: &str = "wasiVersion";
        /// eBPF target version (empty when not an eBPF build).
        pub const EBPF: &str = "ebpf";
    }

    /// The wasm spec version this build targets, or `""` when not a wasm build.
    /// The runtime currently targets the wasm 2.0 feature set under WASI.
    #[must_use]
    pub const fn compiled_wasm_spec() -> &'static str {
        if cfg!(target_arch = "wasm32") {
            "2.0"
        } else {
            ""
        }
    }

    /// The WASI spec version this build targets, or `""` when not a WASI build.
    /// `preview1` (wasm32-wasip1) vs `0.2` (wasm32-wasip2) is read from the
    /// target environment.
    #[must_use]
    pub const fn compiled_wasi_spec() -> &'static str {
        if cfg!(all(target_arch = "wasm32", target_os = "wasi")) {
            if cfg!(target_env = "p2") {
                "0.2"
            } else {
                "preview1"
            }
        } else {
            ""
        }
    }

    /// The WASI host/preview identifier this build targets, or `""` otherwise.
    #[must_use]
    pub const fn compiled_wasi_host() -> &'static str {
        if cfg!(all(target_arch = "wasm32", target_os = "wasi")) {
            if cfg!(target_env = "p2") {
                "wasip2"
            } else {
                "wasip1"
            }
        } else {
            ""
        }
    }

    /// The eBPF target version this build targets. No `cfg` target hosts a full
    /// interpreter, so this is always `""` at compile time; an eBPF evaluation
    /// is declared through the `TCL_EBPF_SPEC` environment override instead.
    #[must_use]
    pub const fn compiled_ebpf_spec() -> &'static str {
        ""
    }

    /// The environment-variable name a runtime consults to override each fact
    /// before publishing it (so a native binary can evaluate another backend's
    /// skip lists). Returns `None` for keys that are never overridden.
    #[must_use]
    pub fn override_env_var(key: &str) -> Option<&'static str> {
        match key {
            self::key::WASM => Some("TCL_WASM_SPEC"),
            self::key::WASI => Some("TCL_WASI_SPEC"),
            self::key::WASI_VERSION => Some("TCL_WASI_VERSION"),
            self::key::EBPF => Some("TCL_EBPF_SPEC"),
            _ => None,
        }
    }
}
