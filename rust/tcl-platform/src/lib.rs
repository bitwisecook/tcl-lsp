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
//! crate is pure trait + type definitions — no syscalls; a [`std::fs::File`] is
//! only carried, as the handle of a [`Stream`] — so it is a `wasm32`-clean leaf.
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

use std::fs::File;
use std::rc::Rc;

/// The time-zone type [`Clock`] speaks, re-exported so hosts need no jiff
/// dependency of their own to implement it.
pub use jiff::tz::TimeZone;
use jiff::tz::TimeZoneDatabase;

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
    /// The target is a directory.
    IsADirectory,
    /// A component of the path is not a directory.
    NotADirectory,
    /// The directory to remove still holds entries.
    DirectoryNotEmpty,
    /// A non-blocking operation would block.
    WouldBlock,
    /// Another POSIX error, by its symbolic name (`EINVAL`).
    Posix(&'static str),
    /// Any other I/O error, with a rendered reason string.
    Io(String),
}

impl HostError {
    /// The POSIX-style reason clause (the text Tcl puts after the `: `), e.g.
    /// `no such file or directory`.
    #[must_use]
    pub fn reason(&self) -> String {
        match self {
            HostError::Unsupported => "operation not supported".to_string(),
            HostError::NotFound => "no such file or directory".to_string(),
            HostError::Permission => "permission denied".to_string(),
            HostError::AlreadyExists => "file already exists".to_string(),
            HostError::IsADirectory => "illegal operation on a directory".to_string(),
            HostError::NotADirectory => "not a directory".to_string(),
            HostError::DirectoryNotEmpty => "directory not empty".to_string(),
            HostError::WouldBlock => "operation would block".to_string(),
            HostError::Posix(errno) => match *errno {
                "EBUSY" => "device or resource busy",
                "EDQUOT" => "disk quota exceeded",
                "EFBIG" => "file too large",
                "EILSEQ" => "invalid or incomplete multibyte or wide character",
                "EINVAL" => "invalid argument",
                "EIO" => "input/output error",
                "ELOOP" => "too many levels of symbolic links",
                "EMFILE" => "too many open files",
                "EMLINK" => "too many links",
                "ENAMETOOLONG" => "file name too long",
                "ENFILE" => "too many open files in system",
                "ENOSPC" => "no space left on device",
                "EPIPE" => "broken pipe",
                "EPERM" => "operation not permitted",
                "EROFS" => "read-only file system",
                "ESPIPE" => "illegal seek",
                "ETXTBSY" => "text file busy",
                "EXDEV" => "invalid cross-device link",
                other => other,
            }
            .to_string(),
            HostError::Io(msg) => msg.clone(),
        }
    }

    /// The symbolic errno name, where the failure has one.
    #[must_use]
    pub const fn errno(&self) -> Option<&'static str> {
        match self {
            HostError::Unsupported => Some("ENOTSUP"),
            HostError::NotFound => Some("ENOENT"),
            HostError::Permission => Some("EACCES"),
            HostError::AlreadyExists => Some("EEXIST"),
            HostError::IsADirectory => Some("EISDIR"),
            HostError::NotADirectory => Some("ENOTDIR"),
            HostError::DirectoryNotEmpty => Some("ENOTEMPTY"),
            HostError::WouldBlock => Some("EAGAIN"),
            HostError::Posix(errno) => Some(errno),
            HostError::Io(_) => None,
        }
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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
    /// The device a character or block special file stands for.
    pub rdev: u64,
    pub atime_secs: i64,
    pub ctime_secs: i64,
}

/// A permission [`Filesystem::accessible`] asks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
    Execute,
}

/// The two kinds of owner a file has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Principal {
    User,
    Group,
}

/// How a finished subprocess ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChildExit {
    /// It exited with this status.
    Exited(i32),
    /// A signal killed it: the host's number for the signal and, where the
    /// host knows one, its `SIG…` name.
    Killed {
        signal: i32,
        name: Option<&'static str>,
    },
}

/// Something a subprocess's standard channel can be connected to.
#[derive(Debug, Clone)]
pub enum Stream {
    /// The interpreter's own standard input.
    Stdin,
    /// The interpreter's own standard output.
    Stdout,
    /// The interpreter's own standard error.
    Stderr,
    /// An open file, whose offset every user of it shares.
    File(Rc<File>),
    /// These bytes, as input.
    Data(Vec<u8>),
}

