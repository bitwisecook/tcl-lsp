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

//! `encoding convertfrom` / `encoding convertto`: the argument grammar, the
//! string-to-bytes view of the data word, and the conversions themselves for
//! C Tcl's catalogue: those the native runtimes implement themselves (`utf-8`,
//! `ascii`, `iso8859-1`, `cesu-8` and the [`wide`] forms), the [`table`]s of
//! one byte and of two ([`multibyte`]), and the [`escape`]-driven ones.
//!
//! Each release reads malformed input its own way. Tcl 8.4/8.5 cap a UTF-8
//! character at three bytes and accept overlong forms; 8.6 rejects overlongs
//! other than `C0 80` and assembles four-byte sequences; both map a byte they
//! cannot decode to the character of the same value. Tcl 9 adds conversion
//! profiles: `strict` (the default) fails at the first bad sequence, `tcl8`
//! maps a stray byte through cp1252, and `replace` substitutes U+FFFD.
//!
//! Runtime conversions preserve isolated Tcl 8.6 surrogates as Tcl value text.

use std::cell::RefCell;

use tcl_dialect::{ByteStringEncoding, TclVersion};
use tcl_platform::{Host, SystemEncoding};
use tcl_syntax::text::TclText;
use tcl_syntax::value::ValueOps;

use crate::CmdError;
use crate::channel::{EncodingProfile, resolve_profile};
use crate::prefix::OptionTable;

pub mod declared;
pub mod escape;
pub mod multibyte;
pub mod table;
mod table_index;
pub mod wide;

pub use escape::EscapeEncoding;
use escape::EscapeStep;
pub use multibyte::MultiByteEncoding;
pub use table::TableEncoding;
pub use wide::WideEncoding;

/// An encoding a conversion names: one the runtimes implement directly, or a
/// table from C Tcl's catalogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    System(SystemEncoding),
    /// Tcl 8's `identity`: a string's internal bytes.
    Identity,
    /// Tcl 9's `cesu-8`: UTF-8 whose supplementary characters are surrogate
    /// pairs of three bytes each.
    Cesu8,
    Wide(WideEncoding),
    Table(TableEncoding),
    MultiByte(MultiByteEncoding),
    Escape(EscapeEncoding),
}

impl From<SystemEncoding> for Encoding {
    fn from(encoding: SystemEncoding) -> Self {
        Self::System(encoding)
    }
}

const IDENTITY: &str = "identity";
const CESU8: &str = "cesu-8";

impl Encoding {
    pub(crate) const UTF8: Self = Self::System(SystemEncoding::Utf8);
    pub(crate) const UNICODE: Self = Self::System(SystemEncoding::Unicode);
    pub(crate) const ISO8859_1: Self = Self::System(SystemEncoding::Iso88591);

    /// Whether every ASCII byte stands for itself.
    #[must_use]
    pub fn keeps_ascii(self) -> bool {
        match self {
            Self::System(encoding) => encoding != SystemEncoding::Unicode,
            Self::Identity | Self::Cesu8 => true,
            Self::Wide(_) | Self::Escape(_) => false,
            Self::Table(table) => table.table().keeps_ascii(),
            Self::MultiByte(encoding) => encoding.table().keeps_ascii(),
        }
    }

    /// The byte that reads as U+001A, Tcl's text-mode EOF character, wherever
    /// it stands; `None` where a byte alone does not tell.
    pub(crate) fn eof_byte(self) -> Option<u8> {
        match self {
            Self::Table(table) => table.table().eof_byte(),
            _ => self.keeps_ascii().then_some(0x1A),
        }
    }

    /// The wide form of the encoding, if its units are wider than a byte.
    pub(crate) const fn wide(self) -> Option<WideEncoding> {
        match self {
            Self::System(SystemEncoding::Unicode) => Some(WideEncoding::UNICODE),
            Self::Wide(encoding) => Some(encoding),
            _ => None,
        }
    }

    /// Whether a supplementary character converts as one character instead of
    /// as the units the release addresses.
    pub(crate) fn takes_whole_characters(self) -> bool {
        matches!(self, Self::UTF8 | Self::UNICODE)
    }

    /// Canonical Tcl encoding name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::System(encoding) => encoding.as_str(),
            Self::Identity => IDENTITY,
            Self::Cesu8 => CESU8,
            Self::Wide(encoding) => encoding.name(),
            Self::Table(table) => table.name(),
            Self::MultiByte(encoding) => encoding.name(),
            Self::Escape(encoding) => encoding.name(),
        }
    }
}

/// `encoding profiles`.
pub const PROFILES: &str = "replace strict tcl8";

/// `encoding names`: the encodings `version` converts.
#[must_use]
pub fn names(version: TclVersion) -> String {
    let built_in = [
        SystemEncoding::Utf8,
        SystemEncoding::Unicode,
        SystemEncoding::Ascii,
        SystemEncoding::Iso88591,
    ];
    tcl_syntax::list::join_list(
        built_in
            .iter()
            .map(|encoding| encoding.as_str())
            .chain([if version < TclVersion::V9_0 {
                IDENTITY
            } else {
                CESU8
            }])
            .chain(WideEncoding::names(version))
            .chain(TableEncoding::names(version))
            .chain(MultiByteEncoding::names(version))
            .chain(EscapeEncoding::names()),
    )
}

