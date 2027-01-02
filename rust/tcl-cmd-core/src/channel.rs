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

//! Tcl channel configuration and output encoding.
//!
//! A channel's encoding, conversion profile, and newline translation are one
//! stateful contract shared by every runtime adapter.  This module owns the
//! release-aware defaults and pure text-to-byte conversion; runtimes retain
//! the mutable configuration beside their handles and supply only the raw byte
//! sink.

use std::cell::Cell;

use tcl_dialect::TclVersion;
use tcl_platform::HostError;
use tcl_syntax::text::TclText;

use crate::CmdError;
use crate::encoding::{EncodeState, Encoding, encode_point};
use crate::prefix::OptionTable;

pub mod input;
pub mod source;

/// Tcl's structured POSIX identity for a channel conversion failure.
pub const EILSEQ_ERROR_CODE: &str =
    "POSIX EILSEQ {invalid or incomplete multibyte or wide character}";

/// The `-buffersize` of a new channel.
const BUFFER_SIZE: u64 = 4096;
/// The largest `-buffersize`; a larger one becomes this.
const MAX_BUFFER_SIZE: i64 = 1024 * 1024;

const EILSEQ_REASON: &str = "invalid or incomplete multibyte or wide character";

/// A channel option understood by `fconfigure`, independent of a runtime's
/// concrete channel table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigOption {
    Blocking,
    Buffering,
    BufferSize,
    Encoding,
    EofChar,
    Profile,
    Translation,
}

/// The encoding of a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelEncoding {
    Named(Encoding),
    /// Tcl 8's `binary` pseudo-encoding (low eight bits of each character).
    Tcl8Binary,
}

impl ChannelEncoding {
    /// Canonical Tcl spelling returned by `fconfigure -encoding`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Named(encoding) => encoding.name(),
            Self::Tcl8Binary => "binary",
        }
    }

    /// The conversion a channel in this encoding applies; Tcl 8's `binary`
    /// reads each byte as the character of the same value.
    const fn conversion(self) -> Encoding {
        match self {
            Self::Named(encoding) => encoding,
            Self::Tcl8Binary => Encoding::ISO8859_1,
        }
    }

    /// The encoding `-translation binary` selects.
    fn binary(version: TclVersion) -> Self {
        if version >= TclVersion::V9_0 {
            Self::Named(Encoding::ISO8859_1)
        } else {
            Self::Tcl8Binary
        }
    }
}

/// Resolve an exact name for `encoding system`; the empty name restores C's
/// default, which was `identity` until 8.6.
///
/// # Errors
/// An encoding `version` does not have, with Tcl's structured lookup identity.
pub fn resolve_system_encoding(version: TclVersion, value: &str) -> Result<Encoding, CmdError> {
    if value.is_empty() {
        return Ok(if version < TclVersion::V8_6 {
            Encoding::Identity
        } else {
            Encoding::ISO8859_1
        });
    }
    crate::encoding::resolve_encoding(version, value)
}

fn resolve_channel_encoding(version: TclVersion, value: &str) -> Result<ChannelEncoding, CmdError> {
    match value {
        "" | "binary" if version < TclVersion::V9_0 => Ok(ChannelEncoding::Tcl8Binary),
        "" | "binary" => Err(CmdError::new(format!(
            "unknown encoding \"{value}\": No longer supported.\n\tplease use either \"-translation binary\" or \"-encoding iso8859-1\""
        ))),
        _ => crate::encoding::resolve_encoding(version, value).map(ChannelEncoding::Named),
    }
}

/// Decoded input for Tcl's script evaluator. Ordinary UTF-8 borrows the
/// original file buffer, while converted Tcl text can retain isolated surrogates.
pub enum SourceText<'a> {
    Borrowed(&'a str),
    Converted(TclText),
}

impl SourceText<'_> {
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Borrowed(text) => text.as_bytes(),
            Self::Converted(text) => text.as_bytes(),
        }
    }

    /// Pass the source to an evaluator that requires Unicode scalar text.
    /// UTF-8 is borrowed. Only isolated Tcl surrogate units need a projection.
    pub fn with_unicode<R>(&self, evaluate: impl FnOnce(&str) -> R) -> R {
        match self {
            Self::Borrowed(text) => evaluate(text),
            Self::Converted(text) => match text.as_utf8() {
                Some(text) => evaluate(text),
                None => evaluate(&text.to_unicode()),
            },
        }
    }
}

/// Decode a source channel, including its text-mode EOF marker, BOM and
/// newline handling. Tcl 8 uses its permissive conversion profile and defaults
/// to the system encoding. Tcl 9 uses strict conversion and defaults to UTF-8.
///
/// # Errors
/// The encoding is unknown or strict conversion fails before the EOF marker.
pub fn decode_source_text<'a>(
    bytes: &'a [u8],
    path: &str,
    version: TclVersion,
    system_encoding: Encoding,
    explicit: Option<&str>,
) -> Result<SourceText<'a>, CmdError> {
    let encoding = match explicit {
        Some(name) => resolve_channel_encoding(version, name)?.conversion(),
        None if version < TclVersion::V9_0 => system_encoding,
        None => Encoding::UTF8,
    };
    let strip_bom = encoding != Encoding::Identity;
    let scan = scan_source(bytes, encoding, version);
    if !scan.needs_conversion
        && let Ok(text) = std::str::from_utf8(scan.bytes)
    {
        let text = if strip_bom {
            text.strip_prefix('\u{feff}').unwrap_or(text)
        } else {
            text
        };
        return Ok(if scan.has_cr {
            SourceText::Converted(TclText::utf8(normalise_utf8_newlines(text)))
        } else {
            SourceText::Borrowed(text)
        });
    }

    let profile = default_profile(version);
    let converted = crate::encoding::convert_text_from(scan.bytes, encoding, version, profile);
    let mut text = converted.value;
    let end = match encoding.eof_byte() {
        Some(_) => None,
        None => text.as_bytes().iter().position(|&byte| byte == 0x1A),
    };
    if let Some(end) = end {
        text = TclText::from_bytes(text.as_bytes()[..end].to_vec());
    } else if converted.failure.is_some() {
        return Err(CmdError::with_error_code(
            format!("couldn't read file \"{path}\": {EILSEQ_REASON}"),
            EILSEQ_ERROR_CODE,
        ));
    }
    Ok(SourceText::Converted(normalise_converted_source(
        text, strip_bom,
    )))
}

/// Decode script text read from standard input, which every release reads in
/// the system encoding; `None` where Tcl 9 refuses the bytes.
#[must_use]
pub fn decode_stdin(bytes: &[u8], version: TclVersion, system: Encoding) -> Option<TclText> {
    let profile = default_profile(version);
    let converted = crate::encoding::convert_text_from(bytes, system, version, profile);
    converted.failure.is_none().then_some(converted.value)
}

/// Decode a word of the command line, which every release reads in the system
/// encoding, keeping the bytes the encoding has no character for.
#[must_use]
pub fn decode_argument(bytes: &[u8], version: TclVersion, system: Encoding) -> TclText {
    crate::encoding::convert_text_from(bytes, system, version, EncodingProfile::Tcl8).value
}

/// The profile a file channel starts with.
const fn default_profile(version: TclVersion) -> EncodingProfile {
    match version {
        TclVersion::V8_4 | TclVersion::V8_5 | TclVersion::V8_6 => EncodingProfile::Tcl8,
        TclVersion::V9_0 | TclVersion::V9_1 => EncodingProfile::Strict,
    }
}

struct SourceScan<'a> {
    bytes: &'a [u8],
    has_cr: bool,
    needs_conversion: bool,
}