/// Where the standard error of a [`Pipeline`]'s commands goes.
#[derive(Debug, Clone)]
pub enum ErrorStream {
    /// Captured into [`ExecOutput::stderr`].
    Captured,
    /// Wherever the last command's standard output goes.
    Output,
    To(Stream),
}

/// One command of a [`Pipeline`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineCommand {
    /// The program and its arguments, in the host's encoding.
    pub words: Vec<Vec<u8>>,
    /// Whether its standard error joins its output in the pipe to the next
    /// command (`|&`).
    pub joins_error: bool,
}

/// Commands that run side by side, each reading what the one before writes.
#[derive(Debug, Clone)]
pub struct Pipeline {
    pub commands: Vec<PipelineCommand>,
    /// The first command's standard input; `None` leaves it to the call.
    pub input: Option<Stream>,
    /// The last command's standard output; `None` leaves it to the call.
    pub output: Option<Stream>,
    pub error: ErrorStream,
}

/// A running pipeline a channel is connected to ([`Process::connect`]).
pub struct PipelineChannel {
    /// The end to read its output from.
    pub output: Option<File>,
    /// The end to write its input to.
    pub input: Option<File>,
    pub pids: Vec<u32>,
    pub children: Box<dyn PipelineChildren>,
}

/// The commands of a [`PipelineChannel`].
pub trait PipelineChildren {
    /// Wait for every command, and report how each ended and what they wrote
    /// to a captured standard error.
    ///
    /// # Errors
    /// The host's reason.
    fn wait(&mut self) -> Result<ExecOutput, HostError>;
}

/// Why a [`Pipeline`] did not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineError {
    /// The command at this index could not be executed.
    Command(usize, HostError),
    /// A pipe or file between the commands could not be made.
    Plumbing(HostError),
}

/// How [`Process::open`] opens a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedirectMode {
    Read,
    /// Created if missing, and emptied.
    Write,
    /// Created if missing, and written at its end.
    Append,
}

/// The output of a finished [`Pipeline`] ([`Process::run`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecOutput {
    /// Each command's process id and how it ended, in the pipeline's order.
    pub children: Vec<(u32, ChildExit)>,
    /// Captured standard output bytes.
    pub stdout: Vec<u8>,
    /// Captured standard error bytes.
    pub stderr: Vec<u8>,
}

/// The small, host-owned system-encoding vocabulary currently implemented by
/// the Rust runtimes.
///
/// Tcl initialises standard and newly-opened channels from the platform's
/// locale-dependent system encoding.  Keeping that fact on [`Host`] prevents
/// command adapters from each interpreting `LC_ALL`/`LC_CTYPE`/`LANG` and lets
/// browser/WASI hosts choose their deterministic UTF-8 default explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemEncoding {
    /// UTF-8 (`utf-8` in Tcl's encoding catalogue).
    Utf8,
    /// ISO-8859-1 (`iso8859-1`), Tcl's byte-for-byte Tcl 9 binary-channel
    /// encoding and the Unix `C`/`POSIX` locale default.
    Iso88591,
    /// Seven-bit ASCII.
    Ascii,
    /// Native-endian UTF-16 (`unicode` in Tcl's encoding catalogue).
    Unicode,
}

impl SystemEncoding {
    /// Canonical Tcl encoding name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Iso88591 => "iso8859-1",
            Self::Ascii => "ascii",
            Self::Unicode => "unicode",
        }
    }
}

/// What macOS keeps for a file besides what every Unix has. Each call follows
/// links.
pub trait FinderFiles {
    /// The 32 bytes of `ATTR_CMN_FNDRINFO`: a type and a creator of four bytes
    /// each, then the flags. They are zero where nothing was set.
    ///
    /// # Errors
    /// The file cannot be read.
    fn info(&self, path: &str) -> Result<[u8; 32], HostError>;
    /// Write what [`Self::info`] reads.
    ///
    /// # Errors
    /// The file cannot be changed.
    fn set_info(&self, path: &str, info: &[u8; 32]) -> Result<(), HostError>;
    /// The length of the resource fork, zero where there is none.
    ///
    /// # Errors
    /// The file cannot be read.
    fn resource_fork_size(&self, path: &str) -> Result<u64, HostError>;
    /// Strip the resource fork.
    ///
    /// # Errors
    /// The file cannot be changed.
    fn empty_resource_fork(&self, path: &str) -> Result<(), HostError>;
    /// Whether the user's immutable flag is set.
    ///
    /// # Errors
    /// The file cannot be read.
    fn is_immutable(&self, path: &str) -> Result<bool, HostError>;
    /// Set or clear the user's immutable flag.
    ///
    /// # Errors
    /// The file cannot be changed.
    fn set_immutable(&self, path: &str, immutable: bool) -> Result<(), HostError>;
}

