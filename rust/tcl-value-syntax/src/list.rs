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

//! Tcl list grammar — `Tcl_SplitList` (split) and `Tcl_Merge` (join), the
//! canonical pair shared by the compiler's const-folder, the LSP, and the
//! runtime's list value type + `{*}` expansion.
//!
//! Re-derived from reference Tcl 9.0 `tmp/tcl9.0.4/generic/tclUtil.c`:
//! `Tcl_SplitList`/`TclFindElement`/`FindElement` for the split (including the
//! `literal` zero-copy flag and `TclCopyAndCollapse`), and
//! `Tcl_ScanElement`/`Tcl_ConvertElement` (`ConvertFlags`) for the join.
//!
//! Backslash decoding is **not** re-implemented here: bare/quoted elements that
//! need collapsing run through [`tcl_lexer::backslash_subst`] (the one canonical
//! decoder, matching `TclParseBackslash`).
//!
//! ## Split utilities
//!
//! [`find_element`] is the single grammar primitive; every splitter is a thin
//! layer over it, so callers should reach for one of these rather than hand-roll
//! another brace/quote/backslash scan:
//!
//! - [`split_list`] — decoded element *values* (`Tcl_SplitList`), strict.
//! - [`split_list_raw`] — verbatim element *text* (no backslash decode), strict —
//!   for re-emitting the original literal.
//! - [`split_list_lenient`] / [`split_list_raw_lenient`] — the same two, but
//!   returning the elements parsed before a malformed tail instead of `Err`.
//!
//! ## The list grammar (`FindElement`)
//!
//! - Leading/trailing element whitespace is space/tab/newline/CR/FF/VT (note:
//!   `;` is **not** a list separator — that is command syntax).
//! - `{braced}` elements group with **nested** braces and are taken **verbatim**
//!   (no substitution, no backslash collapse — `\}` etc. stay literal).
//! - `"quoted"` and bare elements have backslash escapes **collapsed**; a
//!   backslash escapes the next byte (so `\"`/`\{`/`\ ` do not terminate).
//! - A close brace/quote must be followed by element whitespace or end-of-input,
//!   else it is "list element in braces/quotes followed by ...".
//! - An unterminated `{`/`"` is "unmatched open brace/quote in list".

use std::borrow::Cow;
use std::ops::Range;

use tcl_dialect::EscapeSyntax;
use tcl_lexer::backslash_subst_in;

/// Materialise native Tcl concatenation without parsing or re-quoting lists.
/// Whitespace-only operands disappear; other operands are separated by one
/// space after their unescaped boundary whitespace is trimmed.
#[must_use]
pub fn concat_values<'a>(values: impl IntoIterator<Item = &'a str>) -> String {
    // Unicode inputs remain Unicode because trimming only removes ASCII bytes.
    String::from_utf8(concat_bytes(values.into_iter().map(str::as_bytes)))
        .expect("ASCII trimming preserves Unicode")
}

/// Byte-exact native Tcl concatenation, without parsing or re-quoting operands.
#[must_use]
pub fn concat_bytes<'a>(values: impl IntoIterator<Item = &'a [u8]>) -> Vec<u8> {
    let mut output = Vec::new();
    for value in values
        .into_iter()
        .map(trim_concat_bytes)
        .filter(|value| !value.is_empty())
    {
        if !output.is_empty() {
            output.push(b' ');
        }
        output.extend_from_slice(value);
    }
    output
}

/// Concatenate Jim string representations, including a separator before trailing empty inputs.
#[must_use]
pub fn concat_values_jim<'a>(values: impl IntoIterator<Item = &'a str>) -> String {
    String::from_utf8(concat_bytes_jim(values.into_iter().map(str::as_bytes)))
        .expect("ASCII trimming preserves Unicode")
}

/// Byte-exact pinned Jim concatenation. Native ASCII whitespace is trimmed;
/// the immediately preceding backslash protects trailing whitespace.
#[must_use]
pub fn concat_bytes_jim<'a>(values: impl IntoIterator<Item = &'a [u8]>) -> Vec<u8> {
    let values: Vec<_> = values.into_iter().collect();
    let mut output = Vec::new();
    for (position, value) in values.iter().enumerate() {
        let value = trim_concat_bytes(value);
        if !value.is_empty() {
            output.extend_from_slice(value);
            if position + 1 < values.len() {
                output.push(b' ');
            }
        }
    }
    output
}

/// Trim one native concatenation operand while retaining exact non-whitespace bytes.
#[must_use]
pub fn trim_concat_bytes(value: &[u8]) -> &[u8] {
    let mut start = 0;
    while start < value.len() && is_list_space(value[start]) {
        start += 1;
    }
    let mut end = value.len();
    while end > start && is_list_space(value[end - 1]) {
        if end > start + 1 && value[end - 2] == b'\\' {
            break;
        }
        end -= 1;
    }
    &value[start..end]
}

/// Unicode convenience view of the same native byte trim.
#[must_use]
pub fn trim_concat_element(value: &str) -> &str {
    std::str::from_utf8(trim_concat_bytes(value.as_bytes()))
        .expect("ASCII trimming preserves Unicode")
}

#[cfg(test)]
mod concat_tests {
    use super::concat_values;

    #[test]
    fn native_boundaries_preserve_escaped_whitespace_and_drop_empty_operands() {
        assert_eq!(concat_values(["\n a ", "", " b\t", ""]), "a b");
        assert_eq!(concat_values(["a\\ ", "b"]), "a\\  b");
        assert_eq!(concat_values(["a\\\\ ", "b"]), "a\\\\  b");
        assert_eq!(concat_values(["\u{a0}a\u{a0}", "b"]), "\u{a0}a\u{a0} b");
    }

    #[test]
    fn concatenated_comment_loses_the_fragment_boundary_newline() {
        assert_eq!(
            concat_values(["# comment\n", "set x 1"]),
            "# comment set x 1"
        );
    }
}

/// Why splitting a string as a Tcl list failed (the `tclUtil.c` error set).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListError {
    /// `unmatched open brace in list` — a `{` with no matching `}`.
    UnmatchedBrace,
    /// `unmatched open quote in list` — a `"` with no matching `"`.
    UnmatchedQuote,
    /// `list element in braces followed by "..." instead of space` — junk
    /// directly after a closing `}`.
    BraceFollowedByJunk,
    /// `list element in quotes followed by "..." instead of space` — junk
    /// directly after a closing `"`.
    QuoteFollowedByJunk,
}

impl ListError {
    /// The reference Tcl error message (prefix; callers append the offending
    /// fragment for the "...followed by" cases if they want byte-exact text).
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            ListError::UnmatchedBrace => "unmatched open brace in list",
            ListError::UnmatchedQuote => "unmatched open quote in list",
            ListError::BraceFollowedByJunk => "list element in braces followed by",
            ListError::QuoteFollowedByJunk => "list element in quotes followed by",
        }
    }

    /// The failure `message` is the complete message of: the fixed texts,
    /// or a `…followed by "X" instead of space` one.
    #[must_use]
    pub fn from_message(message: &str) -> Option<Self> {
        let fixed = [Self::UnmatchedBrace, Self::UnmatchedQuote];
        let junk = [Self::BraceFollowedByJunk, Self::QuoteFollowedByJunk];
        fixed
            .into_iter()
            .find(|error| message == error.message())
            .or_else(|| {
                junk.into_iter().find(|error| {
                    message.strip_prefix(error.message()).is_some_and(|rest| {
                        rest.starts_with(" \"") && rest.ends_with("\" instead of space")
                    })
                })
            })
    }

    /// Tcl's structured `-errorcode` for this list syntax failure.
    #[must_use]
    pub fn error_code(self) -> &'static str {
        match self {
            ListError::UnmatchedBrace => "TCL VALUE LIST BRACE",
            ListError::UnmatchedQuote => "TCL VALUE LIST QUOTE",
            ListError::BraceFollowedByJunk | ListError::QuoteFollowedByJunk => {
                "TCL VALUE LIST JUNK"
            }
        }
    }

    /// The complete error message retaining an original byte-valued list.
    #[must_use]
    pub fn full_message_bytes(self, source: &[u8]) -> Vec<u8> {
        if let Ok(source) = std::str::from_utf8(source) {
            return self.full_message(source).into_bytes();
        }
        let kind = match self {
            Self::BraceFollowedByJunk => "braces",
            Self::QuoteFollowedByJunk => "quotes",
            _ => return self.message().as_bytes().to_vec(),
        };
        let mut message = format!("list element in {kind} followed by \"").into_bytes();
        message.extend_from_slice(&source[junk_fragment_range(source)]);
        message.extend_from_slice(b"\" instead of space");
        message
    }

    /// The complete Tcl error message for splitting `src` as a list. For the
    /// `…followed by "X" instead of space` cases this surfaces the offending
    /// fragment `X` directly after the closing delimiter (`tclUtil.c`); the other
    /// cases are fixed text.
    #[must_use]
    pub fn full_message(self, src: &str) -> String {
        let kind = match self {
            ListError::BraceFollowedByJunk => "braces",
            ListError::QuoteFollowedByJunk => "quotes",
            _ => return self.message().to_string(),
        };
        let frag = junk_fragment(src);
        format!("list element in {kind} followed by \"{frag}\" instead of space")
    }
}

