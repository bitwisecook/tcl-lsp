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

//! `NativeHost` — the std-backed [`Host`] for the native `TclVM` target.
//!
//! This is the per-target half of the capability seam: the portable command
//! bodies in `tcl-cmd-core::platform` call through the [`tcl_platform`]
//! capability traits, and `NativeHost` services them with real `std` syscalls.
//! It deliberately has all capabilities (filesystem, subprocess, …), in contrast
//! to the WASM runtime's host, which returns `None` for what WASI/the browser
//! cannot do.
//!
//! [`NativeHost::sandboxed`] flips the conditional capabilities off — the same
//! mechanism a restricted (WASM) host uses — so the "platform cannot do this"
//! path is exercisable on native too.
//!
//! `Env::set` keeps an internal override map rather than mutating the global
//! process environment: `std::env::set_var` is `unsafe` under edition 2024
//! (thread-unsafe), and this crate is `forbid(unsafe)`. A per-interp env view is
//! the correct model anyway.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};
#[cfg(windows)]
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(target_os = "macos")]
mod finder;
mod process;
#[cfg(windows)]
mod windows;
#[cfg(any(windows, test))]
mod windows_command;
#[cfg(windows)]
mod windows_keys;

#[cfg(any(unix, windows))]
use tcl_platform::Access;
#[cfg(unix)]
use tcl_platform::Principal;
use tcl_platform::{
    Capabilities, Clock, Env, Filesystem, Host, HostError, Metadata, Process, StdIo, SystemEncoding,
};

use process::NativeProcess;

/// The process's directory and the name a script entered it by.
static CWD_NAME: Mutex<Option<(PathBuf, String)>> = Mutex::new(None);

/// The native, std-backed host. Holds its capability objects so the `Host`
/// accessors can hand out `&dyn` references.
pub struct NativeHost {
    clock: NativeClock,
    stdio: NativeStdIo,
    env: NativeEnv,
    fs: NativeFs,
    process: NativeProcess,
    allow_filesystem: bool,
    allow_process: bool,
}

impl NativeHost {
    /// A host with every native capability.
    #[must_use]
    pub fn new() -> Self {
        let env = NativeEnv::default();
        #[cfg(windows)]
        windows::set_home(&env);
        Self {
            clock: NativeClock,
            stdio: NativeStdIo,
            env: env.clone(),
            fs: NativeFs,
            process: NativeProcess::new(env),
            allow_filesystem: true,
            allow_process: true,
        }
    }

    /// A host with the *conditional* capabilities (subprocess) switched off —
    /// the restricted posture a WASM host has, exercisable natively.
    #[must_use]
    pub fn sandboxed() -> Self {
        Self {
            allow_process: false,
            ..Self::new()
        }
    }
}

impl Default for NativeHost {
    fn default() -> Self {
        Self::new()
    }
}

impl Host for NativeHost {
    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities::empty();
        if self.allow_filesystem {
            caps = caps.union(Capabilities::FILESYSTEM);
        }
        if self.allow_process {
            caps = caps.union(Capabilities::PROCESS);
        }
        caps
    }

    fn clock(&self) -> &dyn Clock {
        &self.clock
    }

    fn stdio(&self) -> &dyn StdIo {
        &self.stdio
    }

    fn env(&self) -> &dyn Env {
        &self.env
    }

    fn system_encoding(&self) -> SystemEncoding {
        if cfg!(windows) {
            return SystemEncoding::Utf8;
        }
        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .into_iter()
            .filter_map(|key| self.env.get(key))
            .find(|value| !value.is_empty());
        locale_system_encoding(locale.as_deref())
    }

    #[cfg(windows)]
    fn code_page(&self) -> Option<u32> {
        windows::code_page()
    }

    fn filesystem(&self) -> Option<&dyn Filesystem> {
        self.allow_filesystem.then_some(&self.fs as &dyn Filesystem)
    }

    fn process(&self) -> Option<&dyn Process> {
        self.allow_process.then_some(&self.process as &dyn Process)
    }

    #[cfg(windows)]
    fn registry(&self) -> Option<&dyn tcl_platform::Registry> {
        self.allow_process
            .then_some(&windows_keys::NativeRegistry as &dyn tcl_platform::Registry)
    }
}

/// Resolve the locale spellings needed by the runtimes' current encoding
/// surface.  Tcl's Unix bootstrap treats the process `C`/`POSIX` locale as
/// ISO-8859-1; UTF-8 locales retain UTF-8.  Other code pages remain outside
/// the runtimes' deliberately small encoding catalogue and conservatively use
/// UTF-8 rather than inventing a lossy mapping.
fn locale_system_encoding(locale: Option<&str>) -> SystemEncoding {
    let Some(locale) = locale else {
        return SystemEncoding::Iso88591;
    };
    let folded = locale.to_ascii_lowercase();
    if folded == "c" || folded == "posix" {
        return SystemEncoding::Iso88591;
    }
    if folded.contains("utf-8") || folded.contains("utf8") {
        return SystemEncoding::Utf8;
    }
    if folded.contains("iso8859-1") || folded.contains("iso-8859-1") {
        return SystemEncoding::Iso88591;
    }
    SystemEncoding::Utf8
}