fn scan_source(bytes: &[u8], encoding: Encoding, version: TclVersion) -> SourceScan<'_> {
    const CHUNK_BYTES: usize = 256;
    // The EOF character is U+001A after decoding, not the raw byte 0x1a.
    // Where no byte alone is one, the converted text is searched for it.
    let eof = encoding.eof_byte();
    let mut end = bytes.len();
    let mut has_cr = false;
    // Check nearby chunks so EOF and CR searches share the same cache lines.
    // The byte membership checks can scan multiple bytes per instruction.
    for (index, chunk) in bytes.chunks(CHUNK_BYTES).enumerate() {
        if let Some(eof) = eof
            && chunk.contains(&eof)
        {
            let local_end = chunk
                .iter()
                .position(|&byte| byte == eof)
                .unwrap_or(chunk.len());
            end = index * CHUNK_BYTES + local_end;
            has_cr |= chunk[..local_end].contains(&b'\r');
            break;
        }
        has_cr |= chunk.contains(&b'\r');
    }
    let bytes = &bytes[..end];
    let needs_conversion = match encoding {
        Encoding::UTF8 => version < TclVersion::V8_6 && bytes.iter().any(|&byte| byte >= 0xf0),
        _ => !(encoding.keeps_ascii() && bytes.is_ascii()),
    };
    SourceScan {
        bytes,
        has_cr,
        needs_conversion,
    }
}

fn normalise_source_lines<T: ?Sized>(
    mut rest: &T,
    next: impl Fn(&T) -> Option<(&T, &T)>,
    mut write: impl FnMut(&T, bool),
) {
    while let Some((line, tail)) = next(rest) {
        write(line, true);
        rest = tail;
    }
    write(rest, false);
}

fn normalise_utf8_newlines(text: &str) -> String {
    let mut normalised = String::with_capacity(text.len());
    normalise_source_lines(
        text,
        |text| {
            let (line, tail) = text.split_once('\r')?;
            Some((line, tail.strip_prefix('\n').unwrap_or(tail)))
        },
        |chunk, newline| {
            normalised.push_str(chunk);
            if newline {
                normalised.push('\n');
            }
        },
    );
    normalised
}

fn normalise_converted_source(text: TclText, strip_bom: bool) -> TclText {
    if let Some(original) = text.as_utf8() {
        let script = if strip_bom {
            original.strip_prefix('\u{feff}').unwrap_or(original)
        } else {
            original
        };
        if script.contains('\r') {
            TclText::utf8(normalise_utf8_newlines(script))
        } else if script.len() == original.len() {
            text
        } else {
            TclText::utf8(script)
        }
    } else {
        let original = text.as_bytes();
        let script = if strip_bom {
            original.strip_prefix(b"\xef\xbb\xbf").unwrap_or(original)
        } else {
            original
        };
        if script.len() == original.len() && !script.contains(&b'\r') {
            return text;
        }
        let mut normalised = Vec::with_capacity(script.len());
        normalise_source_lines(
            script,
            |bytes| {
                let index = bytes.iter().position(|&byte| byte == b'\r')?;
                let (line, tail) = bytes.split_at(index);
                let tail = &tail[1..];
                Some((line, tail.strip_prefix(b"\n").unwrap_or(tail)))
            },
            |chunk, newline| {
                normalised.extend_from_slice(chunk);
                if newline {
                    normalised.push(b'\n');
                }
            },
        );
        TclText::from_bytes(normalised)
    }
}

/// Tcl 9's output conversion profile.  Tcl 8 channels use `tcl8`
/// conversion semantics implicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodingProfile {
    Replace,
    Strict,
    Tcl8,
}

impl EncodingProfile {
    /// Canonical Tcl spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Replace => "replace",
            Self::Strict => "strict",
            Self::Tcl8 => "tcl8",
        }
    }
}

/// Resolve an exact Tcl 9 conversion profile name
/// (`TclEncodingProfileNameToId`).
///
/// # Errors
/// A non-profile spelling.
pub fn resolve_profile(value: &str) -> Result<EncodingProfile, CmdError> {
    match value {
        "replace" => Ok(EncodingProfile::Replace),
        "strict" => Ok(EncodingProfile::Strict),
        "tcl8" => Ok(EncodingProfile::Tcl8),
        _ => Err(CmdError::with_error_code(
            format!("bad profile name \"{value}\": must be replace, strict, or tcl8"),
            tcl_syntax::list::join_list(["TCL", "ENCODING", "PROFILE", value]),
        )),
    }
}

/// Newline translation retained by a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputTranslation {
    Auto,
    Cr,
    Lf,
    CrLf,
}

/// Which direction(s) one channel exposes. Tcl retains input and output
/// newline modes independently and reports a two-element value for a
/// bidirectional channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelDirection {
    Input,
    Output,
    Bidirectional,
}

/// Normalised file-channel facts derived from Tcl's simple or list-form
/// `open` access mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenAccess {
    direction: ChannelDirection,
    flags: u8,
}

impl OpenAccess {
    const APPEND: u8 = 1 << 0;
    const TRUNCATE: u8 = 1 << 1;
    const CREATE: u8 = 1 << 2;
    const EXCLUSIVE: u8 = 1 << 3;
    const BINARY: u8 = 1 << 4;

    const fn new(direction: ChannelDirection, flags: u8) -> Self {
        Self { direction, flags }
    }

    /// Whether the mode permits reads.
    #[must_use]
    pub const fn is_readable(self) -> bool {
        matches!(
            self.direction,
            ChannelDirection::Input | ChannelDirection::Bidirectional
        )
    }

    /// Whether the mode permits writes.
    #[must_use]
    pub const fn is_writable(self) -> bool {
        matches!(
            self.direction,
            ChannelDirection::Output | ChannelDirection::Bidirectional
        )
    }

    /// Whether writes append at the end of the file.
    #[must_use]
    pub const fn appends(self) -> bool {
        self.flags & Self::APPEND != 0
    }

    /// Whether opening truncates an existing file.
    #[must_use]
    pub const fn truncates(self) -> bool {
        self.flags & Self::TRUNCATE != 0
    }

    /// Whether opening creates a missing file.
    #[must_use]
    pub const fn creates(self) -> bool {
        self.flags & Self::CREATE != 0
    }

    /// Whether creation fails if the file already exists.
    #[must_use]
    pub const fn is_exclusive(self) -> bool {
        self.flags & Self::EXCLUSIVE != 0
    }

    /// Whether the channel starts with binary translation.
    #[must_use]
    pub const fn is_binary(self) -> bool {
        self.flags & Self::BINARY != 0
    }
}

impl OutputTranslation {
    /// Canonical Tcl spelling returned by `fconfigure -translation`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Cr => "cr",
            Self::Lf => "lf",
            Self::CrLf => "crlf",
        }
    }

    fn line_ending(self) -> &'static str {
        match self {
            Self::Cr => "\r",
            Self::CrLf => "\r\n",
            Self::Auto | Self::Lf => "\n",
        }
    }
}

/// A channel's `-buffering`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Buffering {
    Full,
    Line,
    None,
}

impl Buffering {
    const ALL: [Self; 3] = [Self::Full, Self::Line, Self::None];

    const fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Line => "line",
            Self::None => "none",
        }
    }

    /// The mode `value` names or begins.
    fn parse(value: &str) -> Result<Self, CmdError> {
        Self::ALL
            .into_iter()
            .find(|mode| !value.is_empty() && mode.as_str().starts_with(value))
            .ok_or_else(|| {
                CmdError::new("bad value for -buffering: must be one of full, line, or none")
            })
    }
}

/// The configuration of one Tcl channel, which a script can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelConfig {
    pub encoding: ChannelEncoding,
    pub profile: EncodingProfile,
    pub direction: ChannelDirection,
    pub input_translation: OutputTranslation,
    /// The output direction consumed by [`encode_output`].
    pub translation: OutputTranslation,
    /// The `-eofchar` byte that ends the input.
    pub input_end: Option<u8>,
    /// The `-eofchar` byte written when the channel closes, before 9.0.
    pub output_end: Option<u8>,
    pub blocking: bool,
    /// When the script expects output to appear; the runtimes write at once.
    pub buffering: Buffering,
    pub buffer_size: u64,
    /// The release whose conversions the channel applies.
    pub version: TclVersion,
    /// How far the output has come in an escape-driven encoding.
    pub output: EncodeState,
}