/// Whole-file and directory access. Streaming channels (the per-fd table,
/// buffering, encoding) layer on top separately; this is the stateless
/// surface the path/`glob`/`file` commands need.
pub trait Filesystem {
    /// Whether the host uses Tcl 9.1 macOS case-insensitive wildcard matching.
    fn macos_glob_nocase(&self) -> bool {
        false
    }
    /// Whether `path` exists.
    fn exists(&self, path: &str) -> bool;
    /// The last element of `path` as the directory spells it, where the file
    /// system ignores case and the entry exists.
    fn name_on_disk(&self, _path: &str) -> Option<String> {
        None
    }
    /// Whether `file normalize` follows symbolic links, as [`Self::real_path`]
    /// reads them.
    fn follows_links(&self) -> bool {
        false
    }
    /// The one name of what `path` names, its links followed (`realpath`).
    fn real_path(&self, _path: &str) -> Option<String> {
        None
    }
    /// The working directory of the drive `letter`, on a host that keeps one
    /// for each.
    fn drive_directory(&self, _letter: char) -> Option<String> {
        None
    }
    /// The roots `file volumes` lists.
    fn volumes(&self) -> Vec<String> {
        vec!["/".to_owned()]
    }
    /// The `FILE_ATTRIBUTE_` bits of the entry `path` itself, on a host whose
    /// files have them.
    ///
    /// # Errors
    /// The entry cannot be read, or [`HostError::Unsupported`].
    fn attribute_bits(&self, _path: &str) -> Result<u32, HostError> {
        Err(HostError::Unsupported)
    }
    /// Set or clear the read-only attribute of `path`, on a host with
    /// [`Self::attribute_bits`].
    fn set_read_only(&self, _path: &str, _read_only: bool) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }
    /// What only macOS keeps for a file, on macOS.
    fn finder(&self) -> Option<&dyn FinderFiles> {
        None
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
    /// Whether the interpreter's user may use `path` as `access` says. By
    /// default whatever exists may be read and written.
    fn accessible(&self, path: &str, access: Access) -> bool {
        self.metadata(path)
            .is_ok_and(|meta| access != Access::Execute || meta.executable)
    }
    /// Move an entry, not following a final symlink, over whatever `rename(2)`
    /// replaces: a file, or an empty directory by a directory.
    fn rename(&self, _source: &str, _target: &str) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }
    /// Copy one entry that is neither a directory nor a link to `target`,
    /// which does not exist: a file by its contents, a device or a fifo as
    /// one of its own kind.
    fn copy(&self, source: &str, target: &str) -> Result<(), HostError> {
        self.write(target, &self.read(source)?)
    }
    /// Make a new empty file, or a directory, named `prefix`, six characters
    /// of the host's choosing and `suffix`, that only its owner can use.
    fn create_temporary(
        &self,
        prefix: &str,
        suffix: &str,
        directory: bool,
    ) -> Result<String, HostError> {
        let path = (0..1_000_000)
            .map(|number| format!("{prefix}{number:06}{suffix}"))
            .find(|path| !self.exists(path))
            .ok_or(HostError::AlreadyExists)?;
        if directory {
            self.create_dir(&path)
        } else {
            self.write(&path, &[])
        }
        .map(|()| path)
    }
    /// Set the permission bits (`chmod`).
    fn set_permissions(&self, _path: &str, _mode: u32) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }
    /// Give the file to another user or group (`chown`).
    fn set_owner(&self, _path: &str, _kind: Principal, _id: u32) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }
    /// Read the target of a symbolic link without following it.
    fn readlink(&self, _path: &str) -> Result<String, HostError> {
        Err(HostError::Unsupported)
    }
    /// Create a symbolic or hard link. Hosts without link support report
    /// `Unsupported` rather than emulating links by copying bytes.
    fn link(&self, _link: &str, _target: &str, _hard: bool) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }
    /// Update access and modification times, in Unix epoch seconds.
    fn set_times(&self, _path: &str, _atime_secs: i64, _mtime_secs: i64) -> Result<(), HostError> {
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
    /// The local time zone, behind `clock format`/`scan`/`add` without `-gmt`
    /// or `-timezone`. Defaults to UTC, so a host with no zone of its own (a
    /// sandbox, a bare browser) keeps local time equal to UTC.
    fn local_time_zone(&self) -> TimeZone {
        TimeZone::UTC
    }
    /// The zone an IANA identifier names (`clock … -timezone :Europe/Paris`),
    /// from the system's zoneinfo, or from the bundled copy where the system
    /// hasn't the name.
    fn time_zone(&self, name: &str) -> Option<TimeZone> {
        TimeZone::get(name)
            .or_else(|_| TimeZoneDatabase::bundled().get(name))
            .ok()
    }
}

