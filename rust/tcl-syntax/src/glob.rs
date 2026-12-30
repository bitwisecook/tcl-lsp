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

//! `string match` glob matching — the shared, byte-exact mirror of
//! `Tcl_StringCaseMatch` (`tmp/tcl9.0.4/generic/tclUtil.c:2138`).
//!
//! One implementation for every consumer: the compiler's `matches_glob`
//! constant-folding, `string match`, `lsearch -glob`, `switch -glob`,
//! `array names pattern`, and the runtime's `namespace export`/`import`/`forget`
//! pattern matching all funnel here so the glob dialect never drifts.
//!
//! Operates on Unicode scalar values (Tcl matches code points and case-folds
//! per code point), consistent with the crate's UTF-8-internal invariant, or
//! on a release's 16-bit character units ([`string_case_match_in`]).
//! Special characters: `*` (any run), `?` (one char), `[...]` (set, with `a-z`
//! ranges — reversed `z-a` too — and no negation, matching Tcl), and `\` (escape
//! the next char to a literal). An unterminated `[` matches only if both pattern
//! and string end together, exactly as the C does.

use tcl_dialect::StringCharacterModel;

/// Tcl `string match pattern text` (case-sensitive).
#[must_use]
pub fn string_match(pattern: &str, text: &str) -> bool {
    string_case_match(pattern, text, false)
}

/// Tcl `string match` over byte-valued strings.
///
/// Valid UTF-8 retains the ordinary Unicode-scalar semantics. An embedder can
/// also supply an invalid-UTF-8 plain string; that is outside Tcl's normal
/// script-created string representation, so the runtime's established policy
/// is deliberately narrow and collision-free: such a pattern/text pair matches
/// only when its bytes are identical. In particular, a valid `*` does not
/// reinterpret an invalid byte string through replacement characters.
#[must_use]
pub fn string_match_bytes(pattern: &[u8], text: &[u8]) -> bool {
    match (core::str::from_utf8(pattern), core::str::from_utf8(text)) {
        (Ok(pattern), Ok(text)) => string_match(pattern, text),
        _ => pattern == text,
    }
}

/// Whether `pattern` contains no glob metacharacter, so
/// [`string_match(pattern, text)`](string_match) is exactly `pattern == text`.
///
/// The metacharacters are the four [`match_one`] and the star loop act on —
/// `*`, `?`, `[` and `\` — named here rather than at each caller so a change
/// to the matcher's dialect cannot leave a "this is a plain name" test behind.
/// (An unterminated `[` is still special: it makes the match depend on where
/// both sides end, which is not string equality.)
///
/// Lets a caller that matches one pattern set against many names put the
/// literal patterns in a hash set and glob-match only the rest — the shape
/// [`crate::glob`]'s `namespace export` consumers need.
#[must_use]
pub fn is_literal(pattern: &str) -> bool {
    is_literal_bytes(pattern.as_bytes())
}

/// [`is_literal`] for a byte-valued Tcl string.
///
/// This is the shared equivalent of C Tcl's `TclMatchIsTrivial`: the four
/// ASCII metacharacters have the same byte representation in every valid Tcl
/// string, and invalid UTF-8 must not be normalised before the decision.
#[must_use]
pub fn is_literal_bytes(pattern: &[u8]) -> bool {
    !pattern
        .iter()
        .any(|byte| matches!(byte, b'*' | b'?' | b'[' | b'\\'))
}

/// A Tcl glob atom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternAtom<'a> {
    Literal(char),
    AnyChar,
    AnyRun,
    Class(GlobClass<'a>),
}

/// A closed, nonempty Tcl bracket expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobClass<'a> {
    source: &'a str,
}

impl<'a> GlobClass<'a> {
    /// Read literals and ranges without expanding their code points.
    pub fn members(self) -> impl Iterator<Item = ClassMember> + 'a {
        let mut chars = self.source.chars().peekable();
        std::iter::from_fn(move || next_class_member(&mut chars))
    }
}

/// A literal code point or an inclusive range in a Tcl bracket expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassMember<U = char> {
    Literal(U),
    Range(U, U),
}

