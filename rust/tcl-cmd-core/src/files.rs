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

//! The filesystem subcommands of `file`: `copy`, `rename`, `link`, `stat`,
//! `attributes` and the rest that look at or change what is on the disk.
//!
//! [`Files`] reads each subcommand's words and builds the emulated release's
//! errors; the host's [`Filesystem`] and [`Env`] do the work. The path-text
//! subcommands (`join`, `dirname`, …) are in [`crate::path`].

use std::borrow::Cow;

use tcl_dialect::TclVersion;
use tcl_platform::{Access, Env, Filesystem, Host, HostError, Metadata, Principal};

use crate::error::CmdError;
use crate::path::{self, PathReading, PathType};
use crate::platform::bad_force_option;
use crate::prefix::OptionTable;
use crate::switch::wide_int;

pub(crate) mod finder;

/// The permission bits `file attributes -permissions` keeps (`0x00007FFF`).
const MODE_BITS: u32 = 0o77777;

/// The low 32 bits, as C's cast to an unsigned `int` keeps them.
fn low_word(value: i64) -> u32 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

const ATTRIBUTES: OptionTable<'static> = OptionTable::abbreviating(
    "option",
    if cfg!(windows) {
        &[
            "-archive",
            "-hidden",
            "-longname",
            "-readonly",
            "-shortname",
            "-system",
        ]
    } else {
        &["-group", "-owner", "-permissions"]
    },
);

/// The bits of [`Filesystem::attribute_bits`].
pub(crate) mod attribute {
    pub(crate) const READONLY: u32 = 0x1;
    pub(crate) const HIDDEN: u32 = 0x2;
    pub(crate) const SYSTEM: u32 = 0x4;
    pub(crate) const DIRECTORY: u32 = 0x10;
    pub(crate) const ARCHIVE: u32 = 0x20;
    pub(crate) const REPARSE_POINT: u32 = 0x400;

    /// The bit that an option of `file attributes` shows.
    pub(crate) fn of_option(option: &str) -> Option<u32> {
        Some(match option {
            "-archive" => ARCHIVE,
            "-hidden" => HIDDEN,
            "-readonly" => READONLY,
            "-system" => SYSTEM,
            _ => return None,
        })
    }
}

/// Which of a file's times `file atime` and `file mtime` mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileTime {
    Access,
    Modification,
}

/// What `file attributes` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attributes {
    /// Every option and its value.
    All(NamedValues),
    /// The value of the one option asked for.
    One(String),
    /// Options were set, so there is no answer.
    Set,
}

/// The errno name, where the host gave one, and the text `Tcl_PosixError`
/// has for `error` in `release`: 9.0 reworded several.
#[must_use]
pub fn posix_error(error: &HostError, release: TclVersion) -> (Option<&'static str>, String) {
    let errno = error.errno();
    let text = match errno {
        Some("EEXIST") if release >= TclVersion::V9_0 => "file exists",
        Some("EISDIR") if release >= TclVersion::V9_0 => "is a directory",
        Some("EPERM") if release < TclVersion::V9_0 => "not owner",
        Some("EBUSY") if release < TclVersion::V9_0 => "file busy",
        Some("EIO") if release < TclVersion::V9_0 => "I/O error",
        Some("EXDEV") if release < TclVersion::V9_0 => "cross-domain link",
        Some("ENFILE") if release < TclVersion::V9_0 => "file table overflow",
        Some("ETXTBSY") if release < TclVersion::V9_0 => "text file or pseudo-device busy",
        _ => return (errno, error.reason()),
    };
    (errno, text.to_owned())
}

/// `message: reason` with the POSIX error code.
pub(crate) fn posix_failure(message: &str, error: &HostError, release: TclVersion) -> CmdError {
    let (errno, reason) = posix_error(error, release);
    coded(format!("{message}: {reason}"), errno, &reason)
}

/// The failure to open the file `name`.
#[must_use]
pub fn open_failure(name: &str, error: &HostError, release: TclVersion) -> CmdError {
    posix_failure(&format!("couldn't open \"{name}\""), error, release)
}

fn coded(message: String, errno: Option<&str>, reason: &str) -> CmdError {
    match errno {
        Some(errno) => CmdError::with_error_code(
            message,
            tcl_syntax::list::join_list(["POSIX", errno, reason]),
        ),
        None => CmdError::new(message),
    }
}

/// `file type`'s word for an entry: from its mode, or from the kind flags on
/// a host that has no modes.
#[must_use]
pub const fn type_name(meta: &Metadata) -> &'static str {
    match meta.mode & 0o170_000 {
        0o100_000 => "file",
        0o040_000 => "directory",
        0o020_000 => "characterSpecial",
        0o060_000 => "blockSpecial",
        0o010_000 => "fifo",
        0o120_000 => "link",
        0o140_000 => "socket",
        _ if meta.is_dir => "directory",
        _ if meta.is_symlink => "link",
        _ if meta.is_file => "file",
        _ => "unknown",
    }
}

/// The two verbs of `FileCopyRename`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Transfer {
    Copy,
    Rename,
}

impl Transfer {
    const fn verb(self) -> &'static str {
        match self {
            Self::Copy => "copying",
            Self::Rename => "renaming",
        }
    }
}

/// A failed step of a copy: the native path it failed on, and why.
type Failure = (String, HostError);

/// Names and their values, in the order Tcl gives them.
pub type NamedValues = Vec<(&'static str, String)>;

/// `file`'s filesystem subcommands over one host, for one release. Each
/// method takes the words after the subcommand's name.
#[derive(Clone, Copy)]
pub struct Files<'h> {
    fs: &'h dyn Filesystem,
    env: &'h dyn Env,
    release: TclVersion,
}

impl<'h> Files<'h> {
    /// The subcommands over `host`'s filesystem.
    ///
    /// # Errors
    /// Where the host has no filesystem.
    pub fn new(host: &'h dyn Host, release: TclVersion) -> Result<Self, CmdError> {
        let fs = host
            .filesystem()
            .ok_or_else(|| CmdError::new("filesystem not available"))?;
        Ok(Self {
            fs,
            env: host.env(),
            release,
        })
    }