/// Let a write beyond the process's file size limit (`ulimit -f`) fail with
/// `EFBIG`, where the system would otherwise end the process.
///
/// The setting is process-wide, so it is for a program to make as it starts,
/// not for a library. It catches `SIGXFSZ`, and doesn't ignore it, because a
/// caught signal has its default again in the programs this one runs.
///
/// # Errors
/// The system refuses the handler.
#[cfg(unix)]
pub fn report_oversized_writes() -> std::io::Result<()> {
    let caught = std::sync::Arc::default();
    signal_hook::flag::register(signal_hook::consts::SIGXFSZ, caught).map(drop)
}

/// Other systems have no such signal.
///
/// # Errors
/// None.
#[cfg(not(unix))]
pub fn report_oversized_writes() -> std::io::Result<()> {
    Ok(())
}

/// Map a `std::io::Error` onto the host-neutral [`HostError`].
/// The host failure a standard library error stands for.
#[must_use]
pub fn map_io(e: &std::io::Error) -> HostError {
    use std::io::ErrorKind;
    if let Some(errno) = named_errno(e) {
        return HostError::Posix(errno);
    }
    #[cfg(windows)]
    if let Some(error) = windows::converted(e) {
        return error;
    }
    match e.kind() {
        ErrorKind::NotFound => HostError::NotFound,
        ErrorKind::PermissionDenied => HostError::Permission,
        ErrorKind::AlreadyExists => HostError::AlreadyExists,
        ErrorKind::IsADirectory => HostError::IsADirectory,
        ErrorKind::NotADirectory => HostError::NotADirectory,
        ErrorKind::DirectoryNotEmpty => HostError::DirectoryNotEmpty,
        ErrorKind::WouldBlock => HostError::WouldBlock,
        _ => HostError::Io(e.to_string()),
    }
}

/// The errnos [`HostError`] has no variant for. `std` files `EPERM` with
/// `EACCES`, and Tcl tells them apart.
#[cfg(unix)]
fn named_errno(e: &std::io::Error) -> Option<&'static str> {
    use nix::errno::Errno;
    Some(match Errno::from_raw(e.raw_os_error()?) {
        Errno::EBUSY => "EBUSY",
        Errno::EDQUOT => "EDQUOT",
        Errno::EFBIG => "EFBIG",
        Errno::EINVAL => "EINVAL",
        Errno::EIO => "EIO",
        Errno::ELOOP => "ELOOP",
        Errno::EMFILE => "EMFILE",
        Errno::EMLINK => "EMLINK",
        Errno::ENAMETOOLONG => "ENAMETOOLONG",
        Errno::ENFILE => "ENFILE",
        Errno::ENOSPC => "ENOSPC",
        Errno::EPIPE => "EPIPE",
        Errno::EPERM => "EPERM",
        Errno::EROFS => "EROFS",
        Errno::ESPIPE => "ESPIPE",
        Errno::ETXTBSY => "ETXTBSY",
        Errno::EXDEV => "EXDEV",
        _ => return None,
    })
}

#[cfg(not(unix))]
fn named_errno(e: &std::io::Error) -> Option<&'static str> {
    use std::io::ErrorKind;
    match e.kind() {
        ErrorKind::BrokenPipe => Some("EPIPE"),
        ErrorKind::CrossesDevices => Some("EXDEV"),
        ErrorKind::InvalidInput => Some("EINVAL"),
        ErrorKind::NotSeekable => Some("ESPIPE"),
        ErrorKind::ReadOnlyFilesystem => Some("EROFS"),
        ErrorKind::StorageFull => Some("ENOSPC"),
        _ => None,
    }
}

struct NativeClock;

impl Clock for NativeClock {
    fn now_secs(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_secs()).ok())
            .unwrap_or(0)
    }

    fn now_millis(&self) -> i128 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| i128::try_from(d.as_millis()).ok())
            .unwrap_or(0)
    }

    fn now_micros(&self) -> i128 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| i128::try_from(d.as_micros()).ok())
            .unwrap_or(0)
    }

    /// The system zone: `TZ` when set, else `/etc/localtime` (or the Windows
    /// zone), falling back to UTC when neither names one.
    fn local_time_zone(&self) -> tcl_platform::TimeZone {
        tcl_platform::TimeZone::system()
    }
}

struct NativeStdIo;

impl StdIo for NativeStdIo {
    fn write_stdout(&self, bytes: &[u8]) {
        let _ = std::io::stdout().write_all(bytes);
    }

    fn write_stderr(&self, bytes: &[u8]) {
        let _ = std::io::stderr().write_all(bytes);
    }

    fn flush_stdout(&self) {
        let _ = std::io::stdout().flush();
    }

    fn flush_stderr(&self) {
        let _ = std::io::stderr().flush();
    }
}

/// Environment view: reads fall through to the real process environment, but
/// writes and unsets are kept in a per-host override map (no `unsafe` global
/// mutation), a `None` entry hiding a variable the process has. The map is
/// shared with [`NativeProcess`], so a subprocess sees the same environment.
#[derive(Default, Clone)]
struct NativeEnv {
    overrides: Rc<RefCell<HashMap<OsString, Option<OsString>>>>,
}

