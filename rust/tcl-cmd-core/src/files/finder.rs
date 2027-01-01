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

//! The attributes that only macOS has: the type, creator and invisible flag
//! the Finder keeps, the resource fork, and the immutable flag
//! (`tclMacOSXFCmd.c` and `tclUnixFCmd.c`).

use tcl_dialect::TclVersion;
use tcl_platform::{FinderFiles, HostError, Metadata};

use super::Files;
use crate::encoding::table::{Table, TableEncoding};
use crate::error::CmdError;
use crate::prefix::OptionTable;
use crate::switch::wide_int;

pub(super) const ATTRIBUTES: OptionTable<'static> = OptionTable::abbreviating(
    "option",
    &[
        "-group",
        "-owner",
        "-permissions",
        "-readonly",
        "-creator",
        "-type",
        "-hidden",
        "-rsrclength",
    ],
);

/// Four bytes that name a type or a creator.
type OsType = [u8; 4];

/// The 32 bytes the Finder keeps for a file.
pub(crate) struct FinderInfo([u8; 32]);

impl FinderInfo {
    const TYPE: usize = 0;
    const CREATOR: usize = 4;
    /// The high byte of the flags, and `kIsInvisible` in it.
    const FLAGS: usize = 8;
    const INVISIBLE: u8 = 0x40;

    pub(crate) fn read(finder: &dyn FinderFiles, native: &str) -> Result<Self, HostError> {
        finder.info(native).map(Self)
    }

    pub(crate) fn is_invisible(&self) -> bool {
        self.0[Self::FLAGS] & Self::INVISIBLE != 0
    }

    pub(crate) fn kind(&self) -> OsType {
        self.os_type(Self::TYPE)
    }

    pub(crate) fn creator(&self) -> OsType {
        self.os_type(Self::CREATOR)
    }

    fn os_type(&self, at: usize) -> OsType {
        std::array::from_fn(|index| self.0[at + index])
    }

    fn set_os_type(&mut self, at: usize, value: OsType) {
        self.0[at..at + value.len()].copy_from_slice(&value);
    }
}

fn mac_roman(release: TclVersion) -> Result<&'static Table, CmdError> {
    TableEncoding::lookup(release, "macRoman")
        .map(TableEncoding::table)
        .ok_or_else(|| CmdError::new("unknown encoding \"macRoman\""))
}

/// `SetOSTypeFromAny`: the value in macRoman, filled up with NULs.
pub(crate) fn os_type(value: &str, release: TclVersion) -> Result<OsType, CmdError> {
    let table = mac_roman(release)?;
    let mut found = OsType::default();
    for (index, character) in value.chars().enumerate() {
        let Some(byte) = found.get_mut(index) else {
            return Err(CmdError::coded_from_8_6(
                format!("expected Macintosh OS type but got \"{value}\": "),
                "TCL VALUE MAC_OSTYPE",
                release,
            ));
        };
        *byte = table.encode(u32::from(character)).unwrap_or(b'?');
    }
    Ok(found)
}

/// `UpdateStringOfOSType`: the text up to the first NUL.
fn os_type_text(value: OsType, release: TclVersion) -> Result<String, CmdError> {
    let table = mac_roman(release)?;
    Ok(value
        .into_iter()
        .take_while(|&byte| byte != 0)
        .map(|byte| {
            table
                .decode(byte)
                .and_then(char::from_u32)
                .unwrap_or(char::from(byte))
        })
        .collect())
}

fn boolean(value: &str) -> Result<bool, CmdError> {
    tcl_syntax::boolean::parse_boolean_strict(value).ok_or_else(|| {
        CmdError::new(tcl_syntax::value::ValueError::NotBoolean(value.to_owned()).to_string())
    })
}