/// Which way an `encoding convert*` call converts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// `convertfrom`: external bytes to a Tcl string.
    From,
    /// `convertto`: a Tcl string to external bytes.
    To,
}

impl Direction {
    const fn subcommand(self) -> &'static str {
        match self {
            Self::From => "convertfrom",
            Self::To => "convertto",
        }
    }
}

/// A parsed `encoding convertfrom|convertto` argument list. Word positions
/// index the slice handed to [`parse_convert_args`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConvertArgs {
    /// The named encoding, or `None` for the interpreter's system encoding.
    pub encoding: Option<Encoding>,
    pub profile: EncodingProfile,
    /// The `-failindex` variable-name word.
    pub fail_var: Option<usize>,
    /// The data word.
    pub data: usize,
}

const OPTIONS: &[&str] = &["-profile", "-failindex"];

/// The option names `encoding convertfrom` / `convertto` accept under
/// `version`: none before 9.0.
#[must_use]
pub fn convert_option_names(version: TclVersion) -> &'static [&'static str] {
    if version < TclVersion::V9_0 {
        &[]
    } else {
        OPTIONS
    }
}

thread_local! {
    /// C's `encodingSearchPath`, which every interpreter of a process shares.
    static SEARCH_PATH: RefCell<TclText> = RefCell::new(TclText::from(""));
}

/// `encoding dirs ?dirList?`. No encoding is read from a file here, so the
/// list is only kept.
///
/// # Errors
/// `dirs` is not a list.
pub fn directories<O: ValueOps>(
    ops: &mut O,
    dirs: Option<&O::Value>,
    version: TclVersion,
) -> Result<O::Value, CmdError> {
    let Some(dirs) = dirs else {
        return Ok(ops.new_text(SEARCH_PATH.with_borrow(TclText::clone)));
    };
    let text = ops.as_text(dirs);
    if ops.list_elements(dirs).is_err() {
        let message = format!("expected directory list but got \"{}\"", text.to_unicode());
        return Err(if version >= TclVersion::V8_6 {
            CmdError::with_error_code(message, "TCL OPERATION ENCODING BADPATH")
        } else {
            CmdError::new(message)
        });
    }
    SEARCH_PATH.set(text);
    Ok(dirs.clone())
}

/// Parse the words after `encoding convertfrom` / `encoding convertto`.
///
/// Tcl 8 takes `?encoding? data`. Tcl 9 takes `data` alone or
/// `?-profile profile? ?-failindex var? encoding data`, with the `strict`
/// profile by default (`EncodingConvertParseOptions`).
///
/// # Errors
/// An arity error, an unknown option or profile, or an unknown encoding.
pub fn parse_convert_args(
    version: TclVersion,
    direction: Direction,
    words: &[&str],
) -> Result<ConvertArgs, CmdError> {
    let sub = direction.subcommand();
    if version < TclVersion::V9_0 {
        return match words {
            [_] => Ok(ConvertArgs {
                encoding: None,
                profile: EncodingProfile::Tcl8,
                fail_var: None,
                data: 0,
            }),
            [name, _] => Ok(ConvertArgs {
                encoding: Some(resolve_encoding(version, name)?),
                profile: EncodingProfile::Tcl8,
                fail_var: None,
                data: 1,
            }),
            _ => Err(CmdError::wrong_args(&format!(
                "encoding {sub} ?encoding? data"
            ))),
        };
    }
    let arity = || {
        CmdError::new(format!(
            "wrong # args: should be \"encoding {sub} ?-profile profile? ?-failindex var? encoding data\" or \"encoding {sub} data\""
        ))
    };
    let mut parsed = ConvertArgs {
        encoding: None,
        profile: EncodingProfile::Strict,
        fail_var: None,
        data: 0,
    };
    match words.len() {
        0 => return Err(arity()),
        1 => return Ok(parsed),
        _ => {}
    }
    let encoding_at = words.len() - 2;
    let table = OptionTable::abbreviating("option", OPTIONS);
    let mut at = 0;
    while at < encoding_at {
        let option = table.index_of_str(words[at])?;
        at += 1;
        if at == encoding_at {
            return Err(arity());
        }
        if option == 0 {
            parsed.profile = resolve_profile(words[at])?;
        } else {
            parsed.fail_var = Some(at);
        }
        at += 1;
    }
    parsed.encoding = Some(resolve_encoding(version, words[encoding_at])?);
    parsed.data = encoding_at + 1;
    Ok(parsed)
}

/// Resolve an exact encoding name the conversions implement in `version`.
///
/// # Errors
/// Any other name, with Tcl's `TCL LOOKUP ENCODING` identity.
pub fn resolve_encoding(version: TclVersion, name: &str) -> Result<Encoding, CmdError> {
    match name {
        "utf-8" => Ok(SystemEncoding::Utf8.into()),
        "iso8859-1" => Ok(SystemEncoding::Iso88591.into()),
        "ascii" => Ok(SystemEncoding::Ascii.into()),
        "unicode" => Ok(SystemEncoding::Unicode.into()),
        IDENTITY if version < TclVersion::V9_0 => Ok(Encoding::Identity),
        CESU8 if version >= TclVersion::V9_0 => Ok(Encoding::Cesu8),
        _ => TableEncoding::lookup(version, name)
            .map(Encoding::Table)
            .or_else(|| WideEncoding::lookup(version, name).map(Encoding::Wide))
            .or_else(|| MultiByteEncoding::lookup(version, name).map(Encoding::MultiByte))
            .or_else(|| EscapeEncoding::lookup(version, name).map(Encoding::Escape))
            .ok_or_else(|| {
                CmdError::with_error_code(
                    format!("unknown encoding \"{name}\""),
                    tcl_syntax::list::join_list(["TCL", "LOOKUP", "ENCODING", name]),
                )
            }),
    }
}