impl NativeEnv {
    /// The one spelling of a variable's name that the overrides use.
    #[cfg(not(windows))]
    fn stored_name<'a>(&self, key: &'a OsStr) -> Cow<'a, OsStr> {
        let _ = self;
        Cow::Borrowed(key)
    }

    /// As the process or an earlier write spells it, which Windows finds
    /// whatever its case, and a new name as it is given.
    #[cfg(windows)]
    fn stored_name<'a>(&self, key: &'a OsStr) -> Cow<'a, OsStr> {
        std::env::vars_os()
            .map(|(name, _)| listed_name(name))
            .chain(self.overrides.borrow().keys().cloned())
            .find(|name| name.eq_ignore_ascii_case(key))
            .map_or(Cow::Borrowed(key), Cow::Owned)
    }

    fn value(&self, key: &OsStr) -> Option<OsString> {
        if let Some(value) = self.overrides.borrow().get(&*self.stored_name(key)) {
            return value.clone();
        }
        std::env::var_os(key)
    }

    fn replace(&self, key: &OsStr, value: Option<&OsStr>) {
        let key = self.stored_name(key).into_owned();
        self.overrides
            .borrow_mut()
            .insert(key, value.map(OsStr::to_owned));
    }

    fn entries(&self) -> HashMap<OsString, OsString> {
        let mut entries: HashMap<OsString, OsString> = std::env::vars_os()
            .map(|(key, value)| (listed_name(key), value))
            .collect();
        for (key, value) in self.overrides.borrow().iter() {
            match value {
                Some(value) => entries.insert(key.clone(), value.clone()),
                None => entries.remove(key),
            };
        }
        entries
    }
}

/// The name `env` gives a variable of the process.
#[cfg(not(windows))]
const fn listed_name(key: OsString) -> OsString {
    key
}

/// `TclSetupEnv`: these two are always in capitals.
#[cfg(windows)]
fn listed_name(key: OsString) -> OsString {
    ["PATH", "COMSPEC"]
        .into_iter()
        .find(|name| key.eq_ignore_ascii_case(name))
        .map_or(key, OsString::from)
}

#[cfg(unix)]
impl tcl_platform::ByteEnv for NativeEnv {
    fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.value(OsStr::from_bytes(key)).map(OsString::into_vec)
    }

    fn set(&self, key: &[u8], val: &[u8]) {
        self.replace(OsStr::from_bytes(key), Some(OsStr::from_bytes(val)));
    }

    fn unset(&self, key: &[u8]) {
        self.replace(OsStr::from_bytes(key), None);
    }

    fn vars(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        self.entries()
            .into_iter()
            .map(|(key, value)| (key.into_vec(), value.into_vec()))
            .collect()
    }
}

impl Env for NativeEnv {
    fn get(&self, key: &str) -> Option<String> {
        self.value(OsStr::new(key))?.into_string().ok()
    }

    fn set(&self, key: &str, val: &str) {
        self.replace(OsStr::new(key), Some(OsStr::new(val)));
    }

    fn unset(&self, key: &str) {
        self.replace(OsStr::new(key), None);
    }

    /// Leaves out an entry that is not Unicode; [`Env::as_bytes`] has it.
    fn vars(&self) -> Vec<(String, String)> {
        self.entries()
            .into_iter()
            .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
            .collect()
    }

    #[cfg(unix)]
    fn as_bytes(&self) -> Option<&dyn tcl_platform::ByteEnv> {
        Some(self)
    }

    fn cwd(&self) -> Result<String, HostError> {
        let current = std::env::current_dir().map_err(|e| map_io(&e))?;
        let named = CWD_NAME.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(match &*named {
            Some((directory, name)) if *directory == current => name.clone(),
            _ => shown(&current),
        })
    }

    fn chdir(&self, path: &str) -> Result<(), HostError> {
        std::env::set_current_dir(native_path(path)).map_err(|e| map_io(&e))?;
        *CWD_NAME.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }

    fn chdir_as(&self, path: &str, name: &str) -> Result<(), HostError> {
        let before = std::env::current_dir().ok();
        std::env::set_current_dir(native_path(path)).map_err(|e| map_io(&e))?;
        let current = std::env::current_dir().ok();
        if current != before {
            *CWD_NAME.lock().unwrap_or_else(PoisonError::into_inner) =
                current.map(|current| (current, name.to_owned()));
        }
        Ok(())
    }

    fn current_exe(&self) -> Option<String> {
        std::env::current_exe().ok().map(|p| shown(&p))
    }

    #[cfg(windows)]
    fn os_version(&self) -> Option<String> {
        let version = windows_version::OsVersion::current();
        Some(format!("{}.{}", version.major, version.minor))
    }

    #[cfg(unix)]
    fn os_version(&self) -> Option<String> {
        let name = nix::sys::utsname::uname().ok()?;
        Some(name.release().to_string_lossy().into_owned())
    }

    fn process_id(&self) -> Option<u32> {
        Some(std::process::id())
    }

    #[cfg(unix)]
    fn host_name(&self) -> Option<String> {
        let name = nix::unistd::gethostname().ok()?;
        Some(name.to_string_lossy().into_owned())
    }

