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

use tcl_dialect::{StringCharacterModel, TclVersion};
use tcl_platform::SystemEncoding;
use tcl_syntax::text::TclText;

use crate::CmdError;
use crate::encoding::{Encoding, TableEncoding};

/// Tcl's structured POSIX identity for a channel conversion failure.
pub const EILSEQ_ERROR_CODE: &str =
    "POSIX EILSEQ {invalid or incomplete multibyte or wide character}";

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

/// Encodings implemented by the native runtimes' channel boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelEncoding {
    Utf8,
    Iso88591,
    Ascii,
    Unicode,
    /// Tcl 8's `binary` pseudo-encoding (low eight bits of each character).
    Tcl8Binary,
    /// A single-byte table from C Tcl's catalogue.
    Table(TableEncoding),
}

impl ChannelEncoding {
    /// Canonical Tcl spelling returned by `fconfigure -encoding`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Iso88591 => "iso8859-1",
            Self::Ascii => "ascii",
            Self::Unicode => "unicode",
            Self::Tcl8Binary => "binary",
            Self::Table(table) => table.name(),
        }
    }

    fn from_system(encoding: SystemEncoding) -> Self {
        match encoding {
            SystemEncoding::Utf8 => Self::Utf8,
            SystemEncoding::Iso88591 => Self::Iso88591,
            SystemEncoding::Ascii => Self::Ascii,
            SystemEncoding::Unicode => Self::Unicode,
        }
    }

    /// The conversion a channel in this encoding applies; Tcl 8's `binary`
    /// reads each byte as the character of the same value.
    const fn conversion(self) -> Encoding {
        match self {
            Self::Utf8 => Encoding::System(SystemEncoding::Utf8),
            Self::Ascii => Encoding::System(SystemEncoding::Ascii),
            Self::Unicode => Encoding::System(SystemEncoding::Unicode),
            Self::Iso88591 | Self::Tcl8Binary => Encoding::System(SystemEncoding::Iso88591),
            Self::Table(table) => Encoding::Table(table),
        }
    }
}

/// Resolve an exact supported name for `encoding system`.
///
/// # Errors
/// An unknown encoding, with Tcl's structured lookup identity.
pub fn resolve_system_encoding(value: &str) -> Result<SystemEncoding, CmdError> {
    match value {
        "utf-8" => Ok(SystemEncoding::Utf8),
        "" | "iso8859-1" => Ok(SystemEncoding::Iso88591),
        "ascii" => Ok(SystemEncoding::Ascii),
        "unicode" => Ok(SystemEncoding::Unicode),
        _ => Err(CmdError::with_error_code(
            format!("unknown encoding \"{value}\""),
            tcl_syntax::list::join_list(["TCL", "LOOKUP", "ENCODING", value]),
        )),
    }
}

fn resolve_channel_encoding(version: TclVersion, value: &str) -> Result<ChannelEncoding, CmdError> {
    match value {
        "" | "binary" if version < TclVersion::V9_0 => Ok(ChannelEncoding::Tcl8Binary),
        "" | "binary" => Err(CmdError::new(format!(
            "unknown encoding \"{value}\": No longer supported.\n\tplease use either \"-translation binary\" or \"-encoding iso8859-1\""
        ))),
        _ => match crate::encoding::resolve_encoding(version, value)? {
            Encoding::System(encoding) => Ok(ChannelEncoding::from_system(encoding)),
            Encoding::Table(table) => Ok(ChannelEncoding::Table(table)),
        },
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
    system_encoding: SystemEncoding,
    explicit: Option<&str>,
) -> Result<SourceText<'a>, CmdError> {
    let encoding = match explicit {
        Some(name) => resolve_channel_encoding(version, name)?.conversion(),
        None if version < TclVersion::V9_0 => system_encoding.into(),
        None => SystemEncoding::Utf8.into(),
    };
    let strip_bom = matches!(
        encoding,
        Encoding::System(SystemEncoding::Utf8 | SystemEncoding::Unicode)
    );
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

    let profile = if version < TclVersion::V9_0 {
        EncodingProfile::Tcl8
    } else {
        EncodingProfile::Strict
    };
    let converted = crate::encoding::convert_text_from(scan.bytes, encoding, version, profile);
    if converted.failure.is_some() {
        return Err(CmdError::with_error_code(
            format!("couldn't read file \"{path}\": {EILSEQ_REASON}"),
            EILSEQ_ERROR_CODE,
        ));
    }
    Ok(SourceText::Converted(normalise_converted_source(
        converted.value,
        strip_bom,
    )))
}