/// The junk text immediately after the closing delimiter of the element that
/// failed to parse — the `"X"` in `…followed by "X" instead of space`. Walks the
/// successfully-parsed prefix to the failing element, past its closing `}`/`"`,
/// and returns the run of non-whitespace bytes there (capped, matching C).
///
/// Public because the same fragment appears in the *dict*-worded form of these
/// errors (`dict element in braces followed by …`), which the WASM runtime
/// composes itself rather than taking [`ListError::full_message`] verbatim.
#[must_use]
pub fn junk_fragment(src: &str) -> String {
    let range = junk_fragment_range(src.as_bytes());
    let mut end = range.end;
    while end > range.start && !src.is_char_boundary(end) {
        end -= 1;
    }
    src.get(range.start..end).unwrap_or("").to_string()
}

fn junk_fragment_range(bytes: &[u8]) -> Range<usize> {
    let len = bytes.len();
    // The failing element begins where the last successful element left off.
    let mut start = 0;
    while let Ok(Some(el)) = find_element_bytes(bytes, start) {
        start = el.next;
    }
    let mut pos = start;
    while pos < len && is_list_space(bytes[pos]) {
        pos += 1;
    }
    // Walk to the delimiter that closes this element, honouring `\`-escapes and
    // brace nesting; the junk starts at the next byte.
    let junk = match bytes.get(pos) {
        Some(b'{') => {
            let mut depth = 1usize;
            pos += 1;
            while pos < len && depth > 0 {
                match bytes[pos] {
                    b'\\' if pos + 1 < len => pos += 1,
                    b'{' => depth += 1,
                    b'}' => depth -= 1,
                    _ => {}
                }
                pos += 1;
            }
            pos
        }
        Some(b'"') => {
            pos += 1;
            while pos < len && bytes[pos] != b'"' {
                pos += if bytes[pos] == b'\\' { 2 } else { 1 };
            }
            pos + 1 // past the closing quote
        }
        _ => return 0..0,
    };
    let end = (junk + 20).min(len);
    let mut p = junk;
    while p < end && !is_list_space(bytes[p]) {
        p += 1;
    }
    junk..p
}

/// One located list element: the interior byte range in the source, whether it
/// is `literal` (no backslash collapse needed — Tcl's `literal` flag), whether
/// it was written `{brace}`-delimited, and the offset to resume scanning at
/// (past trailing whitespace).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    /// Interior byte range (delimiters stripped).
    pub value: Range<usize>,
    /// `true` ⇒ take `s[value]` verbatim; `false` ⇒ collapse its backslashes.
    pub literal: bool,
    /// `true` when the element was written as `{…}`.  A braced element's
    /// value is its source text byte-for-byte at exactly `value`'s offsets —
    /// no escape ever collapses inside braces — which is what a consumer
    /// that re-parses the element *in place* (as script, as a nested list)
    /// and reports source spans back needs.  A bare or double-quoted element
    /// may be `literal` too (when it happens to contain no backslash), but
    /// that is a property of the one value, not of the shape.
    pub braced: bool,
    /// Resume offset for the next [`find_element`] call.
    pub next: usize,
}

/// Tcl list-element whitespace (`TclIsSpaceProcM`): space, tab, NL, CR, FF, VT.
#[inline]
#[must_use]
pub fn is_list_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// Locate the next list element in `s` at/after `start`. Returns `Ok(None)` when
/// only trailing whitespace remains. (`tclUtil.c:577`).
pub fn find_element(s: &str, start: usize) -> Result<Option<Element>, ListError> {
    find_element_bytes(s.as_bytes(), start)
}

/// Locate the next element in exact native string bytes. Delimiter and
/// whitespace parsing does not require a Unicode projection.
pub fn find_element_bytes(bytes: &[u8], start: usize) -> Result<Option<Element>, ListError> {
    let len = bytes.len();
    let mut pos = start;

    // Skip leading element whitespace.
    while pos < len && is_list_space(bytes[pos]) {
        pos += 1;
    }
    if pos >= len {
        return Ok(None);
    }

    let mut open_braces: usize = 0;
    let mut in_quotes = false;
    let mut literal = true;
    let braced = bytes[pos] == b'{';

    let elem_start = match bytes[pos] {
        b'{' => {
            open_braces = 1;
            pos += 1;
            pos
        }
        b'"' => {
            in_quotes = true;
            pos += 1;
            pos
        }
        _ => pos,
    };

    let size;
    loop {
        if pos >= len {
            if open_braces != 0 {
                return Err(ListError::UnmatchedBrace);
            }
            if in_quotes {
                return Err(ListError::UnmatchedQuote);
            }
            size = pos - elem_start;
            break;
        }
        match bytes[pos] {
            // Inside braces a `{` nests; outside, it is a literal char of a bare
            // element (the `_` arm).
            b'{' if open_braces != 0 => {
                open_braces += 1;
            }
            b'}' => {
                if open_braces == 1 {
                    size = pos - elem_start;
                    pos += 1;
                    if pos < len && !is_list_space(bytes[pos]) {
                        return Err(ListError::BraceFollowedByJunk);
                    }
                    break;
                } else if open_braces > 1 {
                    open_braces -= 1;
                }
                // open_braces == 0: literal `}` in a bare element.
            }
            // A closing quote ends a quoted element; outside quotes a `"` is a
            // literal char mid bare element (the `_` arm).
            b'"' if in_quotes => {
                size = pos - elem_start;
                pos += 1;
                if pos < len && !is_list_space(bytes[pos]) {
                    return Err(ListError::QuoteFollowedByJunk);
                }
                break;
            }
            b'\\' => {
                if open_braces == 0 {
                    // A backslash outside braces ⇒ the element needs collapsing.
                    literal = false;
                }
                if pos + 1 < len {
                    // `\<newline>` outside braces is the line-continuation
                    // escape: C `TclParseBackslash` collapses it AND the
                    // following run of spaces/tabs into a single space, so that
                    // whitespace belongs to the element and must not terminate
                    // it — `split_list("a\\\n b")` is one element `a b`, not two.
                    if open_braces == 0 && bytes[pos + 1] == b'\n' {
                        pos += 2;
                        while pos < len && matches!(bytes[pos], b' ' | b'\t') {
                            pos += 1;
                        }
                        continue;
                    }
                    // Skip the escaped byte so `\}` / `\"` / `\<space>` do not
                    // terminate. Only the immediately-following byte matters for
                    // boundary detection (longer escapes' trailing digits are
                    // plain text either way).
                    pos += 2;
                    continue;
                }
                // A trailing lone `\` falls through to EOF.
                pos += 1;
                continue;
            }
            ch if open_braces == 0 && !in_quotes && is_list_space(ch) => {
                size = pos - elem_start;
                break; // pos stays at the separator; trailing-skip handles it.
            }
            _ => {}
        }
        pos += 1;
    }

    // Skip trailing whitespace to the next element.
    while pos < len && is_list_space(bytes[pos]) {
        pos += 1;
    }
    Ok(Some(Element {
        value: elem_start..elem_start + size,
        literal,
        braced,
        next: pos,
    }))
}

