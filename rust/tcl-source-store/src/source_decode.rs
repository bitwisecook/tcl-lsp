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

//! Read and decode Tcl source while retaining the byte-level evidence.
//!
//! The default decoder replaces ill-formed UTF-8 with U+FFFD and records
//! the original byte offset and the replacement's position in the text.
//! A BOM or interleaved NULs can identify bytes unsuitable for analysis.
//! A report records those observations without guessing the exact encoding.

/// How a byte sequence failed to be UTF-8.  Purely descriptive — every class
/// is reported the same way; the class is what tells a user whether they are
/// looking at a truncated file, a mislabelled legacy encoding, or something
/// deliberately crafted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Utf8Fault {
    /// A multi-byte sequence ran off the end of the file, or was cut short by
    /// a byte that cannot continue it. Usually a truncated download or a
    /// buffer split mid-character.
    Truncated,
    /// A codepoint encoded in more bytes than the minimum (`\xc0\xaf` for
    /// `/`). Byte filters and decoded character checks can disagree.
    Overlong,
    /// A UTF-16 surrogate half (`U+D800`-`U+DFFF`) encoded directly — CESU-8 /
    /// WTF-8. Produced by naive UTF-16 → UTF-8 conversion; not valid UTF-8.
    Surrogate,
    /// A lead byte that cannot start any valid sequence (`\xf5`-`\xff`, above
    /// the `U+10FFFF` ceiling).
    OutOfRange,
    /// A continuation byte (`\x80`-`\xbf`) with no lead byte before it —
    /// the signature of a file spliced mid-character, or of legacy 8-bit text.
    StrayContinuation,
}

impl Utf8Fault {
    /// A short human-readable label for the message.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Truncated => "truncated multi-byte sequence",
            Self::Overlong => "overlong encoding",
            Self::Surrogate => "lone surrogate (CESU-8/WTF-8)",
            Self::OutOfRange => "out-of-range lead byte",
            Self::StrayContinuation => "stray continuation byte",
        }
    }
}

/// The first ill-formed sequence found in a byte buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utf8Error {
    /// Offset of the first ill-formed byte, in the **original** buffer.
    pub byte_offset: usize,
    /// Offset of the `U+FFFD` inserted for this fault in the decoded text.
    ///
    /// This is recorded at the byte-to-text boundary rather than recovered by
    /// searching the decoded string: a valid source file may already contain
    /// a literal `U+FFFD` before the decoder has to insert one.
    pub replacement_text_offset: usize,
    /// How it was ill-formed.
    pub fault: Utf8Fault,
}

/// A non-UTF-8 encoding family [`decode_source`] recognised well enough to
/// refuse the file. Never a claim about the *exact* encoding — see the module
/// docs on what is deliberately not guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NonTextEncoding {
    /// A `FF FE` / `FE FF` byte-order mark.
    Utf16Bom,
    /// A `FF FE 00 00` / `00 00 FE FF` byte-order mark.
    Utf32Bom,
    /// No BOM, but NUL bytes at a density no UTF-8 text has — the signature of
    /// BOM-less UTF-16 holding mostly-ASCII content.
    NulInterleaved,
}

impl NonTextEncoding {
    /// A short human-readable label for the message.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Utf16Bom => "a UTF-16 byte-order mark",
            Self::Utf32Bom => "a UTF-32 byte-order mark",
            Self::NulInterleaved => "NUL bytes interleaved through the text (BOM-less UTF-16?)",
        }
    }
}

/// What [`decode_source`] had to substitute, if anything. An all-`None`
/// report is the proof that the decoded text *is* the bytes on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DecodeReport {
    /// The first ill-formed sequence, if the buffer was not valid UTF-8.
    pub first_error: Option<Utf8Error>,
    /// How many ill-formed sequences there were in total (each became one
    /// `U+FFFD`). Zero exactly when `first_error` is `None`.
    pub error_count: usize,
    /// Set when the buffer does not look like UTF-8 text at all.
    pub non_text: Option<NonTextEncoding>,
    /// The encoding that produced the decoded text: `Auto` for the default
    /// UTF-8 reading, or the declared script encoding it was decoded with.
    pub encoding: tcl_cmd_core::encoding::ScriptEncoding,
}