    /// `file copy ?-force? ?--? source ?source ...? target`. A link is copied
    /// as a link, and a directory with all it holds.
    ///
    /// # Errors
    /// The release's option, arity or copy error.
    pub fn copy<W: AsRef<str>>(&self, words: &[W]) -> Result<(), CmdError> {
        self.transfer(words, Transfer::Copy)
    }

    /// `file rename ?-force? ?--? source ?source ...? target`, by copying and
    /// deleting where the target is on another filesystem.
    ///
    /// # Errors
    /// The release's option, arity or rename error.
    pub fn rename<W: AsRef<str>>(&self, words: &[W]) -> Result<(), CmdError> {
        self.transfer(words, Transfer::Rename)
    }

    /// `file mkdir ?dir ...?`, parents included.
    ///
    /// # Errors
    /// The first directory that cannot be made, or no word before 8.6.
    pub fn make_directories<W: AsRef<str>>(&self, words: &[W]) -> Result<(), CmdError> {
        if words.is_empty() && self.release < TclVersion::V8_6 {
            return Err(CmdError::wrong_args("file mkdir name ?name ...?"));
        }
        let reading = PathReading::of_release(self.release);
        for word in words {
            let word = word.as_ref();
            let failed = |name: &str, error: &HostError| {
                self.posix(format!("can't create directory \"{name}\""), error)
            };
            let elements = path::split(word.as_bytes(), reading);
            if elements.is_empty() {
                return Err(failed(word, &HostError::NotFound));
            }
            for count in 1..=elements.len() {
                let name = text(&path::join(&elements[..count], reading)).into_owned();
                let native = self.native(&name)?;
                match self.fs.metadata(&native) {
                    Ok(meta) if meta.is_dir => {}
                    Ok(_) => return Err(failed(&name, &HostError::AlreadyExists)),
                    Err(HostError::NotFound) => match self.fs.create_dir(&native) {
                        // Something else made it in between.
                        Ok(()) | Err(HostError::AlreadyExists) => {}
                        Err(error) => return Err(failed(&name, &error)),
                    },
                    Err(error) => return Err(failed(&name, &error)),
                }
            }
        }
        Ok(())
    }

    /// `file link ?-linktype? linkname ?target?`: what the link holds, or the
    /// `target` it was made with.
    ///
    /// # Errors
    /// The release's option, arity or link error.
    pub fn link<W: AsRef<str>>(&self, words: &[W]) -> Result<String, CmdError> {
        let (hard, link, target) = match words {
            [link] => return self.read_link(link.as_ref(), "read link"),
            [link, target] => (None, link.as_ref(), target.as_ref()),
            [kind, link, target] => (
                Some(self.link_is_hard(kind.as_ref())?),
                link.as_ref(),
                target.as_ref(),
            ),
            _ => {
                return Err(CmdError::wrong_args(
                    "file link ?-linktype? linkname ?target?",
                ));
            }
        };
        match self.make_link(link, target, hard)? {
            Ok(()) => Ok(target.to_owned()),
            Err(error) => Err(self.link_error(link, target, &error)?),
        }
    }

    /// `file readlink name`.
    ///
    /// # Errors
    /// Wrong arity, or a `name` that is no link.
    pub fn readlink<W: AsRef<str>>(&self, words: &[W]) -> Result<String, CmdError> {
        let verb = if self.release >= TclVersion::V8_6 {
            "read link"
        } else {
            "readlink"
        };
        self.read_link(one_name(words, "file readlink name")?, verb)
    }

    /// `file atime` and `file mtime`: the time, set first where a second word
    /// gives one.
    ///
    /// # Errors
    /// Wrong arity, an unreadable file, a bad integer or a time that cannot
    /// be set.
    pub fn time<W: AsRef<str>>(&self, words: &[W], which: FileTime) -> Result<i64, CmdError> {
        let (subcommand, noun) = match which {
            FileTime::Access => ("atime", "access"),
            FileTime::Modification => ("mtime", "modification"),
        };
        let (name, time) = match words {
            [name] => (name.as_ref(), None),
            [name, time] => (name.as_ref(), Some(time.as_ref())),
            _ => {
                return Err(CmdError::wrong_args(&format!(
                    "file {subcommand} name ?time?"
                )));
            }
        };
        let mut meta = self.metadata(name)?;
        if let Some(time) = time {
            let time = wide_int(time, self.release)?;
            let (access, modification) = match which {
                FileTime::Access => (time, meta.mtime_secs),
                FileTime::Modification => (meta.atime_secs, time),
            };
            self.fs
                .set_times(&self.native(name)?, access, modification)
                .map_err(|error| {
                    self.posix(
                        format!("could not set {noun} time for file \"{name}\""),
                        &error,
                    )
                })?;
            meta = self.metadata(name)?;
        }
        Ok(match which {
            FileTime::Access => meta.atime_secs,
            FileTime::Modification => meta.mtime_secs,
        })
    }

    /// `file size name`.
    ///
    /// # Errors
    /// Wrong arity or an unreadable file.
    pub fn size<W: AsRef<str>>(&self, words: &[W]) -> Result<u64, CmdError> {
        Ok(self.metadata(one_name(words, "file size name")?)?.len)
    }