impl ClassMember {
    /// Whether the member admits this code point in a case-sensitive match.
    #[must_use]
    pub fn contains(self, ch: char) -> bool {
        member_matches(self, ch, false)
    }

    fn byte_len(self) -> usize {
        match self {
            Self::Literal(ch) => ch.len_utf8(),
            Self::Range(start, end) => start.len_utf8() + 1 + end.len_utf8(),
        }
    }
}

fn member_matches<U: GlobUnit>(member: ClassMember<U>, ch: U, nocase: bool) -> bool {
    match member {
        ClassMember::Literal(literal) => literal.folded(nocase) == ch,
        ClassMember::Range(start, end) => {
            let start = start.folded(nocase);
            let end = end.folded(nocase);
            (start.min(end)..=start.max(end)).contains(&ch)
        }
    }
}

/// A unit the matcher reads: a scalar, or a release's 16-bit character unit
/// (#2177), which a bracket range compares by value, as
/// `Tcl_UniCharCaseMatch` does, and which folds as the BMP character it is.
trait GlobUnit: Copy + Ord {
    fn ascii(byte: u8) -> Self;
    fn folded(self, nocase: bool) -> Self;
}

impl GlobUnit for char {
    fn ascii(byte: u8) -> Self {
        Self::from(byte)
    }

    fn folded(self, nocase: bool) -> Self {
        fold(self, nocase)
    }
}

impl GlobUnit for u16 {
    fn ascii(byte: u8) -> Self {
        Self::from(byte)
    }

    fn folded(self, nocase: bool) -> Self {
        char::from_u32(u32::from(self))
            .and_then(|ch| Self::try_from(u32::from(fold(ch, nocase))).ok())
            .unwrap_or(self)
    }
}

fn next_class_member<U: GlobUnit>(
    chars: &mut std::iter::Peekable<impl Iterator<Item = U>>,
) -> Option<ClassMember<U>> {
    if chars.peek() == Some(&U::ascii(b']')) {
        return None;
    }
    let start = chars.next()?;
    if chars.next_if_eq(&U::ascii(b'-')).is_some() {
        // The range endpoint may itself be `]`. A dangling range at EOF
        // contributes no member, even if preceding members matched.
        Some(ClassMember::Range(start, chars.next()?))
    } else {
        Some(ClassMember::Literal(start))
    }
}

fn inspect_class(tail: &str) -> Option<(GlobClass<'_>, &str)> {
    let mut chars = tail.chars().peekable();
    let mut bytes = 0;
    while let Some(member) = next_class_member(&mut chars) {
        bytes += member.byte_len();
    }
    if bytes == 0 || chars.next() != Some(']') {
        return None;
    }
    Some((
        GlobClass {
            source: &tail[..bytes],
        },
        &tail[bytes + 1..],
    ))
}

/// Read a Tcl glob as literals, wildcards, and bracket expressions.
/// A dangling escape or an empty or unclosed class yields one `None` item
/// and ends the iterator. A caller must reach the end without that item to
/// classify the whole pattern using this projection.
pub fn pattern_atoms(pattern: &str) -> impl Iterator<Item = Option<PatternAtom<'_>>> + '_ {
    let mut chars = pattern.chars();
    std::iter::from_fn(move || {
        Some(match chars.next()? {
            '*' => Some(PatternAtom::AnyRun),
            '?' => Some(PatternAtom::AnyChar),
            '\\' => chars.next().map(PatternAtom::Literal),
            '[' => {
                if let Some((class, rest)) = inspect_class(chars.as_str()) {
                    chars = rest.chars();
                    Some(PatternAtom::Class(class))
                } else {
                    chars = "".chars();
                    None
                }
            }
            literal => Some(PatternAtom::Literal(literal)),
        })
    })
}

