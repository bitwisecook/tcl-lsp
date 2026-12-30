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

//! What the `file` subcommands report of the entries of a host filesystem.

use std::borrow::Cow;

use tcl_dialect::TclVersion;
use tcl_platform::{Env, FileAccess, Filesystem, Host, HostError, Metadata};

use crate::error::CmdError;
use crate::path::{self, PathReading};
use crate::prefix::OptionTable;
use crate::switch::wide_int;

mod windows;

/// The filesystem of a host as the `file` command of `release` works on it.
///
/// Names are the script's own words: a message quotes them as written, and the
/// filesystem sees them with a leading `~user` replaced.
#[derive(Clone, Copy)]
pub struct Files<'a> {
    pub(crate) fs: &'a dyn Filesystem,
    pub(crate) env: &'a dyn Env,
    pub(crate) release: TclVersion,
}

/// What a `file` subcommand answers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FileAnswer {
    Nothing,
    Truth(bool),
    Integer(i64),
    Text(String),
    List(Vec<String>),
}

/// One field of `file stat`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StatField {
    Integer(i64),
    Kind(&'static str),
}

/// Checks that `file stat` can store its fields in the array `variable`.
///
/// # Errors
/// `variable` names an element, which has none of its own.
pub fn check_stat_variable(variable: &[u8]) -> Result<(), CmdError> {
    if tcl_syntax::naming::split_element_ref_bytes(variable).is_none() {
        return Ok(());
    }
    let name = [variable, b"(dev)"].concat();
    let message = [b"can't set \"", &*name, b"\": variable isn't array"].concat();
    Err(CmdError::with_error_code_bytes(
        message,
        b"TCL VALUE VARNAME".to_vec(),
    ))
}

/// Which timestamp a subcommand reads or sets.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileTime {
    Access,
    Modification,
}

const ATTRIBUTES: OptionTable<'static> =
    OptionTable::abbreviating("option", &["-group", "-owner", "-permissions"]);

impl<'a> Files<'a> {
    /// The files of `host`; `None` where it has no filesystem.
    #[must_use]
    pub fn new(host: &'a dyn Host, release: TclVersion) -> Option<Self> {
        Some(Self {
            fs: host.filesystem()?,
            env: host.env(),
            release,
        })
    }

    /// Runs the subcommand `member` on the words after it. `None` for a wrong
    /// number of words, or a `member` that needs its engine: `stat`, `lstat`,
    /// `tempfile`, and setting a time.
    ///
    /// # Errors
    ///
    /// The subcommand's own failure.
    pub fn run(&self, member: &str, words: &[&str]) -> Option<Result<FileAnswer, CmdError>> {
        use FileAnswer::{Integer, List, Nothing, Text, Truth};

        Some(match (member, words) {
            ("exists", [name]) => Ok(Truth(
                self.reached(name).is_ok_and(|name| self.fs.exists(&name)),
            )),
            ("readable", [name]) => Ok(Truth(self.allows(name, FileAccess::Read))),
            ("writable", [name]) => Ok(Truth(self.allows(name, FileAccess::Write))),
            ("executable", [name]) => Ok(Truth(self.allows(name, FileAccess::Execute))),
            ("isdirectory", [name]) => Ok(Truth(self.is(name, |entry| entry.is_dir))),
            ("isfile", [name]) => Ok(Truth(self.is(name, |entry| entry.is_file))),
            ("owned", [name]) => Ok(Truth(self.is_owned(name))),
            ("size", [name]) => self.stat(name, true).map(|entry| Integer(wide(entry.len))),
            ("atime", [name]) => self.time(name, FileTime::Access).map(Integer),
            ("mtime", [name]) => self.time(name, FileTime::Modification).map(Integer),
            ("type", [name]) => self
                .stat(name, false)
                .map(|entry| Text(kind(&entry).to_owned())),
            ("system", [name]) => self.system(name).map(Text),
            ("volumes", []) => {
                let zipfs = (self.release >= TclVersion::V9_0).then(|| "//zipfs:/".to_owned());
                Ok(List(zipfs.into_iter().chain(self.fs.volumes()).collect()))
            }
            ("attributes", [name, words @ ..]) => self.attributes(name, words),
            ("readlink", [name]) => self.read_link(name, member).map(Text),
            ("link", _) => return self.link(words).map(|made| made.map(Text)),
            ("copy" | "rename", _) => {
                return self
                    .transfer(words, member == "rename")
                    .map(|done| done.map(|()| Nothing));
            }
            ("delete", _) => self.delete(words).map(|()| Nothing),
            ("mkdir", _) => self.make_directories(words).map(|()| Nothing),
            ("tempdir", [] | [_]) => self
                .temporary_directory(words.first().copied().unwrap_or_default())
                .map(Text),
            _ => return None,
        })
    }