    /// `file type name`, a link being a `link`.
    ///
    /// # Errors
    /// Wrong arity or an unreadable file.
    pub fn type_of<W: AsRef<str>>(&self, words: &[W]) -> Result<&'static str, CmdError> {
        let meta = self.link_metadata(one_name(words, "file type name")?)?;
        Ok(type_name(&meta))
    }

    /// The fields of `file stat` and, not following a link, `file lstat`,
    /// with the variable to store them in: 9.0 answers with a dictionary
    /// where no variable is named.
    ///
    /// # Errors
    /// Wrong arity or an unreadable file.
    pub fn stat<'w, W: AsRef<str>>(
        &self,
        words: &'w [W],
        follow: bool,
    ) -> Result<(NamedValues, Option<&'w str>), CmdError> {
        let (name, variable) = match words {
            [name, variable] => (name.as_ref(), Some(variable.as_ref())),
            [name] if self.release >= TclVersion::V9_0 => (name.as_ref(), None),
            _ => {
                let subcommand = if follow { "stat" } else { "lstat" };
                let variable = if self.release >= TclVersion::V9_0 {
                    "?varName?"
                } else {
                    "varName"
                };
                return Err(CmdError::wrong_args(&format!(
                    "file {subcommand} name {variable}"
                )));
            }
        };
        let meta = if follow {
            self.metadata(name)
        } else {
            self.link_metadata(name)
        }?;
        Ok((self.stat_fields(&meta, variable.is_some()), variable))
    }

    /// `file owned name`: whether the interpreter's user owns the file. A
    /// host without users owns whatever exists, and a `~user` that names no
    /// user owns nothing.
    ///
    /// # Errors
    /// Wrong arity.
    pub fn owned<W: AsRef<str>>(&self, words: &[W]) -> Result<bool, CmdError> {
        let name = one_name(words, "file owned name")?;
        Ok(self
            .metadata(name)
            .is_ok_and(|meta| self.env.effective_uid().is_none_or(|uid| uid == meta.uid)))
    }

    /// `file readable`, `file writable` and `file executable`.
    ///
    /// # Errors
    /// Wrong arity.
    pub fn accessible<W: AsRef<str>>(&self, words: &[W], access: Access) -> Result<bool, CmdError> {
        let usage = match access {
            Access::Read => "file readable name",
            Access::Write => "file writable name",
            Access::Execute => "file executable name",
        };
        let name = one_name(words, usage)?;
        Ok(self
            .native(name)
            .is_ok_and(|native| self.fs.accessible(&native, access)))
    }

    /// `file attributes name ?option? ?value? ?option value ...?` with the
    /// options of Unix, macOS or Windows.
    ///
    /// # Errors
    /// The release's arity, option, value or permission error.
    pub fn attributes<W: AsRef<str>>(&self, words: &[W]) -> Result<Attributes, CmdError> {
        let Some((name, words)) = words.split_first() else {
            return Err(CmdError::wrong_args(if self.release >= TclVersion::V8_6 {
                "file attributes name ?-option value ...?"
            } else {
                "file attributes name ?option? ?value? ?option value ...?"
            }));
        };
        let name = name.as_ref();
        let options = if self.release >= TclVersion::V8_5 && self.fs.finder().is_some() {
            finder::ATTRIBUTES
        } else {
            ATTRIBUTES
        };
        let option = |word: &W| {
            options
                .index_of_in(word.as_ref().as_bytes(), self.release)
                .map(|index| options.names()[index])
        };
        match words {
            [] => {
                let value = self.attributes_of(name)?;
                // An option that the file doesn't have is left out.
                Ok(Attributes::All(
                    options
                        .names()
                        .iter()
                        .filter_map(|&option| Some((option, value(option).ok()?)))
                        .collect(),
                ))
            }
            [word] => {
                let option = option(word)?;
                self.attributes_of(name)?(option).map(Attributes::One)
            }
            _ => {
                for pair in words.chunks(2) {
                    let option = option(&pair[0])?;
                    let Some(value) = pair.get(1) else {
                        return Err(CmdError::with_error_code(
                            format!("value for \"{}\" missing", pair[0].as_ref()),
                            "TCL OPERATION FATTR NOVALUE",
                        ));
                    };
                    self.set_attribute(name, option, value.as_ref())?;
                }
                Ok(Attributes::Set)
            }
        }
    }

    /// `file system name`: every path but the empty one is on the native filesystem.
    ///
    /// # Errors
    /// Wrong arity, an empty path, or a `~user` that names no user.
    pub fn system<W: AsRef<str>>(&self, words: &[W]) -> Result<&'static str, CmdError> {
        // The ensemble rewrite names the implementation command from 8.6.
        let usage = if self.release >= TclVersion::V8_6 {
            "::tcl::file::system name"
        } else {
            "file system name"
        };
        let name = one_name(words, usage)?;
        self.native(name)?;
        if name.is_empty() {
            return Err(if self.release < TclVersion::V8_6 {
                CmdError::new("Unrecognised path")
            } else {
                CmdError::with_error_code("unrecognised path", "TCL LOOKUP FILESYSTEM {}")
            });
        }
        Ok("native")
    }

    /// `file volumes`: the root directory, or the drives as a list.
    ///
    /// # Errors
    /// Wrong arity.
    pub fn volumes<W: AsRef<str>>(&self, words: &[W]) -> Result<String, CmdError> {
        if words.is_empty() {
            Ok(tcl_syntax::list::join_list(self.fs.volumes()))
        } else {
            Err(CmdError::wrong_args("file volumes"))
        }
    }

    /// Make the file of `file tempfile ?nameVar? ?template?`, and answer its
    /// path and the variable to store it in. The caller opens it.
    ///
    /// # Errors
    /// Wrong arity, or a file that cannot be made.
    pub fn temporary_file<'w, W: AsRef<str>>(
        &self,
        words: &'w [W],
    ) -> Result<(String, Option<&'w str>), CmdError> {
        if words.len() > 2 {
            return Err(CmdError::wrong_args("file tempfile ?nameVar? ?template?"));
        }
        let template = words.get(1).map_or("", AsRef::as_ref);
        let reading = PathReading::of_release(self.release);
        let variable = words.first().map(AsRef::as_ref);
        if matches!(reading, PathReading::Windows(_)) {
            // Only the template's base counts (`TclpOpenTemporaryFile`).
            let base = text(&path::tail(template.as_bytes(), reading)).into_owned();
            let base = text(path::rootname(base.as_bytes(), reading));
            let base = if base.is_empty() { "TCL" } else { &base };
            let path = self.temporary(None, base, ".TMP", false)?;
            return Ok((path, variable));
        }
        let directory = template
            .contains('/')
            .then(|| text(&path::dirname(template.as_bytes(), reading)).into_owned());
        let tail = if template.ends_with('/') {
            String::new()
        } else {
            text(&path::tail(template.as_bytes(), reading)).into_owned()
        };
        let suffix = text(path::extension(tail.as_bytes(), reading)).into_owned();
        let base = &tail[..tail.len() - suffix.len()];
        let path = self.temporary(directory.as_deref(), base, &suffix, false)?;
        Ok((path, variable))
    }

    /// `file tempdir ?template?`: the directory made.
    ///
    /// # Errors
    /// Wrong arity, or a directory that cannot be made.
    pub fn temporary_directory<W: AsRef<str>>(&self, words: &[W]) -> Result<String, CmdError> {
        if words.len() > 1 {
            return Err(CmdError::wrong_args("file tempdir ?template?"));
        }
        let template = words.first().map_or("", AsRef::as_ref);
        let reading = PathReading::of_release(self.release);
        let separators: &[char] = match reading {
            PathReading::Windows(_) => &['/', '\\'],
            _ => &['/'],
        };
        let (directory, base) = if template.ends_with(separators) {
            (Some(template.to_owned()), String::new())
        } else if template.contains(separators) {
            (
                Some(text(&path::dirname(template.as_bytes(), reading)).into_owned()),
                text(&path::tail(template.as_bytes(), reading)).into_owned(),
            )
        } else {
            (None, template.to_owned())
        };
        self.temporary(directory.as_deref(), &base, "", true)
    }

    /// The path the host is given for `name`: `~` read as the release reads
    /// it.
    fn native(&self, name: &str) -> Result<String, CmdError> {
        path::translate(name.as_bytes(), self.release, self.env)
            .map(|path| text(&path).into_owned())
    }

    /// `message: reason` with the POSIX error code.
    fn posix(&self, message: impl AsRef<str>, error: &HostError) -> CmdError {
        posix_failure(message.as_ref(), error, self.release)
    }

    fn metadata(&self, name: &str) -> Result<Metadata, CmdError> {
        self.fs
            .metadata(&self.native(name)?)
            .map_err(|error| self.posix(format!("could not read \"{name}\""), &error))
    }

    fn link_metadata(&self, name: &str) -> Result<Metadata, CmdError> {
        self.fs
            .symlink_metadata(&self.native(name)?)
            .map_err(|error| self.posix(format!("could not read \"{name}\""), &error))
    }

    /// `FileCopyRename`.
    fn transfer<W: AsRef<str>>(&self, words: &[W], transfer: Transfer) -> Result<(), CmdError> {
        let (force, paths) = force_option(words, self.release)?;
        let Some((target, sources)) = paths.split_last().filter(|(_, rest)| !rest.is_empty())
        else {
            let subcommand = match transfer {
                Transfer::Copy => "copy",
                Transfer::Rename => "rename",
            };
            let options = if self.release >= TclVersion::V8_6 {
                "?-option value ...?"
            } else {
                "?options?"
            };
            return Err(CmdError::wrong_args(&format!(
                "file {subcommand} {options} source ?source ...? target"
            )));
        };
        let target = target.as_ref();
        // A link to a directory takes the sources into that directory.
        if self
            .fs
            .metadata(&self.native(target)?)
            .is_ok_and(|meta| meta.is_dir)
        {
            for source in sources {
                let source = source.as_ref();
                let inside = self.inside_directory(target, source);
                self.transfer_one(source, &inside, transfer, force)?;
            }
            return Ok(());
        }
        if let [source] = sources {
            return self.transfer_one(source.as_ref(), target, transfer, force);
        }
        let (errno, reason) = posix_error(&HostError::NotADirectory, self.release);
        let message = format!(
            "error {}: target \"{target}\" is not a directory",
            transfer.verb()
        );
        Err(coded(message, errno, &reason))
    }

    /// `source`'s last element in the directory `target`; a root has none.
    fn inside_directory(&self, target: &str, source: &str) -> String {
        let reading = PathReading::of_release(self.release);
        let elements = path::split(source.as_bytes(), reading);
        let last = match elements.as_slice() {
            [root] if path::path_type(root, reading) != PathType::Relative => &[][..],
            [.., last] => last.as_ref(),
            [] => &[][..],
        };
        text(&path::join(&[target.as_bytes(), last], reading)).into_owned()
    }

    /// `CopyRenameOneFile`.
    fn transfer_one(
        &self,
        source: &str,
        target: &str,
        transfer: Transfer,
        force: bool,
    ) -> Result<(), CmdError> {
        let from = self.native(source)?;
        let to = self.native(target)?;
        let verb = transfer.verb();
        let onto_target = |error: &HostError| {
            // Tcl compares the two path objects, which from 8.5 a repeated
            // word shares.
            let onto = if source == target && self.release >= TclVersion::V8_5 {
                String::new()
            } else {
                format!(" to \"{target}\"")
            };
            self.posix(format!("error {verb} \"{source}\"{onto}"), error)
        };
        let meta = self
            .fs
            .symlink_metadata(&from)
            .map_err(|error| self.posix(format!("error {verb} \"{source}\""), &error))?;
        match self.fs.symlink_metadata(&to) {
            Err(HostError::NotFound) => {}
            Err(error) => return Err(onto_target(&error)),
            Ok(_) if !force => return Err(onto_target(&HostError::AlreadyExists)),
            Ok(existing) => {
                let same = if cfg!(windows) {
                    // A rename may change the letters' case, and a copy finds
                    // the file in use.
                    if transfer == Transfer::Copy && self.is_same_name(&from, &to) {
                        return Err(onto_target(&HostError::Permission));
                    }
                    false
                } else if meta.ino != 0 && existing.ino != 0 {
                    (meta.ino, meta.dev) == (existing.ino, existing.dev)
                } else {
                    from == to
                };
                if same {
                    return Ok(());
                }
                if meta.is_dir != existing.is_dir {
                    let (old, new) = if meta.is_dir {
                        ("file", "directory")
                    } else {
                        ("directory", "file")
                    };
                    return Err(CmdError::new(format!(
                        "can't overwrite {old} \"{target}\" with {new} \"{source}\""
                    )));
                }
            }
        }
        if transfer == Transfer::Rename {
            let into_itself = || {
                CmdError::new(format!(
                    "error renaming \"{source}\" to \"{target}\": trying to rename a volume or \
                     move a directory into itself"
                ))
            };
            // Before anything else, so that a root can never be copied and
            // then deleted.
            if self.is_root(&from, &meta) {
                return Err(into_itself());
            }
            match self.fs.rename(&from, &to) {
                Ok(()) => return Ok(()),
                Err(HostError::DirectoryNotEmpty) => {
                    return Err(onto_target(&HostError::AlreadyExists));
                }
                Err(HostError::Posix("EINVAL")) => return Err(into_itself()),
                // Another filesystem, or a host that cannot rename.
                Err(HostError::Posix("EXDEV") | HostError::Unsupported) => {}
                Err(error) => return Err(onto_target(&error)),
            }
        }
        if meta.is_dir {
            self.copy_tree(&from, &to, &meta).map_err(|(path, error)| {
                if path == to {
                    onto_target(&error)
                } else if path == from {
                    self.posix(format!("error {verb} \"{source}\""), &error)
                } else {
                    self.posix(
                        format!("error {verb} \"{source}\" to \"{target}\": \"{path}\""),
                        &error,
                    )
                }
            })?;
        } else {
            self.copy_entry(&from, &to, &meta)
                .map_err(|error| onto_target(&error))?;
        }
        if transfer == Transfer::Rename {
            self.fs
                .remove(&from, meta.is_dir)
                .map_err(|error| self.posix(format!("can't unlink \"{source}\""), &error))?;
        }
        Ok(())
    }

    /// Whether two names lead to one file where case is no difference.
    fn is_same_name(&self, one: &str, other: &str) -> bool {
        let normal = |name: &str| {
            path::normalize(name.as_bytes(), self.release, self.env, Some(self.fs))
                .map(|name| text(&name).to_lowercase())
                .ok()
        };
        normal(one) == normal(other)
    }

    /// Whether `path` is the root directory, by that or another name.
    fn is_root(&self, path: &str, meta: &Metadata) -> bool {
        let reading = PathReading::of_release(self.release);
        if matches!(reading, PathReading::Windows(_)) {
            return path::normalize(path.as_bytes(), self.release, self.env, Some(self.fs))
                .is_ok_and(|path| path::split(&path, reading).len() == 1);
        }
        path == "/"
            || meta.is_dir
                && meta.ino != 0
                && self
                    .fs
                    .metadata("/")
                    .is_ok_and(|root| (root.ino, root.dev) == (meta.ino, meta.dev))
    }

    /// Copy the directory `from` and all it holds to `to`, which must not
    /// exist.
    fn copy_tree(&self, from: &str, to: &str, meta: &Metadata) -> Result<(), Failure> {
        self.fs
            .create_dir(to)
            .map_err(|error| (to.to_owned(), error))?;
        let names = self.fs.read_dir(from).map_err(|error| {
            let _ = self.fs.remove(to, false);
            (from.to_owned(), error)
        })?;
        for name in names {
            let from = format!("{}/{name}", from.trim_end_matches('/'));
            let to = format!("{}/{name}", to.trim_end_matches('/'));
            let meta = self
                .fs
                .symlink_metadata(&from)
                .map_err(|error| (from.clone(), error))?;
            if meta.is_dir {
                self.copy_tree(&from, &to, &meta)?;
            } else {
                self.copy_entry(&from, &to, &meta)
                    .map_err(|error| (to, error))?;
            }
        }
        self.copy_attributes(to, meta)
            .map_err(|error| (to.to_owned(), error))
    }

    /// Copy one entry that is no directory, replacing what is at `to`.
    fn copy_entry(&self, from: &str, to: &str, meta: &Metadata) -> Result<(), HostError> {
        match self.fs.symlink_metadata(to) {
            Ok(existing) if existing.is_dir => return Err(HostError::IsADirectory),
            Ok(_) => self.fs.remove(to, false)?,
            Err(_) => {}
        }
        if meta.is_symlink {
            return self.fs.link(to, &self.fs.readlink(from)?, false);
        }
        self.fs.copy(from, to)?;
        self.copy_attributes(to, meta).inspect_err(|_| {
            let _ = self.fs.remove(to, false);
        })
    }

    /// `CopyFileAtts`: the permissions and times, on a host that has them.
    fn copy_attributes(&self, to: &str, meta: &Metadata) -> Result<(), HostError> {
        for done in [
            self.fs.set_permissions(to, meta.mode & 0o7777),
            self.fs.set_times(to, meta.atime_secs, meta.mtime_secs),
        ] {
            match done {
                Ok(()) | Err(HostError::Unsupported) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn link_is_hard(&self, word: &str) -> Result<bool, CmdError> {
        let noun = if self.release >= TclVersion::V8_6 {
            "option"
        } else {
            "switch"
        };
        OptionTable::abbreviating(noun, &["-symbolic", "-hard"])
            .index_of_in(word.as_bytes(), self.release)
            .map(|index| index == 1)
    }

    fn read_link(&self, name: &str, verb: &str) -> Result<String, CmdError> {
        self.fs
            .readlink(&self.native(name)?)
            .map_err(|error| self.posix(format!("could not {verb} \"{name}\""), &error))
    }

    /// `TclpObjLink`: a relative symbolic link must reach its target from the
    /// directory it is in. 8.4 looks from the working directory, and makes
    /// the link absolute. Windows makes a hard link to a file and a symbolic
    /// one to a directory, unless the script says which.
    fn make_link(
        &self,
        link: &str,
        target: &str,
        hard: Option<bool>,
    ) -> Result<Result<(), HostError>, CmdError> {
        let at = self.native(link)?;
        let to = self.native(target)?;
        let hard = if cfg!(windows) {
            let is_directory = self.fs.metadata(&to).is_ok_and(|meta| meta.is_dir);
            if is_directory && hard == Some(true) {
                return Ok(Err(HostError::IsADirectory));
            }
            if !is_directory && hard == Some(false) && self.release < TclVersion::V8_6 {
                return Ok(Err(HostError::NotADirectory));
            }
            hard.unwrap_or(!is_directory)
        } else {
            hard.unwrap_or(false)
        };
        if self.release < TclVersion::V8_5 {
            let absolute =
                path::normalize(target.as_bytes(), self.release, self.env, Some(self.fs))?;
            return Ok(if self.fs.exists(&at) {
                Err(HostError::AlreadyExists)
            } else if self.fs.exists(&to) {
                self.fs.link(&at, &text(&absolute), hard)
            } else {
                Err(HostError::NotFound)
            });
        }
        let reading = PathReading::of_release(self.release);
        let relative = !hard && path::path_type(to.as_bytes(), reading) == PathType::Relative;
        let reached = if relative {
            let directory = path::dirname(at.as_bytes(), reading);
            self.fs.exists(&text(&path::join(
                &[directory.as_ref(), to.as_bytes()],
                reading,
            )))
        } else {
            self.fs.exists(&to)
        };
        Ok(if !reached {
            Err(HostError::NotFound)
        } else if self.fs.exists(&at) {
            Err(HostError::AlreadyExists)
        } else {
            self.fs.link(&at, &to, hard)
        })
    }

    fn link_error(
        &self,
        link: &str,
        target: &str,
        error: &HostError,
    ) -> Result<CmdError, CmdError> {
        let start = format!("could not create new link \"{link}\"");
        let message = match error {
            HostError::AlreadyExists => format!("{start}: that path already exists"),
            HostError::NotFound if self.release < TclVersion::V8_5 => {
                format!("{start} since target \"{target}\" doesn't exist")
            }
            HostError::NotFound => {
                let reading = PathReading::of_release(self.release);
                let at = self.native(link)?;
                if self
                    .fs
                    .exists(&text(&path::dirname(at.as_bytes(), reading)))
                {
                    format!("{start}: target \"{target}\" doesn't exist")
                } else {
                    format!("{start}: no such file or directory")
                }
            }
            _ => return Ok(self.posix(format!("{start} pointing to \"{target}\""), error)),
        };
        // These three set no error code before 8.6.
        if self.release < TclVersion::V8_6 {
            return Ok(CmdError::new(message));
        }
        let (errno, reason) = posix_error(error, self.release);
        Ok(coded(message, errno, &reason))
    }

    /// `StoreStatData`'s fields in its order. 8.4 has no block counts, and
    /// 9.0 stores a device's `rdev` in a variable but not in a dictionary.
    fn stat_fields(&self, meta: &Metadata, in_variable: bool) -> NamedValues {
        let mut fields = vec![
            ("dev", meta.dev.to_string()),
            ("ino", meta.ino.to_string()),
            ("nlink", meta.nlink.to_string()),
            ("uid", meta.uid.to_string()),
            ("gid", meta.gid.to_string()),
            ("size", meta.len.to_string()),
        ];
        if self.release >= TclVersion::V8_5 {
            fields.push(("blocks", meta.blocks.to_string()));
            fields.push(("blksize", meta.blksize.to_string()));
        }
        let kind = type_name(meta);
        if in_variable && self.release >= TclVersion::V9_0 && kind.ends_with("Special") {
            fields.push(("rdev", meta.rdev.to_string()));
        }
        fields.extend([
            ("atime", meta.atime_secs.to_string()),
            ("mtime", meta.mtime_secs.to_string()),
            ("ctime", meta.ctime_secs.to_string()),
            ("mode", (meta.mode & 0xFFFF).to_string()),
            ("type", kind.to_owned()),
        ]);
        fields
    }

    /// The value of each option of `file attributes name`.
    fn attributes_of(
        &self,
        name: &str,
    ) -> Result<impl Fn(&str) -> Result<String, CmdError>, CmdError> {
        let meta = self.metadata(name)?;
        let bits = if cfg!(windows) {
            self.attribute_bits(name)?
        } else {
            0
        };
        Ok(move |option: &str| {
            if let Some(value) = self.finder_attribute(name, &meta, option)? {
                return Ok(value);
            }
            Ok(match attribute::of_option(option) {
                Some(bit) => u8::from(bits & bit != 0).to_string(),
                None => self.attribute(name, &meta, option),
            })
        })
    }

    fn attribute_bits(&self, name: &str) -> Result<u32, CmdError> {
        self.fs
            .attribute_bits(&self.native(name)?)
            .map_err(|error| self.posix(format!("could not read \"{name}\""), &error))
    }

    /// `-longname`, each element as its directory spells it. The host does
    /// not tell the 8.3 name, so `-shortname` is the same, as on a volume
    /// without such names.
    fn name_on_disk(&self, name: &str) -> String {
        let reading = PathReading::of_release(self.release);
        let given = path::split(name.as_bytes(), reading);
        let mut elements = given.clone();
        for index in 0..given.len() {
            let path = path::join(&given[..=index], reading);
            if let Some(found) = self.fs.name_on_disk(&text(&path)) {
                elements[index] = Cow::Owned(found.into_bytes());
            } else if let Some(first) = elements[index].to_mut().first_mut() {
                first.make_ascii_uppercase();
            }
        }
        text(&path::join(&elements, reading)).into_owned()
    }

    fn attribute(&self, name: &str, meta: &Metadata, option: &str) -> String {
        match option {
            "-longname" | "-shortname" => self.name_on_disk(name),
            "-group" => self.principal_name(Principal::Group, meta.gid),
            "-owner" => self.principal_name(Principal::User, meta.uid),
            _ => {
                let mode = meta.mode & MODE_BITS;
                // C's `%0#5o`, which gives zero no prefix.
                if self.release >= TclVersion::V9_0 && mode != 0 {
                    format!("0o{mode:03o}")
                } else {
                    format!("0{mode:04o}")
                }
            }
        }
    }

    /// The name of the user or group `id`, or `id` where it has none.
    fn principal_name(&self, principal: Principal, id: u64) -> String {
        self.env
            .principal_name(principal, id)
            .unwrap_or_else(|| id.to_string())
    }

    /// `SetWinFileAttributes`. The host can change no other than `-readonly`.
    fn set_attribute_bit(&self, name: &str, bit: u32, value: &str) -> Result<(), CmdError> {
        let present = self.attribute_bits(name)?;
        let wanted = tcl_syntax::boolean::parse_boolean_strict(value).ok_or_else(|| {
            CmdError::new(tcl_syntax::value::ValueError::NotBoolean(value.to_owned()).to_string())
        })?;
        let done = if (present & bit != 0) == wanted {
            Ok(())
        } else if bit == attribute::READONLY {
            self.fs.set_read_only(&self.native(name)?, wanted)
        } else {
            Err(HostError::Unsupported)
        };
        done.map_err(|error| self.posix(format!("could not read \"{name}\""), &error))
    }

    fn set_attribute(&self, name: &str, option: &str, value: &str) -> Result<(), CmdError> {
        if self.set_finder_attribute(name, option, value)? {
            return Ok(());
        }
        if let Some(bit) = attribute::of_option(option) {
            return self.set_attribute_bit(name, bit, value);
        }
        if option.ends_with("name") {
            return Err(CmdError::new(format!(
                "cannot set attribute \"{option}\" for file \"{name}\": attribute is readonly"
            )));
        }
        let native = self.native(name)?;
        let failed = |noun: &str, error: &HostError| {
            self.posix(format!("could not set {noun} for file \"{name}\""), error)
        };
        match option {
            "-group" => {
                let gid = self.principal_id(name, Principal::Group, value)?;
                self.fs
                    .set_owner(&native, Principal::Group, gid)
                    .map_err(|error| failed("group", &error))
            }
            "-owner" => {
                let uid = self.principal_id(name, Principal::User, value)?;
                self.fs
                    .set_owner(&native, Principal::User, uid)
                    .map_err(|error| failed("owner", &error))
            }
            _ => {
                let mode = self.permissions(name, value)?;
                self.fs
                    .set_permissions(&native, mode)
                    .map_err(|error| failed("permissions", &error))
            }
        }
    }

    /// The id a `-group` or `-owner` value names: the number itself, or the
    /// name's.
    fn principal_id(&self, file: &str, principal: Principal, value: &str) -> Result<u32, CmdError> {
        if let Ok(id) = wide_int(value, self.release) {
            // C casts to `uid_t`.
            return Ok(low_word(id));
        }
        self.env.principal_id(principal, value).ok_or_else(|| {
            let (option, noun, code) = match principal {
                Principal::Group => ("group", "group", "TCL OPERATION SETGRP NO_GROUP"),
                Principal::User => ("owner", "user", "TCL OPERATION SETOWN NO_USER"),
            };
            CmdError::with_error_code(
                format!(
                    "could not set {option} for file \"{file}\": {noun} \"{value}\" does not exist"
                ),
                code,
            )
        })
    }

    /// The mode a `-permissions` value means: an octal number, `rwxr-xr-x`
    /// or a `chmod` change to the file's present mode.
    fn permissions(&self, name: &str, value: &str) -> Result<u32, CmdError> {
        let digits = value.trim_start();
        let octal = digits
            .strip_prefix('0')
            .filter(|rest| rest.starts_with(|digit| ('0'..='7').contains(&digit)))
            .and_then(|rest| i64::from_str_radix(rest.trim_end(), 8).ok());
        if let Some(mode) = octal.or_else(|| wide_int(value, self.release).ok()) {
            return Ok(low_word(mode) & MODE_BITS);
        }
        let present = self.metadata(name)?.mode & MODE_BITS;
        symbolic_mode(value, present).ok_or_else(|| {
            CmdError::with_error_code(
                format!("unknown permission string format \"{value}\""),
                "TCL VALUE PERMISSION",
            )
        })
    }

    /// Make a uniquely named file or directory: in `directory`, or else the
    /// user's directory for temporary files.
    fn temporary(
        &self,
        directory: Option<&str>,
        base: &str,
        suffix: &str,
        is_directory: bool,
    ) -> Result<String, CmdError> {
        let directory = match directory {
            Some(directory) => self.native(directory)?,
            None => self.temporary_root(),
        };
        let base = if base.is_empty() { "tcl" } else { base };
        let mark = if is_directory || !cfg!(windows) {
            "_"
        } else {
            ""
        };
        let prefix = format!("{}/{base}{mark}", directory.trim_end_matches('/'));
        self.fs
            .create_temporary(&prefix, suffix, is_directory)
            .map_err(|error| {
                let noun = if is_directory { "directory" } else { "file" };
                self.posix(format!("can't create temporary {noun}"), &error)
            })
    }

    /// `DefaultTempDir`: `TMPDIR` where it is a directory that can be
    /// written, else `/tmp`.
    fn temporary_root(&self) -> String {
        if cfg!(windows) {
            // `GetTempPath`.
            let found = ["TMP", "TEMP", "USERPROFILE"]
                .into_iter()
                .find_map(|name| self.env.get(name));
            return found.map_or_else(|| "C:/Windows".to_owned(), |path| path.replace('\\', "/"));
        }
        self.env
            .get("TMPDIR")
            .filter(|directory| {
                self.fs.metadata(directory).is_ok_and(|meta| meta.is_dir)
                    && self.fs.accessible(directory, Access::Write)
            })
            .unwrap_or_else(|| "/tmp".to_owned())
    }
}

fn text(path: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(path)
}

fn one_name<'w, W: AsRef<str>>(words: &'w [W], usage: &str) -> Result<&'w str, CmdError> {
    match words {
        [name] => Ok(name.as_ref()),
        _ => Err(CmdError::wrong_args(usage)),
    }
}