/// Tcl `string match ?-nocase? pattern text`.
///
/// Two allocation-free fast paths stand in front of [`do_match`], which needs
/// random access with backtracking and so has to collect both sides into
/// `Vec<char>` first. Both are answers `do_match` would reach anyway, proven
/// equivalent over a pattern × text matrix by
/// `fast_paths_agree_with_the_general_matcher`:
///
/// - `*` matches every string, including the empty one.
/// - a pattern with no metacharacter ([`is_literal`]) is consumed one
///   folded char per folded char and must end where the text does, which is
///   exactly (folded) string equality.
///
/// They are here rather than at one caller because they are properties of the
/// glob dialect, and because those two shapes dominate every consumer: `*` and
/// a plain name are what `namespace export` / `namespace import` patterns
/// almost always are. The workspace import walk alone called this ~5 M times
/// to answer one `textDocument/references`, and the two `Vec<char>`
/// allocations per call were ~1 s of it.
#[must_use]
pub fn string_case_match(pattern: &str, text: &str, nocase: bool) -> bool {
    if pattern == "*" {
        return true;
    }
    if is_literal(pattern) {
        return if nocase {
            pattern
                .chars()
                .map(|c| fold(c, true))
                .eq(text.chars().map(|c| fold(c, true)))
        } else {
            pattern == text
        };
    }
    let p: Vec<char> = pattern.chars().collect();
    let s: Vec<char> = text.chars().collect();
    do_match(&p, 0, &s, 0, nocase)
}

/// [`string_case_match`] over `model`'s character units, as `string match`
/// reads its operands (`TclStringMatchObj`): 8.4 and 8.5 read a
/// supplementary character as its four bytes and 8.6 as its two surrogate
/// halves, so a `?` matches one of them (#2177).
#[must_use]
pub fn string_case_match_in(
    pattern: &str,
    text: &str,
    nocase: bool,
    model: StringCharacterModel,
) -> bool {
    let supplementary = |s: &str| s.chars().any(|c| u32::from(c) > 0xFFFF);
    if model == StringCharacterModel::UnicodeScalars
        || !(supplementary(pattern) || supplementary(text))
    {
        return string_case_match(pattern, text, nocase);
    }
    let units = |s: &str| -> Vec<u16> {
        crate::text::UnitReader::new(model)
            .indexed_str(s)
            .map(|unit| u16::try_from(unit).unwrap_or(0xFFFD))
            .collect()
    };
    do_match(&units(pattern), 0, &units(text), 0, nocase)
}

/// `Tcl_StringCaseMatch`, which `lsearch`, `switch` and the `dict` and
/// `array` filters call on the UTF-8 string: 8.4 and 8.5 read a
/// supplementary character as its four bytes, as `string match` does, but
/// 8.6 reads it whole (`TclUtfToUCS4`) (#2177).
#[must_use]
pub fn utf_case_match_in(
    pattern: &str,
    text: &str,
    nocase: bool,
    model: StringCharacterModel,
) -> bool {
    let model = match model {
        StringCharacterModel::BmpCharsElseUtf8Bytes => model,
        _ => StringCharacterModel::UnicodeScalars,
    };
    string_case_match_in(pattern, text, nocase, model)
}

/// The case fold of one character (`Tcl_UniCharToLower`).
fn fold(c: char, nocase: bool) -> char {
    if !nocase {
        c
    } else if c.is_ascii() {
        c.to_ascii_lowercase()
    } else {
        crate::backslash::runtime_characters().to_lower(c)
    }
}

