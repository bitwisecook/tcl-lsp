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
//! `file attributes` on Windows (`win/tclWinFCmd.c`).

use tcl_platform::HostError;
use tcl_syntax::value::ValueError;

use super::{FileAnswer, Files, posix};
use crate::error::{CmdError, posix_error_code};
use crate::path;
use crate::prefix::OptionTable;

/// Each attribute, with the bit that keeps it or none for a name.
const ATTRIBUTES: &[(&str, Option<u32>)] = &[
    ("-archive", Some(0x20)),
    ("-hidden", Some(0x2)),
    ("-longname", None),
    ("-readonly", Some(0x1)),
    ("-shortname", None),
    ("-system", Some(0x4)),
];
const HIDDEN: usize = 1;
const LONG_NAME: usize = 2;

impl Files<'_> {
    /// `file attributes name ?option ?value ...??`, with the words after `name`.
    pub(super) fn windows_attributes(
        &self,
        name: &str,
        words: &[&str],
    ) -> Result<FileAnswer, CmdError> {
        let names: Vec<&str> = ATTRIBUTES.iter().map(|(name, _)| *name).collect();
        let index = |word: &str| {
            OptionTable::abbreviating("option", &names).index_of_in(word.as_bytes(), self.release)
        };
        if words.is_empty() {
            let mut listed = Vec::with_capacity(2 * names.len());
            for (at, option) in names.iter().enumerate() {
                listed.push((*option).to_owned());
                listed.push(self.windows_attribute(name, at)?);
            }
            return Ok(FileAnswer::List(listed));
        }
        if let [option] = words {
            return Ok(FileAnswer::Text(
                self.windows_attribute(name, index(option)?)?,
            ));
        }
        for pair in words.chunks(2) {
            let at = index(pair[0])?;
            let [_, value] = pair else {
                return Err(self.coded(
                    format!("value for \"{}\" missing", pair[0]),
                    "TCL OPERATION FATTR NOVALUE",
                ));
            };
            let Some(bit) = ATTRIBUTES[at].1 else {
                let (option, _) = ATTRIBUTES[at];
                return Err(CmdError::with_error_code_bytes(
                    format!(
                        "cannot set attribute \"{option}\" for file \"{name}\": attribute is readonly"
                    ),
                    posix_error_code(&posix("EINVAL"), self.release),
                ));
            };
            let old = self.attribute_bits(name)?;
            let on = tcl_syntax::boolean::truthiness(value)
                .ok_or_else(|| ValueError::NotBoolean((*value).to_owned()))?;
            let new = if on { old | bit } else { old & !bit };
            if new != old {
                self.fs
                    .set_attribute_bits(&self.reached(name)?, new)
                    .map_err(|error| self.unreadable(name, &error))?;
            }
        }
        Ok(FileAnswer::Nothing)
    }

    fn windows_attribute(&self, name: &str, at: usize) -> Result<String, CmdError> {
        let Some(bit) = ATTRIBUTES[at].1 else {
            return self.name_as_kept(name, at == LONG_NAME);
        };
        let kept = self.attribute_bits(name)? & bit != 0;
        // The root of an NTFS drive says it is hidden.
        let is_root = matches!(
            name.as_bytes(),
            [b'/' | b'\\'] | [_, b':'] | [_, b':', b'/' | b'\\']
        );
        let shown = kept && !(at == HIDDEN && is_root);
        Ok(u8::from(shown).to_string())
    }

    fn attribute_bits(&self, name: &str) -> Result<u32, CmdError> {
        self.fs
            .attribute_bits(&self.reached(name)?)
            .map_err(|error| self.unreadable(name, &error))
    }

    fn unreadable(&self, name: &str, error: &HostError) -> CmdError {
        self.host_error(&format!("could not read \"{name}\""), error)
    }

    /// `name` with each element as its directory keeps it, in the long or the
    /// 8.3 form (`ConvertFileNameFormat`).
    fn name_as_kept(&self, name: &str, long: bool) -> Result<String, CmdError> {
        self.attribute_bits(name)?;
        let reading = self.reading();
        let mut reached = Vec::new();
        let mut kept: Vec<String> = Vec::new();
        for element in path::split(self.reached(name)?.as_bytes(), reading) {
            let element = String::from_utf8_lossy(&element).into_owned();
            reached.push(element.clone());
            let words: Vec<&str> = reached.iter().map(String::as_str).collect();
            let entry = path::join(&words, reading);
            let entry = String::from_utf8_lossy(&entry);
            let stored = match element.as_bytes() {
                [b'/', ..] | b"." | b".." | [_, b':', _] => None,
                _ if long => self.fs.stored_name(&entry),
                _ => self
                    .fs
                    .short_name(&entry)
                    .or_else(|| self.fs.stored_name(&entry)),
            };
            kept.push(stored.unwrap_or_else(|| {
                let mut element = element;
                if let Some(first) = element.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                element
            }));
        }
        let words: Vec<&str> = kept.iter().map(String::as_str).collect();
        Ok(String::from_utf8_lossy(&path::join(&words, reading)).into_owned())
    }
}