    /// `InitializeHostName`: in small letters.
    #[cfg(windows)]
    fn host_name(&self) -> Option<String> {
        Some(self.get("COMPUTERNAME")?.to_lowercase())
    }

    #[cfg(windows)]
    fn user_name(&self) -> Option<String> {
        self.get("USERNAME")
    }

    /// The real user's name (`getpwuid(getuid())`).
    #[cfg(unix)]
    fn user_name(&self) -> Option<String> {
        self.principal_name(Principal::User, u64::from(nix::unistd::getuid().as_raw()))
    }

    /// The system user database's `pw_dir` for `user` (`getpwnam_r`).
    fn user_home(&self, user: &str) -> Option<String> {
        user_home(user)
    }

    #[cfg(unix)]
    fn effective_uid(&self) -> Option<u64> {
        Some(u64::from(nix::unistd::geteuid().as_raw()))
    }

    #[cfg(unix)]
    fn principal_name(&self, kind: Principal, id: u64) -> Option<String> {
        use nix::unistd::{Gid, Group, Uid, User};
        let id = u32::try_from(id).ok()?;
        match kind {
            Principal::User => User::from_uid(Uid::from_raw(id))
                .ok()?
                .map(|user| user.name),
            Principal::Group => Group::from_gid(Gid::from_raw(id))
                .ok()?
                .map(|group| group.name),
        }
    }

    #[cfg(unix)]
    fn principal_id(&self, kind: Principal, name: &str) -> Option<u32> {
        use nix::unistd::{Group, User};
        match kind {
            Principal::User => User::from_name(name).ok()?.map(|user| user.uid.as_raw()),
            Principal::Group => Group::from_name(name).ok()?.map(|group| group.gid.as_raw()),
        }
    }
}

/// On a system that ignores case: the last element of `path` as its directory lists it.
#[cfg(any(windows, target_os = "macos"))]
fn name_on_disk(path: &Path) -> Option<String> {
    let Some(std::path::Component::Normal(given)) = path.components().next_back() else {
        return None;
    };
    let text = |name: &OsStr| name.to_string_lossy().into_owned();
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_symlink()
        && let Ok(full) = std::fs::canonicalize(path)
    {
        return full.file_name().map(text);
    }
    let directory = match path.parent() {
        Some(parent) if parent.as_os_str().is_empty() => Path::new("."),
        Some(parent) => parent,
        None => return None,
    };
    let given = text(given);
    let wanted = given.to_lowercase();
    let names = std::fs::read_dir(directory)
        .ok()?
        .filter_map(|entry| Some(text(&entry.ok()?.file_name())));
    let mut found = None;
    for name in names {
        if name == given {
            return Some(name);
        }
        if name.to_lowercase() == wanted {
            found = Some(name);
        }
    }
    found
}

#[cfg(unix)]
fn user_home(user: &str) -> Option<String> {
    if user.is_empty() {
        return None;
    }
    let entry = nix::unistd::User::from_name(user).ok()??;
    Some(entry.dir.to_string_lossy().into_owned())
}

#[cfg(windows)]
fn user_home(user: &str) -> Option<String> {
    windows::user_home(user)
}

#[cfg(not(any(unix, windows)))]
fn user_home(_user: &str) -> Option<String> {
    None
}

/// `path` for the standard library: on Windows with `\`, which a name that
/// starts `\\?\` needs (`TclNativeCreateNativeRep`).
#[must_use]
pub fn native_path(path: &str) -> Cow<'_, Path> {
    if cfg!(windows) && path.contains('/') {
        return Cow::Owned(path.replace('/', "\\").into());
    }
    Cow::Borrowed(Path::new(path))
}

/// Open the file that Tcl calls `path`.
///
/// # Errors
/// As [`OpenOptions::open`].
pub fn open_file(options: &OpenOptions, path: &str) -> std::io::Result<File> {
    let path = native_path(path);
    let opened = options.open(&path);
    #[cfg(windows)]
    if opened.is_err() && windows::is_device(&path) {
        // There is nothing to create or to cut off.
        return options.clone().create(false).truncate(false).open(&path);
    }
    opened
}

/// `path` as Tcl writes it: on Windows with `/`, and without the `\\?\` of a
/// long name (`TclpGetCwd`, `tclWinProcessPath`).
fn shown(path: &Path) -> String {
    let text = path.to_string_lossy();
    if !cfg!(windows) {
        return text.into_owned();
    }
    let text = text.replace('\\', "/");
    match text.strip_prefix("//?/") {
        Some(rest) => match rest.strip_prefix("UNC/") {
            Some(share) => format!("//{share}"),
            None => rest.to_owned(),
        },
        None => text,
    }
}

struct NativeFs;

impl Filesystem for NativeFs {
    fn macos_glob_nocase(&self) -> bool {
        cfg!(target_os = "macos")
    }

    #[cfg(target_os = "macos")]
    fn finder(&self) -> Option<&dyn tcl_platform::FinderFiles> {
        Some(&finder::Finder)
    }

    fn exists(&self, path: &str) -> bool {
        self.metadata(path).is_ok()
    }

    fn metadata(&self, path: &str) -> Result<Metadata, HostError> {
        let path = native_path(path);
        described(&path, std::fs::metadata(&path))
    }

