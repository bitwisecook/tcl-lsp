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
//! How C Tcl starts a program on Windows: the file it takes for a name
//! (`ApplicationType`, in 9.1's order, TIP 753) and the quotes it puts around
//! the words of the command line (`BuildCommandLine`).

use tcl_platform::ChildExit;

/// The file that runs for `name`, with the directories of `path` searched for
/// a name without one. `current_first` is what the user's
/// `NoDefaultCurrentDirectoryInExePath` turns off.
#[cfg(windows)]
pub(crate) fn program(
    name: &std::ffi::OsStr,
    path: Option<&std::ffi::OsStr>,
    system_root: Option<&std::ffi::OsStr>,
    current_first: bool,
) -> Option<std::path::PathBuf> {
    use std::path::{Path, PathBuf};

    let text = name.to_string_lossy();
    let current = std::env::current_dir().ok()?;
    let directories = if text.contains(['\\', '/']) {
        vec![current]
    } else {
        let own = std::env::current_exe().ok();
        let own = own.as_deref().and_then(Path::parent).map(Path::to_owned);
        let root = system_root.map(PathBuf::from);
        own.into_iter()
            .chain(current_first.then_some(current))
            .chain(root.iter().map(|root| root.join("system32")))
            .chain(root.clone())
            .chain(path.iter().flat_map(std::env::split_paths))
            .filter(|directory| !directory.as_os_str().is_empty())
            .collect()
    };
    directories.iter().find_map(|directory| {
        ["", ".com", ".exe", ".bat", ".cmd"]
            .into_iter()
            .map(|extension| directory.join(format!("{text}{extension}")))
            .find(|file| runs(file))
    })
}

#[cfg(windows)]
fn runs(file: &std::path::Path) -> bool {
    use std::io::Read as _;

    let Ok(meta) = std::fs::symlink_metadata(file) else {
        return false;
    };
    if std::fs::metadata(file).is_ok_and(|meta| meta.is_dir()) {
        return false;
    }
    let extension = file.extension().map(std::ffi::OsStr::to_ascii_lowercase);
    if matches!(
        extension.as_deref().and_then(std::ffi::OsStr::to_str),
        Some("bat" | "cmd" | "com")
    ) {
        return true;
    }
    let mut magic = [0; 2];
    meta.is_symlink()
        || std::fs::File::open(file)
            .and_then(|mut file| file.read_exact(&mut magic))
            .is_ok_and(|()| magic == *b"MZ")
        || is_alias(&meta)
}

/// An App Execution Alias, which is a reparse point that nothing can read.
#[cfg(windows)]
fn is_alias(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt as _;

    const REPARSE_POINT: u32 = 0x400;
    meta.file_attributes() & REPARSE_POINT != 0
}

/// `Tcl_WaitPid`: an exit code with either of the two top bits set stands for
/// a signal, by the exception it names or else by its low bits.
pub(crate) fn child_exit(code: i32) -> ChildExit {
    let bits = code.cast_unsigned();
    if bits & 0xC000_0000 == 0 {
        return ChildExit::Exited(code);
    }
    let (signal, name) = match bits {
        0xC000_008D..=0xC000_0095 => (8, Some("SIGFPE")),
        0xC000_0096 | 0xC000_001D => (4, Some("SIGILL")),
        0xC000_0005 | 0xC000_0008 | 0xC000_0025 | 0xC000_0026 | 0xC000_008C | 0xC000_00FD
        | 0x8000_0001 => (11, Some("SIGSEGV")),
        0x8000_0002 => (10, Some("SIGBUS")),
        0x8000_0003 | 0x8000_0004 => (5, Some("SIGTRAP")),
        0xC000_013A => (2, Some("SIGINT")),
        _ => {
            let signal = code & 0x7F;
            let name = match signal {
                2 => Some("SIGINT"),
                4 => Some("SIGILL"),
                5 => Some("SIGTRAP"),
                8 => Some("SIGFPE"),
                10 => Some("SIGBUS"),
                11 => Some("SIGSEGV"),
                15 => Some("SIGTERM"),
                22 => Some("SIGABRT"),
                _ => None,
            };
            (signal, name)
        }
    };
    ChildExit::Killed { signal, name }
}

/// What `cmd.exe` gives a meaning outside quotes.
const SPECIAL: &[char] = &['&', '|', '^', '<', '>', '!', '(', ')'];

/// `arguments` as they stand in the command line.
pub(crate) fn quoted<'a>(arguments: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut unpaired = false;
    arguments
        .into_iter()
        .map(|argument| quote(argument, &mut unpaired))
        .collect()
}

