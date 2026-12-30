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

//! The `file` subcommands that change a host filesystem.

use std::hash::{BuildHasher as _, Hasher as _, RandomState};

use tcl_dialect::TclVersion;
use tcl_platform::posix::Posix;
use tcl_platform::{FileAccess, Filesystem, HostError};

use crate::error::{CmdError, posix_error_code};
use crate::file_info::Files;
use crate::file_usage;
use crate::path;
use crate::prefix::OptionTable;

const LINK_TYPES: &[&str] = &["-symbolic", "-hard"];

impl Files<'_> {
    /// `file delete ?-force? ?--? ?name ...?`, with the words after `delete`.
    ///
    /// Names before the one that fails stay deleted, and a name that is not
    /// there is passed over.
    ///
    /// # Errors
    ///
    /// An unknown option, no name at all before Tcl 8.6, or a failed removal: a
    /// directory that holds entries is only removed under `-force`.
    pub fn delete(&self, words: &[&str]) -> Result<(), CmdError> {
        let (force, names) = self.force_option(words)?;
        if names.is_empty() && !file_usage::admits_no_paths("delete", self.release) {
            let usage = file_usage::usage("delete", self.release).unwrap_or_default();
            return Err(CmdError::wrong_args(&usage));
        }
        for name in names {
            match self.fs.remove(&self.reached(name)?, force) {
                Ok(()) | Err(HostError::NotFound) => {}
                Err(error) => return Err(removal_error(name, &error, self.release)),
            }
        }
        Ok(())
    }

    /// `file mkdir ?name ...?`: each directory and the missing ones above it.
    ///
    /// # Errors
    ///
    /// The error of the first directory that cannot be made, naming the leading
    /// part of the path that is in the way.
    pub fn make_directories(&self, names: &[&str]) -> Result<(), CmdError> {
        for name in names.iter().filter(|name| !name.is_empty()) {
            let reached = self.reached(name)?;
            if let Err(error) = self.fs.create_dir_all(&reached) {
                let (at, error) = obstacle(self.fs, &reached)
                    .map_or((&*reached, error), |file| (file, HostError::AlreadyExists));
                return Err(self.host_error(&format!("can't create directory \"{at}\""), &error));
            }
        }
        Ok(())
    }

    /// The leading `-force` and `--`, and the words after them.
    fn force_option<'w>(&self, words: &'w [&'w str]) -> Result<(bool, &'w [&'w str]), CmdError> {
        let mut force = false;
        let mut names = words;
        while let [first, rest @ ..] = names {
            if !first.starts_with('-') {
                break;
            }
            names = rest;
            match *first {
                "--" => break,
                "-force" => force = true,
                other => return Err(unknown_option(other, self.release)),
            }
        }
        Ok((force, names))
    }

    /// `file copy` and `file rename`, with the words after the subcommand.
    /// `None` where they name no source and target.
    pub(crate) fn transfer(&self, words: &[&str], rename: bool) -> Option<Result<(), CmdError>> {
        let (force, names) = match self.force_option(words) {
            Ok(parsed) => parsed,
            Err(error) => return Some(Err(error)),
        };
        let (target, sources) = names.split_last()?;
        if sources.is_empty() {
            return None;
        }
        let transfer = Transfer {
            files: *self,
            rename,
            force,
        };
        Some(transfer.run(sources, target))
    }

    /// `file link ?-type? link ?target?`, with the words after `link`: the
    /// target. `None` for a wrong number of words.
    pub(crate) fn link(&self, words: &[&str]) -> Option<Result<String, CmdError>> {
        Some(match words {
            [link] => self.read_link(link, "link"),
            [link, target] => {
                let hard = self.reading().is_windows() && !self.is(target, |entry| entry.is_dir);
                self.make_link(link, target, hard)
            }
            [kind, link, target] => {
                let noun = if self.release < TclVersion::V8_6 {
                    "switch"
                } else {
                    "option"
                };
                OptionTable::abbreviating(noun, LINK_TYPES)
                    .index_of_in(kind.as_bytes(), self.release)
                    .and_then(|at| self.make_link(link, target, at == 1))
            }
            _ => return None,
        })
    }

    fn make_link(&self, link: &str, target: &str, hard: bool) -> Result<String, CmdError> {
        let old = self.release == TclVersion::V8_4;
        let reached = self.reached(link)?;
        // A relative symbolic link counts from the directory it is in, which
        // 8.4 avoids by storing an absolute name.
        let to = if old {
            let absolute =
                path::normalize(target.as_bytes(), self.release, self.env, Some(self.fs))?;
            String::from_utf8_lossy(&absolute).into_owned()
        } else {
            self.reached(target)?.into_owned()
        };
        let directory = path::dirname(reached.as_bytes(), self.reading());
        let directory = String::from_utf8_lossy(&directory);
        let from_link = if hard {
            to.clone()
        } else {
            self.join(&directory, &to)
        };
        let failure = if self.fs.exists(&reached) {
            HostError::AlreadyExists
        } else if !self.fs.exists(&from_link) {
            HostError::NotFound
        } else {
            match self.fs.link(&reached, &to, hard) {
                Ok(()) => return Ok(target.to_owned()),
                Err(error) => error,
            }
        };
        let context = format!("could not create new link \"{link}\"");
        let reason = match &failure {
            HostError::AlreadyExists => "that path already exists".to_owned(),
            HostError::NotFound if old => {
                return Err(CmdError::new(format!(
                    "{context} since target \"{target}\" doesn't exist"
                )));
            }
            HostError::NotFound if self.fs.exists(&directory) => {
                format!("target \"{target}\" doesn't exist")
            }
            HostError::NotFound => failure.reason(),
            _ => {
                return Err(
                    self.host_error(&format!("{context} pointing to \"{target}\""), &failure)
                );
            }
        };
        let message = format!("{context}: {reason}");
        Err(match failure.posix() {
            Some(posix) if self.release >= TclVersion::V8_6 => {
                CmdError::with_error_code_bytes(message, posix_error_code(&posix, self.release))
            }
            _ => CmdError::new(message),
        })
    }

    /// `name` in `directory`, or `name` itself where it is absolute.
    fn join(&self, directory: &str, name: &str) -> String {
        let joined = path::join(&[directory, name], self.reading());
        String::from_utf8_lossy(&joined).into_owned()
    }

    /// `file tempdir ?template?`: the directory made.
    pub(crate) fn temporary_directory(&self, template: &str) -> Result<String, CmdError> {
        let last_separator = template.rfind(|at| self.separates(at));
        let directory = match last_separator {
            None => None,
            Some(at) if at + 1 == template.len() => Some(template.to_owned()),
            Some(_) => Some(self.part(&path::dirname(template.as_bytes(), self.reading()))?),
        };
        let mut directory = directory.unwrap_or_else(|| self.temporary_place());
        if !directory.ends_with(|at| self.separates(at)) {
            let native = self.reading().is_windows() && directory.contains('\\');
            directory.push(if native { '\\' } else { '/' });
        }
        let base = &template[last_separator.map_or(0, |at| at + 1)..];
        self.create_temporary(&directory, base, "", true)
    }

    /// The new, empty file of `file tempfile ?nameVar? ?template?`, which the
    /// caller opens for reading and writing.
    ///
    /// # Errors
    ///
    /// Where no file can be made in the template's directory.
    pub fn temporary_file(&self, template: &str) -> Result<String, CmdError> {
        let windows = self.reading().is_windows();
        let directory = if windows {
            // Windows takes only the name from the template.
            self.temporary_place().replace('\\', "/")
        } else if template.contains(|at| self.separates(at)) {
            self.part(&path::dirname(template.as_bytes(), self.reading()))?
        } else {
            self.temporary_place()
        };
        let tail = if template.ends_with(|at| self.separates(at)) {
            String::new()
        } else {
            self.part(&path::tail(template.as_bytes(), self.reading()))?
        };
        let extension = path::extension(tail.as_bytes(), self.reading()).len();
        let (base, extension) = tail.split_at(tail.len() - extension);
        let directory = directory.trim_end_matches(|at| self.separates(at));
        self.create_temporary(&format!("{directory}/"), base, extension, false)
    }

    fn separates(&self, character: char) -> bool {
        u8::try_from(character).is_ok_and(|byte| self.reading().separates(byte))
    }

    /// Removes a file [`Self::temporary_file`] made that no variable names.
    pub fn forget_temporary_file(&self, name: &str) {
        let _ = self.fs.remove(name, false);
    }

    fn part(&self, part: &[u8]) -> Result<String, CmdError> {
        self.reached(&String::from_utf8_lossy(part))
            .map(std::borrow::Cow::into_owned)
    }

    /// `TMPDIR` where it is a directory this user can write in, else `/tmp`. On
    /// Windows the first of the variables that name such a directory.
    fn temporary_place(&self) -> String {
        let variables: &[&str] = if self.reading().is_windows() {
            &["TMP", "TEMP", "USERPROFILE", "SystemRoot"]
        } else {
            &["TMPDIR"]
        };
        variables
            .iter()
            .filter_map(|variable| self.env.get(variable))
            .find(|name| {
                self.fs.metadata(name).is_ok_and(|entry| entry.is_dir)
                    && self.fs.allows_access(name, FileAccess::Write)
            })
            .unwrap_or_else(|| "/tmp".to_owned())
    }

    fn create_temporary(
        &self,
        directory: &str,
        base: &str,
        extension: &str,
        is_directory: bool,
    ) -> Result<String, CmdError> {
        const ATTEMPTS: usize = 100;

        let windows = self.reading().is_windows();
        let (base, extension) = match (windows && !is_directory, base) {
            (true, "") => ("TCL", ".TMP"),
            (true, base) => (base, ".TMP"),
            (false, "") => ("tcl", extension),
            (false, base) => (base, extension),
        };
        let mut failure = HostError::AlreadyExists;
        for _ in 0..ATTEMPTS {
            let name = if extension == ".TMP" && windows {
                format!("{directory}{base}{}{extension}", random_number() % 65_533)
            } else if windows {
                // Names there differ in more than case.
                let letters = random_text(8, b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789");
                format!("{directory}{base}_{letters}{extension}")
            } else {
                // As `mkstemp` fills a name.
                let letters = random_text(
                    6,
                    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
                );
                format!("{directory}{base}_{letters}{extension}")
            };
            match self.fs.create_private(&name, is_directory) {
                Ok(()) => return Ok(name),
                Err(HostError::AlreadyExists) => {}
                Err(error) => {
                    failure = error;
                    break;
                }
            }
        }
        let noun = if is_directory { "directory" } else { "file" };
        Err(self.host_error(&format!("can't create temporary {noun}"), &failure))
    }
}

fn random_number() -> u64 {
    RandomState::new().build_hasher().finish()
}

fn random_text(length: usize, characters: &[u8]) -> String {
    let mut seed = random_number();
    let count = characters.len() as u64;
    (0..length)
        .map(|_| {
            let at = usize::try_from(seed % count).unwrap_or_default();
            seed /= count;
            char::from(characters[at])
        })
        .collect()
}

/// One `file copy` or `file rename` command.
struct Transfer<'a> {
    files: Files<'a>,
    rename: bool,
    force: bool,
}

