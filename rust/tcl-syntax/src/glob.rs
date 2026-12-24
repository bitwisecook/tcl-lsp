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

//! Unicode-scalar glob compatibility helpers for analysis and display strings.
//!
//! Native engines select [`crate::native_glob::NativeGlobProtocol`] with an
//! independently retained issuer and actual object storage or named purpose.
//! These helpers use Rust Unicode casing and grant no native byte/object,
//! C-string extent, exact table lookup or callback-effect proof.

/// Tcl `string match pattern text` (case-sensitive).
#[must_use]
pub fn string_match(pattern: &str, text: &str) -> bool {
    string_case_match(pattern, text, false)
}

/// Compatibility matching for Unicode analysis strings, with exact equality
/// for non-UTF-8 operands. This is not a native Tcl byte-string recipe; native
/// consumers must use [`crate::native_glob`] and an explicit protocol/purpose.
#[must_use]
pub fn string_match_bytes(pattern: &[u8], text: &[u8]) -> bool {
    match (core::str::from_utf8(pattern), core::str::from_utf8(text)) {
        (Ok(pattern), Ok(text)) => string_match(pattern, text),
        _ => pattern == text,
    }
}

use tcl_dialect::TclVersion;
mod atoms;

pub use atoms::{ClassMember, GlobClass, PatternAtom, pattern_atoms};
pub use tcl_value_syntax::glob::{GlobComponent, GlobRole};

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
/// Inspect the complete supplied byte extent without Unicode conversion.
/// Native trivial-pattern selection first applies the operation's extent via
/// [`crate::native_glob::name_pattern_uses_exact_lookup`].
#[must_use]
pub fn is_literal_bytes(pattern: &[u8]) -> bool {
    !pattern
        .iter()
        .any(|&byte| GlobRole::from_unit(u32::from(byte)).is_some())
}

/// Quote glob metacharacters in analytical text without changing other data.
/// Callers retain the selected native matcher, input extent and namespace
/// pattern purpose; this text projection grants no lookup identity.
#[must_use]
pub fn literal_pattern(text: &str) -> String {
    let mut pattern = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(ch, '*' | '?' | '[' | ']' | '\\') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern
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
    let p: Vec<u32> = pattern.chars().map(u32::from).collect();
    let s: Vec<u32> = text.chars().map(u32::from).collect();
    do_match(&p, 0, &s, 0, nocase)
}

/// [`string_case_match`] over a release's own character units, which need not
/// be Unicode scalars. With `nocase` both are read in that release's lower
/// case.
#[must_use]
pub fn unit_case_match(pattern: &[u32], text: &[u32], nocase: Option<TclVersion>) -> bool {
    let Some(release) = nocase else {
        return do_match(pattern, 0, text, 0, false);
    };
    let lower = |units: &[u32]| -> Vec<u32> {
        units.iter().map(|&unit| release.lower_case(unit)).collect()
    };
    do_match(&lower(pattern), 0, &lower(text), 0, false)
}

/// Single-code-point case fold (mirrors `Tcl_UniCharToLower`'s 1:1 mapping).
fn fold(c: char, nocase: bool) -> char {
    if nocase {
        c.to_lowercase().next().unwrap_or(c)
    } else {
        c
    }
}

/// [`fold`] of a unit, half of a surrogate pair having no case.
fn fold_unit(unit: u32, nocase: bool) -> u32 {
    if nocase {
        char::from_u32(unit).map_or(unit, |c| u32::from(fold(c, true)))
    } else {
        unit
    }
}