impl ChannelConfig {
    /// Tcl defaults for a standard channel.  Standard error is replace-mode;
    /// Tcl 9's other standard channels are strict.  Input retains `auto`
    /// translation while output channels are normalised to the platform EOL.
    #[must_use]
    pub fn standard(version: TclVersion, system: impl Into<Encoding>, name: &str) -> Self {
        let profile = if version >= TclVersion::V9_0 && name == "stderr" {
            EncodingProfile::Replace
        } else {
            default_profile(version)
        };
        Self {
            encoding: ChannelEncoding::Named(console_encoding(name).unwrap_or(system.into())),
            profile,
            direction: if name == "stdin" {
                ChannelDirection::Input
            } else {
                ChannelDirection::Output
            },
            input_translation: OutputTranslation::Auto,
            translation: if name == "stdin" {
                OutputTranslation::Auto
            } else {
                platform_translation()
            },
            input_end: platform_end(version),
            output_end: None,
            blocking: true,
            buffering: if name == "stderr" {
                Buffering::None
            } else {
                Buffering::Line
            },
            buffer_size: BUFFER_SIZE,
            version,
            output: EncodeState::default(),
        }
    }

    /// Tcl defaults for a newly opened file channel.
    #[must_use]
    pub fn file(
        version: TclVersion,
        system: impl Into<Encoding>,
        direction: ChannelDirection,
    ) -> Self {
        Self {
            encoding: ChannelEncoding::Named(system.into()),
            profile: default_profile(version),
            direction,
            input_translation: OutputTranslation::Auto,
            translation: platform_translation(),
            input_end: platform_end(version),
            output_end: None,
            blocking: true,
            buffering: Buffering::Full,
            buffer_size: BUFFER_SIZE,
            version,
            output: EncodeState::default(),
        }
    }

    /// Tcl defaults for a channel opened with one normalised access mode.
    #[must_use]
    pub fn for_open_access(
        version: TclVersion,
        system: impl Into<Encoding>,
        access: OpenAccess,
    ) -> Self {
        let mut config = Self::file(version, system, access.direction);
        if access.is_binary() {
            config
                .set_translation(version, "binary")
                .expect("the literal binary translation is valid for every Tcl release");
        }
        config
    }

    /// Tcl's query form for `-translation`.
    #[must_use]
    pub fn translation_value(self) -> String {
        match self.direction {
            ChannelDirection::Input => self.input_translation.as_str().to_owned(),
            ChannelDirection::Output => self.translation.as_str().to_owned(),
            ChannelDirection::Bidirectional => tcl_syntax::list::join_list([
                self.input_translation.as_str(),
                self.translation.as_str(),
            ]),
        }
    }

    /// Tcl's query form for `-eofchar`: before 9.0 an element for each open
    /// direction, afterwards the character that ends the input.
    #[must_use]
    pub fn end_character_value(self) -> String {
        let character =
            |end: Option<u8>| end.map_or_else(String::new, |byte| char::from(byte).to_string());
        if self.version >= TclVersion::V9_0 {
            return character(self.input_end);
        }
        match self.direction {
            ChannelDirection::Input => {
                tcl_syntax::list::join_list([character(self.input_end).as_str()])
            }
            ChannelDirection::Output => {
                tcl_syntax::list::join_list([character(self.output_end).as_str()])
            }
            ChannelDirection::Bidirectional => tcl_syntax::list::join_list([
                character(self.input_end).as_str(),
                character(self.output_end).as_str(),
            ]),
        }
    }

    /// Apply an `-eofchar` value. Before 9.0 it is a list with an element for
    /// each direction or one for both, of which the first byte counts.
    ///
    /// # Errors
    /// A malformed list, or a character the release refuses.
    pub fn set_end_character(&mut self, value: &str) -> Result<(), CmdError> {
        let refused = || CmdError::new("bad value for -eofchar: must be non-NUL ASCII character");
        let first_byte = |text: &str| match text.as_bytes().first() {
            // Tcl's own spelling of NUL.
            Some(0) => Some(0xc0),
            first => first.copied(),
        };
        let (input, output) = if self.version >= TclVersion::V9_0 {
            let one = value.strip_suffix(" {}").unwrap_or(value);
            if one.len() > 1 || first_byte(one).is_some_and(|byte| !byte.is_ascii()) {
                return Err(refused());
            }
            (first_byte(one), None)
        } else {
            let elements = tcl_syntax::list::split_list(value)
                .map_err(|error| CmdError::new(error.message().to_owned()))?;
            let (input, output) = match elements.as_slice() {
                [] => (None, None),
                [both] => (first_byte(both), first_byte(both)),
                [input, output] => (first_byte(input), first_byte(output)),
                _ => {
                    return Err(CmdError::new(
                        "bad value for -eofchar: should be a list of zero, one, or two elements",
                    ));
                }
            };
            if self.version >= TclVersion::V8_5
                && [input, output]
                    .iter()
                    .flatten()
                    .any(|byte| !byte.is_ascii())
            {
                return Err(refused());
            }
            (input, output)
        };
        if self.direction != ChannelDirection::Output {
            self.input_end = input;
        }
        if self.direction != ChannelDirection::Input {
            self.output_end = output;
        }
        Ok(())
    }

    /// What closing the channel still has to write.
    #[must_use]
    pub fn closing_output(self) -> Vec<u8> {
        let mut bytes = self.finish_output();
        bytes.extend(self.output_end);
        bytes
    }

    /// Whether the channel passes bytes through unchanged, as
    /// `chan isbinary` asks.
    #[must_use]
    pub fn is_binary(self) -> bool {
        self.encoding == ChannelEncoding::binary(self.version)
            && self.input_end.is_none()
            && (self.direction == ChannelDirection::Output
                || self.input_translation == OutputTranslation::Lf)
            && (self.direction == ChannelDirection::Input
                || self.translation == OutputTranslation::Lf)
    }

    /// Apply an exact Tcl encoding name.
    ///
    /// # Errors
    /// An unknown encoding, including Tcl 9's removed empty/`binary` spellings.
    pub fn set_encoding(&mut self, version: TclVersion, value: &str) -> Result<(), CmdError> {
        self.encoding = resolve_channel_encoding(version, value)?;
        self.output = EncodeState::default();
        Ok(())
    }

    /// End the output in its encoding, as closing the channel or giving it
    /// another encoding does, with the bytes that remain to write.
    #[must_use]
    pub fn finish_output(mut self) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.output.finish(&mut bytes, self.encoding.conversion());
        bytes
    }

    /// Apply an exact Tcl 9 conversion profile name.
    ///
    /// # Errors
    /// A non-profile spelling.
    pub fn set_profile(&mut self, value: &str) -> Result<(), CmdError> {
        self.profile = resolve_profile(value)?;
        Ok(())
    }

    /// The bytes that end the output of this configuration when `next`
    /// replaces it, which are none unless `next` starts another encoding.
    #[must_use]
    pub fn superseded_by(self, next: Self) -> Vec<u8> {
        if next.output == EncodeState::default() {
            self.finish_output()
        } else {
            Vec::new()
        }
    }

    /// Apply Tcl's one- or two-element translation value to the channel
    /// directions it exposes. `binary` also selects the release's
    /// byte-preserving encoding.
    ///
    /// # Errors
    /// A malformed Tcl list or unknown translation spelling.
    pub fn set_translation(&mut self, version: TclVersion, value: &str) -> Result<(), CmdError> {
        let elements = tcl_syntax::list::split_list(value)
            .map_err(|error| CmdError::new(error.message().to_owned()))?;
        let (input, output) = match elements.as_slice() {
            [one] => (Some(one.as_ref()), Some(one.as_ref())),
            [input, output] => (
                (!input.is_empty()).then(|| input.as_ref()),
                (!output.is_empty()).then(|| output.as_ref()),
            ),
            _ => {
                return Err(CmdError::new(
                    "bad value for -translation: must be a one or two element list",
                ));
            }
        };
        if let Some(input) = input
            && self.direction != ChannelDirection::Output
        {
            self.input_translation = parse_translation(input, true)?;
            if input == "binary" {
                self.input_end = None;
                self.encoding = ChannelEncoding::binary(version);
                self.output = EncodeState::default();
            }
        }
        if let Some(output) = output
            && self.direction != ChannelDirection::Input
        {
            self.translation = parse_translation(output, false)?;
            if output == "binary" {
                self.output_end = None;
                self.encoding = ChannelEncoding::binary(version);
                self.output = EncodeState::default();
            }
        }
        Ok(())
    }
}