struct SourceScan<'a> {
    bytes: &'a [u8],
    has_cr: bool,
    needs_conversion: bool,
}

fn scan_source(bytes: &[u8], encoding: Encoding, version: TclVersion) -> SourceScan<'_> {
    const CHUNK_BYTES: usize = 256;
    if encoding == Encoding::System(SystemEncoding::Unicode) {
        let end = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .position(|&unit| u16::from_ne_bytes(unit) == 0x1a)
            .map_or(bytes.len(), |index| index * 2);
        return SourceScan {
            bytes: &bytes[..end],
            has_cr: false,
            needs_conversion: true,
        };
    }

    // The EOF character is U+001A after decoding, not the raw byte 0x1a.
    let eof = match encoding {
        Encoding::Table(table) => table.table().eof_byte(),
        Encoding::System(_) => Some(0x1a),
    };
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
        Encoding::System(SystemEncoding::Utf8) => {
            version < TclVersion::V8_6 && bytes.iter().any(|&byte| byte >= 0xf0)
        }
        Encoding::System(SystemEncoding::Iso88591 | SystemEncoding::Ascii) => !bytes.is_ascii(),
        Encoding::System(SystemEncoding::Unicode) => true,
        Encoding::Table(table) => !(table.table().keeps_ascii() && bytes.is_ascii()),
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