    /// `name` as the filesystem is asked for it.
    pub(crate) fn reached<'n>(&self, name: &'n str) -> Result<Cow<'n, str>, CmdError> {
        if !name.starts_with('~') {
            return Ok(Cow::Borrowed(name));
        }
        let name = path::translate(name.as_bytes(), self.release, self.env)?;
        Ok(Cow::Owned(String::from_utf8_lossy(&name).into_owned()))
    }

    pub(crate) fn reading(&self) -> PathReading {
        PathReading::of_host(self.release)
    }

    fn allows(&self, name: &str, access: FileAccess) -> bool {
        self.reached(name)
            .is_ok_and(|name| self.fs.allows_access(&name, access))
    }

    /// Whether `name` is an entry for which `test` holds.
    pub(crate) fn is(&self, name: &str, test: impl Fn(&Metadata) -> bool) -> bool {
        self.reached(name)
            .is_ok_and(|name| self.fs.metadata(&name).is_ok_and(|entry| test(&entry)))
    }

    /// The entry `name`, or what it links to where `follow` is set.
    fn stat(&self, name: &str, follow: bool) -> Result<Metadata, CmdError> {
        let reached = self.reached(name)?;
        let entry = if follow {
            self.fs.metadata(&reached)
        } else {
            self.fs.symlink_metadata(&reached)
        };
        entry.map_err(|error| self.host_error(&format!("could not read \"{name}\""), &error))
    }

    pub(crate) fn host_error(&self, context: &str, error: &HostError) -> CmdError {
        CmdError::host(context, error, self.release)
    }

    /// An error whose code Tcl sets from 8.6.
    pub(crate) fn coded(&self, message: String, code: &str) -> CmdError {
        if self.release < TclVersion::V8_6 {
            CmdError::new(message)
        } else {
            CmdError::with_error_code(message, code)
        }
    }

    /// The fields `file stat name` reports, or `file lstat name` where `follow`
    /// is not set.
    ///
    /// # Errors
    ///
    /// Where the entry cannot be read.
    pub fn stat_fields(
        &self,
        name: &str,
        follow: bool,
    ) -> Result<Vec<(&'static str, StatField)>, CmdError> {
        let entry = self.stat(name, follow)?;
        let mut fields = vec![
            ("dev", wide(entry.dev)),
            ("ino", wide(entry.ino)),
            ("nlink", wide(entry.nlink)),
            ("uid", wide(entry.uid)),
            ("gid", wide(entry.gid)),
            ("size", wide(entry.len)),
        ];
        if self.release > TclVersion::V8_4 && !self.reading().is_windows() {
            fields.push(("blocks", wide(entry.blocks)));
            fields.push(("blksize", wide(entry.blksize)));
        }
        fields.extend([
            ("atime", entry.atime_secs),
            ("mtime", entry.mtime_secs),
            ("ctime", entry.ctime_secs),
            ("mode", i64::from(entry.mode)),
        ]);
        Ok(fields
            .into_iter()
            .map(|(field, value)| (field, StatField::Integer(value)))
            .chain([("type", StatField::Kind(kind(&entry)))])
            .collect())
    }

    /// `file atime name` or `file mtime name`.
    ///
    /// # Errors
    ///
    /// Where the entry cannot be read.
    pub fn time(&self, name: &str, which: FileTime) -> Result<i64, CmdError> {
        self.stat(name, true).map(|entry| match which {
            FileTime::Access => entry.atime_secs,
            FileTime::Modification => entry.mtime_secs,
        })
    }

    /// `file atime name seconds` or `file mtime name seconds`: the time the
    /// filesystem then has.
    ///
    /// # Errors
    ///
    /// Where the time cannot be set, or read again.
    pub fn set_time(&self, name: &str, which: FileTime, seconds: i64) -> Result<i64, CmdError> {
        let reached = self.reached(name)?;
        let (set, noun) = match which {
            FileTime::Access => (self.fs.set_times(&reached, Some(seconds), None), "access"),
            FileTime::Modification => (
                self.fs.set_times(&reached, None, Some(seconds)),
                "modification",
            ),
        };
        set.map_err(|error| {
            self.host_error(
                &format!("could not set {noun} time for file \"{name}\""),
                &error,
            )
        })?;
        self.time(name, which)
    }

    fn is_owned(&self, name: &str) -> bool {
        let owned = self
            .reached(name)
            .ok()
            .and_then(|reached| self.fs.is_owned(&reached));
        owned.unwrap_or_else(|| self.is(name, |entry| self.env.effective_user() == Some(entry.uid)))
    }

    fn system(&self, name: &str) -> Result<String, CmdError> {
        let reached = self.reached(name)?;
        if !name.is_empty() {
            let absolute =
                path::normalize(reached.as_bytes(), self.release, self.env, Some(self.fs))?;
            let kind = self.fs.volume_kind(&String::from_utf8_lossy(&absolute));
            return Ok(kind.map_or_else(|| "native".to_owned(), |kind| format!("native {kind}")));
        }
        Err(if self.release < TclVersion::V8_6 {
            CmdError::new("Unrecognised path")
        } else {
            CmdError::lookup("unrecognised path", "FILESYSTEM", b"")
        })
    }

    /// `file readlink name`, and `file link name`, whose message 8.4 and 8.5
    /// word otherwise.
    pub(crate) fn read_link(&self, name: &str, member: &str) -> Result<String, CmdError> {
        let reached = self.reached(name)?;
        let verb = if member == "readlink" && self.release < TclVersion::V8_6 {
            "readlink"
        } else {
            "read link"
        };
        let target = self
            .fs
            .readlink(&reached)
            .map_err(|error| {
                if self.reading().is_windows() && self.is(name, |entry| entry.is_file) {
                    HostError::Posix(posix("ENOTDIR"))
                } else {
                    error
                }
            })
            .map_err(|error| self.host_error(&format!("could not {verb} \"{name}\""), &error))?;
        Ok(target)
    }

    /// `file attributes name ?option ?value ...??`, with the words after `name`.
    fn attributes(&self, name: &str, words: &[&str]) -> Result<FileAnswer, CmdError> {
        self.reached(name)?;
        if self.reading().is_windows() {
            return self.windows_attributes(name, words);
        }
        match words {
            [] => {
                let entry = self.stat(name, true)?;
                let listed = ATTRIBUTES.names().iter().enumerate();
                Ok(FileAnswer::List(
                    listed
                        .flat_map(|(at, option)| [(*option).to_owned(), self.attribute(&entry, at)])
                        .collect(),
                ))
            }
            [option] => {
                let at = ATTRIBUTES.index_of_in(option.as_bytes(), self.release)?;
                let entry = self.stat(name, true)?;
                Ok(FileAnswer::Text(self.attribute(&entry, at)))
            }
            _ => {
                for pair in words.chunks(2) {
                    let at = ATTRIBUTES.index_of_in(pair[0].as_bytes(), self.release)?;
                    let [_, value] = pair else {
                        return Err(self.coded(
                            format!("value for \"{}\" missing", pair[0]),
                            "TCL OPERATION FATTR NOVALUE",
                        ));
                    };
                    match at {
                        0 => self.set_group(name, value)?,
                        1 => self.set_owner(name, value)?,
                        _ => self.set_permissions(name, value)?,
                    }
                }
                Ok(FileAnswer::Nothing)
            }
        }
    }

    /// The attribute at `at` in [`ATTRIBUTES`].
    fn attribute(&self, entry: &Metadata, at: usize) -> String {
        match at {
            0 => self
                .env
                .group_name(entry.gid)
                .unwrap_or_else(|| self.unnamed_id(entry.gid)),
            1 => self
                .env
                .user_name(entry.uid)
                .unwrap_or_else(|| self.unnamed_id(entry.uid)),
            _ => {
                let mode = entry.mode & 0x7FFF;
                let mark = if mode != 0 && self.release >= TclVersion::V9_0 {
                    "0o"
                } else {
                    "0"
                };
                format!("{mark}{mode:0width$o}", width = 5 - mark.len())
            }
        }
    }

    /// An id with no name, which 8.x writes as a signed number.
    fn unnamed_id(&self, id: u64) -> String {
        match u32::try_from(id) {
            Ok(id) if self.release < TclVersion::V9_0 => id.cast_signed().to_string(),
            _ => id.to_string(),
        }
    }

    fn set_group(&self, name: &str, group: &str) -> Result<(), CmdError> {
        let id = numeric_id(group, self.release).or_else(|| self.env.group_id(group));
        let context = format!("could not set group for file \"{name}\"");
        let id = id.ok_or_else(|| {
            self.coded(
                format!("{context}: group \"{group}\" does not exist"),
                "TCL OPERATION SETGRP NO_GROUP",
            )
        })?;
        self.fs
            .set_owner(&self.reached(name)?, None, Some(id))
            .map_err(|error| self.host_error(&context, &error))
    }

    fn set_owner(&self, name: &str, owner: &str) -> Result<(), CmdError> {
        let id = numeric_id(owner, self.release).or_else(|| self.env.user_id(owner));
        let context = format!("could not set owner for file \"{name}\"");
        let id = id.ok_or_else(|| {
            self.coded(
                format!("{context}: user \"{owner}\" does not exist"),
                "TCL OPERATION SETOWN NO_USER",
            )
        })?;
        self.fs
            .set_owner(&self.reached(name)?, Some(id), None)
            .map_err(|error| self.host_error(&context, &error))
    }

    fn set_permissions(&self, name: &str, text: &str) -> Result<(), CmdError> {
        let mode = if let Some(mode) = numeric_mode(text, self.release) {
            mode
        } else {
            let old = self.stat(name, true)?.mode & 0x7FFF;
            symbolic_mode(text, old).ok_or_else(|| {
                self.coded(
                    format!("unknown permission string format \"{text}\""),
                    "TCL VALUE PERMISSION",
                )
            })?
        };
        self.fs
            .set_permissions(&self.reached(name)?, mode & 0x7FFF)
            .map_err(|error| {
                self.host_error(
                    &format!("could not set permissions for file \"{name}\""),
                    &error,
                )
            })
    }
}