#[cfg(test)]
mod clock_tests {
    use super::*;

    struct Host;

    impl Clock for Host {
        fn now_secs(&self) -> i64 {
            0
        }

        fn now_millis(&self) -> i128 {
            0
        }
    }

    /// `NZ` is not among the files of Ubuntu 24.04's `tzdata`.
    #[test]
    fn time_zone_knows_old_names_and_refuses_unknown_ones() {
        let offset_1970 = |name| {
            let zone = Host.time_zone(name)?;
            Some(zone.to_offset(jiff::Timestamp::UNIX_EPOCH).seconds())
        };
        assert_eq!(offset_1970("NZ"), Some(12 * 3600));
        assert_eq!(offset_1970("US/Eastern"), Some(-5 * 3600));
        assert_eq!(offset_1970("Europe/Nowhere"), None);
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
}

/// Environment variables whose names and values are bytes, as in `environ`.
pub trait ByteEnv {
    /// The value of environment variable `key`.
    fn get(&self, key: &[u8]) -> Option<Vec<u8>>;
    /// Set environment variable `key` to `val`.
    fn set(&self, key: &[u8], val: &[u8]);
    /// Remove environment variable `key`.
    fn unset(&self, key: &[u8]);
    /// All environment variables.
    fn vars(&self) -> Vec<(Vec<u8>, Vec<u8>)>;
}

/// Environment variables and the working directory (`env`, `pwd`, `cd`).
/// Mandatory — virtualised on the browser.
pub trait Env {
    /// The value of environment variable `key`.
    fn get(&self, key: &str) -> Option<String>;
    /// Set environment variable `key` to `val`.
    fn set(&self, key: &str, val: &str);
    /// Remove environment variable `key` (`unsetenv`).
    fn unset(&self, key: &str);
    /// All environment variables.
    fn vars(&self) -> Vec<(String, String)>;
    /// The environment as the bytes the host keeps, which a script reads in
    /// its system encoding (Unix). `None` where the host keeps Unicode text.
    fn as_bytes(&self) -> Option<&dyn ByteEnv> {
        None
    }
    /// The current working directory (`pwd`).
    fn cwd(&self) -> Result<String, HostError>;
    /// Change the working directory (`cd`).
    fn chdir(&self, path: &str) -> Result<(), HostError>;
    /// [`Self::chdir`], after which [`Self::cwd`] calls the directory `name`,
    /// which may reach it by a link. A directory entered again keeps the name
    /// it has.
    ///
    /// # Errors
    /// Those of [`Self::chdir`].
    fn chdir_as(&self, path: &str, _name: &str) -> Result<(), HostError> {
        self.chdir(path)
    }
    /// The path of the running executable (`info nameofexecutable`,
    /// `Tcl_GetNameOfExecutable`). `None` on a host with no such notion (the
    /// browser, and WASI where there is no host-process path).
    fn current_exe(&self) -> Option<String> {
        None
    }
    /// The version of the operating system (`tcl_platform(osVersion)`).
    fn os_version(&self) -> Option<String> {
        None
    }
    /// The interpreter's process id (`pid`), where the host has processes.
    fn process_id(&self) -> Option<u32> {
        None
    }
    /// The name of the machine (`info hostname`), where it has one.
    fn host_name(&self) -> Option<String> {
        None
    }
    /// The name of the user running the interpreter (`tcl_platform(user)`),
    /// where the host has a user database.
    fn user_name(&self) -> Option<String> {
        None
    }
    /// The home directory of the user named `user` (`getpwnam`'s `pw_dir`):
    /// `None` where the host knows no such user, or names no users at all
    /// (the browser, WASI).
    fn user_home(&self, _user: &str) -> Option<String> {
        None
    }
    /// The user the interpreter acts as (`geteuid`), where the host has users.
    fn effective_uid(&self) -> Option<u64> {
        None
    }
    /// The name of the user or group `id`.
    fn principal_name(&self, _kind: Principal, _id: u64) -> Option<String> {
        None
    }
    /// The id of the user or group `name`.
    fn principal_id(&self, _kind: Principal, _name: &str) -> Option<u32> {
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
    /// Open `path` for a redirection.
    ///
    /// # Errors
    /// The host's reason.
    fn open(&self, path: &str, mode: RedirectMode) -> Result<File, HostError>;

    /// Run `pipeline` until its captured output ends and every command has
    /// finished. An output of its own is captured into [`ExecOutput::stdout`],
    /// and it reads the interpreter's standard input unless it names another.
    ///
    /// # Errors
    /// What kept the pipeline from starting.
    fn run(&self, pipeline: Pipeline) -> Result<ExecOutput, PipelineError>;

    /// Start `pipeline` in the background, capturing nothing, and return its
    /// process ids.
    ///
    /// # Errors
    /// What kept the pipeline from starting.
    fn detach(&self, pipeline: Pipeline) -> Result<Vec<u32>, PipelineError>;

    /// Start `pipeline` for a channel that reads its output, if `reads`, and
    /// writes its input, if `writes`. A stream the pipeline names itself stays
    /// as named.
    ///
    /// # Errors
    /// What kept the pipeline from starting.
    fn connect(
        &self,
        pipeline: Pipeline,
        reads: bool,
        writes: bool,
    ) -> Result<PipelineChannel, PipelineError>;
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

    /// Locale/platform encoding used for standard and newly-opened channels.
    /// Restricted hosts have no process locale and therefore keep UTF-8.
    fn system_encoding(&self) -> SystemEncoding {
        SystemEncoding::Utf8
    }

    /// The number of the code page that Windows programs use (`GetACP`), on a
    /// host that has one.
    fn code_page(&self) -> Option<u32> {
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
    /// The Windows registry, or `None` (every other system).
    fn registry(&self) -> Option<&dyn Registry> {
        None
    }
}

/// An error of the system, by its number and with the system's own text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemError {
    /// The number (`ERROR_FILE_NOT_FOUND` is 2).
    pub code: i32,
    /// What the system says about it.
    pub message: String,
}

/// Which of the two registries of a 64-bit Windows to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RegistryView {
    /// The one of the running program.
    #[default]
    Own,
    /// `-32bit`.
    Bits32,
    /// `-64bit`.
    Bits64,
}

/// A key of the Windows registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegistryKey<'a> {
    /// `\\host` for the registry of another machine.
    pub host: Option<&'a str>,
    /// The name of the root, such as `HKEY_CURRENT_USER`.
    pub root: &'static str,
    /// The path below the root, empty for the root itself.
    pub path: &'a str,
    /// The registry to look in.
    pub view: RegistryView,
}