impl DecodeReport {
    /// Whether the decoded text faithfully represents the bytes it came from.
    #[must_use]
    pub const fn is_faithful(&self) -> bool {
        self.first_error.is_none() && self.non_text.is_none()
    }

    /// Whether consumers must abstain from analysing the decoded text.
    ///
    /// This is a property of the byte evidence, not of whether the user chose
    /// to display W109. Disabling that diagnostic may hide the explanation,
    /// but it must never turn mis-decoded UTF-16/UTF-32 bytes into analysable
    /// Tcl source.
    #[must_use]
    pub const fn requires_abstention(&self) -> bool {
        self.non_text.is_some()
    }
}

/// Minimum NUL count for the interleaved-NUL encoding signature to apply at
/// all. Mostly-ASCII UTF-16 is about 50% NUL, so the 25% integer threshold
/// below remains conservative; the floor stops a two-byte file qualifying.
const NUL_COUNT_FLOOR: usize = 8;

/// Decode source bytes to text, reporting everything that had to be
/// substituted.
///
/// This is **the** byte → `String` boundary for Tcl source: the CLI's file
/// reader and the LSP's workspace scan both go through it, so neither can
/// re-introduce a silent lossy read.
///
/// The decode itself never fails. Valid UTF-8 is returned unchanged (and
/// without a copy of the validation work being repeated); anything else is
/// decoded lossily *after* being described.
///
/// ```
/// use tcl_source_store::source_decode::{Utf8Fault, decode_source};
///
/// // Valid UTF-8 round-trips with an empty report.
/// let (text, report) = decode_source("puts «héllo»\n".as_bytes());
/// assert_eq!(text, "puts «héllo»\n");
/// assert!(report.is_faithful());
///
/// // An overlong encoding of `/` is named, not silently replaced.
/// let (text, report) = decode_source(b"puts \xc0\xaf\n");
/// assert_eq!(text, "puts \u{fffd}\u{fffd}\n");
/// let err = report.first_error.expect("ill-formed");
/// assert_eq!(err.byte_offset, 5);
/// assert_eq!(err.fault, Utf8Fault::Overlong);
/// ```
#[must_use]
pub fn decode_source(bytes: &[u8]) -> (String, DecodeReport) {
    let non_text = detect_non_text(bytes);
    let Ok(text) = core::str::from_utf8(bytes) else {
        let (first_error, error_count) = scan_utf8_errors(bytes);
        return (
            String::from_utf8_lossy(bytes).into_owned(),
            DecodeReport {
                first_error,
                error_count,
                non_text,
                ..DecodeReport::default()
            },
        );
    };
    (
        text.to_owned(),
        DecodeReport {
            first_error: None,
            error_count: 0,
            non_text,
            ..DecodeReport::default()
        },
    )
}

/// The UTF-8 encoding, for matching a declared [`tcl_cmd_core::encoding::ScriptEncoding`].
pub const SCRIPT_UTF8: tcl_cmd_core::encoding::SystemEncoding =
    tcl_cmd_core::encoding::SystemEncoding::Utf8;

/// Decode source bytes with the declared script encoding
/// (`tclLsp.sourceEncoding`), so the text is the text the target reads.
/// `Auto` and a declared `utf-8` take [`decode_source`]'s reading; another
/// declared encoding converts each byte through the shared codec owner
/// ([`tcl_cmd_core::encoding::convert_from`]), as Tcl 8's script reader does.
/// The report records which encoding produced the text.
#[must_use]
pub fn decode_source_as(
    bytes: &[u8],
    encoding: tcl_cmd_core::encoding::ScriptEncoding,
) -> (String, DecodeReport) {
    use tcl_cmd_core::encoding::ScriptEncoding;
    use tcl_cmd_core::encoding::SystemEncoding;
    let (text, report) = match encoding {
        ScriptEncoding::Auto | ScriptEncoding::Declared(SystemEncoding::Utf8) => {
            decode_source(bytes)
        }
        ScriptEncoding::Declared(declared) => {
            let converted = tcl_cmd_core::encoding::convert_from(
                bytes,
                declared,
                tcl_dialect::TclVersion::V8_6,
                tcl_cmd_core::channel::EncodingProfile::Tcl8,
            );
            (
                converted.value,
                DecodeReport {
                    non_text: detect_non_text(bytes),
                    ..DecodeReport::default()
                },
            )
        }
    };
    (text, DecodeReport { encoding, ..report })
}

