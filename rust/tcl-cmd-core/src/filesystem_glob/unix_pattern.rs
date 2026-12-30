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

//! The section of a filesystem pattern reached by C Tcl's `DoGlob`.
use std::ops::Range;

use tcl_core_types::c_string_extent;

/// Original byte offsets in the current pattern. A brace group is expanded
/// before the filesystem processes even the preceding literal in this section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CGlobHead {
    Component {
        text: Range<usize>,
        /// Includes the quoting backslash for a quoted slash.
        separator: Option<Range<usize>>,
        /// The native matcher is required for `*`, `[`, `]`, `?` or backslash.
        matcher: bool,
    },
    Alternatives {
        braces: Range<usize>,
        /// One range per alternative, including each empty alternative.
        choices: Vec<Range<usize>>,
    },
}

/// The unmatched delimiter in the section actually reached.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GlobBraceError {
    pub offset: usize,
    pub opening: bool,
}

/// Scan through the first directory separator or the first outer brace
/// group. Quoted separators are boundaries too. Inside a brace alternative,
/// a slash belongs to the alternative and nested braces mask commas.
pub fn c_glob_head(pattern: &[u8], system: GlobSystem) -> Result<CGlobHead, GlobBraceError> {
    let pattern = c_string_extent(pattern);
    let mut i = 0;
    let mut matcher = false;
    while i < pattern.len() {
        match pattern[i] {
            b'/' => {
                return Ok(CGlobHead::Component {
                    text: 0..i,
                    separator: Some(i..i + 1),
                    matcher,
                });
            }
            b'\\'
                if pattern
                    .get(i + 1)
                    .is_some_and(|&next| system.separates(next)) =>
            {
                return Ok(CGlobHead::Component {
                    text: 0..i,
                    separator: Some(i..i + 2),
                    matcher,
                });
            }
            b'\\' => {
                matcher = true;
                i += 1;
            }
            b'*' | b'?' | b'[' | b']' => matcher = true,
            b'}' => {
                return Err(GlobBraceError {
                    offset: i,
                    opening: false,
                });
            }
            b'{' => return brace_alternatives(pattern, i),
            _ => {}
        }
        i += 1;
    }
    Ok(CGlobHead::Component {
        text: 0..pattern.len(),
        separator: None,
        matcher,
    })
}

