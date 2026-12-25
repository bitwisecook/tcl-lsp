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

//! Literal parsing and Tcl-source rendering for the optimiser.

pub use tcl_analysis::value_transfer::format_constant_with_policy;
use tcl_values::expr::FoldPolicy;
use tcl_values::lattice::ConstValue;

/// Grammar of a word that can be emitted into Tcl source without
/// needing brace quoting:
/// `[A-Za-z0-9_./:+-]+`.
#[must_use]
pub fn is_safe_word(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'/' | b':' | b'+' | b'-')
        })
}

/// Return `true` when `text` contains no substitutions — no `$`,
/// no `[`, no `{`, no backslash.
#[must_use]
pub fn is_plain_literal(text: &str) -> bool {
    !text.contains(['$', '[', '{', '\\'])
}

/// Parse `value` into a `Literal` (int / bool / safe string), or
/// `None` when the text does not fit those grammars.
///
/// Parses as:
///
/// - decimal integer literal → `Literal::Int`,
/// - case-insensitive `"true"` / `"false"` → `Literal::Bool`,
/// - otherwise, any `is_safe_word` text → `Literal::Str`,
/// - everything else → `None`.
#[must_use]
pub fn literal_from_constant_str(value: &str) -> Option<Literal> {
    if let Some(i) = parse_decimal_int(value) {
        return Some(Literal::Int(i));
    }
    let lowered = value.trim().to_ascii_lowercase();
    if lowered == "true" {
        return Some(Literal::Bool(true));
    }
    if lowered == "false" {
        return Some(Literal::Bool(false));
    }
    if is_safe_word(value) {
        return Some(Literal::Str(value.to_owned()));
    }
    None
}

/// Tagged value used by [`literal_from_constant_str`] and
/// [`render_folded_literal`].
#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    /// Integer literal.
    Int(i64),
    /// Floating-point literal.
    Float(f64),
    /// Boolean literal.
    Bool(bool),
    /// String literal (safe word).
    Str(String),
}

/// Render a folded value back to Tcl source text. Renders as:
///
/// - bool → `"1"` / `"0"`.
/// - int → decimal string.
/// - float whose value is an integer of magnitude below 1e16 →
///   that integer's decimal string; every other float returns
///   `None` (Tcl's default formatting is lossy).
/// - string → echoed verbatim when [`is_safe_word`]; otherwise
///   `None`.
#[must_use]
pub fn render_folded_literal(value: &Literal) -> Option<String> {
    match value {
        Literal::Bool(b) => Some(if *b { "1".into() } else { "0".into() }),
        Literal::Int(i) => Some(i.to_string()),
        Literal::Float(f) => {
            if f.fract() == 0.0 && f.is_finite() && f.abs() < 1e16 {
                // Integral float within +/-1e16 is exactly representable and
                // fits `i64`; render its exact integer decimal (no lossy
                // `as` cast — `{:.0}` of an integral float is exact here).
                // `+ 0.0` normalises `-0.0` to `0.0` so it renders as "0".
                Some(format!("{:.0}", f + 0.0))
            } else {
                None
            }
        }
        Literal::Str(s) => is_safe_word(s).then(|| s.clone()),
    }
}

/// Quote a string value into a Tcl word suitable for emission.
/// Renders as:
///
/// - empty → `"{}"`.
/// - [`is_safe_word`] → unwrapped.
/// - contains `{`, `}`, backslash, or CR/LF → `None` (needs
///   escaping the caller must handle).
/// - otherwise → `{value}`.
#[must_use]
#[cfg(test)]
pub fn render_static_string_word(value: &str) -> Option<String> {
    if value.is_empty() {
        return Some("{}".into());
    }
    if is_safe_word(value) {
        return Some(value.to_owned());
    }
    if value.contains(['{', '}', '\\', '\n', '\r']) {
        return None;
    }
    Some(format!("{{{value}}}"))
}

/// Configured literal source word under the optimiser's existing conservative
/// construction policy. Braces, backslashes and line breaks remain excluded;
/// the shared full-word constructor validates the actual supplied grammar.
/// This provides syntax only, not result/object or rewrite equivalence.
#[must_use]
pub fn render_static_string_word_in(value: &str, config: tcl_lexer::LexerConfig) -> Option<String> {
    if value.contains(['{', '}', '\\', '\n', '\r']) {
        return None;
    }
    tcl_syntax::word_rules::lexical_unicode_source_word(value, config)
}

/// `value` as text to splice into a quoted word, which may itself sit in a
/// braced script: a brace or a control character is escaped, so neither the
/// enclosing script's extent nor the script file's line endings change it.
/// A value whose text Tcl would substitute is refused.
#[must_use]
pub fn quoted_interpolation_text(value: &str, config: tcl_lexer::LexerConfig) -> Option<String> {
    if value.contains(['$', '[', ']', '\\', '"']) {
        return None;
    }
    if !value.contains(['{', '}']) && !value.chars().any(|c| c.is_control() && c != '\n') {
        return Some(value.to_owned());
    }
    tcl_syntax::backslash::literal_quoted_source_fragment_in_braced_script(value, config)
}