/// The system encoding an interpreter of `version` starts with: before 9.0
/// the code page on Windows, and otherwise that of the host.
#[must_use]
pub fn initial_system_encoding(version: TclVersion, host: &dyn Host) -> Encoding {
    if version < TclVersion::V9_0 {
        user_encoding(version, host)
    } else {
        host.system_encoding().into()
    }
}

/// `encoding user`: what other programs of the user write.
#[must_use]
pub fn user_encoding(version: TclVersion, host: &dyn Host) -> Encoding {
    const UTF8_CODE_PAGE: u32 = 65001;
    host.code_page()
        .filter(|&page| page != UTF8_CODE_PAGE)
        .and_then(|page| resolve_encoding(version, &format!("cp{page}")).ok())
        .unwrap_or_else(|| host.system_encoding().into())
}

/// A character outside the byte domain of a Tcl 9 string read as bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteConversionError {
    /// Byte offset in the UTF-8 text where conversion fails.
    pub byte_offset: usize,
    pub code_point: u32,
}

impl From<ByteConversionError> for CmdError {
    fn from(error: ByteConversionError) -> Self {
        Self::with_error_code(
            format!(
                "expected code point values below 0xff but value at byte offset {} was 0x{:x}",
                error.byte_offset, error.code_point
            ),
            "TCL VALUE BYTES",
        )
    }
}

/// The bytes a Tcl string stands for when a command reads it as binary data
/// (`Tcl_GetBytesFromObj`): each character's value, which Tcl 8 truncates to
/// its low byte and Tcl 9 rejects above U+00FF.
///
/// # Errors
/// Under [`ByteStringEncoding::CheckedLatin1`], the first character above
/// U+00FF.
pub fn text_bytes(text: &str, policy: ByteStringEncoding) -> Result<Vec<u8>, ByteConversionError> {
    let mut out = Vec::with_capacity(text.len());
    for (byte_offset, ch) in text.char_indices() {
        let code_point = u32::from(ch);
        if let Ok(byte) = u8::try_from(code_point) {
            out.push(byte);
            continue;
        }
        match policy {
            ByteStringEncoding::LegacyTruncate => out.push(code_point.to_le_bytes()[0]),
            ByteStringEncoding::CheckedLatin1 => {
                return Err(ByteConversionError {
                    byte_offset,
                    code_point,
                });
            }
        }
    }
    Ok(out)
}

/// A conversion's result: everything converted before the first failure, and
/// that failure, which only the Tcl 9 `strict` profile reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Converted<T> {
    pub value: T,
    pub failure: Option<ConversionFailure>,
}

/// Where a `strict` conversion stopped and the error Tcl raises for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionFailure {
    /// The byte offset `-failindex` reports: into the external bytes for
    /// `convertfrom`, into Tcl's internal UTF-8 for `convertto`.
    pub index: usize,
    pub error: CmdError,
}

impl ConversionFailure {
    fn byte(bytes: &[u8], index: usize) -> Self {
        // Past the end C reports its terminator.
        let byte = bytes.get(index).copied().unwrap_or(0);
        Self {
            index,
            error: CmdError::with_error_code(
                format!("unexpected byte sequence starting at index {index}: '\\x{byte:02X}'"),
                format!("TCL ENCODING ILLEGALSEQUENCE {index}"),
            ),
        }
    }

    /// The message counts characters; the error code and `-failindex`
    /// count the bytes before `ch` in Tcl's internal UTF-8, where NUL takes
    /// two (`C0 80`).
    fn character(index: usize, char_index: usize, point: u32) -> Self {
        Self {
            index,
            error: CmdError::with_error_code(
                format!("unexpected character at index {char_index}: 'U+{point:06X}'"),
                format!("TCL ENCODING ILLEGALSEQUENCE {index}"),
            ),
        }
    }
}

/// Tcl 9's cp1252 reading of `0x80..=0x9F` for a stray byte under `tcl8`
/// (`Tcl_UtfToUniChar`); the five bytes cp1252 leaves undefined keep their
/// own value.
const CP1252_C1: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
];

/// The character a byte that decodes as nothing becomes under `profile`, or
/// `None` when `profile` is `strict`.
fn stray_byte(version: TclVersion, profile: EncodingProfile, byte: u8) -> Option<char> {
    match profile {
        EncodingProfile::Strict => None,
        EncodingProfile::Replace => Some(char::REPLACEMENT_CHARACTER),
        EncodingProfile::Tcl8 if version >= TclVersion::V9_0 && (0x80..0xA0).contains(&byte) => {
            char::from_u32(u32::from(CP1252_C1[usize::from(byte - 0x80)]))
        }
        EncodingProfile::Tcl8 => Some(char::from(byte)),
    }
}