    fn symlink_metadata(&self, path: &str) -> Result<Metadata, HostError> {
        let path = native_path(path);
        described(&path, std::fs::symlink_metadata(&path))
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, HostError> {
        std::fs::read(native_path(path)).map_err(|e| map_io(&e))
    }

    fn write(&self, path: &str, data: &[u8]) -> Result<(), HostError> {
        std::fs::write(native_path(path), data).map_err(|e| map_io(&e))
    }

    fn read_dir(&self, path: &str) -> Result<Vec<String>, HostError> {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(native_path(path)).map_err(|e| map_io(&e))? {
            let entry = entry.map_err(|e| map_io(&e))?;
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
        Ok(names)
    }

    fn create_dir_all(&self, path: &str) -> Result<(), HostError> {
        std::fs::create_dir_all(native_path(path)).map_err(|e| map_io(&e))
    }

    fn create_dir(&self, path: &str) -> Result<(), HostError> {
        std::fs::create_dir(native_path(path)).map_err(|e| map_io(&e))
    }

    fn remove(&self, path: &str, recursive: bool) -> Result<(), HostError> {
        let meta = std::fs::symlink_metadata(native_path(path)).map_err(|e| map_io(&e))?;
        #[cfg(windows)]
        if windows::is_link_to_directory(&meta) {
            return std::fs::remove_dir(native_path(path)).map_err(|e| map_io(&e));
        }
        if meta.is_dir() {
            if recursive {
                // On Windows a read-only file would stop `remove_dir_all`.
                if cfg!(windows) {
                    for name in self.read_dir(path)? {
                        self.remove(&format!("{path}/{name}"), true)?;
                    }
                    std::fs::remove_dir(native_path(path))
                } else {
                    std::fs::remove_dir_all(native_path(path))
                }
            } else {
                std::fs::remove_dir(native_path(path))
            }
        } else {
            although_read_only(path, || std::fs::remove_file(native_path(path)))
        }
        .map_err(|e| map_io(&e))
    }

    #[cfg(unix)]
    fn accessible(&self, path: &str, access: Access) -> bool {
        use nix::unistd::AccessFlags;
        let flags = match access {
            Access::Read => AccessFlags::R_OK,
            Access::Write => AccessFlags::W_OK,
            Access::Execute => AccessFlags::X_OK,
        };
        nix::unistd::access(path, flags).is_ok()
    }

    #[cfg(windows)]
    fn accessible(&self, path: &str, access: Access) -> bool {
        windows::accessible(&native_path(path), access)
    }

    #[cfg(any(windows, target_os = "macos"))]
    fn name_on_disk(&self, path: &str) -> Option<String> {
        name_on_disk(&native_path(path))
    }

    #[cfg(unix)]
    fn follows_links(&self) -> bool {
        true
    }

    #[cfg(unix)]
    fn real_path(&self, path: &str) -> Option<String> {
        let path = std::fs::canonicalize(native_path(path)).ok()?;
        Some(shown(&path))
    }

    #[cfg(windows)]
    fn drive_directory(&self, letter: char) -> Option<String> {
        let directory = std::path::absolute(format!("{letter}:")).ok()?;
        Some(shown(&directory))
    }

    #[cfg(windows)]
    fn volumes(&self) -> Vec<String> {
        windows::volumes()
    }

    #[cfg(windows)]
    fn attribute_bits(&self, path: &str) -> Result<u32, HostError> {
        use std::os::windows::fs::MetadataExt;
        std::fs::symlink_metadata(native_path(path))
            .map(|meta| meta.file_attributes())
            .map_err(|e| map_io(&e))
    }

    #[cfg(windows)]
    fn set_read_only(&self, path: &str, read_only: bool) -> Result<(), HostError> {
        let path = native_path(path);
        std::fs::metadata(&path)
            .and_then(|meta| {
                let mut permissions = meta.permissions();
                permissions.set_readonly(read_only);
                std::fs::set_permissions(&path, permissions)
            })
            .map_err(|e| map_io(&e))
    }

    fn rename(&self, source: &str, target: &str) -> Result<(), HostError> {
        although_read_only(target, || {
            std::fs::rename(native_path(source), native_path(target))
        })
        .map_err(|e| map_io(&e))
        .or_else(|error| renamed_otherwise(&native_path(source), &native_path(target), error))
    }

    fn copy(&self, source: &str, target: &str) -> Result<(), HostError> {
        #[cfg(unix)]
        {
            use nix::sys::stat::{Mode, SFlag, mknod};
            use std::os::unix::fs::FileTypeExt;
            let meta = std::fs::symlink_metadata(source).map_err(|e| map_io(&e))?;
            let kind = meta.file_type();
            // Reading a fifo or a device could wait for ever.
            let special = if kind.is_fifo() {
                Some(SFlag::S_IFIFO)
            } else if kind.is_char_device() {
                Some(SFlag::S_IFCHR)
            } else if kind.is_block_device() {
                Some(SFlag::S_IFBLK)
            } else {
                None
            };
            if let Some(special) = special {
                // `lstat` for `st_rdev` in the platform's own `dev_t`.
                return nix::sys::stat::lstat(source)
                    .and_then(|stat| {
                        let mode = Mode::S_IRUSR | Mode::S_IWUSR;
                        mknod(target, special, mode, stat.st_rdev)
                    })
                    .map_err(|errno| map_io(&errno.into()));
            }
        }
        std::fs::copy(native_path(source), native_path(target))
            .map(|_| ())
            .map_err(|e| map_io(&e))
    }

    fn create_temporary(
        &self,
        prefix: &str,
        suffix: &str,
        directory: bool,
    ) -> Result<String, HostError> {
        loop {
            let path = format!("{prefix}{}{suffix}", random_characters());
            let made = if directory {
                #[cfg_attr(not(unix), expect(unused_mut))]
                let mut builder = std::fs::DirBuilder::new();
                #[cfg(unix)]
                std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
                builder.create(native_path(&path))
            } else {
                let mut options = OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
                options.open(native_path(&path)).map(|_| ())
            };
            match made {
                Ok(()) => return Ok(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(map_io(&e)),
            }
        }
    }

    #[cfg(unix)]
    fn set_permissions(&self, path: &str, mode: u32) -> Result<(), HostError> {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
            .map_err(|e| map_io(&e))
    }

    #[cfg(unix)]
    fn set_owner(&self, path: &str, kind: Principal, id: u32) -> Result<(), HostError> {
        let (uid, gid) = match kind {
            Principal::User => (Some(id), None),
            Principal::Group => (None, Some(id)),
        };
        std::os::unix::fs::chown(path, uid, gid).map_err(|e| map_io(&e))
    }

    fn readlink(&self, path: &str) -> Result<String, HostError> {
        std::fs::read_link(native_path(path))
            .map(|p| shown(&p))
            .map_err(|e| {
                const NOT_A_REPARSE_POINT: i32 = 4390;
                if cfg!(windows) && e.raw_os_error() == Some(NOT_A_REPARSE_POINT) {
                    return HostError::NotADirectory;
                }
                map_io(&e)
            })
    }

    fn link(&self, link: &str, target: &str, hard: bool) -> Result<(), HostError> {
        create_link(&native_path(link), &native_path(target), hard)
    }

    /// Through the path, since a file its owner cannot read has times to set
    /// too.
    #[cfg(unix)]
    fn set_times(&self, path: &str, atime_secs: i64, mtime_secs: i64) -> Result<(), HostError> {
        use nix::sys::time::{TimeVal, TimeValLike};
        nix::sys::stat::utimes(
            path,
            &TimeVal::seconds(atime_secs),
            &TimeVal::seconds(mtime_secs),
        )
        .map_err(|errno| map_io(&errno.into()))
    }

    /// `TclpUtime`: a handle for the attributes alone, which a read-only file
    /// and a directory have too.
    #[cfg(windows)]
    fn set_times(&self, path: &str, atime_secs: i64, mtime_secs: i64) -> Result<(), HostError> {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        let times = std::fs::FileTimes::new()
            .set_accessed(epoch_time(atime_secs))
            .set_modified(epoch_time(mtime_secs));
        OpenOptions::new()
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(native_path(path))
            .and_then(|file| file.set_times(times))
            .map_err(|e| map_io(&e))
    }
}

#[cfg(not(windows))]
const fn renamed_otherwise(
    _source: &Path,
    _target: &Path,
    error: HostError,
) -> Result<(), HostError> {
    Err(error)
}

#[cfg(windows)]
use windows::renamed_otherwise;

/// Replace or delete the file `path` through `action`, which a file's own mode
/// does not prevent on Unix.
#[cfg(not(windows))]
fn although_read_only(
    _path: &str,
    action: impl FnOnce() -> std::io::Result<()>,
) -> std::io::Result<()> {
    action()
}

/// Replace or delete the file `path` through `action`. Windows refuses both
/// for a read-only file, so `tclWinFCmd.c` clears the attribute first, and sets
/// it again after a failure.
#[cfg(windows)]
fn although_read_only(
    path: &str,
    action: impl FnOnce() -> std::io::Result<()>,
) -> std::io::Result<()> {
    let path = native_path(path);
    let permissions = match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() && meta.permissions().readonly() => meta.permissions(),
        _ => return action(),
    };
    let mut writable = permissions.clone();
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "clears a single attribute on Windows"
    )]
    writable.set_readonly(false);
    std::fs::set_permissions(&path, writable)?;
    action().inspect_err(|_| {
        let _ = std::fs::set_permissions(&path, permissions);
    })
}