/// Resolve Tcl's simple or list-form `open` access mode once for every runtime.
///
/// # Errors
/// A malformed Tcl list, illegal simple spelling, unknown list flag, missing
/// direction, or conflicting direction flags.
pub fn resolve_open_access_mode(version: TclVersion, access: &str) -> Result<OpenAccess, CmdError> {
    // Tcl 8.4's modes have no `b`.
    if (version > TclVersion::V8_4 || !access.contains('b'))
        && let Some(simple) = resolve_simple_open_access(access)
    {
        return Ok(simple);
    }
    if access
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_lowercase)
        || access.contains('+')
    {
        return Err(open_mode_error(
            version,
            format!("illegal access mode \"{access}\""),
        ));
    }

    let flags = tcl_syntax::list::split_list(access).map_err(|error| {
        if version >= TclVersion::V9_0 {
            CmdError::with_error_code(error.full_message(access), "TCL OPENMODE INVALID")
        } else {
            CmdError::list(error, access)
        }
    })?;
    let mut direction = None;
    let mut access_flags = 0;
    for flag in flags {
        let flag = flag.as_ref();
        match flag {
            "RDONLY" | "WRONLY" | "RDWR" if version >= TclVersion::V9_0 && direction.is_some() => {
                return Err(open_mode_error(
                    version,
                    format!(
                        "invalid access mode \"{flag}\": modes RDONLY, RDWR, and WRONLY cannot be combined"
                    ),
                ));
            }
            "RDONLY" => direction = Some(ChannelDirection::Input),
            "WRONLY" => direction = Some(ChannelDirection::Output),
            "RDWR" => direction = Some(ChannelDirection::Bidirectional),
            "APPEND" => access_flags |= OpenAccess::APPEND,
            "BINARY" => access_flags |= OpenAccess::BINARY,
            "CREAT" => access_flags |= OpenAccess::CREATE,
            "EXCL" => access_flags |= OpenAccess::EXCLUSIVE,
            "TRUNC" => access_flags |= OpenAccess::TRUNCATE,
            "NOCTTY" | "NONBLOCK" => {}
            _ => {
                let choices = if version >= TclVersion::V9_0 {
                    "APPEND, BINARY, CREAT, EXCL, NOCTTY, NONBLOCK, RDONLY, RDWR, TRUNC, or WRONLY"
                } else {
                    "RDONLY, WRONLY, RDWR, APPEND, BINARY, CREAT, EXCL, NOCTTY, NONBLOCK, or TRUNC"
                };
                return Err(open_mode_error(
                    version,
                    format!("invalid access mode \"{flag}\": must be {choices}"),
                ));
            }
        }
    }
    direction.map_or_else(
        || {
            Err(CmdError::new(
                "access mode must include either RDONLY, RDWR, or WRONLY",
            ))
        },
        |direction| Ok(OpenAccess::new(direction, access_flags)),
    )
}

fn open_mode_error(version: TclVersion, message: String) -> CmdError {
    if version >= TclVersion::V9_0 {
        CmdError::with_error_code(message, "TCL OPENMODE INVALID")
    } else {
        CmdError::new(message)
    }
}

fn resolve_simple_open_access(access: &str) -> Option<OpenAccess> {
    match access {
        "r" => Some(OpenAccess::new(ChannelDirection::Input, 0)),
        "rb" => Some(OpenAccess::new(ChannelDirection::Input, OpenAccess::BINARY)),
        "r+" => Some(OpenAccess::new(ChannelDirection::Bidirectional, 0)),
        "rb+" | "r+b" => Some(OpenAccess::new(
            ChannelDirection::Bidirectional,
            OpenAccess::BINARY,
        )),
        "w" => Some(OpenAccess::new(
            ChannelDirection::Output,
            OpenAccess::TRUNCATE | OpenAccess::CREATE,
        )),
        "wb" => Some(OpenAccess::new(
            ChannelDirection::Output,
            OpenAccess::TRUNCATE | OpenAccess::CREATE | OpenAccess::BINARY,
        )),
        "w+" => Some(OpenAccess::new(
            ChannelDirection::Bidirectional,
            OpenAccess::TRUNCATE | OpenAccess::CREATE,
        )),
        "wb+" | "w+b" => Some(OpenAccess::new(
            ChannelDirection::Bidirectional,
            OpenAccess::TRUNCATE | OpenAccess::CREATE | OpenAccess::BINARY,
        )),
        "a" => Some(OpenAccess::new(
            ChannelDirection::Output,
            OpenAccess::APPEND | OpenAccess::CREATE,
        )),
        "ab" => Some(OpenAccess::new(
            ChannelDirection::Output,
            OpenAccess::APPEND | OpenAccess::CREATE | OpenAccess::BINARY,
        )),
        "a+" => Some(OpenAccess::new(
            ChannelDirection::Bidirectional,
            OpenAccess::APPEND | OpenAccess::CREATE,
        )),
        "ab+" | "a+b" => Some(OpenAccess::new(
            ChannelDirection::Bidirectional,
            OpenAccess::APPEND | OpenAccess::CREATE | OpenAccess::BINARY,
        )),
        _ => None,
    }
}

/// Mutable configuration of Tcl's three standard channel handles.
///
/// The runtime owns the sharing topology; this type owns their names and
/// release-aware initial state so every adapter observes the same defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandardChannelConfigs {
    stdin: ChannelConfig,
    stdout: ChannelConfig,
    stderr: ChannelConfig,
    /// Whether a handle was used. C makes the three channels when a script
    /// first names one, with the system encoding of that moment.
    used: Cell<bool>,
}

impl StandardChannelConfigs {
    /// Construct the standard handles for one Tcl release and system encoding.
    #[must_use]
    pub fn new(version: TclVersion, system: impl Into<Encoding>) -> Self {
        let system = system.into();
        Self {
            stdin: ChannelConfig::standard(version, system, "stdin"),
            stdout: ChannelConfig::standard(version, system, "stdout"),
            stderr: ChannelConfig::standard(version, system, "stderr"),
            used: Cell::new(false),
        }
    }

    /// Take a changed system encoding, unless a script has used the handles.
    pub fn follow_system(&mut self, version: TclVersion, system: impl Into<Encoding>) {
        if !self.used.get() {
            *self = Self::new(version, system);
        }
    }

    /// Read a standard handle's configuration by its Tcl channel name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<ChannelConfig> {
        self.used.set(true);
        match name {
            "stdin" => Some(self.stdin),
            "stdout" => Some(self.stdout),
            "stderr" => Some(self.stderr),
            _ => None,
        }
    }

    /// Replace a standard handle's configuration by its Tcl channel name.
    pub fn set(&mut self, name: &str, config: ChannelConfig) -> bool {
        let target = match name {
            "stdin" => &mut self.stdin,
            "stdout" => &mut self.stdout,
            "stderr" => &mut self.stderr,
            _ => return false,
        };
        *target = config;
        true
    }
}