/// Decode `bytes` from `encoding` as `version` does under `profile`.
#[must_use]
pub fn convert_from(
    bytes: &[u8],
    encoding: impl Into<Encoding>,
    version: TclVersion,
    profile: EncodingProfile,
) -> Converted<String> {
    let Converted { value, failure } = convert_text_from(bytes, encoding, version, profile);
    Converted {
        value: value.to_unicode().to_string(),
        failure,
    }
}

/// Decode external bytes into lossless Tcl value text.
#[must_use]
pub fn convert_text_from(
    bytes: &[u8],
    encoding: impl Into<Encoding>,
    version: TclVersion,
    profile: EncodingProfile,
) -> Converted<TclText> {
    let encoding = encoding.into();
    let mut value = Vec::with_capacity(bytes.len());
    let mut at = 0;
    let mut state = 0;
    let mut failed = false;
    while at < bytes.len() {
        let rest = &bytes[at..];
        // Tcl 9 fails at a trailing odd byte under every profile when an
        // unpaired high surrogate precedes it (`Utf16ToUtfProc` keeps its
        // truncation result).
        if version >= TclVersion::V9_0
            && rest.len() == 1
            && let Some(wide) = encoding.wide()
            && wide.ends_in_high_surrogate(&bytes[..at])
        {
            failed = true;
            break;
        }
        match decode_step(rest, encoding, version, profile, &mut state) {
            DecodeStep::Char(point, len) => {
                tcl_syntax::text::push_codepoint(&mut value, point);
                at += len;
            }
            DecodeStep::Skip(len) => at += len,
            DecodeStep::Failed(after) => {
                at += after;
                failed = true;
                break;
            }
        }
    }
    Converted {
        value: TclText::from_bytes(value),
        failure: failed.then(|| ConversionFailure::byte(bytes, at)),
    }
}

/// One character of external text.
pub(crate) enum DecodeStep {
    /// A code point and the bytes it came from.
    Char(u32, usize),
    /// Bytes the release drops.
    Skip(usize),
    /// A `strict` failure this many bytes on.
    Failed(usize),
}

/// Decode the character at the start of `rest`, which is not empty. `state`
/// is the table an escape-driven text has selected, 0 at its start.
pub(crate) fn decode_step(
    rest: &[u8],
    encoding: Encoding,
    version: TclVersion,
    profile: EncodingProfile,
    state: &mut u8,
) -> DecodeStep {
    let byte = rest[0];
    let one = |point: Option<u32>| {
        point.map_or(DecodeStep::Failed(0), |point| DecodeStep::Char(point, 1))
    };
    let stray = || stray_byte(version, profile, byte).map(u32::from);
    match encoding {
        // `TableToUtfProc`: a byte the table leaves undefined reads as a
        // stray byte does.
        Encoding::Table(table) => one(table.table().decode(byte).or_else(stray)),
        Encoding::Identity => match utf8_step(version, rest) {
            Utf8Step::Char(point, len) => DecodeStep::Char(point, len),
            Utf8Step::Stray => one(Some(u32::from(byte))),
        },
        Encoding::System(SystemEncoding::Iso88591) => one(Some(u32::from(byte))),
        Encoding::System(SystemEncoding::Ascii) => {
            if byte.is_ascii() || version < TclVersion::V9_0 {
                one(Some(u32::from(byte)))
            } else {
                one(stray())
            }
        }
        Encoding::System(SystemEncoding::Utf8) => utf8_decode(rest, version, profile),
        Encoding::System(SystemEncoding::Unicode) => {
            WideEncoding::UNICODE.decode(rest, version, profile)
        }
        Encoding::Wide(encoding) => encoding.decode(rest, version, profile),
        Encoding::Cesu8 => cesu8_decode(rest, version, profile),
        Encoding::MultiByte(encoding) => {
            let table = encoding.table();
            let (point, len) = if !table.is_lead(byte) {
                (table.decode(0, byte), 1)
            } else if let Some(&trail) = rest.get(1) {
                (table.decode(byte, trail), 2)
            } else {
                // A lead byte alone: 8.4/8.5 drop it, and `tcl8` later reads
                // it as itself, not through cp1252.
                return match version {
                    TclVersion::V8_4 | TclVersion::V8_5 => DecodeStep::Skip(1),
                    _ if profile == EncodingProfile::Tcl8 => DecodeStep::Char(byte.into(), 1),
                    _ => one(stray()),
                };
            };
            if point == 0 && byte != 0 {
                stray().map_or(DecodeStep::Failed(len - 1), |point| {
                    DecodeStep::Char(point, 1)
                })
            } else {
                DecodeStep::Char(point.into(), len)
            }
        }
        Encoding::Escape(encoding) => {
            let replacement = u32::from(char::REPLACEMENT_CHARACTER);
            let bad = |len: usize| match profile {
                _ if version < TclVersion::V9_0 => DecodeStep::Skip(len),
                EncodingProfile::Strict => DecodeStep::Failed(0),
                _ => DecodeStep::Char(replacement, len),
            };
            match encoding.table().decode(rest, state) {
                EscapeStep::Char(point, len) => DecodeStep::Char(point, len),
                EscapeStep::Sequence(len) => DecodeStep::Skip(len),
                EscapeStep::Unknown(longest) => bad(longest.min(rest.len())),
                EscapeStep::Truncated => bad(rest.len()),
            }
        }
    }
}