fn brace_alternatives(pattern: &[u8], open: usize) -> Result<CGlobHead, GlobBraceError> {
    let mut i = open + 1;
    let mut start = i;
    let mut nested = 0;
    let mut choices = Vec::new();
    while i < pattern.len() {
        match pattern[i] {
            b'\\' => i += 1,
            b'{' => nested += 1,
            b'}' if nested == 0 => {
                choices.push(start..i);
                return Ok(CGlobHead::Alternatives {
                    braces: open..i + 1,
                    choices,
                });
            }
            b'}' => nested -= 1,
            b',' if nested == 0 => {
                choices.push(start..i);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    Err(GlobBraceError {
        offset: open,
        opening: true,
    })
}

use super::{GlobOptions, GlobSystem, argument_error};
use crate::CmdError;
use crate::path::{PathReading, PathType, path_type, volume_root};
use tcl_dialect::TclVersion;
use tcl_platform::{Env, Filesystem};

fn unbalanced(error: &GlobBraceError, version: TclVersion) -> CmdError {
    let message: &[u8] = if error.opening {
        b"unmatched open-brace in file name"
    } else {
        b"unmatched close-brace in file name"
    };
    argument_error(version, message.to_vec(), b"TCL OPERATION GLOB BALANCE")
}

/// Prefix from the option's original value: C `-path` makes its last
/// component literal even if it contains glob syntax.
pub(super) fn c_matches(
    fs: &dyn Filesystem,
    env: &dyn Env,
    system: GlobSystem,
    options: &GlobOptions,
    directory: Option<&[u8]>,
    pattern: &[u8],
    version: TclVersion,
) -> Result<Vec<Vec<u8>>, CmdError> {
    let mut pending = vec![starting_point(env, system, options, directory, pattern)];
    let mut hits = Vec::new();
    while let Some((path, shown, mut rest)) = pending.pop() {
        // DoGlob consumes all leading (including quoted) separators
        // before looking for braces and metacharacters in this component.
        rest.drain(..leading_separators(&rest, system));
        let head = match c_glob_head(&rest, system) {
            Ok(head) => head,
            Err(_) if version == TclVersion::V8_4 && options.no_complain => {
                continue;
            }
            Err(error) => return Err(unbalanced(&error, version)),
        };
        let (text, separator, matcher) = match head {
            CGlobHead::Alternatives { braces, choices } => {
                for choice in choices.into_iter().rev() {
                    let expanded =
                        [&rest[..braces.start], &rest[choice], &rest[braces.end..]].concat();
                    pending.push((path.clone(), shown.clone(), expanded));
                }
                continue;
            }
            CGlobHead::Component {
                text,
                separator,
                matcher,
            } => (text, separator, matcher),
        };
        let component = &rest[text];
        let remaining = separator.as_ref().map(|separator| &rest[separator.end..]);
        let probe = |path: &[u8]| -> Result<bool, CmdError> {
            let path = host_path(path)?;
            Ok(fs.symlink_metadata(path).is_ok()
                && options
                    .types
                    .matches_entry(fs, system, path, version != TclVersion::V8_4))
        };
        if !matcher {
            let (next, result) = if remaining.is_none() && ends_drive(&path, system) {
                // C joins a last name without wildcards to the root of the drive.
                (rooted(&path, component), rooted(&shown, component))
            } else {
                (
                    join(&path, component, system),
                    join(&shown, component, system),
                )
            };
            if let Some(remaining) = remaining {
                pending.push(next_component(next, result, remaining, system, version));
            } else if probe(&next)? {
                let result = if result.is_empty() {
                    b".".to_vec()
                } else {
                    result
                };
                hits.push(result);
            }
            continue;
        }
        let asks_dot = component.starts_with(b".") || component.starts_with(b"\\.");
        let need_hidden = asks_dot
            || (system != GlobSystem::Windows && remaining.is_none() && options.types.hidden);
        let Ok(mut names) = fs.read_dir(host_path(&path)?) else {
            continue;
        };
        if need_hidden {
            names.push(".".to_owned());
            names.push("..".to_owned());
        }
        let mut subdirs = Vec::new();
        for name in names {
            let name = name.as_bytes();
            let listed = match (system, name.starts_with(b".")) {
                (GlobSystem::Windows, _) => true,
                (_, true) => need_hidden,
                (GlobSystem::Unix, false) => !need_hidden,
                (GlobSystem::MacOs, false) => !asks_dot,
            };
            let nocase = system != GlobSystem::Unix;
            if !listed
                || !tcl_syntax::native_glob::match_c_string_glob(version, component, name, nocase)
            {
                continue;
            }
            let next = join(&path, name, system);
            let result = join(&shown, name, system);
            if let Some(remaining) = remaining {
                if fs.metadata(host_path(&next)?).is_ok_and(|meta| meta.is_dir) {
                    subdirs.push(next_component(next, result, remaining, system, version));
                }
            } else if options
                .types
                .matches_entry(fs, system, host_path(&next)?, true)
            {
                hits.push(result);
            }
        }
        pending.extend(subdirs.into_iter().rev());
    }
    Ok(hits)
}

fn starting_point(
    env: &dyn Env,
    system: GlobSystem,
    options: &GlobOptions,
    directory: Option<&[u8]>,
    pattern: &[u8],
) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let pattern = c_string_extent(pattern);
    let mut pattern = pattern.to_vec();
    let mut base = directory.map_or(&[][..], c_string_extent);
    if matches!(options.base, Some(super::GlobBase::Path(_))) {
        let ends = |b: &u8| system.separates(*b) || (system == GlobSystem::Windows && *b == b':');
        let split = base.iter().rposition(ends).map_or(0, |i| i + 1);
        let mut prefixed = Vec::new();
        for &byte in &base[split..] {
            if b"\\{}[]*?".contains(&byte) {
                prefixed.push(b'\\');
            }
            prefixed.push(byte);
        }
        prefixed.append(&mut pattern);
        pattern = prefixed;
        base = &base[..split];
    }
    if system == GlobSystem::Windows && directory.is_none() {
        let (volume, rest) = volume_of(env, &pattern);
        return (volume.clone(), volume, rest);
    }
    let absolute = directory.is_none() && pattern.first() == Some(&b'/');
    let base = if absolute { b"/" } else { base };
    let shown = if options.tails {
        Vec::new()
    } else {
        base.to_vec()
    };
    (base.to_vec(), shown, pattern)
}

fn next_component(
    path: Vec<u8>,
    mut shown: Vec<u8>,
    rest: &[u8],
    system: GlobSystem,
    version: TclVersion,
) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let leading = leading_separators(rest, system);
    shown.push(b'/');
    if version == TclVersion::V8_4 {
        shown.extend(rest[..leading].iter().copied().filter(|byte| *byte == b'/'));
    }
    (path, shown, rest[leading..].to_vec())
}

/// The volume a pattern on Windows starts with, and the pattern after it
/// (`TclGlob`): a drive with the separators that follow it, a share, or for
/// `/x` the drive of the working directory.
fn volume_of(env: &dyn Env, pattern: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let system = GlobSystem::Windows;
    if let [drive, b':', rest @ ..] = pattern {
        let mut volume = vec![*drive, b':'];
        let mut at = 0;
        while let Some(&byte) = rest.get(at) {
            let separator = match (byte, rest.get(at + 1)) {
                (b'\\', Some(b'\\' | b'/')) => b'/',
                (b'\\', Some(b':')) => b':',
                (b'/' | b':', _) => byte,
                _ => break,
            };
            at += if byte == b'\\' { 2 } else { 1 };
            volume.push(separator);
        }
        return (volume, rest[at..].to_vec());
    }
    let leading = leading_separators(pattern, system);
    let reading = PathReading::Windows9;
    match path_type(pattern, reading) {
        _ if leading == 0 => (Vec::new(), pattern.to_vec()),
        PathType::VolumeRelative => {
            let cwd = env.cwd().unwrap_or_default();
            let drive = cwd.as_bytes().get(..3).unwrap_or(b"/");
            (drive.to_vec(), pattern[leading..].to_vec())
        }
        PathType::Absolute => {
            let (root, len) = volume_root(pattern, reading).unwrap_or_default();
            (root, pattern[len..].to_vec())
        }
        PathType::Relative => (Vec::new(), pattern.to_vec()),
    }
}

fn leading_separators(rest: &[u8], system: GlobSystem) -> usize {
    let mut begin = 0;
    while begin < rest.len() {
        if rest[begin] == b'/' {
            begin += 1;
        } else if matches!(rest[begin..], [b'\\', next, ..] if system.separates(next)) {
            begin += 2;
        } else {
            break;
        }
    }
    begin
}

fn host_path(path: &[u8]) -> Result<&str, CmdError> {
    if path.is_empty() {
        return Ok(".");
    }
    std::str::from_utf8(path).map_err(|_| {
        tcl_syntax::value::ValueError::CommandProtocolUnavailable("host filesystem pathname bytes")
            .into()
    })
}

fn join(path: &[u8], name: &[u8], system: GlobSystem) -> Vec<u8> {
    if name.is_empty() {
        return path.to_vec();
    }
    let mut result = path.to_vec();
    if !matches!(result.last(), None | Some(b'/')) && !ends_volume(&result, system) {
        result.push(b'/');
    }
    result.extend_from_slice(name);
    result
}

/// Whether a name on Windows needs no separator before the next element: it
/// ends in one, or is a bare drive.
fn ends_volume(name: &[u8], system: GlobSystem) -> bool {
    ends_drive(name, system) || (system == GlobSystem::Windows && name.ends_with(b"\\"))
}

fn ends_drive(name: &[u8], system: GlobSystem) -> bool {
    system == GlobSystem::Windows && matches!(name, [_, b':'])
}

fn rooted(drive: &[u8], name: &[u8]) -> Vec<u8> {
    [drive, b"/", name].concat()
}
