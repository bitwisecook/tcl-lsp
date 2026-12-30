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
//! The roots and elements of a name on Windows (`ExtractWinRoot` and
//! `SplitWinPath`).

use std::borrow::Cow;

use super::canonical::{Entries, drop_dots_in_place, is_virtual};
use super::{PathReading, PathType, Root, is_guarded, join, path_type};

const fn separates(byte: u8) -> bool {
    matches!(byte, b'/' | b'\\')
}

fn run(name: &[u8], counts: impl Fn(u8) -> bool) -> usize {
    name.iter()
        .position(|&byte| !counts(byte))
        .unwrap_or(name.len())
}

/// The root of `name`, `None` where it has none: `/` or a drive with no
/// separator after it (`c:a`), both relative to a volume; `c:/`, `//host/share`
/// or a device name (`con`, `com1:`). Each may follow `//?/` or `//?/UNC/`,
/// and a name with neither after such a prefix is relative, the prefix gone.
pub(super) fn root(name: &[u8]) -> Option<Root<'_>> {
    let (prefix, start): (&[u8], usize) = match name {
        [a, b, b'?', c, b'U', b'N', b'C', d, ..]
            if [a, b, c, d].into_iter().all(|&byte| separates(byte)) =>
        {
            (b"//?/UNC/", 8)
        }
        [a, b, b'?', c, ..] if [a, b, c].into_iter().all(|&byte| separates(byte)) => (b"//?/", 4),
        _ => (b"", 0),
    };
    let rest = &name[start..];
    let (len, text, kind): (usize, Cow<'_, [u8]>, PathType) = match rest {
        [first, second, ..] if separates(*first) && separates(*second) => {
            return Some(share(name, start, prefix));
        }
        [first, ..] if separates(*first) => (1, Cow::Borrowed(b"/"), PathType::VolumeRelative),
        [_, b':', third, ..] if separates(*third) => (
            2 + run(&rest[2..], separates),
            Cow::Owned([&rest[..2], b"/"].concat()),
            PathType::Absolute,
        ),
        [_, b':', ..] => (2, Cow::Borrowed(&rest[..2]), PathType::VolumeRelative),
        _ => match device(rest) {
            0 if start == 0 => return None,
            0 => (0, Cow::Borrowed(b""), PathType::Relative),
            len => (len, Cow::Borrowed(&rest[..len]), PathType::Absolute),
        },
    };
    let text = if prefix.is_empty() || kind == PathType::Relative {
        text
    } else {
        Cow::Owned([prefix, &text].concat())
    };
    Some(Root {
        len: start + len,
        text,
        kind,
        zipfs: false,
    })
}

/// The root of a name with two separators at `start`: the host and share after
/// them, or `/` where the host is the last element.
fn share<'a>(name: &'a [u8], start: usize, prefix: &[u8]) -> Root<'a> {
    let rest = &name[start..];
    let host = run(rest, separates);
    let host_end = host + run(&rest[host..], |byte| !separates(byte));
    if host_end + 1 >= rest.len() {
        return Root {
            len: start + 2,
            text: Cow::Borrowed(b"/"),
            kind: PathType::VolumeRelative,
            zipfs: false,
        };
    }
    let share = host_end + run(&rest[host_end..], separates);
    let share_end = share + run(&rest[share..], |byte| !separates(byte));
    let end = share_end + run(&rest[share_end..], separates);
    let text = [
        prefix,
        b"//",
        &rest[host..host_end],
        b"/",
        &rest[share..share_end],
    ]
    .concat();
    Root {
        len: start + end,
        text: Cow::Owned(text),
        kind: PathType::Absolute,
        zipfs: false,
    }
}

/// The length of the device `name` is, 0 where it is none.
fn device(name: &[u8]) -> usize {
    let (stem, numbered) = match name {
        [stem @ .., b'1'..=b'9', b':'] | [stem @ .., b'1'..=b'9'] => (stem, true),
        _ => (name, false),
    };
    let known: &[&[u8]] = if numbered {
        &[b"com", b"lpt"]
    } else {
        &[b"con", b"prn", b"nul", b"aux"]
    };
    if known.iter().any(|known| stem.eq_ignore_ascii_case(known)) {
        name.len()
    } else {
        0
    }
}

/// The length of the device name `file normalize` writes in capitals, without
/// a `:` (`WinIsReserved`).
pub(super) fn reserved(name: &[u8]) -> Option<usize> {
    match device(name) {
        0 => None,
        len => Some(len.min(if name.len() > 3 { 4 } else { 3 })),
    }
}