/// Whether `name` is one of Tcl's predefined standard channel handles.
#[must_use]
pub fn is_standard_channel(name: &str) -> bool {
    matches!(name, "stdin" | "stdout" | "stderr")
}

/// The standard channels one interpreter can name. A safe interpreter starts
/// with none, and `close`, `interp share` and `interp transfer` change the set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StandardChannelSet {
    stdin: bool,
    stdout: bool,
    stderr: bool,
}

impl StandardChannelSet {
    /// All three channels.
    pub const ALL: Self = Self {
        stdin: true,
        stdout: true,
        stderr: true,
    };
    /// No channel.
    pub const NONE: Self = Self {
        stdin: false,
        stdout: false,
        stderr: false,
    };

    fn slot(&mut self, name: &str) -> Option<&mut bool> {
        match name {
            "stdin" => Some(&mut self.stdin),
            "stdout" => Some(&mut self.stdout),
            "stderr" => Some(&mut self.stderr),
            _ => None,
        }
    }

    /// Whether `name` is a standard channel in this set.
    #[must_use]
    pub fn contains(mut self, name: &str) -> bool {
        self.slot(name).is_some_and(|open| *open)
    }

    /// Add `name`; `false` if it is not a standard channel.
    pub fn insert(&mut self, name: &str) -> bool {
        self.slot(name).map(|open| *open = true).is_some()
    }

    /// Remove `name`, telling whether it was in the set.
    pub fn remove(&mut self, name: &str) -> bool {
        self.slot(name).is_some_and(std::mem::take)
    }
}

/// The error for a channel name the interpreter does not know.
#[must_use]
pub fn channel_not_found(name: &str) -> CmdError {
    CmdError::with_error_code(
        format!("can not find channel named \"{name}\""),
        tcl_syntax::list::join_list(["TCL", "LOOKUP", "CHANNEL", name]),
    )
}

/// `pid ?channel?`, given the words after `pid`: the interpreter's process id
/// on `host`, or those of a pipeline's commands. `children` gives the latter
/// for a channel the interpreter has, none for one that is no pipeline.
///
/// # Errors
/// Wrong arity or an unknown channel.
pub fn process_id<W: AsRef<str>>(
    host: &dyn tcl_platform::Host,
    words: &[W],
    release: TclVersion,
    children: impl FnOnce(&str) -> Option<Vec<u32>>,
) -> Result<String, CmdError> {
    match words {
        [] => Ok(host
            .env()
            .process_id()
            .map_or_else(String::new, |id| id.to_string())),
        [name] => match children(name.as_ref()) {
            Some(ids) => Ok(ids.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")),
            None => Err(channel_not_found(name.as_ref())),
        },
        _ if release >= TclVersion::V9_0 => Err(CmdError::wrong_args("pid ?channel?")),
        _ => Err(CmdError::wrong_args("pid ?channelId?")),
    }
}

const DIRECTIONS: OptionTable<'static> = OptionTable::abbreviating("direction", &["read", "write"]);

/// What `close channel side` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideClose {
    /// It is the last open side, so the channel closes.
    Channel,
    /// The channel stays open the other way.
    Leaves(ChannelDirection),
}

/// What closing the side `word` does to a channel open for `open`. Only a
/// `pipeline` can close one side of two.
///
/// # Errors
/// A word that is neither side, a side that is not open, or, with C's empty
/// message, one side of a file open for both.
pub fn close_side(
    word: &str,
    open: ChannelDirection,
    pipeline: bool,
) -> Result<SideClose, CmdError> {
    let (side, only, other) = match DIRECTIONS.index_of_str(word)? {
        0 => ("read", ChannelDirection::Input, ChannelDirection::Output),
        _ => ("write", ChannelDirection::Output, ChannelDirection::Input),
    };
    if open == only {
        Ok(SideClose::Channel)
    } else if open != ChannelDirection::Bidirectional {
        Err(CmdError::new(format!(
            "Half-close of {side}-side not possible, side not opened or already closed"
        )))
    } else if pipeline {
        Ok(SideClose::Leaves(other))
    } else {
        Err(CmdError::new(""))
    }
}

const PENDING_MODES: OptionTable<'static> = OptionTable::abbreviating("mode", &["input", "output"]);

/// The direction `chan pending` asks about.
///
/// # Errors
/// A word that is neither mode.
pub fn pending_mode(word: &str) -> Result<ChannelDirection, CmdError> {
    Ok(match PENDING_MODES.index_of_str(word)? {
        0 => ChannelDirection::Input,
        _ => ChannelDirection::Output,
    })
}

/// The bytes C's buffer still holds of a file of `total` bytes once it has
/// read `consumed` of them.
#[must_use]
pub const fn buffered_input(consumed: u64, total: u64) -> u64 {
    let filled = consumed.next_multiple_of(BUFFER_SIZE);
    let filled = if filled < total { filled } else { total };
    filled.saturating_sub(consumed)
}

/// What the word after the channel asks of `read`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadCount {
    Characters(usize),
    /// 8.x's `read channel nonewline`: everything but a last newline.
    NoNewline,
}

/// Read that word as `Tcl_ReadObjCmd` of `release` does.
///
/// # Errors
/// A word that is no count.
pub fn read_count(word: &str, release: TclVersion) -> Result<ReadCount, CmdError> {
    let refused = || {
        CmdError::with_error_code(
            format!("expected non-negative integer but got \"{word}\""),
            "TCL VALUE NUMBER",
        )
    };
    if release < TclVersion::V9_0 && word == "nonewline" {
        return Ok(ReadCount::NoNewline);
    }
    if release == TclVersion::V8_4 && !word.starts_with(|c: char| c.is_ascii_digit()) {
        return Err(CmdError::new(format!(
            "bad argument \"{word}\": should be \"nonewline\""
        )));
    }
    let count = match crate::index::read_int_word(word, release) {
        Err(error) if release < TclVersion::V8_6 => return Err(error),
        read => read.map_err(|_| refused())?,
    };
    usize::try_from(count)
        .map(ReadCount::Characters)
        .map_err(|_| refused())
}

/// The length a `chan truncate` word gives, once it is read as an integer.
///
/// # Errors
/// A length below zero.
pub fn truncation_length(length: i64) -> Result<u64, CmdError> {
    u64::try_from(length).map_err(|_| CmdError::new("cannot truncate to negative length of file"))
}

/// The failure of `chan truncate` on the channel `name`.
#[must_use]
pub fn truncation_error(name: &str, error: &HostError, release: TclVersion) -> CmdError {
    crate::files::posix_failure(
        &format!("error during truncate on \"{name}\""),
        error,
        release,
    )
}

/// Query one resolved `fconfigure` option.
#[must_use]
pub fn config_value(option: ConfigOption, config: ChannelConfig) -> String {
    match option {
        ConfigOption::Blocking => u8::from(config.blocking).to_string(),
        ConfigOption::Buffering => config.buffering.as_str().to_owned(),
        ConfigOption::BufferSize => config.buffer_size.to_string(),
        ConfigOption::Encoding => config.encoding.as_str().to_owned(),
        ConfigOption::EofChar => config.end_character_value(),
        ConfigOption::Profile => config.profile.as_str().to_owned(),
        ConfigOption::Translation => config.translation_value(),
    }
}