/// Match one non-`*` pattern atom at `p[pi]` against the single string char
/// `sc`, returning the pattern index just past the atom if it matched, else
/// `None`. Handles `?`, a `[...]` set/range, a `\`-escaped literal, and a plain
/// folded char — every glob atom except `*` (whose backtracking the caller
/// drives). `pi` is assumed `< p.len()`; the returned index always advances.
///
/// Factored out so the iterative star loop below can call it from both the
/// "try to extend the current match" path and the "resume after a `*`" path
/// without duplicating the atom semantics (which must stay byte-identical to
/// `Tcl_StringCaseMatch`).
fn match_one<U: GlobUnit>(p: &[U], pi: usize, sc: U, nocase: bool) -> Option<usize> {
    let pc = p[pi];

    // `?` — any single char.
    if pc == U::ascii(b'?') {
        return Some(pi + 1);
    }

    // `[...]` — a set, possibly with `a-z`/reversed `z-a` ranges.
    if pc == U::ascii(b'[') {
        let mut members = p[pi + 1..].iter().copied().peekable();
        let ch1 = sc.folded(nocase);
        let mut matched = false;
        // Scan members until the closing `]`. A member match doesn't stop the
        // scan early — we still walk to `]` so the returned index is correct.
        while let Some(member) = next_class_member(&mut members) {
            matched |= member_matches(member, ch1, nocase);
        }
        if !matched {
            return None;
        }
        // At EOF an unclosed class has consumed the rest of the pattern.
        let _ = members.next_if_eq(&U::ascii(b']'));
        return Some(p.len() - members.len());
    }

    // `\` — strip it and match the next char literally (the escaped char folds
    // like any other). A trailing `\` (nothing to escape) cannot match.
    let mut pj = pi;
    if pc == U::ascii(b'\\') {
        pj += 1;
        if pj >= p.len() {
            return None;
        }
    }

    // Ordinary (or escaped) character: fold-compare one char from each side.
    if p[pj].folded(nocase) == sc.folded(nocase) {
        Some(pj + 1)
    } else {
        None
    }
}

/// Iterative glob matcher with a single `*` resume point, giving `O(n·m)` worst
/// case rather than a naive recursion's `O(2^n)` (a pattern like
/// `a*a*…a*b` against a run of `a`s would blow up exponentially with naive
/// backtracking — a denial of
/// service, since glob patterns come from attacker-controllable LSP buffers via
/// `string match`, `lsearch -glob`, `switch -glob`, `array names`, and the
/// compiler's glob folding). This is the classic backtracking wildcard match: on
/// a literal mismatch we rewind only to the most recent `*` and let it swallow
/// one more string char, never re-exploring earlier `*`s.
fn do_match<U: GlobUnit>(p: &[U], mut pi: usize, s: &[U], mut si: usize, nocase: bool) -> bool {
    // The single resume point: `star_pat` is the pattern index just after the
    // last `*` we committed to, and `star_str` is the string index it was first
    // tried at; on a mismatch we backtrack there with `star_str` advanced by one.
    let mut star_pat: Option<usize> = None;
    let mut star_str = 0usize;

    loop {
        let advanced = if pi < p.len() && p[pi] == U::ascii(b'*') {
            // Collapse a `*` run and record the single resume point. A trailing
            // `*` matches the remaining string outright.
            while pi < p.len() && p[pi] == U::ascii(b'*') {
                pi += 1;
            }
            if pi >= p.len() {
                return true;
            }
            star_pat = Some(pi);
            star_str = si;
            true
        } else if pi < p.len()
            && si < s.len()
            && let Some(next_pi) = match_one(p, pi, s[si], nocase)
        {
            // The atom at `pi` matched `s[si]`: advance both. (`match_one` may
            // push `pi` to `p.len()` for an unterminated `[`; the end-of-pattern
            // check below then settles the match on whether `si` is also at the
            // end, exactly as the C's unclosed-bracket rule does.)
            pi = next_pi;
            si += 1;
            true
        } else {
            false
        };
        if advanced {
            continue;
        }

        // Could not advance the pattern here. If both sides ended together it is
        // a match; otherwise rewind to the last `*` (letting it absorb one more
        // char) if there is one, else fail.
        if pi >= p.len() && si >= s.len() {
            return true;
        }
        let Some(resume) = star_pat else {
            return false;
        };
        if star_str >= s.len() {
            return false; // the `*` has already swallowed the whole string
        }
        star_str += 1;
        si = star_str;
        pi = resume;
    }
}