/// The error `name`, which every table has.
fn posix(name: &str) -> tcl_platform::posix::Posix {
    tcl_platform::posix::Posix::named(name).expect("a known errno")
}

fn wide(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// The word `file type` gives an entry.
fn kind(entry: &Metadata) -> &'static str {
    match entry.mode & 0o170_000 {
        _ if entry.is_dir => "directory",
        _ if entry.is_symlink => "link",
        0o020_000 => "characterSpecial",
        0o060_000 => "blockSpecial",
        0o010_000 => "fifo",
        0o140_000 => "socket",
        _ => "file",
    }
}

/// A user or group given by number, cut to the width of the host's ids.
fn numeric_id(text: &str, release: TclVersion) -> Option<u32> {
    let id = wide_int(text, release).ok()?;
    u32::try_from(id & 0xFFFF_FFFF).ok()
}

/// A mode given as a number: octal after a `0`, else as the release reads one.
fn numeric_mode(text: &str, release: TclVersion) -> Option<u32> {
    let digits = text.trim_matches(|c: char| c == ' ' || ('\t'..='\r').contains(&c));
    let octal = match digits.as_bytes() {
        [b'0', b'0'..=b'7', ..] => i64::from_str_radix(digits, 8).ok(),
        _ => None,
    };
    let mode = octal.or_else(|| wide_int(text, release).ok())?;
    u32::try_from(mode & 0x7FFF).ok()
}