/// `file split name`: the root, then each element, one that starts with a
/// drive written `./c:x`.
pub(super) fn split(name: &[u8], reading: PathReading) -> Vec<Cow<'_, [u8]>> {
    let mut elements = Vec::new();
    let mut rest = name;
    if let Some(root) = root(name) {
        rest = &name[root.len..];
        elements.push(root.text);
    }
    let parts = rest
        .split(|&byte| separates(byte))
        .enumerate()
        .filter(|(_, part)| !part.is_empty());
    for (index, part) in parts {
        let leads = index == 0 && rest.len() == name.len();
        elements.push(if !leads && is_guarded(part, reading) {
            Cow::Owned([b"./", part].concat())
        } else {
            Cow::Borrowed(part)
        });
    }
    elements
}

/// Where the scan for `.` and `..` starts in an absolute `path`: at a share's
/// name, since no `..` leaves a host, and past `//?/` or `//?/UNC/`.
pub(super) fn network_start(path: &[u8]) -> usize {
    let extended = |path: &[u8]| matches!(path, [a, b, b'?', c, ..] if [a, b, c].into_iter().all(|&byte| separates(byte)));
    let mut start = 0;
    if extended(path) {
        start = 4;
        if let [unc @ .., last] = &path[start..path.len().min(start + 4)]
            && unc.eq_ignore_ascii_case(b"unc")
            && separates(*last)
        {
            start += 4;
        }
    }
    match &path[start..] {
        [_, b':', third, ..] if separates(*third) => start,
        [first, second, host @ ..] if separates(*first) && separates(*second) => {
            let end = start + 2 + run(host, |byte| !separates(byte));
            (end + 1).min(path.len())
        }
        _ => start,
    }
}

/// `file normalize` of a translated name: made absolute against `cwd` or the
/// root of its volume, `.` and `..` dropped, and what exists of it written as
/// the filesystem spells it, links before the last element followed.
pub(super) fn normalize(
    translated: &[u8],
    cwd: &[u8],
    reading: PathReading,
    entries: &dyn Entries,
) -> Vec<u8> {
    if translated.is_empty() {
        return Vec::new();
    }
    let absolute = match path_type(translated, reading) {
        PathType::Absolute => translated.to_vec(),
        PathType::Relative => join(&[cwd, translated], reading),
        PathType::VolumeRelative => on_volume(translated, cwd),
    };
    let collapsed = drop_dots_in_place(&absolute, reading, entries);
    if is_virtual(&collapsed) {
        return collapsed;
    }
    stored_path(collapsed, entries)
}

/// `/a` on the drive of `cwd`, and `c:a` in `cwd` where that is on the drive,
/// else in the drive's root (`TclWinVolumeRelativeNormalize`, which asks for
/// the directory last used on the drive).
fn on_volume(name: &[u8], cwd: &[u8]) -> Vec<u8> {
    let (&[drive, ..], [_, _, rest @ ..]) = (name, name) else {
        return [&cwd[..cwd.len().min(2)], name].concat();
    };
    if drive == b'/' {
        return [&cwd[..cwd.len().min(2)], name].concat();
    }
    let drive = drive.to_ascii_uppercase();
    let mut absolute = if cwd.first() == Some(&drive) {
        cwd.to_vec()
    } else {
        vec![drive, b':', b'/']
    };
    if !rest.is_empty() && absolute.last() != Some(&b'/') {
        absolute.push(b'/');
    }
    absolute.extend_from_slice(rest);
    absolute
}

/// `TclpObjNormalizePath`: each leading part that exists, spelt as its
/// directory does, a drive or device in capitals.
fn stored_path(mut path: Vec<u8>, entries: &dyn Entries) -> Vec<u8> {
    const LINKS: usize = 64;

    if let Some(len) = reserved(&path) {
        path.truncate(len);
        path.make_ascii_uppercase();
        return path;
    }
    let mut links = 0;
    'restart: loop {
        let mut out = Vec::with_capacity(path.len());
        let mut valid = 0;
        for end in 1..=path.len() {
            if path.get(end).is_some_and(|byte| *byte != b'/') {
                continue;
            }
            let part = &path[..end];
            if !entries.exists(part) {
                break;
            }
            if valid == 0 {
                out.extend_from_slice(part);
                out[0].make_ascii_uppercase();
            } else {
                if end < path.len()
                    && links < LINKS
                    && let Some(target) = entries.link(part)
                {
                    links += 1;
                    path.splice(..end, target);
                    continue 'restart;
                }
                let given = &path[valid..end];
                match entries.stored_name(part) {
                    Some(stored) if given.len() > 1 => {
                        out.push(b'/');
                        out.extend_from_slice(&stored);
                    }
                    _ => out.extend_from_slice(given),
                }
            }
            valid = end;
        }
        out.extend_from_slice(&path[valid..]);
        return out;
    }
}