/// Decode bytes leniently under the specified system encoding.
///
/// UTF-8 is read leniently, an invalid byte becoming U+FFFD; ISO-8859-1 maps
/// each byte to the scalar of the same value; ASCII keeps the low seven bits'
/// scalars and reads anything above as `?`, the character the encoding's table
/// substitutes; Unicode is native-endian UTF-16, a trailing odd byte and an
/// unpaired surrogate each becoming U+FFFD.
#[must_use]
pub fn decode_text(bytes: &[u8], encoding: SystemEncoding) -> String {
    match encoding {
        SystemEncoding::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
        SystemEncoding::Iso88591 => bytes.iter().copied().map(char::from).collect(),
        SystemEncoding::Ascii => bytes
            .iter()
            .map(|&byte| if byte < 0x80 { char::from(byte) } else { '?' })
            .collect(),
        SystemEncoding::Unicode => {
            let units = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .copied()
                .map(u16::from_ne_bytes);
            let mut text: String = char::decode_utf16(units)
                .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect();
            if bytes.len() % 2 == 1 {
                text.push(char::REPLACEMENT_CHARACTER);
            }
            text
        }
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

/// The mutable output-affecting configuration of one Tcl channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelConfig {
    pub encoding: ChannelEncoding,
    pub profile: EncodingProfile,
    pub direction: ChannelDirection,
    pub input_translation: OutputTranslation,
    /// The output direction consumed by [`encode_output`].
    pub translation: OutputTranslation,
    /// How the release addresses characters: a single-byte encoding replaces
    /// each one, so an 8.6 supplementary character takes two fallbacks.
    pub characters: StringCharacterModel,
}

impl ChannelConfig {
    /// Tcl defaults for a standard channel.  Standard error is replace-mode;
    /// Tcl 9's other standard channels are strict.  Input retains `auto`
    /// translation while output channels are normalised to the platform EOL.
    #[must_use]
    pub fn standard(version: TclVersion, system: SystemEncoding, name: &str) -> Self {
        let profile = if version < TclVersion::V9_0 {
            EncodingProfile::Tcl8
        } else if name == "stderr" {
            EncodingProfile::Replace
        } else {
            EncodingProfile::Strict
        };
        Self {
            encoding: ChannelEncoding::from_system(system),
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
            characters: version.string_character_model(),
        }
    }

    /// Tcl defaults for a newly opened file channel.
    #[must_use]
    pub fn file(version: TclVersion, system: SystemEncoding, direction: ChannelDirection) -> Self {
        Self {
            encoding: ChannelEncoding::from_system(system),
            profile: if version >= TclVersion::V9_0 {
                EncodingProfile::Strict
            } else {
                EncodingProfile::Tcl8
            },
            direction,
            input_translation: OutputTranslation::Auto,
            translation: platform_translation(),
            characters: version.string_character_model(),
        }
    }

    /// Tcl defaults for a channel opened with one normalised access mode.
    #[must_use]
    pub fn for_open_access(
        version: TclVersion,
        system: SystemEncoding,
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

    /// Apply an exact Tcl encoding name.
    ///
    /// # Errors
    /// An unknown encoding, including Tcl 9's removed empty/`binary` spellings.
    pub fn set_encoding(&mut self, version: TclVersion, value: &str) -> Result<(), CmdError> {
        self.encoding = resolve_channel_encoding(version, value)?;
        Ok(())
    }

    /// Apply an exact Tcl 9 conversion profile name.
    ///
    /// # Errors
    /// A non-profile spelling.
    pub fn set_profile(&mut self, value: &str) -> Result<(), CmdError> {
        self.profile = resolve_profile(value)?;
        Ok(())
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
                self.encoding = if version >= TclVersion::V9_0 {
                    ChannelEncoding::Iso88591
                } else {
                    ChannelEncoding::Tcl8Binary
                };
            }
        }
        if let Some(output) = output
            && self.direction != ChannelDirection::Input
        {
            self.translation = parse_translation(output, false)?;
            if output == "binary" {
                self.encoding = if version >= TclVersion::V9_0 {
                    ChannelEncoding::Iso88591
                } else {
                    ChannelEncoding::Tcl8Binary
                };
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
    if let Some(simple) = resolve_simple_open_access(access) {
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
}

impl StandardChannelConfigs {
    /// Construct the standard handles for one Tcl release and system encoding.
    #[must_use]
    pub fn new(version: TclVersion, system: SystemEncoding) -> Self {
        Self {
            stdin: ChannelConfig::standard(version, system, "stdin"),
            stdout: ChannelConfig::standard(version, system, "stdout"),
            stderr: ChannelConfig::standard(version, system, "stderr"),
        }
    }

    /// Read a standard handle's configuration by its Tcl channel name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<ChannelConfig> {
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

/// Query one resolved `fconfigure` option.
#[must_use]
pub fn config_value(option: ConfigOption, name: &str, config: ChannelConfig) -> String {
    match option {
        ConfigOption::Blocking => "1".to_owned(),
        ConfigOption::Buffering => channel_buffering(name).to_owned(),
        ConfigOption::BufferSize => "4096".to_owned(),
        ConfigOption::Encoding => config.encoding.as_str().to_owned(),
        ConfigOption::EofChar => String::new(),
        ConfigOption::Profile => config.profile.as_str().to_owned(),
        ConfigOption::Translation => config.translation_value(),
    }
}

/// Query the complete `fconfigure` option/value list for one channel.
#[must_use]
pub fn config_list(version: TclVersion, name: &str, config: ChannelConfig) -> String {
    let mut result = format!(
        "-blocking 1 -buffering {} -buffersize 4096 -encoding {} -eofchar {{}}",
        channel_buffering(name),
        config.encoding.as_str()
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
/// Options outside the byte-conversion subset are accepted for compatibility;
/// their operational backing remains the adapter's responsibility.
///
/// # Errors
/// An invalid encoding, conversion profile, or translation value.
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
        ConfigOption::Blocking
        | ConfigOption::Buffering
        | ConfigOption::BufferSize
        | ConfigOption::EofChar => Ok(()),
    }
}

fn channel_buffering(name: &str) -> &'static str {
    match name {
        "stdin" | "stdout" => "line",
        "stderr" => "none",
        _ => "full",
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
#[must_use]
pub fn encode_output(text: &str, newline: bool, config: ChannelConfig) -> EncodedOutput {
    if config.encoding == ChannelEncoding::Utf8 {
        return translate_utf8_bytes(text.as_bytes(), newline, config.translation);
    }
    encode_points(text.chars().map(u32::from), newline, config)
}

/// Encode Tcl value text, retaining isolated surrogates through UTF-8 and
/// UTF-16 channels.
#[must_use]
pub fn encode_text_output(
    text: &tcl_syntax::text::TclText,
    newline: bool,
    config: ChannelConfig,
) -> EncodedOutput {
    if config.encoding == ChannelEncoding::Utf8 {
        return encode_output_bytes(text.as_bytes(), newline, config);
    }
    encode_points(text.codepoints(), newline, config)
}

fn encode_points(
    points: impl IntoIterator<Item = u32>,
    newline: bool,
    config: ChannelConfig,
) -> EncodedOutput {
    let mut ending = config.translation.line_ending().bytes().map(u32::from);
    let line = [ending.next(), ending.next()];
    let single_byte = !matches!(
        config.encoding,
        ChannelEncoding::Utf8 | ChannelEncoding::Unicode
    );
    let translated = points
        .into_iter()
        .chain(newline.then_some(u32::from('\n')))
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
            let count = if single_byte {
                config.characters.address_codepoint(point, &mut units)
            } else {
                1
            };
            units.into_iter().take(count)
        });
    let mut bytes = Vec::new();
    for point in translated {
        match config.encoding {
            ChannelEncoding::Utf8 => {
                let ch = char::from_u32(point).unwrap_or(char::REPLACEMENT_CHARACTER);
                bytes.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
            }
            ChannelEncoding::Iso88591 if point <= 0xff => {
                bytes.push(u8::try_from(point).expect("checked Latin-1 scalar"));
            }
            ChannelEncoding::Ascii if point <= 0x7f => {
                bytes.push(u8::try_from(point).expect("checked ASCII scalar"));
            }
            ChannelEncoding::Tcl8Binary => bytes.push(point.to_le_bytes()[0]),
            ChannelEncoding::Unicode => {
                if let Ok(unit) = u16::try_from(point) {
                    bytes.extend_from_slice(&unit.to_ne_bytes());
                } else {
                    let ch = char::from_u32(point).unwrap_or(char::REPLACEMENT_CHARACTER);
                    for unit in ch.encode_utf16(&mut [0; 2]) {
                        bytes.extend_from_slice(&unit.to_ne_bytes());
                    }
                }
            }
            ChannelEncoding::Table(table) if let Some(byte) = table.table().encode(point) => {
                bytes.push(byte);
            }
            ChannelEncoding::Iso88591 | ChannelEncoding::Ascii | ChannelEncoding::Table(_)
                if config.profile == EncodingProfile::Strict =>
            {
                return EncodedOutput {
                    bytes,
                    error: Some(CmdError::with_error_code(EILSEQ_REASON, EILSEQ_ERROR_CODE)),
                };
            }
            ChannelEncoding::Iso88591 | ChannelEncoding::Ascii => bytes.push(b'?'),
            ChannelEncoding::Table(table) => bytes.push(table.table().fallback()),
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
pub fn encode_output_bytes(bytes: &[u8], newline: bool, config: ChannelConfig) -> EncodedOutput {
    if let Ok(text) = core::str::from_utf8(bytes) {
        return encode_output(text, newline, config);
    }
    if config.encoding != ChannelEncoding::Utf8 {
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

    #[test]
    fn source_uses_the_release_utf8_character_model() {
        let source = "set value {𝄞}";
        for version in [TclVersion::V8_4, TclVersion::V8_5] {
            let text = decode_source_text(
                source.as_bytes(),
                "source.tcl",
                version,
                SystemEncoding::Utf8,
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
                SystemEncoding::Utf8,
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
                SystemEncoding::Utf8,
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
                SystemEncoding::Utf8,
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
    fn a_files_bytes_decode_under_the_encoding_it_is_read_as() {
        let latin1 = [b'a', 0xe9, b'z'];
        assert_eq!(decode_text(&latin1, SystemEncoding::Iso88591), "a\u{e9}z");
        assert_eq!(decode_text(&latin1, SystemEncoding::Utf8), "a\u{fffd}z");
        assert_eq!(decode_text(&latin1, SystemEncoding::Ascii), "a?z");
        assert_eq!(
            decode_text("a\u{e9}z".as_bytes(), SystemEncoding::Utf8),
            "a\u{e9}z"
        );
        let wide: Vec<u8> = "h\u{e9}\u{1f600}"
            .encode_utf16()
            .flat_map(u16::to_ne_bytes)
            .collect();
        assert_eq!(
            decode_text(&wide, SystemEncoding::Unicode),
            "h\u{e9}\u{1f600}"
        );
        assert_eq!(
            decode_text(&wide[..wide.len() - 1], SystemEncoding::Unicode),
            "h\u{e9}\u{fffd}\u{fffd}"
        );
        assert_eq!(decode_text(b"", SystemEncoding::Unicode), "");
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
        let config = ChannelConfig {
            encoding: ChannelEncoding::Iso88591,
            profile: EncodingProfile::Strict,
            direction: ChannelDirection::Output,
            input_translation: OutputTranslation::Auto,
            translation: OutputTranslation::Lf,
            characters: StringCharacterModel::UnicodeScalars,
        };
        let output = encode_output("A\u{178}B", true, config);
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
        assert_eq!(encode_output("ÿA", false, config).bytes, [0xff, b'A']);
        config.set_encoding(TclVersion::V9_0, "utf-8").unwrap();
        assert_eq!(encode_output("ÿA", false, config).bytes, [0xc3, 0xbf, b'A']);
    }

    #[test]
    fn system_and_channel_encoding_errors_retain_tcl_identity() {
        assert_eq!(resolve_system_encoding(""), Ok(SystemEncoding::Iso88591));
        let system = resolve_system_encoding("bogus").expect_err("unknown system encoding");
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
        let config = ChannelConfig::standard(TclVersion::V9_0, SystemEncoding::Utf8, "stdout");
        assert_eq!(
            encode_output_bytes(&[0xff, b'\n', 0x80], true, config).bytes,
            [0xff, b'\n', 0x80, b'\n']
        );
    }

    #[test]
    fn replace_profile_and_crlf_translation_apply_to_all_newlines() {
        let config = ChannelConfig {
            encoding: ChannelEncoding::Ascii,
            profile: EncodingProfile::Replace,
            direction: ChannelDirection::Output,
            input_translation: OutputTranslation::Auto,
            translation: OutputTranslation::CrLf,
            characters: StringCharacterModel::UnicodeScalars,
        };
        assert_eq!(
            encode_output("A\u{178}\nB", true, config).bytes,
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
        assert_eq!(
            config_value(ConfigOption::Encoding, "file1", config),
            "ebcdic"
        );
        config.profile = EncodingProfile::Replace;
        assert_eq!(
            encode_output("AB\u{4e2d}", false, config).bytes,
            [0xc1, 0xc2, 0x6f]
        );
        config.profile = EncodingProfile::Strict;
        let strict = encode_output("A\u{4e2d}", false, config);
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
            encode_output("a\u{1F600}b", false, config).bytes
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
        let config = ChannelConfig {
            encoding: ChannelEncoding::Unicode,
            profile: EncodingProfile::Strict,
            direction: ChannelDirection::Output,
            input_translation: OutputTranslation::Auto,
            translation: OutputTranslation::Lf,
            characters: StringCharacterModel::UnicodeScalars,
        };
        let mut expected = Vec::new();
        expected.extend_from_slice(&u16::from(b'A').to_ne_bytes());
        expected.extend_from_slice(&0x0178_u16.to_ne_bytes());
        assert_eq!(encode_output("A\u{178}", false, config).bytes, expected);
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
        assert_eq!(config.encoding, ChannelEncoding::Iso88591);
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