/// Split `s` into its Tcl list elements (`Tcl_SplitList`), collapsing backslash
/// escapes in bare/quoted elements. Literal elements borrow `s`; collapsed ones
/// own a fresh `String`.
pub fn split_list(s: &str) -> Result<Vec<Cow<'_, str>>, ListError> {
    split_list_in(s, EscapeSyntax::default())
}

/// [`split_list`] collapsing the backslashes under the escape grammar of the
/// release the list is read by: before Tcl 8.6 a `\x` takes every hex digit
/// that follows and keeps the last two, so the element `a\x41b` is `a` and
/// U+001B there and `aAb` from 8.6.
pub fn split_list_in(s: &str, escapes: EscapeSyntax) -> Result<Vec<Cow<'_, str>>, ListError> {
    split_list_with_syntax(s, tcl_dialect::ListParse::Strict, escapes)
}

/// Split an exact Unicode list value under the actual receiver's selected
/// list and escape grammars. This is value parsing, not a native list getter
/// or authority to observe an original object.
///
/// # Errors
/// Returns the selected strict list grammar's actual syntax error.
pub fn split_list_with_syntax(
    s: &str,
    syntax: tcl_dialect::ListParse,
    escapes: EscapeSyntax,
) -> Result<Vec<Cow<'_, str>>, ListError> {
    decoded_elements(s, syntax, escapes).collect()
}

/// Decode complete elements under both configured grammars. A strict malformed
/// tail ends tolerant reading after the valid prefix; Jim uses its own recovery.
#[must_use]
pub fn split_list_tolerant_with_syntax(
    s: &str,
    syntax: tcl_dialect::ListParse,
    escapes: EscapeSyntax,
) -> Vec<Cow<'_, str>> {
    decoded_elements(s, syntax, escapes)
        .map_while(Result::ok)
        .collect()
}

fn decoded_elements(
    s: &str,
    syntax: tcl_dialect::ListParse,
    escapes: EscapeSyntax,
) -> impl Iterator<Item = Result<Cow<'_, str>, ListError>> {
    let mut next = Some(0);
    std::iter::from_fn(move || {
        let selected = find_element_with_syntax(s, next.take()?, syntax).transpose()?;
        Some(selected.map(|element| {
            next = Some(element.next);
            let raw = &s[element.value];
            if element.literal {
                Cow::Borrowed(raw)
            } else {
                backslash_subst_in(raw, escapes)
            }
        }))
    })
}

/// Split `s` into its Tcl list elements **verbatim** — each element's raw
/// interior text (delimiters stripped, backslashes *not* decoded), borrowing
/// `s`. This is the split for consumers that re-emit the original literal or
/// keep raw text (a split-then-[`list_element`] round-trip reproduces the
/// source), where [`split_list`]'s backslash decoding would be wrong.
pub fn split_list_raw(s: &str) -> Result<Vec<&str>, ListError> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(el) = find_element(s, pos)? {
        out.push(&s[el.value.clone()]);
        pos = el.next;
    }
    Ok(out)
}

/// [`split_list`] under `JimTcl`'s list grammar, which never raises.
///
/// Distinct from [`split_list_lenient`], which returns the elements parsed
/// *before* a malformed tail and drops the rest — a best-effort partial for
/// consumers that would rather see something than nothing. Jim does not
/// truncate: it produces a complete list in which the malformed construct is
/// simply an element. All four [`ListError`] cases become values, and the two
/// shapes differ:
///
/// * **Unterminated `{` or `"`** — the element runs to the end of the string.
///   `a {b c` is `a` + `b c`, and `a {` is `a` + the empty element.
/// * **Junk after a closing delimiter** — the junk *begins the next element*
///   rather than being an error, so `a {b}c` is three elements, `a` `b` `c`.
///
/// Backslashes follow the same rule as a well-formed element, unterminated or
/// not: a braced value is verbatim (`a {b\nc` keeps the two characters), a
/// quoted one is substituted (`a "b\nc` yields a real newline).
///
/// Every expectation above was measured on jimsh 0.76 and 0.84 against
/// tclsh 8.6 / 9.0, which raise on each of them.
#[must_use]
pub fn split_list_jim(s: &str) -> Vec<Cow<'_, str>> {
    split_list_tolerant_with_syntax(s, tcl_dialect::ListParse::Lenient, EscapeSyntax::Jim)
}

/// Locate an element under the selected native list grammar. Values that need
/// escape decoding retain their source extent but are not byte-preserving.
pub fn find_element_with_syntax(
    s: &str,
    start: usize,
    syntax: tcl_dialect::ListParse,
) -> Result<Option<Element>, ListError> {
    match syntax {
        tcl_dialect::ListParse::Strict => find_element(s, start),
        tcl_dialect::ListParse::Lenient => Ok(find_element_jim(s, start)),
    }
}

fn find_element_jim(s: &str, pos: usize) -> Option<Element> {
    find_element_jim_bytes(s.as_bytes(), pos)
}

fn find_element_jim_bytes(bytes: &[u8], pos: usize) -> Option<Element> {
    find_element_jim_bytes_at_line(bytes, pos, &mut 0).map(|(element, _)| element)
}

fn find_element_jim_bytes_at_line(
    bytes: &[u8],
    mut pos: usize,
    line: &mut u32,
) -> Option<(Element, u32)> {
    let len = bytes.len();
    while pos < len && is_list_space(bytes[pos]) {
        if bytes[pos] == b'\n' {
            *line = line.wrapping_add(1);
        }
        pos += 1;
    }
    let element_line = *line;
    let opener = *bytes.get(pos)?;
    let (start, end, next, braced) = match opener {
        b'{' => {
            let start = pos + 1;
            let mut depth = 1usize;
            let mut i = start;
            let mut close = None;
            while i < len {
                match bytes[i] {
                    b'\\' => {
                        i += 1;
                        if bytes.get(i) == Some(&b'\n') {
                            *line = line.wrapping_add(1);
                        }
                    }
                    b'\n' => *line = line.wrapping_add(1),
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(i);
                            break;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            let (end, next) = close.map_or((len, len), |c| (c, c + 1));
            (start, end, next, true)
        }
        b'"' => {
            let start = pos + 1;
            let mut i = start;
            let mut close = None;
            while i < len {
                match bytes[i] {
                    b'\\' => i += 1,
                    b'\n' => *line = line.wrapping_add(1),
                    b'"' => {
                        close = Some(i);
                        break;
                    }
                    _ => {}
                }
                i += 1;
            }
            let (end, next) = close.map_or((len, len), |c| (c, c + 1));
            (start, end, next, false)
        }
        _ => {
            let mut i = pos;
            while i < len && !is_list_space(bytes[i]) {
                if bytes[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            let end = i.min(len);
            (pos, end, end, false)
        }
    };
    Some((
        Element {
            value: start..end,
            literal: braced || !bytes[start..end].contains(&b'\\'),
            braced,
            next,
        },
        element_line,
    ))
}

/// Locate a native list element in exact bytes under the selected grammar.
pub fn find_element_bytes_with_syntax(
    bytes: &[u8],
    start: usize,
    syntax: tcl_dialect::ListParse,
) -> Result<Option<Element>, ListError> {
    match syntax {
        tcl_dialect::ListParse::Strict => find_element_bytes(bytes, start),
        tcl_dialect::ListParse::Lenient => Ok(find_element_jim_bytes(bytes, start)),
    }
}

/// Split native string bytes using the selected list and escape grammars.
/// Braced and unescaped elements borrow their original bytes; decoded elements
/// retain the byte decoder's exact result, including Jim numeric UTF8 units.
pub fn split_list_bytes_in(
    bytes: &[u8],
    syntax: tcl_dialect::ListParse,
    escapes: tcl_dialect::EscapeSyntax,
) -> Result<Vec<Cow<'_, [u8]>>, ListError> {
    let mut elements = Vec::new();
    let mut offset = 0;
    while let Some(element) = find_element_bytes_with_syntax(bytes, offset, syntax)? {
        let value = &bytes[element.value];
        elements.push(if element.literal {
            Cow::Borrowed(value)
        } else {
            tcl_lexer::backslash_subst_bytes_in(value, escapes)
        });
        offset = element.next;
    }
    Ok(elements)
}

/// One original native List element and its selected parser line offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeListElement<'a> {
    /// Decoded counted native element bytes.
    pub value: Cow<'a, [u8]>,
    /// Jim parser line delta from the caller's signed source baseline.
    pub line_delta: u32,
    /// Exact interior extent and literal/delimiter form in the supplied bytes.
    pub source: Element,
}

/// Split an actual native object's string, independently of source lexer overrides.
/// Existing literal elements retain their exact bytes; backslash conversions
/// use the selected engine's native string units.
///
/// # Errors
/// Returns a native list-shape error under the selected C or Jim recipe.
pub fn split_native_list_bytes(
    bytes: &[u8],
    protocol: crate::native_string::NativeStringProtocol,
) -> Result<Vec<Cow<'_, [u8]>>, ListError> {
    split_native_list_elements(bytes, protocol)
        .map(|elements| elements.into_iter().map(|element| element.value).collect())
}

/// Split native element values and retain the original Jim scanner line.
/// Quoted and bare escaped newlines differ from braced and separator newlines.
///
/// # Errors
/// Returns the selected native List shape error.
pub fn split_native_list_elements(
    bytes: &[u8],
    protocol: crate::native_string::NativeStringProtocol,
) -> Result<Vec<NativeListElement<'_>>, ListError> {
    let mut elements = Vec::new();
    let mut offset = 0;
    let mut line = 0;
    loop {
        let selected = if protocol.is_jim084() {
            find_element_jim_bytes_at_line(bytes, offset, &mut line)
        } else {
            find_element_bytes(bytes, offset)?.map(|element| (element, 0))
        };
        let Some((element, line_delta)) = selected else {
            break;
        };
        let raw = &bytes[element.value.clone()];
        let value = if element.literal {
            Cow::Borrowed(raw)
        } else {
            crate::backslash::native_source_string_bytes_in(raw, protocol.escape_syntax(), protocol)
                .expect("the native recipe supplies its own compatible escape grammar")
        };
        let next = element.next;
        elements.push(NativeListElement {
            value,
            line_delta,
            source: element,
        });
        offset = next;
    }
    Ok(elements)
}