impl Transfer<'_> {
    fn verb(&self) -> &'static str {
        if self.rename { "renaming" } else { "copying" }
    }

    fn run(&self, sources: &[&str], target: &str) -> Result<(), CmdError> {
        let files = &self.files;
        let reached = files.reached(target)?;
        if files.fs.metadata(&reached).is_ok_and(|entry| entry.is_dir) {
            for source in sources {
                let part =
                    path::part_name(source.as_bytes(), files.release, files.env, Some(files.fs))?;
                let tail = path::tail(&part, files.reading());
                let to = files.join(target, &String::from_utf8_lossy(&tail));
                self.one(source, &to)?;
            }
            return Ok(());
        }
        let [source] = sources else {
            let message = format!(
                "error {}: target \"{target}\" is not a directory",
                self.verb()
            );
            return Err(match Posix::named("ENOTDIR") {
                Some(posix) => CmdError::with_error_code_bytes(
                    message,
                    posix_error_code(&posix, files.release),
                ),
                None => CmdError::new(message),
            });
        };
        self.one(source, target)
    }

    /// Copies or renames a link and not what it links to, and replaces a link
    /// at `target` likewise.
    fn one(&self, source: &str, target: &str) -> Result<(), CmdError> {
        let files = &self.files;
        let (from, to) = (files.reached(source)?, files.reached(target)?);
        let context = format!("error {} \"{source}\"", self.verb());
        let at_target = format!("{context} to \"{target}\"");
        let entry = files
            .fs
            .symlink_metadata(&from)
            .map_err(|error| files.host_error(&context, &error))?;
        match files.fs.symlink_metadata(&to) {
            Err(HostError::NotFound) => {}
            Err(error) => return Err(files.host_error(&at_target, &error)),
            Ok(_) if !self.force => {
                return Err(files.host_error(&at_target, &HostError::AlreadyExists));
            }
            Ok(old) => {
                if entry.ino != 0 && !cfg!(windows) && (entry.ino, entry.dev) == (old.ino, old.dev)
                {
                    return Ok(());
                }
                if entry.is_dir != old.is_dir {
                    let (kind, other) = if entry.is_dir {
                        ("file", "directory")
                    } else {
                        ("directory", "file")
                    };
                    return Err(CmdError::new(format!(
                        "can't overwrite {kind} \"{target}\" with {other} \"{source}\""
                    )));
                }
                if let Ok(old) = files.fs.metadata(&to)
                    && old.mode & 0o200 == 0
                {
                    let _ = files.fs.set_permissions(&to, old.mode & 0x7FFF | 0o200);
                }
            }
        }
        if self.rename {
            match files.fs.rename(&from, &to) {
                Ok(()) => return Ok(()),
                Err(error) => match error_name(&error) {
                    Some("EXDEV") => {}
                    Some("EINVAL" | "EIO") => return Err(into_itself(&at_target)),
                    _ if &*from == "/" => return Err(into_itself(&at_target)),
                    Some("ENOTEMPTY") => {
                        return Err(files.host_error(&at_target, &HostError::AlreadyExists));
                    }
                    _ => return Err(files.host_error(&at_target, &error)),
                },
            }
        }
        files.fs.copy(&from, &to).map_err(|failure| {
            let context = if !entry.is_dir || failure.path == to {
                at_target.clone()
            } else if failure.path == from {
                context.clone()
            } else {
                format!("{at_target}: \"{}\"", failure.path)
            };
            files.host_error(&context, &failure.error)
        })?;
        if self.rename {
            files
                .fs
                .remove(&from, true)
                .map_err(|error| files.host_error(&format!("can't unlink \"{source}\""), &error))?;
        }
        Ok(())
    }
}