/// The glob pattern `release` compiles the literal regular expression `re`
/// into, with whether matching it is an exact comparison, or `None` where it
/// compiles no such pattern: [`re_to_glob`] from 8.5, and in 8.4 only plain
/// text with anchors or `.*` at its ends.
#[must_use]
pub fn compiled_re_glob(re: &[u8], release: tcl_dialect::TclVersion) -> Option<(Vec<u8>, bool)> {
    if release > tcl_dialect::TclVersion::V8_4 {
        return re_to_glob(re);
    }
    if re.is_empty() {
        return Some((b"*".to_vec(), false));
    }
    let mut text = re;
    let mut anchor_left = false;
    if let Some(rest) = text.strip_prefix(b"^") {
        (text, anchor_left) = (rest, true);
    }
    let mut anchor_right = false;
    if let Some(rest) = text
        .strip_suffix(b"$")
        .filter(|rest| !rest.ends_with(b"\\"))
    {
        (text, anchor_right) = (rest, true);
    }
    if let Some(rest) = text.strip_prefix(b".*") {
        (text, anchor_left) = (rest, false);
    }
    if let Some(rest) = text
        .strip_suffix(b".*")
        .filter(|rest| !rest.is_empty() && !rest.ends_with(b"\\"))
    {
        (text, anchor_right) = (rest, false);
    }
    if text.iter().any(|c| b"*+?{}()[].\\|^$".contains(c)) {
        return None;
    }
    let star = |anchored: bool| if anchored { &b""[..] } else { b"*" };
    let glob = [star(anchor_left), text, star(anchor_right)].concat();
    Some((glob, anchor_left && anchor_right))
}

