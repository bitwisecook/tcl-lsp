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

//! Finding one run of character units inside another, in time linear in both.

/// Where `needle` first starts in `haystack`, or last starts when `reverse`
/// (Knuth, Morris and Pratt). An empty needle is never found, as in C.
pub(super) fn find<T: PartialEq>(haystack: &[T], needle: &[T], reverse: bool) -> Option<usize> {
    let length = needle.len();
    if length == 0 || length > haystack.len() {
        return None;
    }
    if reverse {
        let end = haystack.len() - 1;
        scan(
            haystack.len(),
            length,
            |at| &haystack[end - at],
            |at| &needle[length - 1 - at],
        )
        .map(|start| haystack.len() - start - length)
    } else {
        scan(haystack.len(), length, |at| &haystack[at], |at| &needle[at])
    }
}

fn scan<'a, T: PartialEq + 'a>(
    total: usize,
    length: usize,
    unit: impl Fn(usize) -> &'a T,
    wanted: impl Fn(usize) -> &'a T,
) -> Option<usize> {
    // The borders are only needed once a prefix has matched.
    let mut start = 0;
    while unit(start) != wanted(0) {
        start += 1;
        if start + length > total {
            return None;
        }
    }
    let mut borders = vec![0; length];
    let mut border = 0;
    for at in 1..length {
        while border > 0 && wanted(at) != wanted(border) {
            border = borders[border - 1];
        }
        if wanted(at) == wanted(border) {
            border += 1;
        }
        borders[at] = border;
    }
    let mut matched = 0;
    for at in start..total {
        while matched > 0 && unit(at) != wanted(matched) {
            matched = borders[matched - 1];
        }
        if unit(at) == wanted(matched) {
            matched += 1;
        }
        if matched == length {
            return Some(at + 1 - length);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::find;

    #[test]
    fn finds_what_a_sliding_comparison_finds() {
        let words: Vec<Vec<u8>> = (0..4096_u32)
            .map(|bits| {
                (0..bits % 13)
                    .map(|at| b'a' + u8::from(bits >> at & 1 == 1))
                    .collect()
            })
            .collect();
        for haystack in words.iter().step_by(7) {
            for needle in words.iter().step_by(31).filter(|word| !word.is_empty()) {
                let mut windows = haystack.windows(needle.len());
                assert_eq!(
                    find(haystack, needle, false),
                    windows.clone().position(|window| window == needle)
                );
                assert_eq!(
                    find(haystack, needle, true),
                    windows.rposition(|window| window == needle)
                );
            }
        }
        assert_eq!(find(b"abc", b"", false), None);
    }
}
