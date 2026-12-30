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

//! Windows and macOS names, read on any system.

use tcl_cmd_core::filesystem_glob::{GlobOptions, GlobSystem, GlobTypes};
use tcl_cmd_core::path::{self, PathReading, PathType};
use tcl_dialect::TclVersion;
use tcl_platform::{Env, Filesystem, HostError, Metadata};
use tcl_syntax::list::{join_list, split_list};

/// Each answer tclsh 9.1.0 on Windows gave about a name.
#[test]
fn names_read_as_windows_tclsh_reads_them() {
    let reading = PathReading::Windows9;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let mut wrong = Vec::new();
    for line in include_str!("data/windows_names.expect").lines() {
        let (command, answer) = line.rsplit_once(" => 0 ").expect("an answer");
        let words = split_list(command).expect("a command");
        let [_, member, names @ ..] = &words[..] else {
            panic!("{line}")
        };
        let name = names[0].as_bytes();
        let ours = match &**member {
            "split" => join_list(path::split(name, reading).iter().map(|part| text(part))),
            "join" => text(&path::join(
                &names.iter().map(|name| name.as_bytes()).collect::<Vec<_>>(),
                reading,
            )),
            "pathtype" => match path::path_type(name, reading) {
                PathType::Absolute => "absolute",
                PathType::Relative => "relative",
                PathType::VolumeRelative => "volumerelative",
            }
            .to_owned(),
            "dirname" => text(&path::dirname(name, reading)),
            "tail" => text(&path::tail(name, reading)),
            "extension" => text(path::extension(name, reading)),
            "rootname" => text(path::rootname(name, reading)),
            _ => continue,
        };
        if join_list([&ours]) != answer {
            wrong.push(format!("{line}, not {ours}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A filesystem in which case does not count.
struct Names(&'static [&'static str]);

const ENTRIES: &[&str] = &[
    "File.txt",
    "other.TXT",
    ".dot",
    "Sub/",
    "Sub/x.c",
    "Sub/.in",
];
const HIDDEN: &str = "other.TXT";

impl Names {
    fn find(&self, path: &str) -> Option<&'static str> {
        let path = path
            .strip_prefix("Z:/")
            .or(path.strip_prefix("Z:"))
            .unwrap_or(path);
        let path = path.strip_prefix("./").unwrap_or(path);
        let same = |entry: &&&str| entry.trim_end_matches('/').eq_ignore_ascii_case(path);
        self.0.iter().find(same).copied()
    }

    fn is_top(path: &str) -> bool {
        matches!(path, "" | "." | ".." | "Z:" | "Z:/")
    }
}

impl Filesystem for Names {
    fn exists(&self, path: &str) -> bool {
        Self::is_top(path) || self.find(path).is_some()
    }

    fn metadata(&self, path: &str) -> Result<Metadata, HostError> {
        let is_dir =
            Self::is_top(path) || self.find(path).ok_or(HostError::NotFound)?.ends_with('/');
        Ok(Metadata {
            is_dir,
            is_file: !is_dir,
            is_symlink: false,
            executable: is_dir,
            len: 0,
            mtime_secs: 0,
            dev: 0,
            ino: 0,
            nlink: 1,
            uid: 0,
            gid: 0,
            mode: 0o644,
            blocks: 0,
            blksize: 0,
            atime_secs: 0,
            ctime_secs: 0,
        })
    }

    fn read_dir(&self, path: &str) -> Result<Vec<String>, HostError> {
        let within = if Self::is_top(path) { "" } else { "Sub/" };
        let names = self.0.iter().filter_map(|entry| entry.strip_prefix(within));
        Ok(names
            .map(|name| name.trim_end_matches('/'))
            .filter(|name| !name.is_empty() && !name.contains('/'))
            .map(str::to_owned)
            .collect())
    }

    fn is_hidden(&self, path: &str) -> bool {
        path.ends_with(HIDDEN)
    }

    fn read(&self, _: &str) -> Result<Vec<u8>, HostError> {
        Err(HostError::Unsupported)
    }

    fn write(&self, _: &str, _: &[u8]) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }

    fn create_dir_all(&self, _: &str) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }

    fn remove(&self, _: &str, _: bool) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }
}

struct AtDrive;

impl Env for AtDrive {
    fn get(&self, _: &str) -> Option<String> {
        None
    }

    fn set(&self, _: &str, _: &str) {}

    fn unset(&self, _: &str) {}

    fn vars(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    fn cwd(&self) -> Result<String, HostError> {
        Ok("Z:/".to_owned())
    }

    fn chdir(&self, _: &str) -> Result<(), HostError> {
        Err(HostError::Unsupported)
    }
}

fn listed(system: GlobSystem, pattern: &str, hidden: bool) -> String {
    let mut types = GlobTypes::default();
    types.hidden = hidden;
    let options = GlobOptions {
        base: None,
        join: false,
        tails: false,
        no_complain: true,
        types,
        patterns_start: 0,
    };
    let patterns = [pattern.as_bytes().to_vec()];
    let found = options
        .c_matches(
            &Names(ENTRIES),
            &AtDrive,
            system,
            None,
            &patterns,
            TclVersion::V9_1,
        )
        .expect("a pattern");
    let mut names: Vec<String> = found
        .iter()
        .map(|name| String::from_utf8_lossy(name).into_owned())
        .collect();
    names.sort();
    names.join(" ")
}

/// Whether case counts, which entries are hidden, and what separates. The
/// Windows answers are those of tclsh 9.1.0 on Windows.
#[test]
fn each_system_lists_its_own_matches() {
    use GlobSystem::{MacOs, Unix, Windows};

    for (system, pattern, expected) in [
        (Unix, "*", "File.txt Sub other.TXT"),
        (MacOs, "*", "File.txt Sub other.TXT"),
        (Windows, "*", ".dot File.txt Sub"),
        (Unix, "f*", ""),
        (MacOs, "f*", "File.txt"),
        (Windows, "f*", "File.txt"),
        (MacOs, "sub/*", "sub/x.c"),
        (Windows, "sub/*", "sub/.in sub/x.c"),
        (MacOs, ".*", ". .. .dot"),
        (Windows, ".*", ". .. .dot"),
        (Windows, r"sub\\*", "sub/.in sub/x.c"),
        (Unix, r"sub\\*", ""),
        (Windows, "Z:s*", "Z:Sub"),
        (Windows, "Z:[s]ub/x*", "Z:Sub/x.c"),
        (Windows, "Z:/f*", "Z:/File.txt"),
        (Windows, "/f*", "Z:/File.txt"),
        (Windows, "Z:Sub", "Z:/Sub"),
        (Windows, "{File,Sub}*", "File.txt Sub"),
    ] {
        assert_eq!(
            listed(system, pattern, false),
            expected,
            "{system:?} {pattern}"
        );
    }
    for (system, expected) in [
        (Unix, ". .. .dot"),
        (MacOs, ". .. .dot other.TXT"),
        (Windows, "other.TXT"),
    ] {
        assert_eq!(listed(system, "*", true), expected, "{system:?} hidden");
    }
}