/// The most bytes [`sequence_limit`] answers.
pub(crate) const LONGEST_SEQUENCE: usize = 8;

/// How many bytes the character that starts with `start` can take, as far as
/// `start` tells.
pub(crate) fn sequence_limit(
    encoding: Encoding,
    version: TclVersion,
    start: &[u8],
    state: u8,
) -> usize {
    if let Some(wide) = encoding.wide() {
        return wide.sequence_limit(start);
    }
    let Some(&lead) = start.first() else {
        return 1;
    };
    match encoding {
        Encoding::Cesu8 if matches!(start, [0xED, 0xA0..=0xAF, 0x80..=0xBF, ..]) => 6,
        Encoding::UTF8 | Encoding::Identity | Encoding::Cesu8 => utf8_length(version, lead),
        Encoding::MultiByte(encoding) => 1 + usize::from(encoding.table().is_lead(lead)),
        Encoding::Escape(encoding) => encoding.table().sequence_limit(lead, state),
        _ => 1,
    }
}

/// One step of a release's UTF-8 reader.
enum Utf8Step {
    /// A code point (possibly a surrogate) and its length in bytes.
    Char(u32, usize),
    /// The lead byte decodes as nothing and stands alone.
    Stray,
}

fn is_continuation(rest: &[u8], at: usize) -> bool {
    rest.get(at).is_some_and(|&byte| byte & 0xC0 == 0x80)
}

fn assemble(rest: &[u8], len: usize, lead_bits: u8) -> u32 {
    rest[1..len]
        .iter()
        .fold(u32::from(rest[0] & lead_bits), |ch, &byte| {
            (ch << 6) | u32::from(byte & 0x3F)
        })
}

/// The length a lead byte announces, or 1 for a byte that leads nothing.
fn utf8_length(version: TclVersion, lead: u8) -> usize {
    let legacy = version < TclVersion::V8_6;
    match lead {
        0xC0 | 0xC2..=0xDF => 2,
        0xC1 if legacy => 2,
        0xE0..=0xEF => 3,
        // 8.4/8.5 hold at most three bytes per character.
        0xF0..=0xF4 if !legacy => 4,
        _ => 1,
    }
}

/// `Tcl_UtfToUniChar` for the release, at the start of `rest`.
fn utf8_step(version: TclVersion, rest: &[u8]) -> Utf8Step {
    let lead = rest[0];
    if lead < 0x80 {
        return Utf8Step::Char(u32::from(lead), 1);
    }
    let len = utf8_length(version, lead);
    let accept: fn(u32) -> bool = match len {
        1 => return Utf8Step::Stray,
        _ if version < TclVersion::V8_6 => |_| true,
        // `C0 80` is Tcl's internal NUL; every other overlong is rejected.
        2 => |ch| ch == 0 || ch >= 0x80,
        3 => |ch| ch > 0x7FF,
        _ => |ch| (0x1_0000..=0x10_FFFF).contains(&ch),
    };
    if !(1..len).all(|at| is_continuation(rest, at)) {
        return Utf8Step::Stray;
    }
    let ch = assemble(rest, len, 0x7F >> len);
    if accept(ch) {
        Utf8Step::Char(ch, len)
    } else {
        Utf8Step::Stray
    }
}

const fn is_surrogate(ch: u32) -> bool {
    matches!(ch, 0xD800..=0xDFFF)
}

/// What a byte sequence no character has reads as: U+FFFD, or a failure.
fn replaced(profile: EncodingProfile, len: usize) -> DecodeStep {
    if profile == EncodingProfile::Strict {
        DecodeStep::Failed(0)
    } else {
        DecodeStep::Char(char::REPLACEMENT_CHARACTER.into(), len)
    }
}

fn utf8_decode(rest: &[u8], version: TclVersion, profile: EncodingProfile) -> DecodeStep {
    let step = utf8_step(version, rest);
    match step {
        // Only `tcl8` reads a surrogate, or `C0 80` as NUL, from Tcl 9 on.
        Utf8Step::Char(ch, len)
            if version >= TclVersion::V9_0
                && profile != EncodingProfile::Tcl8
                && (is_surrogate(ch) || (ch, len) == (0, 2)) =>
        {
            replaced(profile, len)
        }
        Utf8Step::Char(ch, len) => DecodeStep::Char(ch, len),
        Utf8Step::Stray => stray_byte(version, profile, rest[0])
            .map_or(DecodeStep::Failed(0), |ch| {
                DecodeStep::Char(u32::from(ch), 1)
            }),
    }
}