/// The Windows registry. Values are the bytes that the registry keeps, with
/// the number of their type.
pub trait Registry {
    /// Make a key that isn't there yet.
    ///
    /// # Errors
    /// What the system reports.
    fn create(&self, key: RegistryKey<'_>) -> Result<(), SystemError>;
    /// Delete `name`, a key directly below `parent`, with all that it holds.
    ///
    /// # Errors
    /// What the system reports.
    fn delete_key(&self, parent: RegistryKey<'_>, name: &str) -> Result<(), SystemError>;
    /// Whether `key` can be opened to read it, or to write it.
    ///
    /// # Errors
    /// What the system reports.
    fn open(&self, key: RegistryKey<'_>, write: bool) -> Result<(), SystemError>;
    /// Delete a value.
    ///
    /// # Errors
    /// What the system reports.
    fn delete_value(&self, key: RegistryKey<'_>, name: &str) -> Result<(), SystemError>;
    /// The names of the keys directly below `key`.
    ///
    /// # Errors
    /// What the system reports.
    fn keys(&self, key: RegistryKey<'_>) -> Result<Vec<String>, SystemError>;
    /// The names of the values of `key`.
    ///
    /// # Errors
    /// What the system reports.
    fn values(&self, key: RegistryKey<'_>) -> Result<Vec<String>, SystemError>;
    /// The type and the bytes of a value.
    ///
    /// # Errors
    /// What the system reports.
    fn value(&self, key: RegistryKey<'_>, name: &str) -> Result<(u32, Vec<u8>), SystemError>;
    /// Write a value.
    ///
    /// # Errors
    /// What the system reports.
    fn set_value(
        &self,
        key: RegistryKey<'_>,
        name: &str,
        kind: u32,
        data: &[u8],
    ) -> Result<(), SystemError>;
}

/// Canonical bootstrap schema for the predefined `tcl_platform` array.
///
/// The two interpreters supply the few host- and engine-dependent values via
/// [`Values`], then install every [`entries`] row.  Keeping the key set, its
/// portable defaults, and the safe-interpreter scrub policy in this leaf crate
/// prevents a runtime from silently acquiring a different platform surface.
pub mod bootstrap {
    use super::{Host, backend};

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
    } else if cfg!(target_os = "macos") {
        ".dylib"
    } else {
        ".so"
    };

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

        /// Whether the attached host opts fresh interpreters into latest
        /// package selection. Presence includes an empty environment value.
        #[must_use]
        pub fn prefers_latest_package(&self) -> bool {
            self.environment
                .binary_search_by(|(name, _)| name.as_str().cmp("TCL_PKG_PREFER_LATEST"))
                .is_ok()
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
        Entry::new(
            "platform",
            ValueSource::Literal(if cfg!(windows) { "windows" } else { "unix" }),
            false,
        ),
        Entry::new(
            "os",
            ValueSource::Literal(if cfg!(windows) {
                "Windows NT"
            } else if cfg!(target_os = "macos") {
                "Darwin"
            } else {
                "Linux"
            }),
            true,
        ),
        Entry::new("osVersion", ValueSource::OsVersion, true),
        Entry::new("machine", ValueSource::Machine, true),
        Entry::new("byteOrder", ValueSource::Literal("littleEndian"), false),
        // C's `sizeof(long)`.
        Entry::new(
            "wordSize",
            ValueSource::Literal(if cfg!(windows) { "4" } else { "8" }),
            false,
        ),
        Entry::new("pointerSize", ValueSource::Literal("8"), false),
        Entry::new(
            "pathSeparator",
            ValueSource::Literal(if cfg!(windows) { ";" } else { ":" }),
            false,
        ),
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

    /// `tcl_platform(user)`: whom the user database names.
    fn user_name(host: &dyn Host) -> String {
        host.env()
            .user_name()
            .or_else(|| host.env().get("USER"))
            .or_else(|| host.env().get("USERNAME"))
            .unwrap_or_default()
    }

    /// `tcl_platform(user)` in Tcl 8.4, which asks only the environment.
    #[must_use]
    pub fn environment_user(host: &dyn Host) -> String {
        host.env()
            .get("USER")
            .or_else(|| host.env().get("LOGNAME"))
            .or_else(|| cfg!(windows).then(|| host.env().user_name())?)
            .unwrap_or_default()
    }

    /// `tcl_platform(machine)`, whose names Windows has of its own.
    const fn machine() -> &'static str {
        if cfg!(all(windows, target_arch = "x86_64")) {
            "amd64"
        } else if cfg!(all(
            any(windows, target_os = "macos"),
            target_arch = "aarch64"
        )) {
            "arm64"
        } else {
            std::env::consts::ARCH
        }
    }

    /// Capture every host-derived bootstrap value for one interpreter engine.
    #[must_use]
    pub fn snapshot(host: &dyn Host, runtime: &str, runtime_version: &str) -> Snapshot {
        use backend::key;

        let detected = |name: &str, compiled: &str| -> String {
            backend::override_env_var(name)
                .and_then(|variable| host.env().get(variable))
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| compiled.to_string())
        };
        let webassembly_level = detected(key::WASM, backend::compiled_wasm_spec());
        let interface_level = detected(key::WASI, backend::compiled_wasi_spec());
        let interface_host = detected(key::WASI_VERSION, backend::compiled_wasi_host());
        let bpf_level = detected(key::EBPF, backend::compiled_ebpf_spec());
        let user = user_name(host);
        let values = Values {
            os_version: &host.env().os_version().unwrap_or_default(),
            machine: machine(),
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
        let mut environment = host.env().vars();
        environment.sort_unstable();
        let tcl_library = host.env().get("TCL_LIBRARY").unwrap_or_default();
        Snapshot {
            platform,
            environment,
            tcl_library,
        }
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