impl Files<'_> {
    /// What macOS keeps for `option`, or `None` for an option of every Unix.
    pub(super) fn finder_attribute(
        &self,
        name: &str,
        meta: &Metadata,
        option: &str,
    ) -> Result<Option<String>, CmdError> {
        let Some(finder) = self.finder_of(option) else {
            return Ok(None);
        };
        let native = self.native(name)?;
        if option == "-readonly" {
            let immutable = finder
                .is_immutable(&native)
                .map_err(|error| self.unread(name, &error))?;
            return Ok(Some(u8::from(immutable).to_string()));
        }
        self.finder_keeps(meta, option)?;
        let failed = |error| self.attributes_unread(name, &error);
        if option == "-rsrclength" {
            let size = finder.resource_fork_size(&native).map_err(failed)?;
            return Ok(Some(size.to_string()));
        }
        let info = FinderInfo::read(finder, &native).map_err(failed)?;
        match option {
            "-creator" => os_type_text(info.creator(), self.release),
            "-type" => os_type_text(info.kind(), self.release),
            _ => Ok(u8::from(info.is_invisible()).to_string()),
        }
        .map(Some)
    }

    /// Set `option` if it is one of macOS, and tell whether it is.
    pub(super) fn set_finder_attribute(
        &self,
        name: &str,
        option: &str,
        value: &str,
    ) -> Result<bool, CmdError> {
        let Some(finder) = self.finder_of(option) else {
            return Ok(false);
        };
        if option == "-readonly" {
            let immutable = boolean(value)?;
            self.metadata(name)?;
            finder
                .set_immutable(&self.native(name)?, immutable)
                .map_err(|error| {
                    self.posix(format!("could not set flags for file \"{name}\""), &error)
                })?;
            return Ok(true);
        }
        self.finder_keeps(&self.metadata(name)?, option)?;
        let native = self.native(name)?;
        let failed = |error| self.attributes_unread(name, &error);
        if option == "-rsrclength" {
            let size = finder.resource_fork_size(&native).map_err(failed)?;
            return self
                .resize_resource_fork(finder, name, size, value)
                .map(|()| true);
        }
        let mut info = FinderInfo::read(finder, &native).map_err(failed)?;
        match option {
            "-creator" => info.set_os_type(FinderInfo::CREATOR, os_type(value, self.release)?),
            "-type" => info.set_os_type(FinderInfo::TYPE, os_type(value, self.release)?),
            _ if boolean(value)? => info.0[FinderInfo::FLAGS] |= FinderInfo::INVISIBLE,
            _ => info.0[FinderInfo::FLAGS] &= !FinderInfo::INVISIBLE,
        }
        finder.set_info(&native, &info.0).map_err(|error| {
            self.posix(format!("could not set attributes of \"{name}\""), &error)
        })?;
        Ok(true)
    }

    /// A resource fork can only be emptied.
    fn resize_resource_fork(
        &self,
        finder: &dyn FinderFiles,
        name: &str,
        size: u64,
        value: &str,
    ) -> Result<(), CmdError> {
        let wanted = wide_int(value, self.release)?;
        if u64::try_from(wanted) == Ok(size) {
            return Ok(());
        }
        if wanted != 0 {
            return Err(CmdError::coded_from_8_6(
                "setting nonzero rsrclength not supported",
                "TCL UNSUPPORTED",
                self.release,
            ));
        }
        finder
            .empty_resource_fork(&self.native(name)?)
            .map_err(|error| {
                self.posix(
                    format!("could not truncate resource fork of \"{name}\""),
                    &error,
                )
            })
    }

    fn finder_of(&self, option: &str) -> Option<&dyn FinderFiles> {
        self.fs.finder().filter(|_| {
            matches!(
                option,
                "-readonly" | "-creator" | "-type" | "-hidden" | "-rsrclength"
            )
        })
    }

    /// Directories have only `-hidden`.
    fn finder_keeps(&self, meta: &Metadata, option: &str) -> Result<(), CmdError> {
        if meta.is_dir && option != "-hidden" {
            return Err(self.posix("invalid attribute", &HostError::IsADirectory));
        }
        Ok(())
    }

    fn unread(&self, name: &str, error: &HostError) -> CmdError {
        self.posix(format!("could not read \"{name}\""), error)
    }

    fn attributes_unread(&self, name: &str, error: &HostError) -> CmdError {
        self.posix(format!("could not read attributes of \"{name}\""), error)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use tcl_platform::{Capabilities, Clock, Env, Filesystem, Host, StdIo};

    use super::*;
    use crate::files::Attributes;

    #[derive(Default)]
    struct Entry {
        is_dir: bool,
        info: [u8; 32],
        fork: u64,
        immutable: bool,
    }

    /// A host with the directory `/d` and its entries.
    struct Mac(RefCell<BTreeMap<String, Entry>>);

    impl Mac {
        fn new(names: &[&str]) -> Self {
            let mut entries: BTreeMap<_, _> = names
                .iter()
                .map(|name| (format!("/d/{name}"), Entry::default()))
                .collect();
            let directory = Entry {
                is_dir: true,
                ..Entry::default()
            };
            entries.insert("/d".to_owned(), directory);
            Self(RefCell::new(entries))
        }

        fn entry<T>(&self, path: &str, read: impl FnOnce(&mut Entry) -> T) -> Result<T, HostError> {
            let mut entries = self.0.borrow_mut();
            entries.get_mut(path).map(read).ok_or(HostError::NotFound)
        }

        fn attributes(&self, release: TclVersion, words: &[&str]) -> Result<Attributes, CmdError> {
            Files {
                fs: self,
                env: self,
                release,
            }
            .attributes(words)
        }

        fn get(&self, name: &str, option: &str) -> String {
            match self.attributes(TclVersion::V9_1, &[name, option]) {
                Ok(Attributes::One(value)) => value,
                other => panic!("{other:?}"),
            }
        }

        fn refuses(&self, release: TclVersion, words: &[&str]) -> (String, Option<String>) {
            let error = self.attributes(release, words).unwrap_err();
            (
                error.message().to_owned(),
                error.error_code().map(str::to_owned),
            )
        }

        fn glob(&self, release: TclVersion, types: &str) -> Result<Vec<String>, CmdError> {
            crate::glob::glob(
                self,
                &[
                    "-nocomplain",
                    "-tails",
                    "-directory",
                    "/d",
                    "-types",
                    types,
                    "*",
                ],
                release,
            )
        }
    }

    impl FinderFiles for Mac {
        fn info(&self, path: &str) -> Result<[u8; 32], HostError> {
            self.entry(path, |entry| entry.info)
        }
        fn set_info(&self, path: &str, info: &[u8; 32]) -> Result<(), HostError> {
            self.entry(path, |entry| entry.info = *info)
        }
        fn resource_fork_size(&self, path: &str) -> Result<u64, HostError> {
            self.entry(path, |entry| entry.fork)
        }
        fn empty_resource_fork(&self, path: &str) -> Result<(), HostError> {
            self.entry(path, |entry| entry.fork = 0)
        }
        fn is_immutable(&self, path: &str) -> Result<bool, HostError> {
            self.entry(path, |entry| entry.immutable)
        }
        fn set_immutable(&self, path: &str, immutable: bool) -> Result<(), HostError> {
            self.entry(path, |entry| entry.immutable = immutable)
        }
    }

    impl Filesystem for Mac {
        fn finder(&self) -> Option<&dyn FinderFiles> {
            Some(self)
        }
        fn exists(&self, path: &str) -> bool {
            self.metadata(path).is_ok()
        }
        fn metadata(&self, path: &str) -> Result<Metadata, HostError> {
            self.entry(path, |entry| Metadata {
                is_dir: entry.is_dir,
                is_file: !entry.is_dir,
                mode: 0o644,
                ..Metadata::default()
            })
        }
        fn read(&self, _: &str) -> Result<Vec<u8>, HostError> {
            Err(HostError::Unsupported)
        }
        fn write(&self, _: &str, _: &[u8]) -> Result<(), HostError> {
            Err(HostError::Unsupported)
        }
        fn read_dir(&self, path: &str) -> Result<Vec<String>, HostError> {
            let entries = self.0.borrow();
            Ok(entries
                .keys()
                .filter_map(|name| name.strip_prefix(path)?.strip_prefix('/'))
                .map(str::to_owned)
                .collect())
        }
        fn create_dir_all(&self, _: &str) -> Result<(), HostError> {
            Err(HostError::Unsupported)
        }
        fn remove(&self, _: &str, _: bool) -> Result<(), HostError> {
            Err(HostError::Unsupported)
        }
    }

    impl Env for Mac {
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
            Err(HostError::Unsupported)
        }
    }

    impl Host for Mac {
        fn capabilities(&self) -> Capabilities {
            Capabilities::empty()
        }
        fn clock(&self) -> &dyn Clock {
            unimplemented!()
        }
        fn stdio(&self) -> &dyn StdIo {
            unimplemented!()
        }
        fn env(&self) -> &dyn Env {
            self
        }
        fn filesystem(&self) -> Option<&dyn Filesystem> {
            Some(self)
        }
    }

    const ALL: [TclVersion; 4] = [
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ];

    #[test]
    fn a_file_has_every_option_and_a_directory_only_some() {
        let mac = Mac::new(&["f"]);
        let names = |release, name| match mac.attributes(release, &[name]) {
            Ok(Attributes::All(all)) => all.into_iter().map(|(option, _)| option).collect(),
            other => panic!("{other:?}"),
        };
        for release in ALL {
            let found: Vec<&str> = names(release, "/d/f");
            assert_eq!(found, ATTRIBUTES.names());
            let found = names(release, "/d");
            assert_eq!(
                found,
                ["-group", "-owner", "-permissions", "-readonly", "-hidden"]
            );
        }
        let found = names(TclVersion::V8_4, "/d/f");
        assert_eq!(found, ["-group", "-owner", "-permissions"]);
    }

    #[test]
    fn values_come_back_as_they_were_set() {
        let mac = Mac::new(&["f"]);
        for (option, value) in [
            ("-type", "TEXT"),
            ("-creator", "é†"),
            ("-hidden", "1"),
            ("-readonly", "1"),
        ] {
            assert!(matches!(mac.get("/d/f", option).as_str(), "" | "0"));
            mac.attributes(TclVersion::V9_1, &["/d/f", option, value])
                .unwrap();
            assert_eq!(mac.get("/d/f", option), value);
        }
        let info = mac.info("/d/f").unwrap();
        assert_eq!(&info[..10], b"TEXT\x8e\xa0\0\0\x40\0");
        mac.attributes(
            TclVersion::V9_1,
            &["/d/f", "-hidden", "no", "-type", "€\0x"],
        )
        .unwrap();
        assert_eq!(mac.get("/d/f", "-hidden"), "0");
        assert_eq!(mac.get("/d/f", "-type"), "€");
    }

    #[test]
    fn a_resource_fork_can_only_be_emptied() {
        let mac = Mac::new(&["f"]);
        mac.entry("/d/f", |entry| entry.fork = 7).unwrap();
        let set = |value| mac.attributes(TclVersion::V9_1, &["/d/f", "-rsrclength", value]);
        set("7").unwrap();
        assert_eq!(
            mac.refuses(TclVersion::V9_1, &["/d/f", "-rsrclength", "8"]),
            (
                "setting nonzero rsrclength not supported".to_owned(),
                Some("TCL UNSUPPORTED".to_owned())
            )
        );
        assert_eq!(mac.get("/d/f", "-rsrclength"), "7");
        set("0").unwrap();
        assert_eq!(mac.get("/d/f", "-rsrclength"), "0");
    }

    #[test]
    fn errors_are_those_of_c() {
        let mac = Mac::new(&["f"]);
        let long = "expected Macintosh OS type but got \"LONGER\": ".to_owned();
        let set = ["/d/f", "-type", "LONGER"];
        assert_eq!(mac.refuses(TclVersion::V8_5, &set), (long.clone(), None));
        assert_eq!(
            mac.refuses(TclVersion::V9_1, &set),
            (long, Some("TCL VALUE MAC_OSTYPE".to_owned()))
        );
        for words in [&["/d", "-type"][..], &["/d", "-type", "LONGER"]] {
            assert_eq!(
                mac.refuses(TclVersion::V9_1, words).0,
                "invalid attribute: is a directory"
            );
            assert_eq!(
                mac.refuses(TclVersion::V8_6, words).0,
                "invalid attribute: illegal operation on a directory"
            );
        }
        assert_eq!(
            mac.refuses(TclVersion::V9_1, &["/d/none", "-readonly", "1"])
                .0,
            "could not read \"/d/none\": no such file or directory"
        );
    }

    #[test]
    fn glob_reads_the_finders_attributes() {
        let mac = Mac::new(&[".dot", "hid", "plain"]);
        mac.attributes(
            TclVersion::V9_1,
            &[
                "/d/hid", "-hidden", "1", "-type", "TEXT", "-creator", "ABCD",
            ],
        )
        .unwrap();
        mac.attributes(TclVersion::V9_1, &["/d/plain", "-readonly", "1"])
            .unwrap();
        for release in ALL {
            for (types, names) in [
                ("hidden", &[".dot", "hid"][..]),
                ("TEXT", &["hid"]),
                ("{macintosh type TEXT} {macintosh creator ABCD}", &["hid"]),
                ("{macintosh creator ABCE}", &[]),
                ("d TEXT", &[]),
                ("readonly", &["plain"]),
                ("f", &["hid", "plain"]),
            ] {
                assert_eq!(
                    mac.glob(release, types).unwrap(),
                    names,
                    "{release:?} {types}"
                );
            }
            let error = mac.glob(release, "{macintosh type LONGER}").unwrap_err();
            assert_eq!(
                error.message(),
                "expected Macintosh OS type but got \"LONGER\": "
            );
        }
        assert_eq!(mac.glob(TclVersion::V8_4, "hidden").unwrap(), [".dot"]);
        assert_eq!(
            mac.glob(TclVersion::V8_4, "TEXT").unwrap(),
            ["hid", "plain"]
        );
    }
}