fn cesu8_decode(rest: &[u8], version: TclVersion, profile: EncodingProfile) -> DecodeStep {
    let tcl8 = profile == EncodingProfile::Tcl8;
    match utf8_step(version, rest) {
        Utf8Step::Char(high @ 0xD800..=0xDBFF, len) => {
            if rest.len() > len
                && let Utf8Step::Char(low @ 0xDC00..=0xDFFF, _) = utf8_step(version, &rest[len..])
            {
                let point = 0x1_0000 + ((high - 0xD800) << 10) + (low - 0xDC00);
                DecodeStep::Char(point, 2 * len)
            } else if profile == EncodingProfile::Strict {
                // C notices the missing half where it should be.
                DecodeStep::Failed(len)
            } else if tcl8 {
                DecodeStep::Char(high, len)
            } else {
                replaced(profile, len)
            }
        }
        Utf8Step::Char(ch, len) if ch > 0xFFFF && !tcl8 => replaced(profile, len),
        _ => utf8_decode(rest, version, profile),
    }
}

/// Encode `text` into `encoding` as `version` does under `profile`. A
/// character the encoding cannot represent becomes `?`, or fails under
/// `strict`.
#[must_use]
pub fn convert_to(
    text: &str,
    encoding: impl Into<Encoding>,
    version: TclVersion,
    profile: EncodingProfile,
) -> Converted<Vec<u8>> {
    convert_text_to(&TclText::from(text), encoding, version, profile)
}

/// Encode a Tcl value without first projecting it to a Rust string. A
/// single-byte encoding sees the characters the release addresses, so an 8.6
/// supplementary character is two surrogates and an 8.4/8.5 one its four
/// UTF-8 bytes, each encoded or replaced on its own.
#[must_use]
pub fn convert_text_to(
    text: &TclText,
    encoding: impl Into<Encoding>,
    version: TclVersion,
    profile: EncodingProfile,
) -> Converted<Vec<u8>> {
    let encoding = encoding.into();
    if encoding == Encoding::UTF8 && (text.as_utf8().is_some() || profile == EncodingProfile::Tcl8)
    {
        return Converted {
            value: text.as_bytes().to_vec(),
            failure: None,
        };
    }
    let model = version.string_character_model();
    let whole = encoding.takes_whole_characters();
    let mut value = Vec::with_capacity(text.as_bytes().len());
    let mut state = EncodeState::default();
    state.start(&mut value, encoding);
    let mut offset = 0;
    let mut index = 0;
    for point in text.codepoints() {
        let mut units = [point, 0, 0, 0];
        let count = if whole {
            1
        } else {
            model.address_codepoint(point, &mut units)
        };
        for &unit in &units[..count] {
            if !encode_point(&mut value, unit, encoding, version, profile, &mut state) {
                return Converted {
                    value,
                    failure: Some(ConversionFailure::character(offset, index, unit)),
                };
            }
            offset += TclText::tcl_byte_width(unit, model);
            index += 1;
        }
    }
    state.finish(&mut value, encoding);
    Converted {
        value,
        failure: None,
    }
}

/// Append a BMP code point from U+0800 up in UTF-8's three bytes, which a
/// surrogate has too.
fn push_three_bytes(out: &mut Vec<u8>, unit: u16) {
    let [low, high] = unit.to_le_bytes();
    out.extend_from_slice(&[
        0xE0 | (high >> 4),
        0x80 | ((high & 0x0F) << 2) | (low >> 6),
        0x80 | (low & 0x3F),
    ]);
}

/// How far an escape-driven text written in pieces has come.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EncodeState {
    started: bool,
    selected: u8,
}

impl EncodeState {
    /// Append what a text in `encoding` starts with, once.
    pub(crate) fn start(&mut self, out: &mut Vec<u8>, encoding: Encoding) {
        if let Encoding::Escape(encoding) = encoding
            && !std::mem::replace(&mut self.started, true)
        {
            out.extend_from_slice(encoding.table().start());
        }
    }

    /// Append what ends a text that has started.
    pub(crate) fn finish(&mut self, out: &mut Vec<u8>, encoding: Encoding) {
        let state = std::mem::take(self);
        if let Encoding::Escape(encoding) = encoding
            && state.started
        {
            encoding.table().finish(out, state.selected);
        }
    }
}