/// Whether `prefix`, part of a quoted word, ends in a `$name` that `following`
/// would become a part of.
#[must_use]
pub fn extends_open_reference(prefix: &str, following: Option<char>) -> bool {
    let extends_a_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | ':');
    following.is_some_and(|c| extends_a_name(c) || matches!(c, '{' | '('))
        && prefix
            .trim_end_matches(extends_a_name)
            .strip_suffix('$')
            .is_some_and(|before| {
                let slashes = before.bytes().rev().take_while(|b| *b == b'\\').count();
                slashes % 2 == 0
            })
}

/// Whether splicing `text` between `prefix` and `suffix` of a quoted word
/// leaves both as they were read: no escape and no `$name` of the prefix takes
/// characters from what follows it. `escapes` are the grammars that may read
/// the word.
#[must_use]
pub fn quoted_splice_is_inert(
    prefix: &str,
    text: &str,
    suffix: &str,
    escapes: &[tcl_dialect::EscapeSyntax],
) -> bool {
    let joined = format!("{prefix}{text}{suffix}");
    if extends_open_reference(prefix, joined[prefix.len()..].chars().next()) {
        return false;
    }
    escapes.iter().all(|escapes| {
        prefix.match_indices('\\').all(|(start, _)| {
            tcl_syntax::backslash::escape_end_in(&joined, start, *escapes) <= prefix.len()
        })
    })
}

/// Render a [`ConstValue`] (from the SCCP lattice) as Tcl source
/// text. Without an execution policy, floating string materialisation is
/// unproved; use [`format_constant_with_policy`] when the caller retains one.
#[must_use]
pub fn format_constant(value: &ConstValue) -> Option<String> {
    format_constant_with_policy(value, FoldPolicy::default())
}

// Decimal int parsing (kept private so the rest of the crate is
// not tempted to use it as a general-purpose integer parser).