/// `FileForceOption`: whether `-force` was given, and the words after the
/// options.
pub(crate) fn force_option<W: AsRef<str>>(
    words: &[W],
    release: TclVersion,
) -> Result<(bool, &[W]), CmdError> {
    let mut force = false;
    let mut rest = words;
    while let Some((word, after)) = rest.split_first() {
        match word.as_ref() {
            "-force" => force = true,
            "--" => return Ok((force, after)),
            option if option.starts_with('-') => return Err(bad_force_option(option, release)),
            _ => break,
        }
        rest = after;
    }
    Ok((force, rest))
}

/// `GetModeFromPermString`: `rwxr-xr-x`, or `chmod` clauses applied to
/// `present`.
fn symbolic_mode(value: &str, present: u32) -> Option<u32> {
    if let Some(mode) = listed_mode(value) {
        return Some(mode);
    }
    let mut mode = present;
    let mut clauses = value.split(',').peekable();
    while let Some(clause) = clauses.next() {
        // C ignores a last clause that ends before its operator.
        if clause.bytes().all(|letter| b"ugoa".contains(&letter)) {
            return clauses.peek().is_none().then_some(mode);
        }
        mode = chmod_clause(mode, clause)?;
    }
    Some(mode)
}

/// The mode the nine letters of `ls -l` spell.
fn listed_mode(value: &str) -> Option<u32> {
    let letters: &[u8; 9] = value.as_bytes().try_into().ok()?;
    let mut mode = 0;
    for (index, letter) in letters.iter().enumerate() {
        let bit = 1 << (8 - index);
        let special = 1 << (11 - index / 3);
        mode |= match (letter, index % 3) {
            (b'-', _) => 0,
            (b'r', 0) | (b'w', 1) | (b'x', 2) => bit,
            (b's', 2) if index < 8 => bit | special,
            (b'S', 2) if index < 8 => special,
            (b't', 2) if index == 8 => bit | special,
            (b'T', 2) if index == 8 => special,
            _ => return None,
        };
    }
    Some(mode)
}