/// Append `point` in `encoding`; `false` is a `strict` failure.
pub(crate) fn encode_point(
    out: &mut Vec<u8>,
    point: u32,
    encoding: Encoding,
    version: TclVersion,
    profile: EncodingProfile,
    state: &mut EncodeState,
) -> bool {
    let strict = profile == EncodingProfile::Strict;
    if let Some(wide) = encoding.wide() {
        return wide.encode(out, point, profile);
    }
    let encoding = match encoding {
        Encoding::System(encoding) => encoding,
        Encoding::Wide(_) => unreachable!("written above"),
        Encoding::Cesu8 => {
            let mut units = [0; 2];
            match char::from_u32(point) {
                Some(ch) if point > 0xFFFF => {
                    for &unit in &*ch.encode_utf16(&mut units) {
                        push_three_bytes(out, unit);
                    }
                }
                Some(ch) => out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes()),
                None => push_three_bytes(out, u16::try_from(point).unwrap_or(0xFFFD)),
            }
            return true;
        }
        Encoding::MultiByte(encoding) => {
            let table = encoding.table();
            let code = table.encode(point);
            if code.is_none() && strict {
                return false;
            }
            table.write(out, code.unwrap_or_else(|| table.fallback()));
            return true;
        }
        Encoding::Escape(encoding) => {
            return encoding
                .table()
                .encode(out, point, strict, &mut state.selected);
        }
        Encoding::Identity => {
            if point == 0 {
                out.extend_from_slice(&[0xC0, 0x80]);
            } else {
                tcl_syntax::text::push_codepoint(out, point);
            }
            return true;
        }
        // `TableFromUtfProc`: the table's fallback, or a `strict` failure.
        Encoding::Table(table) => {
            let table = table.table();
            match table.encode(point) {
                Some(byte) => out.push(byte),
                None if strict => return false,
                None => out.push(table.fallback()),
            }
            return true;
        }
    };
    match encoding {
        SystemEncoding::Utf8 | SystemEncoding::Unicode => {
            if is_surrogate(point) && strict {
                return false;
            }
            let ch = char::from_u32(point).unwrap_or(char::REPLACEMENT_CHARACTER);
            out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
        }
        SystemEncoding::Iso88591 | SystemEncoding::Ascii => {
            let limit = match encoding {
                SystemEncoding::Iso88591 => 0xff,
                SystemEncoding::Ascii if version < TclVersion::V9_0 => 0x7e,
                _ => 0x7f,
            };
            match u8::try_from(point) {
                Ok(byte) if byte <= limit => out.push(byte),
                _ if strict => return false,
                _ => out.push(b'?'),
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const V84: TclVersion = TclVersion::V8_4;
    const V86: TclVersion = TclVersion::V8_6;
    const V90: TclVersion = TclVersion::V9_0;

    fn from_utf8(bytes: &[u8], version: TclVersion, profile: EncodingProfile) -> Vec<u32> {
        tcl_syntax::number::set_runtime_release(version);
        let converted = convert_text_from(bytes, SystemEncoding::Utf8, version, profile);
        assert!(converted.failure.is_none(), "{bytes:02x?} failed");
        converted.value.codepoints().collect()
    }

    fn failure(converted: &Converted<String>) -> (usize, &str) {
        let failure = converted.failure.as_ref().expect("a strict failure");
        (failure.index, failure.error.message())
    }

    /// The witnesses of the report (tclsh 8.4.20 / 8.6.18 / 9.0.4).
    #[test]
    fn well_formed_utf8_decodes_per_release() {
        let tcl8 = EncodingProfile::Tcl8;
        let strict = EncodingProfile::Strict;
        let euro = [0xE2, 0x82, 0xAC];
        let clef = [0xF0, 0x9D, 0x84, 0x9E];
        assert_eq!(from_utf8(&euro, V84, tcl8), [0x20AC]);
        assert_eq!(from_utf8(&euro, V90, strict), [0x20AC]);
        assert_eq!(from_utf8(&clef, V84, tcl8), [0xF0, 0x9D, 0x84, 0x9E]);
        assert_eq!(from_utf8(&clef, V86, tcl8), [0x1D11E]);
        assert_eq!(from_utf8(&clef, V90, strict), [0x1D11E]);
    }

    #[test]
    fn malformed_utf8_follows_each_release_and_profile() {
        let tcl8 = EncodingProfile::Tcl8;
        // 8.4 accepts overlongs; 8.6 only `C0 80`.
        assert_eq!(from_utf8(&[0xC1, 0xBF], V84, tcl8), [0x7F]);
        assert_eq!(from_utf8(&[0xC1, 0xBF], V86, tcl8), [0xC1, 0xBF]);
        assert_eq!(from_utf8(&[0xC0, 0x80], V86, tcl8), [0]);
        assert_eq!(from_utf8(&[0xE0, 0x80, 0x80], V84, tcl8), [0]);
        assert_eq!(
            from_utf8(&[0xE0, 0x80, 0x80], V86, tcl8),
            [0xE0, 0x80, 0x80]
        );
        // 8.6 pairs CESU-8 surrogates; 9.0 `tcl8` keeps them apart.
        let cesu = [0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80];
        assert_eq!(from_utf8(&cesu, V86, tcl8), [0x1F600]);
        assert_eq!(from_utf8(&cesu, V90, tcl8), [0xD83D, 0xDE00]);
        // 9.0 `tcl8` reads a stray C1 byte through cp1252, 8.x as Latin-1.
        let stray = [0x41, 0xF0, 0x9D, 0x84, 0x41];
        assert_eq!(from_utf8(&stray, V86, tcl8), [0x41, 0xF0, 0x9D, 0x84, 0x41]);
        assert_eq!(
            from_utf8(&stray, V90, tcl8),
            [0x41, 0xF0, 0x9D, 0x201E, 0x41]
        );
        let replace = EncodingProfile::Replace;
        assert_eq!(
            from_utf8(&stray, V90, replace),
            [0x41, 0xFFFD, 0xFFFD, 0xFFFD, 0x41]
        );
        assert_eq!(from_utf8(&[0xC0, 0x80], V90, replace), [0xFFFD]);
        assert_eq!(from_utf8(&[0xC0, 0x80], V90, tcl8), [0]);
    }

    #[test]
    fn strict_reports_the_first_bad_byte() {
        let converted = convert_from(
            &[0x41, 0xF0, 0x9D],
            SystemEncoding::Utf8,
            V90,
            EncodingProfile::Strict,
        );
        assert_eq!(converted.value, "A");
        assert_eq!(
            failure(&converted),
            (1, "unexpected byte sequence starting at index 1: '\\xF0'")
        );
        let odd = convert_from(
            &[0x41, 0x00, 0x42],
            SystemEncoding::Unicode,
            V90,
            EncodingProfile::Strict,
        );
        assert_eq!(odd.value, "A");
        assert_eq!(failure(&odd).0, 2);
        let encoded = convert_to(
            "\0\u{E9}\u{20AC}",
            SystemEncoding::Iso88591,
            V90,
            EncodingProfile::Strict,
        );
        assert_eq!(encoded.value, [0, 0xE9]);
        let failure = encoded.failure.expect("a strict failure");
        assert_eq!(failure.index, 4);
        assert_eq!(
            failure.error.message(),
            "unexpected character at index 2: 'U+0020AC'"
        );
        assert_eq!(
            failure.error.error_code(),
            Some("TCL ENCODING ILLEGALSEQUENCE 4")
        );
    }

    #[test]
    fn table_encodings_substitute_a_question_mark() {
        let tcl8 = EncodingProfile::Tcl8;
        let encoded = convert_to("\u{E9}A\x7F", SystemEncoding::Ascii, V86, tcl8);
        assert_eq!(encoded.value, b"?A?");
        let encoded = convert_to("\u{E9}A\x7F", SystemEncoding::Ascii, V90, tcl8);
        assert_eq!(encoded.value, b"?A\x7F");
        let latin = convert_to("\u{E9}\u{20AC}", SystemEncoding::Iso88591, V86, tcl8);
        assert_eq!(latin.value, [0xE9, b'?']);
    }

    /// tclsh 8.4.20 / 8.6.18 / 9.0.5 on `a\U0001F600b`.
    #[test]
    fn a_single_byte_encoding_replaces_each_character_the_release_addresses() {
        let tcl8 = EncodingProfile::Tcl8;
        let cp1252 = |version| Encoding::Table(TableEncoding::lookup(version, "cp1252").unwrap());
        let ebcdic = |version| Encoding::Table(TableEncoding::lookup(version, "ebcdic").unwrap());
        let to = |encoding, version| convert_to("a\u{1F600}b", encoding, version, tcl8).value;
        assert_eq!(to(cp1252(V84), V84), b"a\xF0???b");
        assert_eq!(to(cp1252(V86), V86), b"a??b");
        assert_eq!(to(ebcdic(V86), V86), [0x81, 0x6F, 0x6F, 0x82]);
        assert_eq!(to(SystemEncoding::Ascii.into(), V86), b"a??b");
        assert_eq!(to(SystemEncoding::Iso88591.into(), V86), b"a??b");
        assert_eq!(to(cp1252(V90), V90), b"a?b");
        assert_eq!(
            to(SystemEncoding::Utf8.into(), V86),
            "a\u{1F600}b".as_bytes()
        );
    }

    #[test]
    fn tcl8_takes_an_optional_encoding_and_tcl9_options() {
        let parsed = parse_convert_args(V86, Direction::From, &["utf-8", "x"]).expect("parses");
        assert_eq!(parsed.encoding, Some(SystemEncoding::Utf8.into()));
        assert_eq!(parsed.data, 1);
        let error = parse_convert_args(V86, Direction::From, &["-profile", "tcl8", "utf-8", "x"])
            .expect_err("8.6 has no options");
        assert_eq!(
            error.message(),
            "wrong # args: should be \"encoding convertfrom ?encoding? data\""
        );

        let parsed = parse_convert_args(
            V90,
            Direction::To,
            &["-prof", "replace", "-failindex", "v", "ascii", "x"],
        )
        .expect("parses");
        assert_eq!(parsed.profile, EncodingProfile::Replace);
        assert_eq!(parsed.fail_var, Some(3));
        assert_eq!(parsed.encoding, Some(SystemEncoding::Ascii.into()));
        assert_eq!(parsed.data, 5);

        let lone = parse_convert_args(V90, Direction::From, &["x"]).expect("data alone");
        assert_eq!(
            (lone.encoding, lone.profile),
            (None, EncodingProfile::Strict)
        );
        for (words, message) in [
            (
                &["-failindex", "v", "x"][..],
                "wrong # args: should be \"encoding convertfrom ?-profile profile? ?-failindex var? encoding data\" or \"encoding convertfrom data\"",
            ),
            (
                &["-bogus", "v", "x"][..],
                "bad option \"-bogus\": must be -profile or -failindex",
            ),
            (
                &["-profile", "x", "utf-8", "d"][..],
                "bad profile name \"x\": must be replace, strict, or tcl8",
            ),
            (&["-failindex", "v", "x", "d"][..], "unknown encoding \"x\""),
        ] {
            let error = parse_convert_args(V90, Direction::From, words).expect_err("rejected");
            assert_eq!(error.message(), message);
        }
    }

    #[test]
    fn text_bytes_follows_the_release_byte_policy() {
        assert_eq!(
            text_bytes("A\u{178}", ByteStringEncoding::LegacyTruncate),
            Ok(vec![b'A', 0x78])
        );
        let error =
            text_bytes("A\u{178}", ByteStringEncoding::CheckedLatin1).expect_err("above U+00FF");
        assert_eq!(
            CmdError::from(error).message(),
            "expected code point values below 0xff but value at byte offset 1 was 0x178"
        );
    }
}