fn parse_decimal_int(text: &str) -> Option<i64> {
    let s = text.trim();
    if s.is_empty() {
        return None;
    }
    // Tcl accepts an optional leading `+` or `-`.
    let (sign, rest) = match s.as_bytes()[0] {
        b'+' => (1_i64, &s[1..]),
        b'-' => (-1_i64, &s[1..]),
        _ => (1_i64, s),
    };
    if rest.is_empty() {
        return None;
    }
    if !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Leading zero only allowed for the single digit "0" (to avoid
    // octal-shaped values being reparsed by downstream code).
    if rest.len() > 1 && rest.starts_with('0') {
        return None;
    }
    let mag: i64 = rest.parse().ok()?;
    sign.checked_mul(mag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_word_grammar() {
        assert!(is_safe_word("foo"));
        assert!(is_safe_word("foo-bar"));
        assert!(is_safe_word("ns::proc"));
        assert!(is_safe_word("/path/to/file.tcl"));
        assert!(is_safe_word("+7"));
        assert!(!is_safe_word(""));
        assert!(!is_safe_word("has space"));
        assert!(!is_safe_word("has$dollar"));
        assert!(!is_safe_word("has{brace"));
    }

    #[test]
    fn static_var_word_grammar() {
        assert!(tcl_syntax::naming::is_static_variable_source_word("foo"));
        assert!(tcl_syntax::naming::is_static_variable_source_word("_foo"));
        assert!(tcl_syntax::naming::is_static_variable_source_word(
            "ns::var"
        ));
        assert!(!tcl_syntax::naming::is_static_variable_source_word(""));
        assert!(!tcl_syntax::naming::is_static_variable_source_word("1abc"));
        assert!(!tcl_syntax::naming::is_static_variable_source_word("ab-cd"));
        assert!(!tcl_syntax::naming::is_static_variable_source_word(
            "has space"
        ));
    }

    #[test]
    fn plain_literal_rejects_substitutions() {
        assert!(is_plain_literal("abc"));
        assert!(is_plain_literal(""));
        assert!(!is_plain_literal("$x"));
        assert!(!is_plain_literal("[cmd]"));
        assert!(!is_plain_literal("{body}"));
        assert!(!is_plain_literal("a\\nb"));
    }

    #[test]
    fn literal_from_constant_str_parses_int_bool_word() {
        assert_eq!(literal_from_constant_str("42"), Some(Literal::Int(42)));
        assert_eq!(literal_from_constant_str("-7"), Some(Literal::Int(-7)));
        assert_eq!(literal_from_constant_str("true"), Some(Literal::Bool(true)),);
        assert_eq!(
            literal_from_constant_str("False"),
            Some(Literal::Bool(false)),
        );
        assert_eq!(
            literal_from_constant_str("foo"),
            Some(Literal::Str("foo".into())),
        );
        // A multi-digit leading zero is octal-shaped, so it is not a
        // decimal int and falls through to safe-word; the single digit
        // "0" is still an int.
        assert_eq!(literal_from_constant_str("0"), Some(Literal::Int(0)));
        assert_eq!(
            literal_from_constant_str("01"),
            Some(Literal::Str("01".into())),
        );
        // Not a word at all.
        assert!(literal_from_constant_str("hello world").is_none());
        assert!(literal_from_constant_str("a\\b").is_none());
    }

    #[test]
    fn render_folded_literal_roundtrips() {
        assert_eq!(
            render_folded_literal(&Literal::Bool(true)).as_deref(),
            Some("1"),
        );
        assert_eq!(
            render_folded_literal(&Literal::Bool(false)).as_deref(),
            Some("0"),
        );
        assert_eq!(
            render_folded_literal(&Literal::Int(42)).as_deref(),
            Some("42"),
        );
        // Integer-valued float renders as integer.
        assert_eq!(
            render_folded_literal(&Literal::Float(3.0)).as_deref(),
            Some("3"),
        );
        // Negative integer-valued float renders as a signed integer.
        assert_eq!(
            render_folded_literal(&Literal::Float(-7.0)).as_deref(),
            Some("-7"),
        );
        // `-0.0` normalises to "0" (not "-0"): tclsh `int(-0.0)` == 0.
        assert_eq!(
            render_folded_literal(&Literal::Float(-0.0)).as_deref(),
            Some("0"),
        );
        // Fractional float refused.
        assert!(render_folded_literal(&Literal::Float(3.5)).is_none());
        // Safe-word string.
        assert_eq!(
            render_folded_literal(&Literal::Str("hello".into())).as_deref(),
            Some("hello"),
        );
        // Unsafe string refused.
        assert!(render_folded_literal(&Literal::Str("has space".into())).is_none());
    }

    #[test]
    fn render_static_string_word_rules() {
        assert_eq!(render_static_string_word("").as_deref(), Some("{}"));
        assert_eq!(render_static_string_word("foo").as_deref(), Some("foo"),);
        assert_eq!(
            render_static_string_word("hello world").as_deref(),
            Some("{hello world}"),
        );
        assert!(render_static_string_word("has{brace").is_none());
        assert!(render_static_string_word("has\nnewline").is_none());
        assert!(render_static_string_word("back\\slash").is_none());
    }

    #[test]
    fn format_constant_rendering() {
        assert_eq!(
            format_constant(&ConstValue::boolean(true)).as_deref(),
            Some("1"),
        );
        assert_eq!(format_constant(&ConstValue::int(42)).as_deref(), Some("42"),);
        assert_eq!(
            format_constant(&ConstValue::String("hello".into())).as_deref(),
            Some("hello"),
        );
        // Float renders via format_tcl_value.
        let rendered = format_constant_with_policy(
            &ConstValue::float(1.0),
            FoldPolicy::for_profile(Some(false), tcl_dialect::DialectProfile::find("tcl9.0")),
        )
        .unwrap();
        assert_eq!(rendered, "1.0");
        let rendered = format_constant_with_policy(
            &ConstValue::float(3.5),
            FoldPolicy::for_profile(Some(false), tcl_dialect::DialectProfile::find("tcl9.0")),
        )
        .unwrap();
        assert_eq!(rendered, "3.5");
    }

    #[test]
    fn decimal_int_parser_rejects_octal_and_nondigits() {
        assert_eq!(parse_decimal_int("42"), Some(42));
        assert_eq!(parse_decimal_int("+7"), Some(7));
        assert_eq!(parse_decimal_int("-9"), Some(-9));
        assert_eq!(parse_decimal_int("0"), Some(0));
        // Leading-zero multi-digit is octal-shaped — refused.
        assert!(parse_decimal_int("01").is_none());
        assert!(parse_decimal_int("0x1a").is_none());
        assert!(parse_decimal_int("abc").is_none());
        assert!(parse_decimal_int("").is_none());
        assert!(parse_decimal_int("   ").is_none());
    }

    #[test]
    fn configured_static_literal_word_uses_shared_source_constructor_with_existing_policy() {
        let mut config = tcl_lexer::LexerConfig::for_dialect("tcl8.6");
        config.expand_syntax = false;
        for value in ["", "hello world", "$literal [data]", "quoted \"value\""] {
            let spelling = render_static_string_word_in(value, config).unwrap();
            assert!(tcl_syntax::word_rules::lexical_unicode_source_word_matches(
                &spelling, value, config
            ));
        }
        for value in ["a{b", "a}b", "back\\slash", "a\nb", "a\rb"] {
            assert!(render_static_string_word_in(value, config).is_none());
        }
        assert_eq!(
            render_static_string_word_in("hello world", config).as_deref(),
            Some("{hello world}")
        );
    }
}