/// `unpaired` is whether the words so far hold an odd number of quotation
/// marks, which `cmd.exe` counts although the program does not.
fn quote(argument: &str, unpaired: &mut bool) -> String {
    let is_space = |ch: char| ch.is_ascii_whitespace() || ch == '\u{b}';
    let enclosed =
        argument.is_empty() || argument.contains(|ch| is_space(ch) || SPECIAL.contains(&ch));
    let mut line = String::from(if enclosed { "\"" } else { "" });
    let mut rest = argument;
    while !rest.is_empty() {
        let text = rest.trim_start_matches('\\');
        let backslashes = &rest[..rest.len() - text.len()];
        line.push_str(backslashes);
        let Some(ch) = text.chars().next() else {
            if enclosed {
                line.push_str(backslashes);
            }
            break;
        };
        if ch == '"' {
            // In front of a quotation mark each backslash counts half.
            line.push_str(backslashes);
            line.push_str("\\\"");
            *unpaired = !*unpaired;
            rest = &text[1..];
        } else if *unpaired && SPECIAL.contains(&ch) {
            let length = special_length(text);
            line.insert(line.len() - backslashes.len(), '"');
            line.push_str(&text[..length]);
            line.push('"');
            rest = &text[length..];
        } else {
            line.push(ch);
            rest = &text[ch.len_utf8()..];
        }
    }
    if enclosed {
        line.push('"');
    }
    line
}

/// Up to the last special character that only others and backslashes come
/// before.
fn special_length(text: &str) -> usize {
    text.find(|ch| ch != '\\' && !SPECIAL.contains(&ch))
        .map_or(text, |end| &text[..end])
        .trim_end_matches('\\')
        .len()
}

#[cfg(test)]
mod tests {
    use super::{ChildExit, child_exit, quoted};

    #[test]
    fn an_exception_code_is_a_signal() {
        let killed = |code: u32| match child_exit(code.cast_signed()) {
            ChildExit::Killed { signal, name } => (signal, name),
            ChildExit::Exited(code) => panic!("exited with {code}"),
        };
        assert!(matches!(child_exit(259), ChildExit::Exited(259)));
        assert_eq!(killed(0xC000_0005), (11, Some("SIGSEGV")));
        assert_eq!(killed(0xC000_0094), (8, Some("SIGFPE")));
        assert_eq!(killed(0xC000_0016), (22, Some("SIGABRT")));
        assert_eq!(killed(u32::MAX), (127, None));
    }

    /// Each line is what C Tcl 9.1.0 wrote for the words before it.
    #[test]
    fn words_are_quoted_as_c_tcl_quotes_them() {
        for (words, line) in [
            (&["foo", "", "bar"][..], "foo \"\" bar"),
            (&["\"", "a&b"][..], "\\\" \"a\"&\"b\""),
            (&["\"\"", "a&b", "c d"][..], "\\\"\\\" \"a&b\" \"c d\""),
            (&["\\ \\\\"][..], "\"\\ \\\\\\\\\""),
            (&["a\\"][..], "a\\"),
            (&["a \\\"b\\"][..], "\"a \\\\\\\"b\\\\\""),
            (&["test\\&\\test"][..], "\"test\\&\\test\""),
            (&["\"test\\&\\test", "x"][..], "\"\\\"test\"\\&\"\\test\" x"),
            (
                &["\"a&|\\b", "e|f\\"][..],
                "\"\\\"a\"&|\"\\b\" \"e\"|\"f\\\\\"",
            ),
            (
                &["\"\"a^\"&^b", "c<>\\ "][..],
                "\"\\\"\\\"a^\\\"\"&^\"b\" \"c\"<>\"\\ \"",
            ),
            (&["x \"&\\", "y&"][..], "\"x \\\"\"&\"\\\\\" \"y\"&\"\""),
            (&["a%b", "\"a%b%"][..], "a%b \\\"a%b%"),
            (&["\"\\", "\\&\\"][..], "\\\"\\ \"\"\\&\"\\\\\""),
            (
                &["\"a\\\\\"b\\&\\\\|\\c\\"][..],
                "\"\\\"a\\\\\\\\\\\"b\\&\\\\|\\c\\\\\"",
            ),
            (&["\"", "(x)\\\\"][..], "\\\" \"\"(\"x\")\"\\\\\\\\\""),
        ] {
            assert_eq!(quoted(words.iter().copied()).join(" "), line);
        }
    }
}