/// A mode given as `rwxr-xr-x`, or as `u+w,go=r` over the mode `old`.
fn symbolic_mode(text: &str, old: u32) -> Option<u32> {
    listed_mode(text).or_else(|| text.split_inclusive(',').try_fold(old, changed_mode))
}

fn listed_mode(text: &str) -> Option<u32> {
    let letters: &[u8; 9] = text.as_bytes().try_into().ok()?;
    letters
        .iter()
        .enumerate()
        .try_fold(0, |mode, (at, letter)| {
            let bit = 1 << (8 - at);
            let set_id = 1 << (11 - at / 3);
            Some(
                mode | match (letter, at % 3) {
                    (b'-', _) => 0,
                    (b'r', 0) | (b'w', 1) | (b'x', 2) => bit,
                    (b's', 2) if at < 8 => bit | set_id,
                    (b'S', 2) if at < 8 => set_id,
                    (b't', 2) if at == 8 => bit | set_id,
                    (b'T', 2) if at == 8 => set_id,
                    _ => return None,
                },
            )
        })
}

/// Applies one `ugoa+-=rwxst` clause, with the comma that ends it.
fn changed_mode(old: u32, clause: &str) -> Option<u32> {
    let (clause, last) = match clause.strip_suffix(',') {
        Some(clause) => (clause, false),
        None => (clause, true),
    };
    let at = clause.find(|letter| !"ugoa".contains(letter));
    let (who, rest) = clause.split_at(at.unwrap_or(clause.len()));
    let who = match who {
        "" => 0xFFF,
        who => who.bytes().fold(0, |mask, letter| {
            mask | match letter {
                b'u' => 0x9C0,
                b'g' => 0x438,
                b'o' => 0x207,
                _ => 0xFFF,
            }
        }),
    };
    let mut rest = rest.bytes();
    let Some(change) = rest.next() else {
        return last.then_some(old);
    };
    let what = rest.try_fold(0, |mask, letter| {
        Some(
            mask | match letter {
                b'r' => 0o444,
                b'w' => 0o222,
                b'x' => 0o111,
                b's' => 0o6000,
                b't' => 0o1000,
                _ => return None,
            },
        )
    })?;
    match change {
        b'+' => Some(old | (who & what)),
        b'-' => Some(old & !(who & what)),
        b'=' => Some((old & !who) | (who & what)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{numeric_mode, symbolic_mode};
    use tcl_dialect::TclVersion::{V8_4, V8_6, V9_0};

    #[test]
    fn a_mode_reads_as_each_release_reads_it() {
        for (text, release, mode) in [
            ("0644", V9_0, Some(0o644)),
            (" 0644", V8_6, Some(0o644)),
            ("0o644", V9_0, Some(0o644)),
            ("0o644", V8_4, None),
            ("493", V8_6, Some(0o755)),
            ("089", V9_0, Some(0o131)),
            ("089", V8_6, None),
            ("u+x", V8_6, None),
        ] {
            assert_eq!(numeric_mode(text, release), mode, "{text} {release:?}");
        }
    }

    #[test]
    fn a_symbolic_mode_replaces_or_changes_the_old_one() {
        for (text, mode) in [
            ("rwxr-x--x", Some(0o751)),
            ("rwsr-Sr-T", Some(0o7744)),
            ("u+x,go=r", Some(0o744)),
            ("+t", Some(0o1600)),
            ("a-w,u+s", Some(0o4400)),
            ("u", Some(0o600)),
            ("", Some(0o600)),
            ("u+x,", Some(0o700)),
            ("zz", None),
            (",", None),
            ("u,", None),
            ("u+q", None),
            ("rwxrwxrwz", None),
        ] {
            assert_eq!(symbolic_mode(text, 0o600), mode, "{text}");
        }
    }
}