/// Six characters nothing else is likely to choose, as `mkstemp` picks them.
fn random_characters() -> String {
    use std::hash::{BuildHasher, Hasher};
    const LETTERS: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut bits = std::hash::RandomState::new().build_hasher().finish();
    (0..6)
        .map(|_| {
            let letter = LETTERS[usize::try_from(bits % 62).expect("under 62")];
            bits /= 62;
            char::from(letter)
        })
        .collect()
}

#[cfg(windows)]
fn epoch_time(secs: i64) -> SystemTime {
    if secs < 0 {
        UNIX_EPOCH - Duration::from_secs(secs.unsigned_abs())
    } else {
        UNIX_EPOCH + Duration::from_secs(secs.cast_unsigned())
    }
}

fn create_link(
    link: &std::path::Path,
    target: &std::path::Path,
    hard: bool,
) -> Result<(), HostError> {
    if hard {
        std::fs::hard_link(target, link).map_err(|e| map_io(&e))
    } else {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).map_err(|e| map_io(&e))
        }
        #[cfg(windows)]
        {
            let is_dir = std::fs::metadata(target).is_ok_and(|m| m.is_dir());
            if is_dir {
                std::os::windows::fs::symlink_dir(target, link).map_err(|e| map_io(&e))
            } else {
                std::os::windows::fs::symlink_file(target, link).map_err(|e| map_io(&e))
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (link, target);
            Err(HostError::Unsupported)
        }
    }
}

