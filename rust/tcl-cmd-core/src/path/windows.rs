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

//! Names as Tcl reads them on Windows (`ExtractWinRoot`, `SplitWinPath` and
//! the `TCL_PLATFORM_WINDOWS` branches of `tclFileName.c` and
//! `tclPathObj.c`, `tclWinFile.c`).
//!
//! `\` separates elements as `/` does and every result has `/`. A root is a
//! drive (`C:/`, or `C:` for that drive's working directory), a share
//! (`//host/share`), a device (`nul`, `com1:`) or `/` of the current drive.
//! From 8.5 the prefixes `//?/` and `//?/UNC/` are part of a root.

use std::borrow::Cow;

use tcl_dialect::TclVersion;
use tcl_platform::Filesystem;

use super::{PathType, ZIPFS_VOLUME};

const fn separates(byte: u8) -> bool {
    matches!(byte, b'/' | b'\\')
}

/// The position of the first separator in `name`, or its length.
fn element_end(name: &[u8]) -> usize {
    name.iter()
        .position(|&byte| separates(byte))
        .unwrap_or(name.len())
}

fn skip_separators(name: &[u8]) -> &[u8] {
    let start = name
        .iter()
        .position(|&byte| !separates(byte))
        .unwrap_or(name.len());
    &name[start..]
}

/// Whether `name` starts with a drive's letter and a `:`.
fn starts_with_drive(name: &[u8]) -> bool {
    matches!(name, [letter, b':', ..] if letter.is_ascii_alphabetic())
}

/// The length of the device `name` is, without the `:` that may end it
/// (`WinIsReserved`).
fn device(name: &[u8]) -> Option<usize> {
    let named = |wanted: &str| name.eq_ignore_ascii_case(wanted.as_bytes());
    if ["con", "prn", "nul", "aux"].into_iter().any(named) {
        return Some(3);
    }
    let port = name.strip_suffix(b":").unwrap_or(name);
    let numbered = port.len() == 4
        && matches!(port[3], b'1'..=b'9')
        && [b"com", b"lpt"]
            .into_iter()
            .any(|kind| port[..3].eq_ignore_ascii_case(kind));
    numbered.then_some(4)
}

/// What [`root`] finds.
pub(super) struct Root<'a> {
    /// The root in its final form; empty where the name has none.
    pub(super) text: Vec<u8>,
    /// The name after its root.
    pub(super) rest: &'a [u8],
    pub(super) kind: PathType,
}

/// `ExtractWinRoot`.
pub(super) fn root(name: &[u8], release: TclVersion) -> Root<'_> {
    let mut path = name;
    let mut prefix: &[u8] = b"";
    if release >= TclVersion::V8_5
        && let [a, b, b'?', c, rest @ ..] = name
        && separates(*a)
        && separates(*b)
        && separates(*c)
    {
        (path, prefix) = match rest {
            [b'U', b'N', b'C', d, share @ ..] if separates(*d) => (share, b"//?/UNC/".as_slice()),
            _ => (rest, b"//?/".as_slice()),
        };
    }
    let found = |parts: &[&[u8]], rest, kind| Root {
        text: [&[prefix], parts].concat().concat(),
        rest,
        kind,
    };
    match path {
        [a, b, rest @ ..] if separates(*a) && separates(*b) => {
            let host = skip_separators(rest);
            let end = element_end(host);
            // `//name` has no share, so its separators are superfluous.
            if end + 1 >= host.len() {
                return Root {
                    text: b"/".to_vec(),
                    rest,
                    kind: PathType::VolumeRelative,
                };
            }
            let share = skip_separators(&host[end..]);
            let (share, rest) = share.split_at(element_end(share));
            found(
                &[b"//", &host[..end], b"/", share],
                skip_separators(rest),
                PathType::Absolute,
            )
        }
        [a, rest @ ..] if separates(*a) => found(&[b"/"], rest, PathType::VolumeRelative),
        [_, b':', rest @ ..] => {
            if rest.first().is_some_and(|&byte| separates(byte)) {
                let rest = skip_separators(rest);
                return found(&[&path[..2], b"/"], rest, PathType::Absolute);
            }
            found(&[&path[..2]], rest, PathType::VolumeRelative)
        }
        _ if device(path).is_some() => found(&[path], b"", PathType::Absolute),
        _ => Root {
            text: Vec::new(),
            rest: path,
            kind: PathType::Relative,
        },
    }
}