/// A regular expression as the glob pattern `TclReToGlob` turns it into, with
/// whether matching it is an exact comparison (both anchors and nothing
/// else special), or `None` where it is no simple glob: the conversion
/// `TclCompileRegexpCmd` (8.5 on) makes of a literal pattern before it
/// chooses `INST_STR_EQ` or `INST_STR_MATCH` over `INST_REGEXP`.
#[must_use]
pub fn re_to_glob(re: &[u8]) -> Option<(Vec<u8>, bool)> {
    let mut out = Vec::with_capacity(re.len() + 2);
    if let Some(rest) = re.strip_prefix(b"***=") {
        out.push(b'*');
        for &c in rest {
            if matches!(c, b'\\' | b'*' | b'[' | b']' | b'?') {
                out.push(b'\\');
            }
            out.push(c);
        }
        out.push(b'*');
        return Some((out, false));
    }
    let mut anchor_left = re.first() == Some(&b'^');
    let mut anchor_right = false;
    let mut last_is_star = !anchor_left;
    let mut stars = 0;
    let mut p = usize::from(anchor_left);
    if !anchor_left {
        out.push(b'*');
    }
    while p < re.len() {
        match re[p] {
            b'\\' => {
                p += 1;
                match re.get(p).copied().unwrap_or(0) {
                    b'a' => out.push(0x07),
                    b'b' => out.push(0x08),
                    b'f' => out.push(0x0c),
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'v' => out.push(0x0b),
                    b'B' | b'\\' => {
                        out.extend_from_slice(b"\\\\");
                        anchor_left = false;
                    }
                    c @ (b'*' | b'[' | b']' | b'?') => {
                        out.push(b'\\');
                        out.push(c);
                        anchor_left = false;
                    }
                    c @ (b'{' | b'}' | b'(' | b')' | b'+' | b'.' | b'|' | b'^' | b'$') => {
                        out.push(c);
                    }
                    _ => return None,
                }
            }
            b'.' => {
                anchor_left = false;
                match re.get(p + 1) {
                    Some(b'*') => {
                        p += 2;
                        if !last_is_star {
                            out.push(b'*');
                            last_is_star = true;
                            stars += 1;
                        }
                        continue;
                    }
                    Some(b'+') => {
                        p += 2;
                        out.extend_from_slice(b"?*");
                        last_is_star = true;
                        stars += 1;
                        continue;
                    }
                    _ => out.push(b'?'),
                }
            }
            b'$' => {
                if p + 1 != re.len() {
                    return None;
                }
                anchor_right = true;
            }
            b'*' | b'+' | b'?' | b'|' | b'^' | b'{' | b'}' | b'(' | b')' | b'[' | b']' => {
                return None;
            }
            c => out.push(c),
        }
        last_is_star = false;
        p += 1;
    }
    // More than one unanchored `*` risks more backtracking than the regexp
    // engine, so C declines it.
    if stars > 1 {
        return None;
    }
    if !anchor_right && !last_is_star {
        out.push(b'*');
    }
    Some((out, anchor_left && anchor_right))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// U+1D11E under each release, as tclsh 8.4.20, 8.6.18 and 9.0.5 match
    /// it: `string match` reads units, the glob filters read 8.6's whole.
    #[test]
    fn a_supplementary_character_matches_by_the_releases_units() {
        let text = "a\u{1D11E}b";
        let read = |pattern, model| {
            (
                string_case_match_in(pattern, text, false, model),
                utf_case_match_in(pattern, text, false, model),
            )
        };
        let bytes = StringCharacterModel::BmpCharsElseUtf8Bytes;
        let utf16 = StringCharacterModel::Utf16CodeUnits;
        let scalars = StringCharacterModel::UnicodeScalars;
        assert_eq!(read("a????b", bytes), (true, true));
        assert_eq!(read("a?b", bytes), (false, false));
        assert_eq!(read("a??b", utf16), (true, false));
        assert_eq!(read("a?b", utf16), (false, true));
        assert_eq!(read("a?b", scalars), (true, true));
        for (model, inside) in [
            (bytes, (false, false)),
            (utf16, (true, false)),
            (scalars, (false, false)),
        ] {
            assert_eq!(read("a[\u{D7FF}-\u{E000}]*", model), inside, "{model:?}");
            assert_eq!(
                read("a[\u{E000}-\u{1D11E}]*", model),
                (true, true),
                "{model:?}"
            );
        }
        assert!(string_case_match_in(
            "*\u{FF41}",
            "\u{10000}\u{FF21}",
            true,
            utf16
        ));
    }

    #[test]
    fn literals_and_empty() {
        assert!(string_match("", ""));
        assert!(string_match("abc", "abc"));
        assert!(!string_match("abc", "abd"));
        assert!(!string_match("abc", "ab"));
        assert!(!string_match("ab", "abc"));
    }

    #[test]
    fn star() {
        assert!(string_match("*", ""));
        assert!(string_match("*", "anything"));
        assert!(string_match("a*", "abc"));
        assert!(string_match("*c", "abc"));
        assert!(string_match("a*c", "abXYZc"));
        assert!(string_match("a**c", "ac")); // collapsed run
        assert!(!string_match("a*c", "ab"));
        assert!(string_match("::foo::*", "::foo::bar"));
        assert!(!string_match("::foo::*", "::baz::bar"));
    }

    #[test]
    fn question() {
        assert!(string_match("a?c", "abc"));
        assert!(!string_match("a?c", "ac"));
        assert!(!string_match("a?", "a"));
    }

    #[test]
    fn classes_and_ranges() {
        assert!(string_match("[abc]", "b"));
        assert!(!string_match("[abc]", "d"));
        assert!(string_match("[a-z]", "m"));
        assert!(string_match("[z-a]", "m")); // reversed range
        assert!(!string_match("[a-z]", "M"));
        assert!(string_match("foo[0-9]", "foo7"));
        assert!(string_match("[A-Za-z]*", "Hello"));
        assert!(string_match("[a-]]x", "]x"));
        assert!(string_match(r"[\]", "\\"));
        assert!(string_match("[[]", "["));
        assert!(!string_match("[]", "]"));
    }

    #[test]
    fn escapes() {
        assert!(string_match(r"a\*c", "a*c"));
        assert!(!string_match(r"a\*c", "abc"));
        assert!(string_match(r"\[x\]", "[x]"));
    }

    #[test]
    fn pattern_atoms_decode_escapes_and_keep_wildcards() {
        use PatternAtom::{AnyChar, AnyRun, Literal};

        assert!(pattern_atoms(r"\?\[\]\*\\?*Ω]").eq([
            Some(Literal('?')),
            Some(Literal('[')),
            Some(Literal(']')),
            Some(Literal('*')),
            Some(Literal('\\')),
            Some(AnyChar),
            Some(AnyRun),
            Some(Literal('Ω')),
            Some(Literal(']')),
        ]));
    }

    #[test]
    fn pattern_atoms_keep_bracket_members_and_the_next_atom() {
        use ClassMember::{Literal, Range};

        let mut atoms = pattern_atoms(r"[9-0][a-]][Ω?*\]*");
        for expected in [
            &[Range('9', '0')][..],
            &[Range('a', ']')],
            &[Literal('Ω'), Literal('?'), Literal('*'), Literal('\\')],
        ] {
            let Some(Some(PatternAtom::Class(class))) = atoms.next() else {
                panic!("expected a class with members {expected:?}");
            };
            assert!(class.members().eq(expected.iter().copied()));
        }
        assert_eq!(atoms.next(), Some(Some(PatternAtom::AnyRun)));
        assert_eq!(atoms.next(), None);
        assert!(Range('9', '0').contains('7'));
        assert!(!Range('9', '0').contains('='));
    }

    #[test]
    fn pattern_atoms_stop_on_empty_or_unclosed_classes_and_dangling_escape() {
        for pattern in ["a[]*", "a[bc", "a[a-]", "a\\"] {
            let mut atoms = pattern_atoms(pattern);
            assert_eq!(atoms.next(), Some(Some(PatternAtom::Literal('a'))));
            assert_eq!(atoms.next(), Some(None));
            assert_eq!(atoms.next(), None);
        }
    }

    #[test]
    fn nocase() {
        assert!(string_case_match("ABC", "abc", true));
        assert!(string_case_match("[a-z]", "M", true));
        assert!(!string_case_match("ABC", "abc", false));
    }

    #[test]
    fn unclosed_class() {
        // Matches a member, then runs out of pattern: match iff string also ends.
        assert!(string_match("[abc", "a"));
        assert!(!string_match("[abc", "ab"));
        // No member match before the (missing) close ⇒ no match.
        assert!(!string_match("[xyz", "a"));
        // An unterminated class ending in a dangling `-` still honours an earlier
        // member match: the scan runs to the (missing) `]`, skipping the `-`.
        assert!(string_match("[ab-", "a"));
        assert!(!string_match("[ab-", "b"));
        assert!(!string_match("[ab-", "aa"));
        assert!(string_match("[a-]", "]"));
    }

    /// [`string_case_match`]'s two allocation-free fast paths
    /// (`*`, and a metacharacter-free pattern) must answer exactly what the
    /// general matcher would. Checked over a full pattern × text matrix, in
    /// both case modes, against [`do_match`] called directly — so a future
    /// change to either side that makes them disagree fails here rather than
    /// silently changing what `namespace export` covers.
    ///
    /// The matrix deliberately mixes the shapes the fast paths claim (`*`, a
    /// plain name, the empty pattern, non-ASCII, case pairs) with ones they
    /// must decline to (`*x`, `?`, `[ab]`, an escaped literal, an
    /// unterminated class), so the test also pins that [`is_literal`] is not
    /// over-claiming.
    #[test]
    fn fast_paths_agree_with_the_general_matcher() {
        let patterns = [
            "*", "", "Resistor", "resistor", "R", "*x", "x*", "a*b", "?", "a?", "[ab]", "[abc",
            "\\*", "\\a", "p[ab]", "Ω", "ΩΩ", "a\\", "**", "*R*",
        ];
        let texts = [
            "", "*", "R", "Resistor", "resistor", "RESISTOR", "x", "ax", "ab", "a", "p a", "pa",
            "Ω", "ω", "a\\", "\\", "aXb",
        ];
        for pattern in patterns {
            for text in texts {
                for nocase in [false, true] {
                    let p: Vec<char> = pattern.chars().collect();
                    let s: Vec<char> = text.chars().collect();
                    let general = do_match(&p, 0, &s, 0, nocase);
                    assert_eq!(
                        string_case_match(pattern, text, nocase),
                        general,
                        "fast path disagreed: pattern={pattern:?} text={text:?} nocase={nocase}",
                    );
                }
            }
        }
    }

    /// [`is_literal`] must claim a pattern only when `string_match` against it
    /// really is string equality — the property the fast path above rests on.
    #[test]
    fn is_literal_claims_exactly_the_patterns_that_are_string_equality() {
        for pattern in ["", "R", "Resistor", "a b", "Ω", "-", "]", "{p}"] {
            assert!(is_literal(pattern), "should be literal: {pattern:?}");
            assert!(string_match(pattern, pattern), "{pattern:?}");
        }
        // Every metacharacter the matcher acts on disqualifies a pattern, and
        // each of these really does match something other than itself.
        for (pattern, other) in [
            ("*", "anything"),
            ("?", "z"),
            ("[ab]", "a"),
            ("\\*", "*"),
            ("a*", "abc"),
        ] {
            assert!(!is_literal(pattern), "should not be literal: {pattern:?}");
            assert!(string_match(pattern, other), "{pattern:?} vs {other:?}");
            assert_ne!(pattern, other);
        }
    }

    #[test]
    fn byte_literal_detection_matches_tcl_match_is_trivial() {
        for pattern in [&b""[..], &b"plain"[..], &b"raw\xff"[..], &b"]"[..]] {
            assert!(is_literal_bytes(pattern), "should be literal: {pattern:?}");
        }
        for pattern in [&b"*"[..], &b"a?"[..], &b"[ab]"[..], &b"raw\xff\\x"[..]] {
            assert!(
                !is_literal_bytes(pattern),
                "should not be literal: {pattern:?}"
            );
        }
    }

    #[test]
    fn byte_match_preserves_invalid_utf8_identity() {
        assert!(string_match_bytes(b"plain*", b"plaintext"));
        assert!(string_match_bytes(b"raw\xff", b"raw\xff"));
        assert!(!string_match_bytes(b"raw\xff", b"raw\xfe"));
        assert!(!string_match_bytes(b"*", b"raw\xff"));
    }

    #[test]
    fn star_backtracking_is_not_exponential() {
        // A naive recursive `*` handling is O(2^n): `a*a*…a*b` (16 stars)
        // against a run of 'a's with no trailing 'b' takes
        // ~14s for 32 'a's — a DoS reachable from `string match`/`switch -glob`/
        // `array names` on attacker-controlled buffers. The iterative single-
        // resume matcher is O(n·m), so 40 'a's must return (no match) instantly.
        let pattern = "a*a*a*a*a*a*a*a*a*a*a*a*a*a*a*a*b";
        let text = "a".repeat(40);
        let start = std::time::Instant::now();
        assert!(!string_match(pattern, &text));
        // Generous bound: the pathological recursion was seconds; this is µs.
        assert!(
            start.elapsed() < std::time::Duration::from_secs(1),
            "glob match took too long: {:?}",
            start.elapsed()
        );
    }

    /// `TclReToGlob` (8.6.18): anchors become an exact comparison, `.` a
    /// `?`, `.*` and `.+` a star, and anything else special declines.
    #[test]
    fn re_to_glob_converts_as_tcl_re_to_glob_does() {
        let glob =
            |re: &str| re_to_glob(re.as_bytes()).map(|(g, e)| (String::from_utf8(g).unwrap(), e));
        assert_eq!(glob("abc"), Some(("*abc*".into(), false)));
        assert_eq!(glob("^abc$"), Some(("abc".into(), true)));
        assert_eq!(glob("^a.c$"), Some(("a?c".into(), false)));
        assert_eq!(glob("^a.*"), Some(("a*".into(), false)));
        assert_eq!(glob("a.+b"), Some(("*a?*b*".into(), false)));
        assert_eq!(glob("a\\.b"), Some(("*a.b*".into(), false)));
        assert_eq!(glob("***=a*b"), Some(("*a\\*b*".into(), false)));
        assert_eq!(glob("a.*b.*c"), None);
        assert_eq!(glob("a+"), None);
        assert_eq!(glob("a$b"), None);
        assert_eq!(glob("a\\d"), None);
        assert_eq!(glob(""), Some(("*".into(), false)));
    }
}