/// [`split_list`] that never fails: on a malformed tail (unmatched brace/quote,
/// junk after a delimiter) it returns the elements parsed *before* the error
/// rather than `Err`. For best-effort consumers (constant folding, `llength` /
/// `in` estimates) that would rather see a partial list than nothing.
#[must_use]
pub fn split_list_lenient(s: &str) -> Vec<Cow<'_, str>> {
    split_list_tolerant_with_syntax(s, tcl_dialect::ListParse::Strict, EscapeSyntax::default())
}

/// [`split_list_raw`] that never fails, mirroring [`split_list_lenient`]'s
/// error tolerance — verbatim elements up to the first malformed tail.
#[must_use]
pub fn split_list_raw_lenient(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Ok(Some(el)) = find_element(s, pos) {
        out.push(&s[el.value.clone()]);
        pos = el.next;
    }
    out
}

/// The largest number of elements `s` could hold as a list: a count of
/// whitespace-separated runs, *ignoring* grouping (braces/quotes/backslashes).
/// A fast over-estimate mirroring `TclMaxListLength` (`tclUtil.c`) — used to
/// decide error phrasing, never as an actual element count (`{a b}` counts 2).
#[must_use]
pub fn max_list_length(s: &str) -> usize {
    max_list_length_bytes(s.as_bytes())
}