/// `file split` (`SplitWinPath`): an element that a later `join` would take
/// for a root is written `./C:x`, and to 8.x `./~x`.
pub(super) fn split(name: &[u8], release: TclVersion) -> Vec<Cow<'_, [u8]>> {
    let root = root(name, release);
    let mut elements = Vec::new();
    let whole = root.rest.len() == name.len();
    if !whole {
        elements.push(Cow::Owned(root.text));
    }
    let mut leads = whole;
    for part in root.rest.split(|&byte| separates(byte)) {
        if !part.is_empty() {
            let home = release < TclVersion::V9_0 && part[0] == b'~';
            elements.push(if !leads && (home || starts_with_drive(part)) {
                Cow::Owned([b"./", part].concat())
            } else {
                Cow::Borrowed(part)
            });
        }
        leads = false;
    }
    elements
}

/// `TclpNativeJoinPath`: append the relative `part` to `out`.
pub(super) fn append(out: &mut Vec<u8>, part: &[u8], release: TclVersion) {
    let part = match part.strip_prefix(b"./") {
        Some(rest)
            if !out.is_empty()
                && (starts_with_drive(rest)
                    || (release < TclVersion::V9_0 && rest.first() == Some(&b'~'))) =>
        {
            rest
        }
        _ => part,
    };
    if part.is_empty() {
        return;
    }
    if !matches!(out.last(), None | Some(b'/' | b':')) {
        out.push(b'/');
    }
    let mut elements = part
        .split(|&byte| separates(byte))
        .filter(|element| !element.is_empty());
    if let Some(first) = elements.next() {
        out.extend_from_slice(first);
    }
    for element in elements {
        out.push(b'/');
        out.extend_from_slice(element);
    }
}

/// `name` with each `/` a `\`, as the system's own interfaces want it.
pub(super) fn native(name: &[u8]) -> Vec<u8> {
    name.iter()
        .map(|&byte| if byte == b'/' { b'\\' } else { byte })
        .collect()
}

/// `file extension`'s start: the last dot after the last separator or `:`.
pub(super) fn extension_start(name: &[u8]) -> Option<usize> {
    let dot = name.iter().rposition(|&byte| byte == b'.')?;
    (!name[dot..]
        .iter()
        .any(|&byte| separates(byte) || byte == b':'))
    .then_some(dot)
}

/// A name from a volume's working directory made absolute
/// (`TclWinVolumeRelativeNormalize`). Until 9.0 another drive than the
/// current one stands for its root, from 9.1 for its own working directory.
pub(super) fn from_volume(
    name: &[u8],
    cwd: &[u8],
    release: TclVersion,
    fs: Option<&dyn Filesystem>,
) -> Vec<u8> {
    if name[0] == b'/' {
        return [&cwd[..cwd.len().min(2)], name].concat();
    }
    let rest = name.get(2..).unwrap_or_default();
    let drive = name[0].to_ascii_uppercase();
    let own;
    let directory = if cwd.first() == Some(&drive) {
        cwd
    } else {
        own = (release >= TclVersion::V9_1 && drive.is_ascii_uppercase())
            .then(|| fs?.drive_directory(char::from(drive)))
            .flatten()
            .map(|directory| directory.replace('\\', "/").into_bytes());
        match &own {
            Some(own) => own,
            None => return [&name[..name.len().min(2)], b"/", rest].concat(),
        }
    };
    let separator: &[u8] = if directory.ends_with(b"/") || rest.is_empty() {
        b""
    } else {
        b"/"
    };
    [directory, separator, rest].concat()
}

/// `TclFSNormalizeAbsolutePath`, then `TclpObjNormalizePath`.
pub(super) fn normalize_absolute(
    path: &[u8],
    release: TclVersion,
    fs: Option<&dyn Filesystem>,
) -> Vec<u8> {
    let plain = if release < TclVersion::V8_5 {
        drop_dots_by_elements(path)
    } else {
        drop_dots_in_place(path, fs)
    };
    match fs {
        Some(fs) => on_disk(plain, release, fs),
        None => plain,
    }
}

/// 8.4's: split, drop each `.` and each `..` with the element before it,
/// unless that is the root, and join.
fn drop_dots_by_elements(path: &[u8]) -> Vec<u8> {
    let mut kept: Vec<Cow<'_, [u8]>> = Vec::new();
    for element in split(path, TclVersion::V8_4) {
        match element.as_ref() {
            b"." => {}
            b".." => {
                if kept.len() > 1 {
                    kept.pop();
                }
            }
            _ => kept.push(element),
        }
    }
    super::join(&kept, super::PathReading::Windows(TclVersion::V8_4))
}

/// The start of what [`drop_dots_in_place`] scans: after `//?/` and after the
/// host of a share, whose first two elements belong together.
fn scan_start(path: &[u8]) -> usize {
    let mut at = 0;
    if let [a, b, b'?', c, rest @ ..] = path
        && separates(*a)
        && separates(*b)
        && separates(*c)
    {
        at = 4;
        if let [u, n, c, d, ..] = rest
            && [*u, *n, *c].eq_ignore_ascii_case(b"unc")
            && separates(*d)
        {
            at = 8;
        }
    }
    if let [a, b, host @ ..] = &path[at..]
        && separates(*a)
        && separates(*b)
    {
        at += 2 + element_end(host);
        if at < path.len() {
            at += 1;
        }
    }
    at
}