/// One `[ugoa]*[+-=][rwxst]*` clause applied to `mode`.
fn chmod_clause(mode: u32, clause: &str) -> Option<u32> {
    let operator = clause
        .find(|letter| !"ugoa".contains(letter))
        .unwrap_or(clause.len());
    let (who, rest) = clause.split_at(operator);
    let mut who = who.bytes().fold(0, |who, letter| {
        who | match letter {
            b'u' => 0o4700,
            b'g' => 0o2070,
            b'o' => 0o1007,
            _ => 0o7777,
        }
    });
    if who == 0 {
        who = 0o7777;
    }
    let mut letters = rest.bytes();
    let operator = letters.next()?;
    let mut what = 0;
    for letter in letters {
        what |= match letter {
            b'r' => 0o444,
            b'w' => 0o222,
            b'x' => 0o111,
            b's' => 0o6000,
            b't' => 0o1000,
            _ => return None,
        };
    }
    match operator {
        b'+' => Some(mode | (who & what)),
        b'-' => Some(mode & !(who & what)),
        b'=' => Some((mode & !who) | (who & what)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_strings_change_the_present_mode() {
        for (value, mode) in [
            ("rwsr-Sr-T", Some(0o7744)),
            ("rwxrwxrwt", Some(0o1777)),
            ("---------", Some(0)),
            ("g+s", Some(0o2644)),
            ("+s", Some(0o6644)),
            ("o+t", Some(0o1644)),
            ("+t", Some(0o1644)),
            ("a+rwxst", Some(0o7777)),
            ("u=rwx,g=rx,o=", Some(0o750)),
            ("u=s", Some(0o4044)),
            ("u+x,", Some(0o744)),
            ("", Some(0o644)),
            ("u,", None),
            ("rwtr-xr-x", None),
        ] {
            assert_eq!(symbolic_mode(value, 0o644), mode, "{value:?}");
        }
    }

    #[test]
    fn each_release_has_its_own_error_texts() {
        for (error, before_9, from_9) in [
            (
                HostError::AlreadyExists,
                "file already exists",
                "file exists",
            ),
            (
                HostError::IsADirectory,
                "illegal operation on a directory",
                "is a directory",
            ),
            (
                HostError::Posix("EPERM"),
                "not owner",
                "operation not permitted",
            ),
            (
                HostError::Posix("EXDEV"),
                "cross-domain link",
                "invalid cross-device link",
            ),
            (
                HostError::Posix("EINVAL"),
                "invalid argument",
                "invalid argument",
            ),
        ] {
            assert_eq!(posix_error(&error, TclVersion::V8_6).1, before_9);
            assert_eq!(posix_error(&error, TclVersion::V9_0).1, from_9);
        }
    }

    const DIRECTORY: Metadata = Metadata {
        is_dir: true,
        is_file: false,
        is_symlink: false,
        executable: true,
        len: 0,
        mtime_secs: 0,
        dev: 1,
        ino: 2,
        nlink: 1,
        uid: 1000,
        gid: 1000,
        mode: 0o040_755,
        blocks: 0,
        blksize: 0,
        rdev: 0,
        atime_secs: 0,
        ctime_secs: 0,
    };

    /// A host whose root, also reachable as `/tmp/..`, must not be touched.
    struct RootOnly;

    impl Filesystem for RootOnly {
        fn exists(&self, path: &str) -> bool {
            self.metadata(path).is_ok()
        }
        fn metadata(&self, path: &str) -> Result<Metadata, HostError> {
            match path {
                "/" | "/tmp/.." => Ok(DIRECTORY),
                _ => Err(HostError::NotFound),
            }
        }
        fn read(&self, _: &str) -> Result<Vec<u8>, HostError> {
            panic!("read")
        }
        fn write(&self, _: &str, _: &[u8]) -> Result<(), HostError> {
            panic!("written")
        }
        fn read_dir(&self, _: &str) -> Result<Vec<String>, HostError> {
            panic!("listed")
        }
        fn create_dir_all(&self, _: &str) -> Result<(), HostError> {
            panic!("created")
        }
        fn remove(&self, _: &str, _: bool) -> Result<(), HostError> {
            panic!("removed")
        }
        fn rename(&self, _: &str, _: &str) -> Result<(), HostError> {
            Err(HostError::Posix("EXDEV"))
        }
    }

    impl Env for RootOnly {
        fn get(&self, _: &str) -> Option<String> {
            None
        }
        fn set(&self, _: &str, _: &str) {}
        fn unset(&self, _: &str) {}
        fn vars(&self) -> Vec<(String, String)> {
            Vec::new()
        }
        fn cwd(&self) -> Result<String, HostError> {
            Ok("/".into())
        }
        fn chdir(&self, _: &str) -> Result<(), HostError> {
            Ok(())
        }
    }

    /// Moving the root to another filesystem would copy and then delete
    /// everything.
    #[test]
    fn the_root_is_never_renamed() {
        let files = Files {
            fs: &RootOnly,
            env: &RootOnly,
            release: TclVersion::V9_0,
        };
        for root in ["/", "//", "/tmp/.."] {
            let error = files.rename(&[root, "/other/disk"]).unwrap_err();
            assert_eq!(
                error.message(),
                format!(
                    "error renaming \"{root}\" to \"/other/disk\": trying to rename a volume or \
                     move a directory into itself"
                )
            );
        }
    }

    #[test]
    fn attributes_lists_every_option() {
        let files = Files {
            fs: &RootOnly,
            env: &RootOnly,
            release: TclVersion::V8_6,
        };
        assert_eq!(
            files.attributes(&["/"]).unwrap(),
            Attributes::All(vec![
                ("-group", "1000".into()),
                ("-owner", "1000".into()),
                ("-permissions", "040755".into()),
            ])
        );
        assert_eq!(
            files.attributes(&["/", "-foo"]).unwrap_err().message(),
            "bad option \"-foo\": must be -group, -owner, or -permissions"
        );
    }
}