/// Native whitespace-run upper bound, retaining arbitrary original bytes.
/// This does not validate list grammar or count decoded elements.
#[must_use]
pub fn max_list_length_bytes(bytes: &[u8]) -> usize {
    let Some(&first) = bytes.first() else {
        return 0; // empty string: no elements
    };
    // No element precedes leading whitespace.
    let mut count = usize::from(!is_list_space(first));
    let mut i = 0;
    while i < bytes.len() {
        if is_list_space(bytes[i]) {
            count += 1; // a whitespace run starts a (possible) new element
            while i < bytes.len() && is_list_space(bytes[i]) {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    // No element follows trailing whitespace.
    count - usize::from(is_list_space(bytes[bytes.len() - 1]))
}

/// Describe a value that failed a numeric/boolean coercion, for the
/// `expected <type> but got <here>` error. Matches C (`tclStrToD.c` `formaterr`
/// and `tclObj.c` `TclSetBooleanFromAny`): a multi-token, well-formed list is
/// reported as `a list`; any other value is quoted, truncated to 50 bytes with
/// no ellipsis (`Tcl_AppendLimitedToObj(..., 50, "")`).
#[must_use]
pub fn describe_bad_value(s: &str) -> String {
    if max_list_length(s) > 1 && split_list(s).is_ok() {
        "a list".to_string()
    } else {
        let mut end = s.len().min(50);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("\"{}\"", &s[..end])
    }
}

/// Numeric/boolean diagnostic operand on native C bytes and character boundaries.
/// List recognition uses the selected native list and escape grammars; clipping
/// preserves the original byte spelling and never repairs it through Unicode.
#[must_use]
pub fn describe_bad_value_bytes_in(
    bytes: &[u8],
    version: tcl_dialect::TclVersion,
    syntax: tcl_dialect::ListParse,
    escapes: tcl_dialect::EscapeSyntax,
) -> Vec<u8> {
    let bytes = if version == tcl_dialect::TclVersion::V8_4 {
        tcl_core_types::c_string_extent(bytes)
    } else {
        bytes
    };
    if version >= tcl_dialect::TclVersion::V9_0
        && max_list_length_bytes(bytes) > 1
        && split_list_bytes_in(bytes, syntax, escapes).is_ok()
    {
        return b"a list".to_vec();
    }
    let end = if bytes.len() <= 50 {
        bytes.len()
    } else if version >= tcl_dialect::TclVersion::V8_5 {
        crate::native_tcl_utf::NativeTclUtf::for_version(version)
            .previous_character_boundary(bytes, 51)
            .expect("retained operand boundary")
    } else {
        50
    };
    let mut result = Vec::with_capacity(end + 2);
    result.push(b'"');
    result.extend_from_slice(&bytes[..end]);
    result.push(b'"');
    result
}

// Join — `Tcl_Merge` / `Tcl_ScanElement` + `Tcl_ConvertElement`.

/// How a value must be quoted to appear as one Tcl list element. Mirrors the
/// `CONVERT_*` modes of `TclConvertElement` (tclUtil.c, COMPAT path).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quote {
    /// `CONVERT_NONE` — copy verbatim.
    None,
    /// `CONVERT_BRACE` — wrap in `{...}`.
    Brace,
    /// `CONVERT_ESCAPE` — backslash-escape every special byte, braces included.
    Escape,
    /// `CONVERT_MASK` — backslash-escape special bytes but leave braces bare
    /// (chosen when quoting is driven solely by `]` / `"`).
    Mask,
}

/// Decide the quoting for `b` as a list element. `leading_hash_unsafe` is the
/// `#`-could-start-a-comment case (true for the first element of a list / a
/// command word; the `TCL_DONT_QUOTE_HASH` inverse).
///
/// Byte-oriented because every character this decision turns on is ASCII: a
/// UTF-8 continuation byte is `>= 0x80` and so falls in the `_` arm, exactly as
/// C's `CHAR_TYPE` table classifies it `TYPE_NORMAL`.
fn scan_element(b: &[u8], leading_hash_unsafe: bool) -> Quote {
    if b.is_empty() {
        return Quote::Brace; // the empty element renders as `{}`.
    }
    // Follows `TclScanElement` (tclUtil.c, `COMPAT 1` — the form Tcl 9.0
    // actually ships). Flags:
    //   forbid_none    ⇒ cannot copy verbatim (must brace or escape).
    //   require_escape ⇒ cannot brace-quote (must escape every special byte).
    //   prefer_escape  ⇒ `]` / `"` seen — prefer the brace-free escape (MASK).
    //   prefer_brace   ⇒ `[` / `$` / `;` / space / backslash / leading char.
    // Balanced braces alone never forbid the bare form; only a *leading* `{`/`"`
    // (or leading `#`) and the substitution/space bytes do. *Unbalanced* braces
    // force escaping.
    let mut forbid_none = false;
    let mut require_escape = false;
    let mut prefer_escape = false;
    let mut prefer_brace = false;
    let mut depth: i32 = 0;

    if leading_hash_unsafe && b[0] == b'#' {
        prefer_brace = true;
    }
    if b[0] == b'{' || b[0] == b'"' {
        forbid_none = true;
        prefer_brace = true;
    }

    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth < 0 {
                    require_escape = true; // unbalanced ⇒ cannot brace.
                }
            }
            b']' | b'"' => {
                forbid_none = true;
                prefer_escape = true;
            }
            b'[' | b'$' | b';' | b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c => {
                // Substitution / terminator / whitespace bytes: cannot copy
                // verbatim, and brace quoting is the preferred protection.
                forbid_none = true;
                prefer_brace = true;
            }
            b'\\' => {
                if i + 1 >= b.len() {
                    require_escape = true; // trailing backslash.
                } else if b[i + 1] == b'\n' {
                    require_escape = true; // `\<newline>` cannot be braced.
                    i += 2;
                    continue;
                } else {
                    forbid_none = true;
                    prefer_brace = true;
                    // `\{` / `\}` / `\\` consume the next byte so it does not
                    // perturb the brace-nesting count.
                    if matches!(b[i + 1], b'{' | b'}' | b'\\') {
                        i += 2;
                        continue;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    if depth > 0 {
        require_escape = true; // unbalanced open brace.
    }

    if require_escape {
        Quote::Escape
    } else if forbid_none {
        if prefer_escape && !prefer_brace {
            Quote::Mask
        } else {
            Quote::Brace
        }
    } else {
        Quote::None
    }
}

fn convert_element(b: &[u8], quote: Quote, leading_hash_unsafe: bool, out: &mut Vec<u8>) {
    // `TclConvertElement`: a leading `#` is forced into brace quoting unless we
    // are already in full-escape mode (where it becomes `\#`).
    let lead_hash = leading_hash_unsafe && b.first() == Some(&b'#');
    let quote = if lead_hash && quote != Quote::Escape {
        Quote::Brace
    } else {
        quote
    };
    match quote {
        Quote::None => out.extend_from_slice(b),
        Quote::Brace => {
            out.push(b'{');
            out.extend_from_slice(b);
            out.push(b'}');
        }
        Quote::Escape | Quote::Mask => {
            // MASK mode leaves balanced braces bare; ESCAPE escapes them too.
            let escape_braces = quote == Quote::Escape;
            for (i, &c) in b.iter().enumerate() {
                match c {
                    b'#' if i == 0 && leading_hash_unsafe => out.extend_from_slice(b"\\#"),
                    b'{' | b'}' => {
                        if escape_braces {
                            out.push(b'\\');
                        }
                        out.push(c);
                    }
                    b'[' | b']' | b'$' | b';' | b'\\' | b'"' | b' ' => {
                        out.push(b'\\');
                        out.push(c);
                    }
                    b'\n' => out.extend_from_slice(b"\\n"),
                    b'\t' => out.extend_from_slice(b"\\t"),
                    b'\r' => out.extend_from_slice(b"\\r"),
                    0x0b => out.extend_from_slice(b"\\v"),
                    0x0c => out.extend_from_slice(b"\\f"),
                    _ => out.push(c),
                }
            }
        }
    }
}

/// Append `elem` to `out` quoted as one Tcl list element (`Tcl_ScanElement` +
/// `Tcl_ConvertElement`, tclUtil.c:1056 / :1422) — the **byte** entry point.
///
/// This is the single renderer behind [`list_element`] and [`join_list`] *and*
/// behind the WASM runtime's list/dict string-rep generation, which works in
/// raw bytes (a Tcl value is not required to be UTF-8) rather than carrying
/// its own port of the same four `CONVERT_*` modes.
///
/// `leading_hash_unsafe` is the `TCL_DONT_QUOTE_HASH` inverse: pass `true` for
/// the first element of a list or a command word, where a bare leading `#`
/// would be read as a comment.
pub fn append_list_element(out: &mut Vec<u8>, elem: &[u8], leading_hash_unsafe: bool) {
    convert_element(
        elem,
        scan_element(elem, leading_hash_unsafe),
        leading_hash_unsafe,
        out,
    );
}

/// The rendered bytes as a `String`. Every byte the escaper *adds* is ASCII and
/// every byte it copies comes from the (valid UTF-8) input, so the result is
/// still valid UTF-8.
fn rendered_utf8(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).expect("ASCII-only escaping over valid UTF-8 stays UTF-8")
}

/// Quote a single value as a Tcl list element (`Tcl_ScanElement` +
/// `Tcl_ConvertElement`). The standalone form treats a leading `#` as unsafe.
#[must_use]
pub fn list_element(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len() + 2);
    append_list_element(&mut out, s.as_bytes(), true);
    rendered_utf8(out)
}

/// Join values into a Tcl list string (`Tcl_Merge`). Only the first element's
/// leading `#` is comment-unsafe.
#[must_use]
pub fn join_list<I, S>(elems: I) -> String
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut out = Vec::new();
    for (idx, e) in elems.into_iter().enumerate() {
        if idx != 0 {
            out.push(b' ');
        }
        append_list_element(&mut out, e.as_ref().as_bytes(), idx == 0);
    }
    rendered_utf8(out)
}

/// Re-render `s` as a canonical Tcl list: the same elements, separated by
/// exactly one space, each re-quoted by the shared list-element encoder.
///
/// This is `Tcl_SplitList` followed by `Tcl_Merge` — the only way to
/// re-space a list without changing what it *is*. A hand-rolled scan that
/// splits on whitespace and balanced braces gets the escaped forms wrong:
/// `a\ b` is **one** element (the escaped space is data), `{a b}` is one
/// element whose braces are structure, and a `"a b"` element is one element
/// too. Losing any of those changes the list's length, which for a `proc`
/// parameter list is a change of arity.
///
/// Returns `Err` for input that is not a well-formed list (an unmatched brace
/// or quote, junk after a closing delimiter). A caller that is reformatting
/// source must then preserve the original text verbatim rather than guess.
///
/// Note that Tcl's `\<newline>` line-continuation collapse happens in a
/// *pre-pass* over the script, before any word is list-parsed — even inside
/// braces. A caller holding raw source text must run
/// the script grammar’s brace-continuation decoder over it first, or
/// the backslash will be read as escaping the newline *inside* an element.
///
/// ```
/// use tcl_value_syntax::list::normalise_spacing;
/// assert_eq!(normalise_spacing("a    b   c").unwrap(), "a b c");
/// // Structure is preserved, not flattened.
/// assert_eq!(normalise_spacing("a  {b 1}  c").unwrap(), "a {b 1} c");
/// assert_eq!(normalise_spacing(r"a\ b  c").unwrap(), r"{a b} c");
/// assert!(normalise_spacing("a {b").is_err());
/// ```
pub fn normalise_spacing(s: &str) -> Result<String, ListError> {
    Ok(join_list(split_list(s)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(s: &str) -> Vec<String> {
        split_list(s)
            .unwrap()
            .into_iter()
            .map(Cow::into_owned)
            .collect()
    }

    /// `from_message` names the failure `full_message` builds the message of,
    /// and none for a text that merely starts or ends alike.
    #[test]
    fn a_list_error_message_is_recognised_whole() {
        for (error, source) in [
            (ListError::UnmatchedBrace, "{a"),
            (ListError::UnmatchedQuote, "\"a"),
            (ListError::BraceFollowedByJunk, "{b}x"),
            (ListError::QuoteFollowedByJunk, "\"b\"x"),
        ] {
            assert_eq!(
                ListError::from_message(&error.full_message(source)),
                Some(error)
            );
        }
        for text in [
            "",
            "bad index",
            "unmatched open brace",
            "unmatched open brace in list.",
            "list element in braces followed by",
            "list element in braces followed by \"x\"",
            "list element in braces followed by x instead of space",
            "list element in braces followed by x\" instead of space",
        ] {
            assert_eq!(ListError::from_message(text), None, "{text:?}");
        }
    }

    /// The junk-fragment cap counts **bytes**, so it can land inside a
    /// multi-byte character. C copies raw bytes there; a `&str` slice cannot,
    /// and `str::get` on a mid-character index returns `None` — which silently
    /// emptied the whole fragment. The scan now backs off to the previous
    /// character boundary, dropping the partial character exactly as tclsh
    /// renders it.
    ///
    /// Every expectation is the byte-exact fragment from `tclsh8.6.16` and
    /// `tclsh9.0.4`, which agree.
    #[test]
    fn junk_fragment_cap_backs_off_to_a_character_boundary() {
        // `{b}` + 19 ASCII + `é`: the 20-byte cap falls between the `é`'s two
        // bytes. tclsh reports the 19 ASCII characters, not an empty fragment.
        let mid = "{b}abcdefghijklmnopqrs\u{e9}";
        assert_eq!(junk_fragment(mid), "abcdefghijklmnopqrs");
        assert_eq!(
            ListError::BraceFollowedByJunk.full_message(mid),
            "list element in braces followed by \"abcdefghijklmnopqrs\" instead of space"
        );

        // Boundary controls: 19 ASCII never reaches the cap; 21 ASCII hits it
        // on a clean boundary and keeps a full 20 characters.
        assert_eq!(
            junk_fragment("{b}abcdefghijklmnopqrs"),
            "abcdefghijklmnopqrs"
        );
        assert_eq!(
            junk_fragment("{b}abcdefghijklmnopqrstuvw"),
            "abcdefghijklmnopqrst"
        );

        // A multi-byte character wholly inside the cap is kept intact.
        assert_eq!(junk_fragment("{b}a\u{e9}b"), "a\u{e9}b");
        // The quote-delimited form takes the same path.
        assert_eq!(
            junk_fragment("\"b\"abcdefghijklmnopqrs\u{e9}"),
            "abcdefghijklmnopqrs"
        );
    }

    #[test]
    fn normalise_spacing_preserves_element_count_and_structure() {
        // TP — plain whitespace runs collapse.
        assert_eq!(normalise_spacing("a    b\t\tc").unwrap(), "a b c");
        // TP — a braced element keeps its braces (one element, not two).
        assert_eq!(normalise_spacing("a   {b 1}   c").unwrap(), "a {b 1} c");
        // TP — an escaped space is data: one element, re-quoted as a brace.
        assert_eq!(normalise_spacing(r"a\ b c").unwrap(), r"{a b} c");
        // TP — a quoted element is one element, re-quoted canonically.
        assert_eq!(normalise_spacing(r#""a b" c"#).unwrap(), "{a b} c");
        // TN — malformed input has no canonical rendering.
        assert!(normalise_spacing("a {b").is_err());
        assert!(normalise_spacing(r#"a "b"#).is_err());
        // FP guard — empty and whitespace-only lists stay empty.
        assert_eq!(normalise_spacing("").unwrap(), "");
        assert_eq!(normalise_spacing("  \n ").unwrap(), "");
    }

    #[test]
    fn normalise_spacing_is_idempotent() {
        for src in [
            "a b c",
            "a {b 1} c",
            r"a\ b c",
            "{} a",
            "args",
            "{a {b c} d}",
        ] {
            let once = normalise_spacing(src).expect("well-formed");
            let twice = normalise_spacing(&once).expect("well-formed");
            assert_eq!(once, twice, "not idempotent for {src:?}");
        }
    }

    #[test]
    fn plain_words() {
        assert_eq!(split("a b c"), ["a", "b", "c"]);
        assert_eq!(split("   "), Vec::<String>::new());
        assert_eq!(split(""), Vec::<String>::new());
    }

    #[test]
    fn whitespace_is_any_list_space() {
        // newline / tab / FF / VT are list separators (unlike command syntax).
        assert_eq!(split("x\ny\tz"), ["x", "y", "z"]);
        assert_eq!(split("a\u{0b}b\u{0c}c"), ["a", "b", "c"]);
    }

    #[test]
    fn braced_elements_are_verbatim() {
        assert_eq!(split("{a b} c"), ["a b", "c"]);
        assert_eq!(split("{a {b c} d}"), ["a {b c} d"]); // nested braces kept
        assert_eq!(split("{a\\nb}"), ["a\\nb"]); // no collapse inside braces
        assert_eq!(split("{}"), [""]); // empty braced element
    }

    #[test]
    fn quoted_and_bare_collapse_backslashes() {
        assert_eq!(split("c\\td"), ["c\td"]);
        assert_eq!(split("\"a b\" c"), ["a b", "c"]);
        assert_eq!(split("\"a\\tb\""), ["a\tb"]);
        // a backslash escapes a would-be terminator
        assert_eq!(split("a\\ b"), ["a b"]);
        assert_eq!(split("\"a\\\"b\""), ["a\"b"]);
    }

    /// A bare or quoted element collapses its backslashes under the escape
    /// grammar given: before Tcl 8.6 a `\x` takes every hex digit that follows
    /// and keeps the last two. A braced element is verbatim under any.
    #[test]
    fn a_bare_or_quoted_element_collapses_under_the_given_escape_grammar() {
        let split = |list: &str, escapes| -> Vec<String> {
            split_list_in(list, escapes)
                .unwrap()
                .into_iter()
                .map(Cow::into_owned)
                .collect()
        };
        for list in [r#""a\x41b" c"#, r"a\x41b c"] {
            assert_eq!(split(list, EscapeSyntax::Tcl84), ["a\u{1b}", "c"], "{list}");
            assert_eq!(split(list, EscapeSyntax::F5Tcl84), ["aAb", "c"], "{list}");
            assert_eq!(split(list, EscapeSyntax::Tcl86), ["aAb", "c"], "{list}");
            assert_eq!(split(list, EscapeSyntax::Tcl90), ["aAb", "c"], "{list}");
        }
        assert_eq!(split(r"{a\x41b}", EscapeSyntax::Tcl84), [r"a\x41b"]);
        assert_eq!(
            split_list(r"a\x41b").unwrap(),
            split_list_in(r"a\x41b", EscapeSyntax::default()).unwrap()
        );
    }

    #[test]
    fn errors() {
        assert_eq!(split_list("{unmatched"), Err(ListError::UnmatchedBrace));
        assert_eq!(split_list("\"unmatched"), Err(ListError::UnmatchedQuote));
        assert_eq!(split_list("{a}b"), Err(ListError::BraceFollowedByJunk));
        assert_eq!(split_list("\"a\"b"), Err(ListError::QuoteFollowedByJunk));
    }

    #[test]
    fn list_errors_own_their_structured_codes() {
        assert_eq!(
            ListError::UnmatchedBrace.error_code(),
            "TCL VALUE LIST BRACE"
        );
        assert_eq!(
            ListError::UnmatchedQuote.error_code(),
            "TCL VALUE LIST QUOTE"
        );
        assert_eq!(
            ListError::BraceFollowedByJunk.error_code(),
            "TCL VALUE LIST JUNK"
        );
        assert_eq!(
            ListError::QuoteFollowedByJunk.error_code(),
            "TCL VALUE LIST JUNK"
        );
    }

    #[test]
    fn backslash_newline_continuation_is_one_element() {
        // `\<newline>` is a line continuation that absorbs the
        // following run of spaces/tabs, so `a\<newline> b` is ONE element, not
        // two — the whitespace after the continuation is part of the element.
        assert_eq!(split_list_raw("a\\\n b").unwrap().len(), 1);
        assert_eq!(split_list_raw("a\\\n\t  b").unwrap().len(), 1);
        // Decoded, the continuation + whitespace collapses to a single space.
        assert_eq!(split_list("a\\\n b").unwrap(), ["a b"]);
        // FP-guard: a real (unescaped) newline/space still separates elements.
        assert_eq!(split_list_raw("a\n b").unwrap().len(), 2);
        assert_eq!(split_list_raw("a b").unwrap().len(), 2);
    }

    #[test]
    fn split_list_raw_keeps_backslashes() {
        // Raw split strips delimiters but does NOT decode backslashes — the
        // element text is verbatim, unlike `split_list`.
        assert_eq!(split_list_raw("a\\ b").unwrap(), ["a\\ b"]); // one element, undecoded
        assert_eq!(split_list_raw("c\\td").unwrap(), ["c\\td"]); // `\t` NOT a tab
        assert_eq!(split_list_raw("{a b} c").unwrap(), ["a b", "c"]);
        assert_eq!(split_list_raw("\"a\\tb\"").unwrap(), ["a\\tb"]);
        // Same error set as `split_list`.
        assert_eq!(split_list_raw("{unmatched"), Err(ListError::UnmatchedBrace));
    }

    #[test]
    fn lenient_variants_recover_on_malformed_tail() {
        // A malformed tail yields the elements parsed before the error, not Err.
        assert_eq!(
            split_list_lenient("a b {unmatched")
                .into_iter()
                .map(Cow::into_owned)
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(split_list_raw_lenient("a b {unmatched"), ["a", "b"]);
        // Well-formed input matches the strict variants (raw stays undecoded).
        assert_eq!(split_list_raw_lenient("a\\ b"), ["a\\ b"]);
        assert_eq!(
            split_list_lenient("a\\ b")
                .into_iter()
                .map(Cow::into_owned)
                .collect::<Vec<_>>(),
            ["a b"] // decoded: escaped space, one element
        );
    }

    #[test]
    fn literal_flag_borrows() {
        // A braced element and a backslash-free bare element are literal borrows.
        let s = "{a b} cd";
        let e0 = find_element(s, 0).unwrap().unwrap();
        assert!(e0.literal);
        let e1 = find_element(s, e0.next).unwrap().unwrap();
        assert!(e1.literal);
        // A bare element with a backslash is not literal (needs collapse).
        let e = find_element("a\\tb", 0).unwrap().unwrap();
        assert!(!e.literal);
    }

    #[test]
    fn split_borrows_when_literal() {
        let s = "alpha beta";
        let v = split_list(s).unwrap();
        assert!(matches!(v[0], Cow::Borrowed(_)));
        assert!(matches!(v[1], Cow::Borrowed(_)));
    }

    #[test]
    fn join_basic() {
        assert_eq!(join_list(["a", "b", "c"]), "a b c");
        assert_eq!(join_list(["a b", "c"]), "{a b} c");
        assert_eq!(join_list([""]), "{}");
        assert_eq!(join_list(["a", ""]), "a {}");
    }

    #[test]
    fn join_quoting_choices() {
        // unbalanced brace ⇒ escape mode
        assert_eq!(join_list(["a}b"]), "a\\}b");
        // trailing backslash ⇒ escape mode
        assert_eq!(join_list(["a\\"]), "a\\\\");
        // balanced braces ⇒ brace mode
        assert_eq!(join_list(["a {b} c"]), "{a {b} c}");
        // leading # only quoted for the first element; brace mode is preferred
        assert_eq!(join_list(["#c", "#d"]), "{#c} #d");
        // a leading # that cannot be braced (unbalanced) escapes instead
        assert_eq!(join_list(["#a}b"]), "\\#a\\}b");
        // whitespace/specials force quoting
        assert_eq!(join_list(["a;b"]), "{a;b}");
    }

    #[test]
    fn round_trip() {
        for case in [
            vec!["a", "b", "c"],
            vec!["a b", "c d"],
            vec!["", "x", ""],
            vec!["a}b", "c{d"],
            vec!["a\\b", "x\ty"],
            vec!["#hash", "normal"],
        ] {
            let joined = join_list(&case);
            let back = split(&joined);
            assert_eq!(back, case, "round-trip failed for {case:?} -> {joined:?}");
        }
    }

    /// `list_element` must match C Tcl 9.0's `[list $e]` exactly (COMPAT path of
    /// `TclScanElement`/`TclConvertElement`). Each pair is `(value, rendered)`
    /// captured from `tclsh9.0`. The key cases: balanced braces stay bare
    /// (`b{}`), unbalanced braces escape (`a{}}`/`c}`), `]`/`"` use brace-free
    /// escaping (`a]b`→`a\]b`, `a"b`→`a\"b`) while `[`/`$`/`;` prefer braces
    /// (`a[b`→`{a[b}`, `$x`→`{$x}`), and a leading `#` braces (`{#}`).
    #[test]
    fn list_element_matches_tcl9() {
        for (value, want) in [
            ("b{}", "b{}"),
            ("a{}}", "a\\{\\}\\}"),
            ("c}", "c\\}"),
            ("a{b}c", "a{b}c"),
            ("a{b", "a\\{b"),
            ("{}", "{{}}"),
            ("#", "{#}"),
            ("a\\{b", "{a\\{b}"),
            ("abc", "abc"),
            ("$x", "{$x}"),
            ("[x]", "{[x]}"),
            ("hello world", "{hello world}"),
            ("a;b", "{a;b}"),
            ("x}y", "x\\}y"),
            ("a}}b", "a\\}\\}b"),
            ("a]b", "a\\]b"),
            ("a[b", "{a[b}"),
            ("a\"b", "a\\\"b"),
            ("[append", "{[append}"),
            ("a$b", "{a$b}"),
            ("a[b]c", "{a[b]c}"),
            (".b]", ".b\\]"),
            ("#c", "{#c}"),
            ("a b", "{a b}"),
            // A trailing backslash and a `\<newline>` both forbid braces, so
            // they take full escape mode — the newline as `\n`, not literally.
            ("a\\", "a\\\\"),
            ("a\\\nb", "a\\\\\\nb"),
            // Whitespace on its own prefers braces, so it stays literal there.
            ("a\nb", "{a\nb}"),
            ("a\tb", "{a\tb}"),
            ("a\rb", "{a\rb}"),
            ("\x0b", "{\x0b}"),
            // Multi-byte text is copied through: every byte the codec reacts to
            // is ASCII, and a UTF-8 continuation byte is `>= 0x80`.
            ("éx", "éx"),
        ] {
            assert_eq!(list_element(value), want, "list_element({value:?})");
        }
    }

    /// The byte entry point is the *same* renderer
    /// [`list_element`] uses, and it stays byte-exact for input the `&str` API
    /// cannot carry: a Tcl value is a byte string, and the WASM runtime feeds
    /// this codec raw object bytes that need not be valid UTF-8.
    #[test]
    fn append_list_element_is_byte_exact_and_agrees_with_the_str_api() {
        let render = |elem: &[u8], hash_unsafe: bool| {
            let mut out = Vec::new();
            append_list_element(&mut out, elem, hash_unsafe);
            out
        };
        // Agreement with the `&str` façade on every parity row above.
        for value in [
            "b{}", "a{}}", "c}", "a{b}c", "a{b", "{}", "#", "abc", "$x", "[x]", "a;b", "a]b",
            "a\"b", "a b", "a\\", "éx",
        ] {
            assert_eq!(
                render(value.as_bytes(), true),
                list_element(value).into_bytes(),
                "byte/str disagreement on {value:?}"
            );
        }
        // Lone high bytes are neither mangled nor UTF-8-replaced.
        assert_eq!(render(&[0x80, b'a', 0xff], true), vec![0x80, b'a', 0xff]);
        assert_eq!(
            render(&[0xff, b' ', 0xfe], true),
            vec![b'{', 0xff, b' ', 0xfe, b'}']
        );
        // `leading_hash_unsafe = false` is `TCL_DONT_QUOTE_HASH`: a non-first
        // element's leading `#` needs no protection.
        assert_eq!(render(b"#c", false), b"#c".to_vec());
        assert_eq!(render(b"#c", true), b"{#c}".to_vec());
    }

    #[test]
    fn max_list_length_counts_whitespace_runs() {
        // Empty / blank.
        assert_eq!(max_list_length(""), 0);
        assert_eq!(max_list_length("   "), 0);
        // Leading/trailing whitespace does not add elements.
        assert_eq!(max_list_length("a"), 1);
        assert_eq!(max_list_length("  ++1  "), 1);
        // A whitespace run is one separator regardless of width.
        assert_eq!(max_list_length("a   b"), 2);
        assert_eq!(max_list_length("- +1"), 2);
        // Grouping/backslashes are *ignored* — this is an over-estimate, so a
        // single braced/escaped element with inner space still counts > 1.
        assert_eq!(max_list_length("{a b}"), 2);
        assert_eq!(max_list_length("a\\ b"), 2);
        assert_eq!(max_list_length("a b c"), 3);
    }

    #[test]
    fn describe_bad_value_matches_c() {
        // Multi-token well-formed lists report as "a list" (tclStrToD.c formaterr).
        assert_eq!(describe_bad_value("- +1"), "a list");
        assert_eq!(describe_bad_value("{a b}"), "a list");
        assert_eq!(describe_bad_value("a\\ b"), "a list");
        assert_eq!(describe_bad_value("a b c"), "a list");
        // Single tokens are quoted verbatim.
        assert_eq!(describe_bad_value("++1"), "\"++1\"");
        assert_eq!(describe_bad_value("--1.0"), "\"--1.0\"");
        assert_eq!(describe_bad_value("  ++1  "), "\"  ++1  \"");
        // A multi-token string that is *not* a valid list falls back to quoting.
        assert_eq!(describe_bad_value("{a b"), "\"{a b\"");
        // The quoted form truncates to 50 bytes, no ellipsis.
        let long = "x".repeat(60);
        assert_eq!(describe_bad_value(&long), format!("\"{}\"", "x".repeat(50)));
    }
}

/// `JimTcl`'s list grammar, asserted against the C-Tcl splitter.
///
/// Every case was measured on jimsh 0.76 and 0.84 against tclsh 8.6 / 9.0 by
/// building the string with `\173` / `\042` (so the probe script itself stays
/// well-formed) and reading `llength` plus each `lindex`.
#[cfg(test)]
mod jim_list_tests {
    use super::*;

    fn jim(s: &str) -> Vec<String> {
        split_list_jim(s)
            .into_iter()
            .map(std::borrow::Cow::into_owned)
            .collect()
    }

    /// The cases where Jim and C Tcl agree: Jim's leniency must not change a
    /// well-formed list.
    #[test]
    fn well_formed_lists_match_the_strict_splitter() {
        for src in [
            "a b",
            "a  b",
            "{a b} c",
            "a\\ b c",
            "\"a b\" c",
            "{}",
            "a {} b",
            "a {b} c",
            "a b{c",
            "",
            "   ",
        ] {
            let strict: Vec<String> = split_list(src)
                .expect("well-formed")
                .into_iter()
                .map(std::borrow::Cow::into_owned)
                .collect();
            assert_eq!(jim(src), strict, "{src:?}");
        }
    }

    /// An unterminated `{` or `"` runs to the end of the string rather than
    /// raising. Each expectation is jimsh 0.84's; tclsh 8.6 errors on all of
    /// them.
    #[test]
    fn unterminated_element_runs_to_end_of_string() {
        assert_eq!(jim("a {b"), ["a", "b"]);
        assert_eq!(jim("a {b c"), ["a", "b c"]);
        assert_eq!(jim("a \"b"), ["a", "b"]);
        assert_eq!(jim("a \"b c"), ["a", "b c"]);
        assert_eq!(jim("{a"), ["a"]);
        assert_eq!(jim("a {"), ["a", ""]);
        assert_eq!(jim("a \""), ["a", ""]);
        // Nesting is honoured while scanning, so an inner `{…}` does not
        // satisfy the outer one: the value is the raw remainder.
        assert_eq!(jim("a {b {c"), ["a", "b {c"]);
        assert_eq!(jim("a {b {c} "), ["a", "b {c} "]);
        // `\}` is escaped and so never closes the brace.
        assert_eq!(jim("a {b\\} c"), ["a", "b\\} c"]);
        for src in ["a {b", "a \"b", "{a", "a {b {c"] {
            assert!(split_list(src).is_err(), "C Tcl raises on {src:?}");
        }
    }

    /// Junk after a closing delimiter starts the next element instead of
    /// raising `BraceFollowedByJunk` / `QuoteFollowedByJunk`.
    #[test]
    fn junk_after_a_close_delimiter_begins_the_next_element() {
        assert_eq!(jim("a {b}c"), ["a", "b", "c"]);
        assert_eq!(jim("a \"b\"c"), ["a", "b", "c"]);
        assert!(matches!(
            split_list("a {b}c"),
            Err(ListError::BraceFollowedByJunk)
        ));
        assert!(matches!(
            split_list("a \"b\"c"),
            Err(ListError::QuoteFollowedByJunk)
        ));
    }

    /// Backslashes follow the element's shape, terminated or not: braced
    /// values are verbatim, quoted values are substituted.
    #[test]
    fn backslashes_follow_the_element_shape() {
        assert_eq!(jim("a {b\\nc"), ["a", "b\\nc"], "braced: verbatim");
        assert_eq!(jim("a \"b\\nc"), ["a", "b\nc"], "quoted: substituted");
        assert_eq!(jim("a \"b\\\\c"), ["a", "b\\c"]);
    }
}

#[cfg(test)]
mod element_syntax_tests {
    use super::find_element_with_syntax;
    use tcl_dialect::ListParse;

    #[test]
    fn selected_element_spans_preserve_jim_adjacent_and_unterminated_values() {
        for source in ["{a}b", "\"a\"b", "{a", "\"a"] {
            assert!(find_element_with_syntax(source, 0, ListParse::Strict).is_err());
            let first = find_element_with_syntax(source, 0, ListParse::Lenient)
                .unwrap()
                .unwrap();
            assert_eq!(&source[first.value], "a");
            assert!(first.literal);
            let next = find_element_with_syntax(source, first.next, ListParse::Lenient).unwrap();
            assert_eq!(
                next.map(|element| &source[element.value]),
                source.ends_with('b').then_some("b")
            );
        }
        let escaped = find_element_with_syntax("a\\ b", 0, ListParse::Lenient)
            .unwrap()
            .unwrap();
        assert!(!escaped.literal);
        assert_eq!(escaped.value, 0..4);
    }
}

#[cfg(test)]
mod byte_list_tests {
    use super::split_list_bytes_in;
    use tcl_dialect::{EscapeSyntax, ListParse};

    #[test]
    fn jim_elements_keep_literal_bytes_and_decode_actual_byte_escapes() {
        let source = [
            b'{', 0xff, b'}', b' ', b'\\', b'x', b'f', b'f', b' ', b'"', b'\\', b'u', b'D', b'8',
            b'0', b'0', b'"',
        ];
        let elements = split_list_bytes_in(&source, ListParse::Lenient, EscapeSyntax::Jim).unwrap();
        assert_eq!(
            elements.iter().map(AsRef::as_ref).collect::<Vec<_>>(),
            vec![&[0xff][..], &[0xff][..], &[0xed, 0xa0, 0x80][..]]
        );
        assert!(matches!(elements[0], std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn native_list_shape_errors_and_jim_unclosed_tail_remain_distinct() {
        let source = [b'{', 0xff];
        assert_eq!(
            split_list_bytes_in(&source, ListParse::Strict, EscapeSyntax::Tcl90),
            Err(super::ListError::UnmatchedBrace)
        );
        assert_eq!(
            split_list_bytes_in(&source, ListParse::Lenient, EscapeSyntax::Jim).unwrap()[0]
                .as_ref(),
            &[0xff]
        );
        assert_eq!(
            split_list_bytes_in(b"{a}b", ListParse::Strict, EscapeSyntax::Tcl90),
            Err(super::ListError::BraceFollowedByJunk)
        );
        assert_eq!(
            split_list_bytes_in(b"{a}b", ListParse::Lenient, EscapeSyntax::Jim)
                .unwrap()
                .iter()
                .map(AsRef::as_ref)
                .collect::<Vec<_>>(),
            vec![&b"a"[..], &b"b"[..]]
        );
    }
}

#[cfg(test)]
mod configured_unicode_metadata_list_controls {
    use super::*;

    #[test]
    fn metadata_unicode_lists_keep_grouping_and_selected_escape_release() {
        let value = "{red green} café {[inert]}";
        let items =
            split_list_with_syntax(value, tcl_dialect::ListParse::Strict, EscapeSyntax::Tcl90)
                .unwrap();
        assert_eq!(items, ["red green", "café", "[inert]"]);
        assert!(
            split_list_with_syntax(
                "{unclosed",
                tcl_dialect::ListParse::Strict,
                EscapeSyntax::Tcl90
            )
            .is_err()
        );
        assert_eq!(
            split_list_with_syntax(
                r"\x4142",
                tcl_dialect::ListParse::Strict,
                EscapeSyntax::Tcl84
            )
            .unwrap(),
            ["B"]
        );
        assert_eq!(
            split_list_with_syntax(
                r"\x4142",
                tcl_dialect::ListParse::Strict,
                EscapeSyntax::Tcl90
            )
            .unwrap(),
            ["A42"]
        );
    }
}