/// The loop of `TclFSNormalizeAbsolutePath` from 8.5. `sep` walks from one
/// separator to the next; `out` is the result once it differs from `path`.
fn drop_dots_in_place(path: &[u8], fs: Option<&dyn Filesystem>) -> Vec<u8> {
    let at = |index: usize| path.get(index).copied();
    let ends_element = |index: usize| at(index).is_none_or(separates);
    let mut sep = scan_start(path);
    let mut first = true;
    let mut out: Option<Vec<u8>> = None;
    'scan: while sep < path.len() {
        let mut start = sep;
        if !first {
            sep += 1;
        }
        sep += element_end(&path[sep..]);
        if sep + 1 >= path.len() {
            if let Some(out) = out.as_mut() {
                out.extend_from_slice(&path[start..sep]);
            }
            break;
        }
        if at(sep + 1) == Some(b'.') {
            if let Some(out) = out.as_mut() {
                out.extend_from_slice(&path[start..sep]);
                start = sep;
            }
            loop {
                let up = at(sep + 2) == Some(b'.') && ends_element(sep + 3);
                if !up && !ends_element(sep + 2) {
                    break;
                }
                let out = out.get_or_insert_with(|| path[..sep].to_vec());
                if out.is_empty() {
                    out.push(path[sep]);
                }
                sep += if up { 3 } else { 2 };
                start = sep;
                if up && !first {
                    if let Some(target) = link_target(out, fs) {
                        *out = target;
                    }
                    let cut = out.iter().rposition(|&byte| separates(byte));
                    if let Some(cut) = cut {
                        out.truncate(cut.max(1));
                    }
                    if cut == Some(0) && sep < path.len() {
                        out.clear();
                    }
                }
                if at(sep + 1) != Some(b'.') || sep >= path.len() {
                    continue 'scan;
                }
            }
        }
        first = false;
        if let Some(out) = out.as_mut() {
            out.extend_from_slice(&path[start..sep]);
        }
    }
    let mut out = out.unwrap_or_else(|| path.to_vec());
    if matches!(out.as_slice(), [_, b':']) {
        out.push(b'/');
    }
    out
}

/// Where the link `name` leads, written with `/`.
fn link_target(name: &[u8], fs: Option<&dyn Filesystem>) -> Option<Vec<u8>> {
    let target = fs?.readlink(&String::from_utf8_lossy(name)).ok()?;
    let target = target.strip_prefix(r"\\?\").unwrap_or(&target);
    Some(target.replace('\\', "/").into_bytes())
}

/// `TclpObjNormalizePath`: the drive's letter in upper case, each element that
/// exists as the disk spells it, and a link that is not the last element
/// followed.
fn on_disk(mut path: Vec<u8>, release: TclVersion, fs: &dyn Filesystem) -> Vec<u8> {
    /// As many links as Windows follows in one name.
    const MOST_LINKS: usize = 63;
    if release >= TclVersion::V9_0 && super::canonical::is_virtual(&path) {
        return path;
    }
    let mut links = 0;
    'start: loop {
        let mut out = Vec::new();
        let mut known = 0;
        for end in 1..=path.len() {
            if end < path.len() && path[end] != b'/' {
                continue;
            }
            let prefix = String::from_utf8_lossy(&path[..end]).into_owned();
            let leads = known == 0;
            if let Some(len) = device(&path) {
                out = path[..len].to_ascii_uppercase();
            } else if !fs.exists(&prefix) && fs.symlink_metadata(&prefix).is_err() {
                break;
            } else if leads {
                out.extend_from_slice(&path[..end]);
                out[0].make_ascii_uppercase();
            } else {
                if end < path.len()
                    && links < MOST_LINKS
                    && let Some(mut target) = link_target(&path[..end], Some(fs))
                {
                    target.extend_from_slice(&path[end..]);
                    path = target;
                    links += 1;
                    continue 'start;
                }
                let element = &path[known + 1..end];
                out.push(b'/');
                match fs.name_on_disk(&prefix) {
                    Some(name) if !element.iter().all(|&byte| byte == b'.') => {
                        out.extend_from_slice(name.as_bytes());
                    }
                    _ => out.extend_from_slice(element),
                }
            }
            known = end;
        }
        if known == 0 {
            return path;
        }
        out.extend_from_slice(&path[known..]);
        return out;
    }
}

/// Whether zipfs, not Windows, reads `name`.
pub(super) fn is_zipfs(name: &[u8], release: TclVersion) -> bool {
    release >= TclVersion::V9_0 && name.starts_with(ZIPFS_VOLUME)
}