/// Query the complete `fconfigure` option/value list for one channel.
#[must_use]
pub fn config_list(version: TclVersion, config: ChannelConfig) -> String {
    let mut result = format!(
        "-blocking {} -buffering {} -buffersize {} -encoding {} -eofchar {}",
        u8::from(config.blocking),
        config.buffering.as_str(),
        config.buffer_size,
        config.encoding.as_str(),
        // One direction's element stands by itself.
        if version < TclVersion::V9_0 && config.direction != ChannelDirection::Bidirectional {
            config.end_character_value()
        } else {
            tcl_syntax::list::list_element(&config.end_character_value())
        }
    );
    if version >= TclVersion::V9_0 {
        result.push_str(" -profile ");
        result.push_str(config.profile.as_str());
    }
    result.push_str(" -translation ");
    result.push_str(&tcl_syntax::list::list_element(&config.translation_value()));
    result
}

/// Apply one resolved `fconfigure` option to the retained channel state.
///
/// The runtimes read and write synchronously, so `-blocking`, `-buffering`
/// and `-buffersize` are only remembered.
///
/// # Errors
/// A value the option refuses.
pub fn set_config_value(
    version: TclVersion,
    config: &mut ChannelConfig,
    option: ConfigOption,
    value: &str,
) -> Result<(), CmdError> {
    match option {
        ConfigOption::Encoding => config.set_encoding(version, value),
        ConfigOption::Profile => config.set_profile(value),
        ConfigOption::Translation => config.set_translation(version, value),
        ConfigOption::EofChar => config.set_end_character(value),
        ConfigOption::Blocking => {
            config.blocking =
                tcl_syntax::boolean::parse_boolean_strict(value).ok_or_else(|| {
                    let error = tcl_syntax::value::ValueError::NotBoolean(value.to_owned());
                    CmdError::with_error_code(error.message(), "TCL VALUE BOOLEAN")
                })?;
            Ok(())
        }
        ConfigOption::Buffering => {
            config.buffering = Buffering::parse(value)?;
            Ok(())
        }
        ConfigOption::BufferSize => {
            let size = crate::index::read_int_word(value, version)?;
            config.buffer_size = u64::try_from(size.clamp(1, MAX_BUFFER_SIZE)).unwrap_or(1);
            Ok(())
        }
    }
}

fn parse_translation(value: &str, input: bool) -> Result<OutputTranslation, CmdError> {
    match value {
        "auto" if input => Ok(OutputTranslation::Auto),
        "auto" | "platform" => Ok(platform_translation()),
        "binary" | "lf" => Ok(OutputTranslation::Lf),
        "cr" => Ok(OutputTranslation::Cr),
        "crlf" => Ok(OutputTranslation::CrLf),
        _ => Err(bad_translation()),
    }
}

fn bad_translation() -> CmdError {
    CmdError::new(
        "bad value for -translation: must be one of auto, binary, cr, lf, crlf, or platform",
    )
}

/// The character that ends a file on Windows, before 9.0.
fn platform_end(version: TclVersion) -> Option<u8> {
    const CONTROL_Z: u8 = 0x1A;
    (cfg!(windows) && version < TclVersion::V9_0).then_some(CONTROL_Z)
}

/// What a standard handle uses on a Windows console, which takes characters
/// whatever the system encoding is; the standard library gives them as UTF-8.
fn console_encoding(name: &str) -> Option<Encoding> {
    use std::io::IsTerminal as _;
    let on_console = cfg!(windows)
        && match name {
            "stdin" => std::io::stdin().is_terminal(),
            "stdout" => std::io::stdout().is_terminal(),
            _ => std::io::stderr().is_terminal(),
        };
    on_console.then_some(Encoding::UTF8)
}

const fn platform_translation() -> OutputTranslation {
    if cfg!(windows) {
        OutputTranslation::CrLf
    } else {
        OutputTranslation::Lf
    }
}

/// Encoded bytes plus an optional conversion failure that occurred after the
/// returned prefix.  Tcl writes the representable prefix before reporting
/// `EILSEQ`; the runtime sink therefore must consume `bytes` even when `error`
/// is present.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedOutput {
    pub bytes: Vec<u8>,
    pub error: Option<CmdError>,
}

/// Encode Tcl string text according to one channel's retained configuration.
/// The optional `puts` newline participates in the same newline translation as
/// embedded line feeds and is omitted if conversion fails first.
/// `config` remembers the output's place in an escape-driven encoding.
#[must_use]
pub fn encode_output(text: &str, newline: bool, config: &mut ChannelConfig) -> EncodedOutput {
    if config.encoding.conversion() == Encoding::UTF8 {
        return translate_utf8_bytes(text.as_bytes(), newline, config.translation);
    }
    encode_points(text.chars().map(u32::from), newline, config)
}

/// Encode Tcl value text, retaining isolated surrogates through UTF-8 and
/// UTF-16 channels. `config` is as for [`encode_output`].
#[must_use]
pub fn encode_text_output(
    text: &tcl_syntax::text::TclText,
    newline: bool,
    config: &mut ChannelConfig,
) -> EncodedOutput {
    if config.encoding.conversion() == Encoding::UTF8 {
        return encode_output_bytes(text.as_bytes(), newline, config);
    }
    encode_points(text.codepoints(), newline, config)
}

fn encode_points(
    points: impl IntoIterator<Item = u32>,
    newline: bool,
    config: &mut ChannelConfig,
) -> EncodedOutput {
    let mut ending = config.translation.line_ending().bytes().map(u32::from);
    let line = [ending.next(), ending.next()];
    let encoding = config.encoding.conversion();
    let model = config.version.string_character_model();
    let mut points = points
        .into_iter()
        .chain(newline.then_some(u32::from('\n')))
        .peekable();
    let mut bytes = Vec::new();
    if points.peek().is_some() {
        config.output.start(&mut bytes, encoding);
    }
    let translated = points
        .flat_map(|point| {
            if point == u32::from('\n') {
                line
            } else {
                [Some(point), None]
            }
        })
        .flatten()
        .flat_map(|point| {
            let mut units = [point, 0, 0, 0];
            let count = if encoding.takes_whole_characters() {
                1
            } else {
                model.address_codepoint(point, &mut units)
            };
            units.into_iter().take(count)
        });
    for point in translated {
        if config.encoding == ChannelEncoding::Tcl8Binary {
            bytes.push(point.to_le_bytes()[0]);
        } else if !encode_point(
            &mut bytes,
            point,
            encoding,
            config.version,
            config.profile,
            &mut config.output,
        ) {
            return EncodedOutput {
                bytes,
                error: Some(CmdError::with_error_code(EILSEQ_REASON, EILSEQ_ERROR_CODE)),
            };
        }
    }
    EncodedOutput { bytes, error: None }
}

/// Encode a runtime object's Tcl string bytes at the channel boundary.
///
/// Runtime-created Tcl strings are UTF-8 and take the Unicode conversion path.
/// A C embedder can nevertheless supply an opaque invalid-UTF-8 string; the
/// default UTF-8 channel preserves those bytes exactly, while a legacy target
/// interprets each byte as its corresponding U+00XX character.
#[must_use]
pub fn encode_output_bytes(
    bytes: &[u8],
    newline: bool,
    config: &mut ChannelConfig,
) -> EncodedOutput {
    if let Ok(text) = core::str::from_utf8(bytes) {
        return encode_output(text, newline, config);
    }
    if config.encoding.conversion() != Encoding::UTF8 {
        if tcl_syntax::text::TclText::is_text(bytes) {
            let text = tcl_syntax::text::TclText::from_bytes(bytes.to_vec());
            return encode_text_output(&text, newline, config);
        }
        let text: String = bytes.iter().copied().map(char::from).collect();
        return encode_output(&text, newline, config);
    }

    translate_utf8_bytes(bytes, newline, config.translation)
}

fn translate_utf8_bytes(
    bytes: &[u8],
    newline: bool,
    translation: OutputTranslation,
) -> EncodedOutput {
    let ending = translation.line_ending().as_bytes();
    let mut output = Vec::with_capacity(bytes.len() + usize::from(newline));
    for &byte in bytes {
        if byte == b'\n' {
            output.extend_from_slice(ending);
        } else {
            output.push(byte);
        }
    }
    if newline {
        output.extend_from_slice(ending);
    }
    EncodedOutput {
        bytes: output,
        error: None,
    }
}