/// Encode source text back to bytes in the declared script encoding, the
/// inverse of [`decode_source_as`] for text it produced. `Auto` and `utf-8`
/// give UTF-8.
///
/// # Errors
///
/// The first character the declared encoding cannot hold.
pub fn encode_source_as(
    text: &str,
    encoding: tcl_cmd_core::encoding::ScriptEncoding,
) -> Result<Vec<u8>, char> {
    let tcl_cmd_core::encoding::ScriptEncoding::Declared(declared) = encoding else {
        return Ok(text.as_bytes().to_vec());
    };
    let converted = tcl_cmd_core::encoding::convert_to(
        text,
        declared,
        tcl_dialect::TclVersion::V8_6,
        tcl_cmd_core::channel::EncodingProfile::Strict,
    );
    match converted.failure {
        None => Ok(converted.value),
        Some(_) => Err(text
            .chars()
            .nth(converted.value.len())
            .unwrap_or(char::REPLACEMENT_CHARACTER)),
    }
}

/// Read a source file and decode it through [`decode_source`].
///
/// The reason to prefer this over `std::fs::read_to_string` for *source* is
/// that `read_to_string` fails outright on ill-formed UTF-8, and every call
/// site in a language server ends that failure with `.ok()?` — so a file with
/// one bad byte disappears from the workspace index entirely, taking its
/// procedures, its `source` edges and its symbols with it, and the user is
/// told nothing. Reading through the lossy decoder keeps the file in the
/// index and keeps the reason for it in [`DecodeReport`].
///
/// # Errors
///
/// Propagates the underlying I/O error. Decoding itself never fails.
pub fn read_source_file(path: &std::path::Path) -> std::io::Result<(String, DecodeReport)> {
    Ok(decode_source(&std::fs::read(path)?))
}

/// Read a source file and decode it with the declared script encoding
/// ([`decode_source_as`]).
///
/// # Errors
///
/// Propagates the underlying I/O error. Decoding itself never fails.
pub fn read_source_file_as(
    path: &std::path::Path,
    encoding: tcl_cmd_core::encoding::ScriptEncoding,
) -> std::io::Result<(String, DecodeReport)> {
    Ok(decode_source_as(&std::fs::read(path)?, encoding))
}

/// Recognise a buffer that is not UTF-8 text at all, from its BOM or its NUL
/// density. Deliberately conservative: a file with a handful of NULs in
/// otherwise-valid UTF-8 is real (if odd) text and must not be refused.
fn detect_non_text(bytes: &[u8]) -> Option<NonTextEncoding> {
    // UTF-32 BOMs are checked first: `FF FE 00 00` also starts with the
    // UTF-16LE BOM, so testing UTF-16 first would mislabel it.
    if bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00]) || bytes.starts_with(&[0x00, 0x00, 0xFE, 0xFF])
    {
        return Some(NonTextEncoding::Utf32Bom);
    }
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return Some(NonTextEncoding::Utf16Bom);
    }
    // A fold rather than `filter(..).count()`: the latter is the shape
    // `clippy::naive_bytecount` flags, and its suggested fix is a new
    // dependency this crate does not need for one count on a cold path.
    let nuls = bytes.iter().fold(0usize, |n, &b| n + usize::from(b == 0));
    (nuls >= NUL_COUNT_FLOOR && nuls >= bytes.len().div_ceil(4))
        .then_some(NonTextEncoding::NulInterleaved)
}