fn into_itself(context: &str) -> CmdError {
    CmdError::new(format!(
        "{context}: trying to rename a volume or move a directory into itself"
    ))
}

fn error_name(error: &HostError) -> Option<&'static str> {
    error.posix().and_then(|posix| posix.name())
}

/// The first leading part of `path` that exists and is not a directory.
fn obstacle<'a>(fs: &dyn Filesystem, path: &'a str) -> Option<&'a str> {
    path.match_indices('/')
        .map(|(at, _)| &path[..at])
        .chain([path])
        .filter(|part| !part.is_empty())
        .find(|part| fs.metadata(part).is_ok_and(|meta| !meta.is_dir))
}

fn unknown_option(word: &str, release: TclVersion) -> CmdError {
    if release < TclVersion::V8_6 {
        return CmdError::new(format!("bad option \"{word}\": should be -force or --"));
    }
    CmdError::lookup_index_bytes(
        format!("bad option \"{word}\": must be -force or --"),
        b"option",
        word.as_bytes(),
    )
}

/// Tcl says why a directory stays in its own words, and codes it as `EEXIST`.
fn removal_error(name: &str, error: &HostError, release: TclVersion) -> CmdError {
    let context = format!("error deleting \"{name}\"");
    let occupied = matches!(error, HostError::AlreadyExists)
        || error
            .posix()
            .is_some_and(|posix| posix.name() == Some("ENOTEMPTY"));
    if !occupied {
        return CmdError::host(&context, error, release);
    }
    let message = format!("{context}: directory not empty");
    match HostError::AlreadyExists.posix() {
        Some(posix) => CmdError::with_error_code_bytes(message, posix_error_code(&posix, release)),
        None => CmdError::new(message),
    }
}
