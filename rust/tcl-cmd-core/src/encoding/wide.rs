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
//! The encodings whose code units are wider than a byte: `unicode` in every
//! release, and the UTF-16, UTF-32 and UCS-2 names of Tcl 9.

use tcl_dialect::TclVersion;

use super::{DecodeStep, is_surrogate};
use crate::channel::EncodingProfile;

/// What one encoding writes for a character outside the BMP, and its unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// Reads surrogate pairs and writes no character outside the BMP.
    Ucs2,
    Utf16,
    Utf32,
}

/// One wide encoding in one byte order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WideEncoding {
    name: &'static str,
    form: Form,
    big_endian: bool,
}

const NATIVE_BIG: bool = cfg!(target_endian = "big");

const fn wide(name: &'static str, form: Form, big_endian: bool) -> WideEncoding {
    WideEncoding {
        name,
        form,
        big_endian,
    }
}

const TCL9: [WideEncoding; 9] = [
    wide("ucs-2", Form::Ucs2, NATIVE_BIG),
    wide("ucs-2be", Form::Ucs2, true),
    wide("ucs-2le", Form::Ucs2, false),
    wide("utf-16", Form::Utf16, NATIVE_BIG),
    wide("utf-16be", Form::Utf16, true),
    wide("utf-16le", Form::Utf16, false),
    wide("utf-32", Form::Utf32, NATIVE_BIG),
    wide("utf-32be", Form::Utf32, true),
    wide("utf-32le", Form::Utf32, false),
];

impl WideEncoding {
    /// `unicode`: UTF-16 in the host's byte order.
    pub(super) const UNICODE: Self = wide("unicode", Form::Utf16, NATIVE_BIG);

    #[must_use]
    pub fn lookup(version: TclVersion, name: &str) -> Option<Self> {
        Self::all(version).find(|encoding| encoding.name == name)
    }

    /// The names `version` has besides `unicode`.
    pub fn names(version: TclVersion) -> impl Iterator<Item = &'static str> {
        Self::all(version).map(Self::name)
    }

    fn all(version: TclVersion) -> impl Iterator<Item = Self> {
        TCL9.into_iter()
            .filter(move |_| version >= TclVersion::V9_0)
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        self.name
    }

    const fn unit_len(self) -> usize {
        match self.form {
            Form::Ucs2 | Form::Utf16 => 2,
            Form::Utf32 => 4,
        }
    }

    fn unit(self, bytes: &[u8]) -> Option<u32> {
        let ordered = |bytes: [u8; 4]| {
            if self.big_endian {
                u32::from_be_bytes(bytes)
            } else {
                u32::from_le_bytes(bytes)
            }
        };
        if self.unit_len() == 4 {
            return bytes.first_chunk().copied().map(ordered);
        }
        let &[a, b] = bytes.first_chunk()?;
        Some(ordered(if self.big_endian {
            [0, 0, a, b]
        } else {
            [a, b, 0, 0]
        }))
    }

    /// Whether `bytes`, the text before a trailing odd byte, end in an
    /// unpaired high surrogate.
    pub(super) fn ends_in_high_surrogate(self, bytes: &[u8]) -> bool {
        self.unit_len() == 2
            && bytes
                .last_chunk::<2>()
                .and_then(|unit| self.unit(unit))
                .is_some_and(|unit| matches!(unit, 0xD800..=0xDBFF))
    }

    /// How many bytes the character starting with `start` can take.
    pub(super) fn sequence_limit(self, start: &[u8]) -> usize {
        match self.unit(start) {
            Some(0xD800..=0xDBFF) if self.unit_len() == 2 => 4,
            _ => self.unit_len(),
        }
    }

    pub(super) fn decode(
        self,
        rest: &[u8],
        version: TclVersion,
        profile: EncodingProfile,
    ) -> DecodeStep {
        const REPLACEMENT: u32 = char::REPLACEMENT_CHARACTER as u32;
        let strict = profile == EncodingProfile::Strict;
        // A truncated unit: 8.4/8.5 drop it, later releases read U+FFFD.
        let Some(point) = self.unit(rest) else {
            return match version {
                _ if strict => DecodeStep::Failed(0),
                TclVersion::V8_4 | TclVersion::V8_5 => DecodeStep::Skip(rest.len()),
                _ => DecodeStep::Char(REPLACEMENT, rest.len()),
            };
        };
        let len = self.unit_len();
        // 8.4/8.5 never pair surrogates.
        if len == 2
            && version >= TclVersion::V8_6
            && let (0xD800..=0xDBFF, Some(low @ 0xDC00..=0xDFFF)) = (point, self.unit(&rest[2..]))
        {
            let point = 0x1_0000 + ((point - 0xD800) << 10) + (low - 0xDC00);
            return DecodeStep::Char(point, 4);
        }
        if point > 0x10_FFFF || is_surrogate(point) {
            if strict {
                return DecodeStep::Failed(0);
            }
            if point > 0x10_FFFF || profile == EncodingProfile::Replace {
                return DecodeStep::Char(REPLACEMENT, len);
            }
        }
        DecodeStep::Char(point, len)
    }

    /// Append `point`; `false` is a `strict` failure.
    pub(super) fn encode(self, out: &mut Vec<u8>, point: u32, profile: EncodingProfile) -> bool {
        let too_wide = self.form == Form::Ucs2 && point > 0xFFFF;
        if profile == EncodingProfile::Strict && (too_wide || is_surrogate(point)) {
            return false;
        }
        let replaced = too_wide
            || (is_surrogate(point)
                && profile == EncodingProfile::Replace
                && self.form != Form::Ucs2);
        let point = if replaced {
            char::REPLACEMENT_CHARACTER.into()
        } else {
            point
        };
        match char::from_u32(point) {
            Some(ch) if self.form == Form::Utf16 && point > 0xFFFF => {
                for &unit in &*ch.encode_utf16(&mut [0; 2]) {
                    self.push_unit(out, unit.into());
                }
            }
            _ => self.push_unit(out, point),
        }
        true
    }

    fn push_unit(self, out: &mut Vec<u8>, unit: u32) {
        let len = self.unit_len();
        if self.big_endian {
            out.extend_from_slice(&unit.to_be_bytes()[4 - len..]);
        } else {
            out.extend_from_slice(&unit.to_le_bytes()[..len]);
        }
    }
}