const STAR: u32 = b'*' as u32;
const ANY: u32 = b'?' as u32;
const OPEN: u32 = b'[' as u32;
const CLOSE: u32 = b']' as u32;
const RANGE: u32 = b'-' as u32;
const ESCAPE: u32 = b'\\' as u32;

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
fn match_one(p: &[u32], pi: usize, sc: u32, nocase: bool) -> Option<usize> {
    let pc = p[pi];

    // `?` — any single char.
    if pc == ANY {
        return Some(pi + 1);
    }

    // `[...]` — a set, possibly with `a-z`/reversed `z-a` ranges.
    if pc == OPEN {
        let mut pj = pi + 1;
        let ch1 = fold_unit(sc, nocase);
        let mut matched = false;
        // Scan members until the closing `]`. A member match doesn't stop the
        // scan early — we still walk to `]` so the returned index is correct.
        while pj < p.len() && p[pj] != CLOSE {
            let start = fold_unit(p[pj], nocase);
            pj += 1;
            if pj < p.len() && p[pj] == RANGE {
                pj += 1;
                if pj >= p.len() {
                    // Dangling `-` with the pattern exhausted (an unterminated
                    // class ending in `-`): the C just runs off the end skipping
                    // it, so any *earlier* member match still stands. Stop the
                    // scan and keep whatever `matched` we already have.
                    break;
                }
                let end = fold_unit(p[pj], nocase);
                pj += 1;
                if (start <= ch1 && ch1 <= end) || (end <= ch1 && ch1 <= start) {
                    matched = true;
                }
            } else if start == ch1 {
                matched = true;
            }
        }
        if !matched {
            return None;
        }
        // Skip past the closing `]`. If the pattern ran out before `]` (an
        // unterminated class that still matched a member), the C treats the rest
        // of the pattern as consumed — leave `pj` at `p.len()` so the caller's
        // end-of-pattern check decides the overall match on the string's end.
        while pj < p.len() && p[pj] != CLOSE {
            pj += 1;
        }
        if pj < p.len() {
            pj += 1; // step over the `]`
        }
        return Some(pj);
    }

    // `\` — strip it and match the next char literally (the escaped char folds
    // like any other). A trailing `\` (nothing to escape) cannot match.
    let mut pj = pi;
    if pc == ESCAPE {
        pj += 1;
        if pj >= p.len() {
            return None;
        }
    }

    // Ordinary (or escaped) character: fold-compare one char from each side.
    if fold_unit(p[pj], nocase) == fold_unit(sc, nocase) {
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
fn do_match(p: &[u32], mut pi: usize, s: &[u32], mut si: usize, nocase: bool) -> bool {
    // The single resume point: `star_pat` is the pattern index just after the
    // last `*` we committed to, and `star_str` is the string index it was first
    // tried at; on a mismatch we backtrack there with `star_str` advanced by one.
    let mut star_pat: Option<usize> = None;
    let mut star_str = 0usize;

    loop {
        let advanced = if pi < p.len() && p[pi] == STAR {
            // Collapse a `*` run and record the single resume point. A trailing
            // `*` matches the remaining string outright.
            while pi < p.len() && p[pi] == STAR {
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

/// The anchored, dot-all regular expression that matches exactly what the Tcl `string
/// match` pattern `pattern` matches, case-sensitively: `*` and `?` become
/// `.*` and `.`, a `[...]` set (ranges in either order, an unterminated set
/// running to the end) becomes a class, a backslash makes the next character
/// literal, and every
/// other character is literal. The F5 `matches` and `matches_glob`
/// operators measure as this match on BIG-IP 21.1.0.1
/// (`evidence/tcl/bigip-f5-matches-operator-semantics.md`).
#[must_use]
pub fn glob_to_re(pattern: &str) -> String {
    fn literal(out: &mut String, c: char) {
        if "\\.+*?()|[]{}^$-".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::from("(?s)^");
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' => out.push_str(".*"),
            '?' => out.push('.'),
            '\\' if i + 1 < chars.len() => {
                i += 1;
                literal(&mut out, chars[i]);
            }
            '[' => {
                // `Tcl_StringCaseMatch`: a `]` before any item closes the set,
                // `-` takes the next character (even `]`) as a range end, a
                // range missing its end never matches, and an unterminated
                // set is the pattern's last element.
                let mut class = String::new();
                i += 1;
                while let Some(&start) = chars.get(i).filter(|&&c| c != ']') {
                    if chars.get(i + 1) == Some(&'-') {
                        if let Some(&end) = chars.get(i + 2) {
                            let (from, to) = if start <= end {
                                (start, end)
                            } else {
                                (end, start)
                            };
                            literal(&mut class, from);
                            class.push('-');
                            literal(&mut class, to);
                        }
                        i += 3;
                    } else {
                        literal(&mut class, start);
                        i += 1;
                    }
                }
                if class.is_empty() {
                    out.push_str("\\b\\B");
                } else {
                    out.push('[');
                    out.push_str(&class);
                    out.push(']');
                }
            }
            '\\' if i + 1 == chars.len() => out.push_str("\\b\\B"),
            c => literal(&mut out, c),
        }
        i += 1;
    }
    out.push('$');
    out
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
mod glob_to_re_tests {
    use super::{glob_to_re, string_match};

    /// The regex agrees with `string match` on every pattern and subject,
    /// including the BIG-IP `matches` table.
    #[test]
    fn regex_agrees_with_string_match() {
        let patterns = [
            "a*",
            "a?c",
            "[abc]",
            "a.c",
            "*",
            "",
            "?",
            "[a-z]*",
            "[z-a]",
            "x[0-9]y",
            "\\*lit",
            "a\\?b",
            "[abc",
            "[]",
            "a+b",
            "(a)",
            "^a$",
            "a|b",
            "[.]",
            "[-]",
            "[a-]",
            "*.io",
            "/api/*/v2",
            "\\[x\\]",
            "a\\",
            "[\\]]",
            "[]]",
            "[a-",
            "[ab-",
            "x[",
            "[a-]",
        ];
        let subjects = [
            "abc",
            "a.c",
            "axc",
            "b",
            "d",
            "",
            "abcd",
            "ABC",
            "m",
            "x5y",
            "*lit",
            "a?b",
            "a",
            "a+b",
            "(a)",
            "^a$",
            "a|b",
            ".",
            "-",
            "www.io",
            "/api/x/v2",
            "[x]",
            "a\\",
            "]",
            "a\nc",
            "\n",
        ];
        for pattern in patterns {
            let re = regex::Regex::new(&glob_to_re(pattern)).unwrap();
            for subject in subjects {
                assert_eq!(
                    re.is_match(subject),
                    string_match(pattern, subject),
                    "{pattern:?} on {subject:?} via {}",
                    glob_to_re(pattern)
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_pattern_preserves_metacharacters_as_data() {
        for text in [
            "",
            ":literal",
            "ghost*",
            "quer?",
            "a[0]",
            r"a\b",
            "é*",
            "::N::cmd?",
        ] {
            let pattern = literal_pattern(text);
            assert!(string_match(&pattern, text));
            assert!(!string_match(&pattern, &format!("{text}x")));
        }
        assert!(!string_match(&literal_pattern("ghost*"), "ghostOther"));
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
    }

    #[test]
    fn escapes() {
        assert!(string_match(r"a\*c", "a*c"));
        assert!(!string_match(r"a\*c", "abc"));
        assert!(string_match(r"\[x\]", "[x]"));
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
        assert!(!string_match("[ab-", "aa"));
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
                    let p: Vec<u32> = pattern.chars().map(u32::from).collect();
                    let s: Vec<u32> = text.chars().map(u32::from).collect();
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