/// Walk `bytes`, classifying the first ill-formed sequence and counting them
/// all. Only reached when `from_utf8` has already said the buffer is invalid.
fn scan_utf8_errors(bytes: &[u8]) -> (Option<Utf8Error>, usize) {
    let mut first = None;
    let mut count = 0usize;
    let mut rest = bytes;
    let mut base = 0usize;
    loop {
        match core::str::from_utf8(rest) {
            Ok(_) => return (first, count),
            Err(e) => {
                let at = base + e.valid_up_to();
                count += 1;
                if first.is_none() {
                    first = Some(Utf8Error {
                        byte_offset: at,
                        // `at` follows a completely valid UTF-8 prefix. The
                        // lossy decoder copies that prefix byte-for-byte, so
                        // its first inserted replacement starts at the same
                        // byte offset in the decoded `String`. Keep the text
                        // offset as explicit evidence so range construction
                        // never has to guess from the string's contents.
                        replacement_text_offset: at,
                        fault: classify_fault(&bytes[at..]),
                    });
                }
                // `error_len() == None` means "ran off the end": nothing left
                // to scan, so the count is final.
                let Some(skip) = e.error_len() else {
                    return (first, count);
                };
                let consumed = e.valid_up_to() + skip;
                base += consumed;
                rest = &rest[consumed..];
            }
        }
    }
}

/// Classify the ill-formed sequence starting at `at[0]`.
///
/// The lead byte — and, where the lead byte alone is not decisive, the byte
/// after it — picks the class, following the Unicode 15 well-formed
/// byte-sequence table (§3.9, Table 3-7). Anything left over is a well-formed
/// lead byte that was not followed by the continuation bytes it needs, which
/// is [`Utf8Fault::Truncated`] whether the file ran out or the next byte was
/// simply not a continuation.
fn classify_fault(at: &[u8]) -> Utf8Fault {
    let Some(&lead) = at.first() else {
        return Utf8Fault::Truncated;
    };
    let next = at.get(1).copied();
    match lead {
        0x80..=0xBF => Utf8Fault::StrayContinuation,
        // C0/C1 can only ever encode a codepoint that fits in one byte.
        0xC0 | 0xC1 => Utf8Fault::Overlong,
        // E0 A0..BF is the shortest 3-byte form; E0 80..9F is overlong.
        0xE0 if matches!(next, Some(0x80..=0x9F)) => Utf8Fault::Overlong,
        // ED A0..BF encodes U+D800..U+DFFF — the surrogate range.
        0xED if matches!(next, Some(0xA0..=0xBF)) => Utf8Fault::Surrogate,
        // F0 90..BF is the shortest 4-byte form; F0 80..8F is overlong.
        0xF0 if matches!(next, Some(0x80..=0x8F)) => Utf8Fault::Overlong,
        // F4 90..BF would exceed U+10FFFF, as does any lead byte above F4.
        0xF4 if matches!(next, Some(0x90..=0xBF)) => Utf8Fault::OutOfRange,
        0xF5..=0xFF => Utf8Fault::OutOfRange,
        _ => Utf8Fault::Truncated,
    }
}

/// Whether the caller should **abstain** from analysing beyond the encoding
/// diagnostics — true exactly when the byte report identifies non-UTF-8 text.
///
/// Abstention here is a positive answer, not a silent degradation: the file
/// gets one accurate diagnostic saying it is not UTF-8, instead of dozens of
/// findings about characters that are decoding artefacts.
///
/// The *rule* is [`DecodeReport::requires_abstention`], and it has only ever
/// had one implementation — this is its `Option`-lifting form, for the many
/// callers that hold an `Option<&DecodeReport>` because a document may not
/// have been decoded through this boundary at all. A caller holding a report
/// outright (the CLI's `InputDocument::abstains_on_encoding`) asks the rule
/// directly. Every surface that abstains goes through one of those two, so
/// the editor and the CLI cannot drift — which is what
/// `docs/design/contracts/lsp-diagnostics-publication.md` § Encoding
/// integrity and abstention requires (#2122).
#[must_use]
pub fn should_abstain(report: Option<&DecodeReport>) -> bool {
    report.is_some_and(DecodeReport::requires_abstention)
}

#[cfg(test)]
mod tests;