/// `error reading "…"`, for input its channel's `strict` profile refuses.
#[must_use]
pub fn channel_input_error(name: &str) -> CmdError {
    CmdError::with_error_code(
        format!("error reading \"{name}\": {EILSEQ_REASON}"),
        EILSEQ_ERROR_CODE,
    )
}

/// Add the channel identity to a conversion failure after its representable
/// prefix has been written, preserving the structured error code.
#[must_use]
pub fn channel_output_error(name: &str, error: CmdError) -> CmdError {
    let (message, code) = error.into_parts();
    let message = format!("error writing \"{name}\": {message}");
    match code {
        Some(code) => CmdError::with_error_code(message, code),
        None => CmdError::new(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_platform::SystemEncoding;

    #[test]
    fn source_uses_the_release_utf8_character_model() {
        let source = "set value {𝄞}";
        for version in [TclVersion::V8_4, TclVersion::V8_5] {
            let text = decode_source_text(
                source.as_bytes(),
                "source.tcl",
                version,
                Encoding::UTF8,
                None,
            )
            .unwrap();
            assert_eq!(
                text.as_bytes(),
                "set value {ð\u{9d}\u{84}\u{9e}}".as_bytes()
            );
        }
        for version in [TclVersion::V8_6, TclVersion::V9_0] {
            let text = decode_source_text(
                source.as_bytes(),
                "source.tcl",
                version,
                Encoding::UTF8,
                None,
            )
            .unwrap();
            let SourceText::Borrowed(value) = text else {
                panic!("valid UTF-8 should reuse the source buffer");
            };
            assert_eq!(value.as_ptr(), source.as_ptr());
            assert_eq!(value.len(), source.len());
        }
    }

    #[test]
    fn a_table_source_stops_at_the_byte_it_reads_as_eof() {
        // `ebcdic` reads 0x3f as U+001A and 0x1a as U+009C.
        let bytes = [0x81, 0x1a, 0x82, 0x3f, 0x83];
        for version in [TclVersion::V8_5, TclVersion::V8_6, TclVersion::V9_0] {
            let text = decode_source_text(
                &bytes,
                "source.tcl",
                version,
                Encoding::UTF8,
                Some("ebcdic"),
            )
            .unwrap();
            assert_eq!(text.as_bytes(), "a\u{9c}b".as_bytes());
        }
    }

    #[test]
    fn source_utf16_validates_only_units_before_the_eof_marker() {
        let check = |bytes: &[u8], version| {
            decode_source_text(
                bytes,
                "source.tcl",
                version,
                Encoding::UTF8,
                Some("unicode"),
            )
            .map(|text| text.as_bytes().to_vec())
        };
        for (invalid, permissive) in [
            (
                0xd800_u16.to_ne_bytes().to_vec(),
                b"\xed\xa0\x80".as_slice(),
            ),
            (vec![0x08], "\u{fffd}".as_bytes()),
        ] {
            let prefix = u16::from(b'a').to_ne_bytes();
            let before_eof = [prefix.as_slice(), &invalid].concat();
            assert_eq!(
                check(&before_eof, TclVersion::V8_6).unwrap(),
                [b"a", permissive].concat()
            );
            assert_eq!(
                check(&before_eof, TclVersion::V9_0)
                    .unwrap_err()
                    .error_code(),
                Some(EILSEQ_ERROR_CODE)
            );
            let marker = 0x1a_u16.to_ne_bytes();
            let after_eof = [prefix.as_slice(), &marker, &invalid].concat();
            for version in [TclVersion::V8_6, TclVersion::V9_0] {
                assert_eq!(check(&after_eof, version).unwrap(), b"a");
            }
        }
    }

    #[test]
    fn binary_translation_is_release_aware() {
        let mut nine = ChannelConfig::file(
            TclVersion::V9_0,
            SystemEncoding::Utf8,
            ChannelDirection::Output,
        );
        nine.set_translation(TclVersion::V9_0, "binary").unwrap();
        assert_eq!(nine.encoding.as_str(), "iso8859-1");
        assert_eq!(nine.translation.as_str(), "lf");

        let mut eight = ChannelConfig::file(
            TclVersion::V8_6,
            SystemEncoding::Utf8,
            ChannelDirection::Output,
        );
        eight.set_translation(TclVersion::V8_6, "binary").unwrap();
        assert_eq!(eight.encoding.as_str(), "binary");
        assert_eq!(eight.profile.as_str(), "tcl8");
    }

    #[test]
    fn strict_conversion_returns_the_written_prefix_and_eilseq() {
        let mut config = ChannelConfig {
            encoding: ChannelEncoding::Named(Encoding::ISO8859_1),
            profile: EncodingProfile::Strict,
            direction: ChannelDirection::Output,
            input_translation: OutputTranslation::Auto,
            translation: OutputTranslation::Lf,
            input_end: None,
            output_end: None,
            blocking: true,
            buffering: Buffering::Full,
            buffer_size: BUFFER_SIZE,
            version: TclVersion::V9_0,
            output: EncodeState::default(),
        };
        let output = encode_output("A\u{178}B", true, &mut config);
        assert_eq!(output.bytes, b"A");
        let error = output.error.expect("strict conversion failure");
        assert_eq!(error.message(), EILSEQ_REASON);
        assert_eq!(error.error_code(), Some(EILSEQ_ERROR_CODE));
    }

    #[test]
    fn binary_and_explicit_utf8_are_distinct() {
        let mut config = ChannelConfig::file(
            TclVersion::V9_0,
            SystemEncoding::Utf8,
            ChannelDirection::Output,
        );
        config.set_translation(TclVersion::V9_0, "binary").unwrap();
        assert_eq!(encode_output("ÿA", false, &mut config).bytes, [0xff, b'A']);
        config.set_encoding(TclVersion::V9_0, "utf-8").unwrap();
        assert_eq!(
            encode_output("ÿA", false, &mut config).bytes,
            [0xc3, 0xbf, b'A']
        );
    }

    #[test]
    fn system_and_channel_encoding_errors_retain_tcl_identity() {
        let nine = |name| resolve_system_encoding(TclVersion::V9_0, name);
        assert_eq!(nine(""), Ok(Encoding::ISO8859_1));
        assert_eq!(nine("cp1252").map(Encoding::name), Ok("cp1252"));
        assert!(nine("identity").is_err());
        assert_eq!(
            resolve_system_encoding(TclVersion::V8_6, "identity"),
            Ok(Encoding::Identity)
        );
        let system = nine("bogus").expect_err("unknown system encoding");
        assert_eq!(system.message(), "unknown encoding \"bogus\"");
        assert_eq!(system.error_code(), Some("TCL LOOKUP ENCODING bogus"));

        let mut config = ChannelConfig::file(
            TclVersion::V9_0,
            SystemEncoding::Utf8,
            ChannelDirection::Output,
        );
        let profile = config.set_profile("bogus").expect_err("unknown profile");
        assert_eq!(profile.error_code(), Some("TCL ENCODING PROFILE bogus"));
        let binary = config
            .set_encoding(TclVersion::V9_0, "binary")
            .expect_err("Tcl 9 removed binary encoding");
        assert!(binary.message().contains("-translation binary"));
        assert_eq!(binary.error_code(), None);
        let empty = config
            .set_encoding(TclVersion::V9_0, "")
            .expect_err("Tcl 9 removed the empty binary encoding");
        assert!(empty.message().starts_with("unknown encoding \"\""));
        assert!(empty.message().contains("-translation binary"));
        assert_eq!(empty.error_code(), None);

        let mut eight = config;
        eight
            .set_encoding(TclVersion::V8_6, "")
            .expect("Tcl 8 empty encoding selects binary");
        assert_eq!(eight.encoding, ChannelEncoding::Tcl8Binary);
    }

    #[test]
    fn open_access_mode_uses_simple_and_tcl_list_grammars() {
        for access in ["wb", "rb+", "r+b", "RDWR BINARY", "WRONLY {BINARY}"] {
            let resolved = resolve_open_access_mode(TclVersion::V9_0, access)
                .expect("valid binary access mode");
            assert!(resolved.is_binary(), "{access:?}");
        }
        let list = resolve_open_access_mode(TclVersion::V9_0, "RDWR CREAT TRUNC")
            .expect("valid access list");
        assert!(list.is_readable());
        assert!(list.is_writable());
        assert!(list.creates());
        assert!(list.truncates());
        assert!(!list.appends());
        assert!(!list.is_exclusive());
        assert!(!list.is_binary());

        let illegal =
            resolve_open_access_mode(TclVersion::V9_0, "brw").expect_err("illegal simple mode");
        assert_eq!(illegal.error_code(), Some("TCL OPENMODE INVALID"));
        let unknown = resolve_open_access_mode(TclVersion::V9_0, "WRONLY BAD")
            .expect_err("unknown list flag");
        assert_eq!(unknown.error_code(), Some("TCL OPENMODE INVALID"));
        assert!(
            resolve_open_access_mode(TclVersion::V9_0, "RDONLY WRONLY")
                .expect_err("conflicting list flags")
                .message()
                .contains("cannot be combined")
        );
        assert_eq!(
            resolve_open_access_mode(TclVersion::V9_0, "BINARY")
                .expect_err("missing direction")
                .message(),
            "access mode must include either RDONLY, RDWR, or WRONLY"
        );

        let eight = resolve_open_access_mode(TclVersion::V8_6, "RDONLY WRONLY")
            .expect("Tcl 8 uses the last direction flag");
        assert!(!eight.is_readable());
        assert!(eight.is_writable());
        let eight_unknown = resolve_open_access_mode(TclVersion::V8_6, "WRONLY BAD")
            .expect_err("unknown Tcl 8 list flag");
        assert_eq!(eight_unknown.error_code(), None);

        let malformed_nine = resolve_open_access_mode(TclVersion::V9_0, "{RDONLY")
            .expect_err("malformed Tcl 9 access list");
        assert_eq!(malformed_nine.error_code(), Some("TCL OPENMODE INVALID"));
        let malformed_eight = resolve_open_access_mode(TclVersion::V8_6, "{RDONLY")
            .expect_err("malformed Tcl 8 access list");
        assert_eq!(malformed_eight.error_code(), Some("TCL VALUE LIST BRACE"));
    }

    #[test]
    fn opaque_invalid_utf8_remains_byte_exact_on_a_utf8_channel() {
        let mut config = ChannelConfig::standard(TclVersion::V9_0, SystemEncoding::Utf8, "stdout");
        assert_eq!(
            encode_output_bytes(&[0xff, b'\n', 0x80], true, &mut config).bytes,
            [0xff, b'\n', 0x80, b'\n']
        );
    }

    #[test]
    fn replace_profile_and_crlf_translation_apply_to_all_newlines() {
        let mut config = ChannelConfig {
            encoding: ChannelEncoding::Named(SystemEncoding::Ascii.into()),
            profile: EncodingProfile::Replace,
            direction: ChannelDirection::Output,
            input_translation: OutputTranslation::Auto,
            translation: OutputTranslation::CrLf,
            input_end: None,
            output_end: None,
            blocking: true,
            buffering: Buffering::Full,
            buffer_size: BUFFER_SIZE,
            version: TclVersion::V9_0,
            output: EncodeState::default(),
        };
        assert_eq!(
            encode_output("A\u{178}\nB", true, &mut config).bytes,
            b"A?\r\nB\r\n"
        );
    }

    #[test]
    fn a_table_channel_writes_its_bytes_and_fallback() {
        let mut config = ChannelConfig::file(
            TclVersion::V9_0,
            SystemEncoding::Utf8,
            ChannelDirection::Output,
        );
        config
            .set_encoding(TclVersion::V9_0, "ebcdic")
            .expect("ebcdic");
        assert_eq!(config_value(ConfigOption::Encoding, config), "ebcdic");
        config.profile = EncodingProfile::Replace;
        assert_eq!(
            encode_output("AB\u{4e2d}", false, &mut config).bytes,
            [0xc1, 0xc2, 0x6f]
        );
        config.profile = EncodingProfile::Strict;
        let strict = encode_output("A\u{4e2d}", false, &mut config);
        assert_eq!(strict.bytes, [0xc1]);
        assert!(strict.error.is_some());
    }

    /// tclsh 8.4.20 / 8.6.18 / 9.0.5 writing `a\U0001F600b`.
    #[test]
    fn a_single_byte_channel_replaces_each_character_the_release_addresses() {
        let write = |version, encoding| {
            let mut config =
                ChannelConfig::file(version, SystemEncoding::Utf8, ChannelDirection::Output);
            config.set_encoding(version, encoding).unwrap();
            config.profile = EncodingProfile::Tcl8;
            encode_output("a\u{1F600}b", false, &mut config).bytes
        };
        assert_eq!(write(TclVersion::V8_4, "iso8859-1"), b"a\xF0\x9F\x98\x80b");
        assert_eq!(write(TclVersion::V8_4, "cp1252"), b"a\xF0???b");
        assert_eq!(write(TclVersion::V8_6, "cp1252"), b"a??b");
        assert_eq!(write(TclVersion::V8_6, "ebcdic"), [0x81, 0x6F, 0x6F, 0x82]);
        assert_eq!(write(TclVersion::V8_6, "binary"), b"a\x3D\x00b");
        assert_eq!(write(TclVersion::V9_0, "cp1252"), b"a?b");
        assert_eq!(write(TclVersion::V8_6, "utf-8"), "a\u{1F600}b".as_bytes());
    }

    #[test]
    fn unicode_uses_native_endian_utf16() {
        let mut config = ChannelConfig {
            encoding: ChannelEncoding::Named(Encoding::UNICODE),
            profile: EncodingProfile::Strict,
            direction: ChannelDirection::Output,
            input_translation: OutputTranslation::Auto,
            translation: OutputTranslation::Lf,
            input_end: None,
            output_end: None,
            blocking: true,
            buffering: Buffering::Full,
            buffer_size: BUFFER_SIZE,
            version: TclVersion::V9_0,
            output: EncodeState::default(),
        };
        let mut expected = Vec::new();
        expected.extend_from_slice(&u16::from(b'A').to_ne_bytes());
        expected.extend_from_slice(&0x0178_u16.to_ne_bytes());
        assert_eq!(
            encode_output("A\u{178}", false, &mut config).bytes,
            expected
        );
    }

    #[test]
    fn bidirectional_translation_retains_both_directions() {
        let mut config = ChannelConfig::file(
            TclVersion::V9_0,
            SystemEncoding::Utf8,
            ChannelDirection::Bidirectional,
        );
        assert_eq!(config.translation_value(), "auto lf");
        config.set_translation(TclVersion::V9_0, "cr {}").unwrap();
        assert_eq!(config.translation_value(), "cr lf");
        config
            .set_translation(TclVersion::V9_0, "binary {}")
            .unwrap();
        assert_eq!(config.translation_value(), "lf lf");
        assert_eq!(config.encoding, ChannelEncoding::Named(Encoding::ISO8859_1));
    }

    #[test]
    fn bidirectional_translation_commits_each_direction_in_order() {
        let mut config = ChannelConfig::file(
            TclVersion::V9_0,
            SystemEncoding::Utf8,
            ChannelDirection::Bidirectional,
        );
        assert!(
            config
                .set_translation(TclVersion::V9_0, "cr invalid")
                .is_err()
        );
        assert_eq!(config.translation_value(), "cr lf");
    }
}