#[cfg(not(windows))]
fn described(
    _path: &Path,
    found: std::io::Result<std::fs::Metadata>,
) -> Result<Metadata, HostError> {
    found.map(|meta| meta_from(&meta)).map_err(|e| map_io(&e))
}

/// `NativeStat`: with the mode and device number that C makes up.
#[cfg(windows)]
fn described(
    path: &Path,
    found: std::io::Result<std::fs::Metadata>,
) -> Result<Metadata, HostError> {
    let meta = match found {
        Ok(meta) => meta,
        Err(_) if windows::is_device(path) => return Ok(windows::device_metadata()),
        Err(error) => return Err(map_io(&error)),
    };
    let mode = windows::mode(path, &meta);
    let dev = windows::drive_number(path);
    Ok(Metadata {
        mode,
        executable: mode & 0o111 != 0,
        dev,
        rdev: dev,
        ctime_secs: meta.created().map_or(0, epoch_seconds),
        ..meta_from(&meta)
    })
}

#[cfg(not(unix))]
fn epoch_seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_secs()).ok())
        .unwrap_or(0)
}

/// Project a `std::fs::Metadata` onto the portable [`Metadata`]. `is_symlink`
/// comes from the file type, so it is `true` only when the source was a
/// non-following `symlink_metadata` of an actual link (a following `metadata`
/// resolves the link and reports the target).
fn meta_from(m: &std::fs::Metadata) -> Metadata {
    let ft = m.file_type();
    // Executability from the Unix mode bits; elsewhere (no Unix perms) we cannot
    // tell, so assume yes rather than hiding a runnable file.
    #[cfg(unix)]
    let executable = {
        use std::os::unix::fs::PermissionsExt;
        m.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(unix))]
    let executable = true;
    #[cfg(unix)]
    let (
        dev,
        ino,
        nlink,
        uid,
        gid,
        mode,
        blocks,
        blksize,
        rdev,
        atime_secs,
        mtime_secs,
        ctime_secs,
    ) = {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        (
            m.dev(),
            m.ino(),
            m.nlink(),
            u64::from(m.uid()),
            u64::from(m.gid()),
            m.permissions().mode(),
            m.blocks(),
            m.blksize(),
            m.rdev(),
            m.atime(),
            m.mtime(),
            m.ctime(),
        )
    };
    #[cfg(not(unix))]
    let (
        dev,
        ino,
        nlink,
        uid,
        gid,
        mode,
        blocks,
        blksize,
        rdev,
        atime_secs,
        mtime_secs,
        ctime_secs,
    ) = {
        let seconds = |time: std::io::Result<SystemTime>| time.map_or(0, epoch_seconds);
        (
            0,
            0,
            1,
            0,
            0,
            0,
            0,
            0,
            0,
            seconds(m.accessed()),
            seconds(m.modified()),
            0,
        )
    };
    Metadata {
        is_dir: ft.is_dir(),
        is_file: ft.is_file(),
        is_symlink: ft.is_symlink(),
        executable,
        len: m.len(),
        mtime_secs,
        dev,
        ino,
        nlink,
        uid,
        gid,
        mode,
        blocks,
        blksize,
        rdev,
        atime_secs,
        ctime_secs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use tcl_platform::{ErrorStream, Pipeline, PipelineCommand};

    #[cfg(unix)]
    fn command(words: &[&str]) -> Pipeline {
        Pipeline {
            commands: vec![PipelineCommand {
                words: words.iter().map(|word| word.as_bytes().to_vec()).collect(),
                joins_error: false,
            }],
            input: None,
            output: None,
            error: ErrorStream::Captured,
        }
    }

    #[test]
    fn a_directory_and_a_read_only_file_have_times_to_set() {
        let dir = std::env::temp_dir().join(format!("tcl-host-times-{}", std::process::id()));
        std::fs::create_dir(&dir).expect("a directory");
        let file = dir.join("file");
        std::fs::write(&file, "x").expect("a file");
        let writable = std::fs::metadata(&file).expect("its data").permissions();
        let mut read_only = writable.clone();
        read_only.set_readonly(true);
        std::fs::set_permissions(&file, read_only).expect("read only");

        let host = NativeHost::new();
        let fs = host.filesystem().expect("a filesystem capability");
        let modified = [&file, &dir].map(|path| {
            let path = path.to_str().expect("UTF-8");
            fs.set_times(path, 1_000_000_000, 1_100_000_000)
                .and_then(|()| fs.metadata(path))
                .map(|meta| meta.mtime_secs)
        });

        std::fs::set_permissions(&file, writable).expect("writable");
        std::fs::remove_dir_all(&dir).expect("removed");
        assert_eq!(modified, [Ok(1_100_000_000), Ok(1_100_000_000)]);
    }

    #[cfg(unix)]
    #[test]
    fn commands_run_side_by_side() {
        let mut pipeline = command(&["yes"]);
        pipeline.commands.extend(command(&["head", "-2"]).commands);
        let out = NativeHost::new()
            .process()
            .expect("a process capability")
            .run(pipeline)
            .expect("both start");
        assert_eq!(out.stdout, b"y\ny\n");
        assert_eq!(out.children.len(), 2);
    }

    #[test]
    fn an_unset_hides_the_process_variable_and_a_set_restores_it() {
        let env = NativeEnv::default();
        let path = env.get("PATH");
        env.unset("PATH");
        assert_eq!(env.get("PATH"), None);
        assert!(env.vars().iter().all(|(key, _)| key != "PATH"));
        env.set("PATH", "/x");
        assert_eq!(env.get("PATH").as_deref(), Some("/x"));
        assert!(env.vars().contains(&("PATH".to_owned(), "/x".to_owned())));
        assert!(path.is_some(), "the test process has a PATH");
    }

    /// tclsh hands `set env() val` to a child as the entry `=val`.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_empty_name_reaches_a_subprocess() {
        let host = NativeHost::new();
        host.env().set("", "val");
        let out = host
            .process()
            .expect("a process capability")
            .run(command(&["cat", "/proc/self/environ"]))
            .expect("cat runs");
        assert!(
            out.stdout
                .split(|&byte| byte == 0)
                .any(|entry| entry == b"=val")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_subprocess_runs_in_the_hosts_environment() {
        let host = NativeHost::new();
        host.env().set("TCL_LSP_ENV_PROBE", "seen");
        host.env().unset("HOME");
        host.env().set("TCL_LSP_NUL\0NAME", "x");
        host.env().set("TCL_LSP_NUL_VALUE", "a\0b");
        let out = host
            .process()
            .expect("a process capability")
            .run(command(&[
                "sh",
                "-c",
                "echo \"$TCL_LSP_ENV_PROBE:${HOME-unset}:$TCL_LSP_NUL_VALUE\"",
            ]))
            .expect("sh runs despite NULs in the overrides");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "seen:unset:a");
    }

    #[cfg(unix)]
    #[test]
    fn a_user_home_comes_from_the_system_user_database() {
        let home = NativeEnv::default()
            .user_home("root")
            .expect("root has a home");
        assert!(home.starts_with('/'), "{home}");
        assert_eq!(NativeEnv::default().user_home("no_such_user_x"), None);
        assert_eq!(NativeEnv::default().user_home(""), None);
        assert_eq!(NativeEnv::default().user_home("a\0b"), None);
    }

    #[test]
    fn system_encoding_follows_tcl_unix_locale_defaults() {
        assert_eq!(locale_system_encoding(None), SystemEncoding::Iso88591);
        assert_eq!(locale_system_encoding(Some("C")), SystemEncoding::Iso88591);
        assert_eq!(
            locale_system_encoding(Some("POSIX")),
            SystemEncoding::Iso88591
        );
        assert_eq!(
            locale_system_encoding(Some("C.UTF-8")),
            SystemEncoding::Utf8
        );
        assert_eq!(
            locale_system_encoding(Some("en_GB.utf8")),
            SystemEncoding::Utf8
        );
        assert_eq!(
            locale_system_encoding(Some("en_US.ISO-8859-1")),
            SystemEncoding::Iso88591
        );
    }

    #[cfg(unix)]
    #[test]
    fn native_environment_skips_non_unicode_entries_without_panicking() {
        use std::os::unix::ffi::OsStringExt;

        const CHILD_MARKER: &str = "TCL_HOST_NATIVE_NON_UNICODE_CHILD";
        const UNICODE_SENTINEL: &str = "TCL_HOST_NATIVE_UNICODE_SENTINEL";
        if std::env::var_os(CHILD_MARKER).is_some() {
            let vars = NativeHost::new().env().vars();
            assert!(
                vars.iter()
                    .any(|(key, value)| { key == UNICODE_SENTINEL && value == "visible" })
            );
            return;
        }

        let executable = std::env::current_exe().expect("current test executable");
        let invalid_name = std::ffi::OsString::from_vec(b"TCL_HOST_NATIVE_\xff".to_vec());
        let invalid_value = std::ffi::OsString::from_vec(vec![0xff]);
        let status = std::process::Command::new(executable)
            .arg("--exact")
            .arg("tests::native_environment_skips_non_unicode_entries_without_panicking")
            .arg("--nocapture")
            .env(CHILD_MARKER, "1")
            .env(UNICODE_SENTINEL, "visible")
            .env(invalid_name, "ignored")
            .env("TCL_HOST_NATIVE_INVALID_VALUE", invalid_value)
            .status()
            .expect("run child test process");
        assert!(status.success(), "child test process failed: {status}");
    }
}
