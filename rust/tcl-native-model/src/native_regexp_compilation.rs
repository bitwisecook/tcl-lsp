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

//! C9 `TclCompileRegexpCmd` selection and ordered stack recipe.

use crate::native_compilation::{
    NativeCompilationGuard, NativeCompilationSelection, NativeCompilationWordShape,
};
use crate::native_compiler_word_projection::{
    NativeCompilerWordOperand, NativeProjectedCompilerWord, project_native_compiler_words,
};
use crate::native_compiler_words::NativeCompilerWords;
use crate::semantic_operation::SemanticOperationId;
use tcl_dialect::TclVersion;

/// `TCL_REG_ADVANCED`, always passed by the compiled regexp instruction.
pub const REGEXP_ADVANCED: i32 = 3;
/// `TCL_REG_NOCASE`, added for an accepted `-nocase` option.
pub const REGEXP_NOCASE: i32 = 0o10;

/// Matcher selected by the C compiler after its `TclReToGlob` attempt.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NativeRegexpMatcher {
    /// An anchored literal without `-nocase`: push the converted bytes, then `STR_EQ`.
    Equal(Vec<u8>),
    /// Push the converted glob, then `STR_MATCH` with the case flag.
    Glob {
        /// Converted glob pattern bytes.
        pattern: Vec<u8>,
        /// Whether `-nocase` was accepted.
        nocase: bool,
    },
    /// Compile the original pattern word, then `REGEXP` with its flags.
    Regexp {
        /// Original pattern word, compiled before the subject.
        pattern: NativeCompilerWordOperand,
        /// Whether `-nocase` was accepted.
        nocase: bool,
    },
    /// C8.4 and C8.5 push "1" for an empty pattern and never compile the subject.
    Always,
}

impl NativeRegexpMatcher {
    /// The `REGEXP` immediate, or `None` for a glob reduction.
    #[must_use]
    pub const fn regexp_flags(&self) -> Option<i32> {
        match self {
            Self::Regexp { nocase, .. } => Some(if *nocase {
                REGEXP_ADVANCED | REGEXP_NOCASE
            } else {
                REGEXP_ADVANCED
            }),
            Self::Equal(_) | Self::Glob { .. } | Self::Always => None,
        }
    }
}

/// Pattern then subject, followed by the selected matcher instruction.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NativeRegexpInstruction {
    /// Selected matcher, retaining either converted bytes or the original pattern word.
    pub matcher: NativeRegexpMatcher,
    /// Original subject word, compiled after the pattern.
    pub subject: NativeCompilerWordOperand,
}

impl NativeRegexpInstruction {
    /// Original words compiled by this recipe, in stack order.
    pub fn original_operands(&self) -> impl Iterator<Item = &NativeCompilerWordOperand> {
        let (pattern, subject) = match &self.matcher {
            NativeRegexpMatcher::Regexp { pattern, .. } => (Some(pattern), Some(&self.subject)),
            NativeRegexpMatcher::Equal(_) | NativeRegexpMatcher::Glob { .. } => {
                (None, Some(&self.subject))
            }
            NativeRegexpMatcher::Always => (None, None),
        };
        pattern.into_iter().chain(subject)
    }
}

/// Whether this release's regexp compiler is modelled here.
#[must_use]
pub const fn modelled(version: TclVersion) -> bool {
    // C8.5 and C8.6's compilers and TclReToGlob match C9 apart from the
    // latter's unused quantifier out-parameter and C8.5's empty-pattern
    // short cut. C8.4 has its own plain-pattern rewrite ([`c84_pattern`]).
    matches!(
        version,
        TclVersion::V8_4
            | TclVersion::V8_5
            | TclVersion::V8_6
            | TclVersion::V9_0
            | TclVersion::V9_1
    )
}

/// What C8.4's `TclCompileRegexpCmd` makes of a literal pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum C84Pattern {
    /// Empty: C pushes "1" without compiling the subject.
    Empty,
    /// A plain string once anchors and outer `.*` are set aside: the literal
    /// to compare, and whether both ends are anchored.
    Plain(Vec<u8>, bool),
    /// Anything else compiles out of line.
    Declined,
}

/// C8.4's rewrite: a leading `^`, an unescaped trailing `$`, then a leading
/// or trailing `.*`; what remains must hold none of `*+?{}()[].\|^$`.
#[must_use]
pub fn c84_pattern(pattern: &[u8]) -> C84Pattern {
    let mut end = pattern.len();
    if end == 0 {
        return C84Pattern::Empty;
    }
    let mut start = 0;
    let mut left = pattern[0] == b'^';
    if left {
        start = 1;
    }
    let mut right = pattern[end - 1] == b'$' && (end == 1 || pattern[end - 2] != b'\\');
    if right {
        end -= 1;
    }
    if end > start + 1 && pattern[start] == b'.' && pattern[start + 1] == b'*' {
        start += 2;
        left = false;
    }
    if end > start + 2
        && pattern[end - 3] != b'\\'
        && pattern[end - 2] == b'.'
        && pattern[end - 1] == b'*'
    {
        end -= 2;
        right = false;
    }
    let body = &pattern[start.min(end)..end];
    if body.iter().any(|byte| b"*+?{}()[].\\|^$".contains(byte)) {
        return C84Pattern::Declined;
    }
    if left && right {
        return C84Pattern::Plain(body.to_vec(), true);
    }
    let mut literal = Vec::with_capacity(body.len() + 2);
    if !left {
        literal.push(b'*');
    }
    literal.extend_from_slice(body);
    if !right {
        literal.push(b'*');
    }
    C84Pattern::Plain(literal, false)
}

/// The bytes of a `TCL_TOKEN_SIMPLE_WORD`, or `None` for any other token.
#[must_use]
pub fn simple_word_bytes(shape: NativeCompilationWordShape, value: Option<&[u8]>) -> Option<&[u8]> {
    use NativeCompilationWordShape as Shape;
    match shape {
        Shape::Literal | Shape::QuotedLiteral | Shape::BracedLiteral => value,
        _ => None,
    }
}

fn projected_simple(word: &NativeProjectedCompilerWord) -> Option<&[u8]> {
    simple_word_bytes(word.shape, word.literal.as_deref())
}

/// Option prefix accepted by the compiler, and whether it ends the options.
pub enum RegexpOption {
    /// A `-nocase` prefix of two or more characters.
    Nocase,
    /// `--`, which ends the options.
    Last,
}

/// Read one option prefix the `regexp` compiler accepts.
#[must_use]
pub fn regexp_option(option: &[u8]) -> Option<RegexpOption> {
    if option == b"--" {
        Some(RegexpOption::Last)
    } else if option.len() > 1 && b"-nocase".starts_with(option) {
        Some(RegexpOption::Nocase)
    } else {
        None
    }
}

/// Select the compiler's outcome on the parser's projected words.
#[must_use]
pub fn select_original(
    words: &NativeCompilerWords<'_>,
    operand_from: usize,
    version: TclVersion,
    operation: SemanticOperationId,
) -> NativeCompilationSelection {
    match recipe(words, operand_from, version) {
        Ok(_) => NativeCompilationSelection::Inline {
            operation,
            guard: NativeCompilationGuard::for_c_version(version),
        },
        Err(selection) => selection,
    }
}

/// Project an admitted inline selection onto its stack recipe.
#[must_use]
pub fn instruction(
    words: &NativeCompilerWords<'_>,
    operand_from: usize,
    version: TclVersion,
) -> Option<NativeRegexpInstruction> {
    recipe(words, operand_from, version).ok()
}

fn recipe(
    words: &NativeCompilerWords<'_>,
    operand_from: usize,
    version: TclVersion,
) -> Result<NativeRegexpInstruction, NativeCompilationSelection> {
    use NativeCompilationSelection as Selection;
    if !modelled(version) {
        return Err(Selection::Unknown);
    }
    let projected =
        project_native_compiler_words(words, version).map_err(|_| Selection::Unknown)?;
    let arguments = projected.get(operand_from..).ok_or(Selection::Unknown)?;
    if arguments
        .iter()
        .any(|word| word.shape == NativeCompilationWordShape::Opaque)
    {
        return Err(Selection::Unknown);
    }
    if arguments.len() < 2
        || arguments
            .iter()
            .any(|word| word.shape == NativeCompilationWordShape::Expanded)
    {
        return Err(Selection::Generic);
    }
    let literals: Vec<_> = arguments.iter().map(projected_simple).collect();
    let form = compiled_form(&literals, version).ok_or(Selection::Generic)?;
    let nocase = form.nocase;
    let [pattern, subject] = &arguments[form.switches..] else {
        return Err(Selection::Generic);
    };
    let matcher = match form.pattern {
        CompiledPattern::Always => NativeRegexpMatcher::Always,
        CompiledPattern::Glob(glob, true) if !nocase => NativeRegexpMatcher::Equal(glob),
        CompiledPattern::Glob(pattern, _) => NativeRegexpMatcher::Glob { pattern, nocase },
        CompiledPattern::Regexp => NativeRegexpMatcher::Regexp {
            pattern: pattern.operand.clone(),
            nocase,
        },
    };
    Ok(NativeRegexpInstruction {
        matcher,
        subject: subject.operand.clone(),
    })
}

/// How `TclCompileRegexpCmd` treats the pattern word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompiledPattern {
    /// Matches without reading the subject.
    Always,
    /// Compared as this glob, or as a string when it is exact.
    Glob(Vec<u8>, bool),
    /// Compiled as a regular expression.
    Regexp,
}

/// The parts of a `regexp` call that `TclCompileRegexpCmd` compiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledRegexpForm {
    /// Whether a `-nocase` abbreviation was accepted.
    pub nocase: bool,
    /// How many arguments come before the pattern.
    pub switches: usize,
    /// What the pattern becomes.
    pub pattern: CompiledPattern,
}

/// Read the arguments after the command name, each given its text when it is
/// a simple word. `None` where the release invokes the command instead.
#[must_use]
pub fn compiled_form(
    arguments: &[Option<&[u8]>],
    version: TclVersion,
) -> Option<CompiledRegexpForm> {
    let options = arguments.len().checked_sub(2)?;
    let mut nocase = false;
    let mut saw_last = false;
    let mut switches = 0;
    while switches < options {
        let option = regexp_option(arguments[switches]?)?;
        switches += 1;
        match option {
            RegexpOption::Last => {
                saw_last = true;
                break;
            }
            RegexpOption::Nocase => nocase = true,
        }
    }
    let [pattern, _] = &arguments[switches..] else {
        return None;
    };
    let dashed = pattern.is_some_and(|bytes| bytes.first() == Some(&b'-'));
    let pattern = if version == TclVersion::V8_4 {
        // C8.4 rejects a leading `-` even after `--`.
        match c84_pattern(pattern.filter(|_| !dashed)?) {
            C84Pattern::Plain(literal, exact) => CompiledPattern::Glob(literal, exact),
            C84Pattern::Empty => CompiledPattern::Always,
            C84Pattern::Declined => return None,
        }
    } else {
        match pattern {
            Some(_) if dashed && !saw_last => return None,
            Some([]) if version == TclVersion::V8_5 => CompiledPattern::Always,
            Some(bytes) => tcl_syntax::glob::re_to_glob(bytes)
                .map_or(CompiledPattern::Regexp, |(glob, exact)| {
                    CompiledPattern::Glob(glob, exact)
                }),
            None => CompiledPattern::Regexp,
        }
    };
    Some(CompiledRegexpForm {
        nocase,
        switches,
        pattern,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_lexer::{LexerConfig, SourceImage, Span, native_script_words_in};
    use tcl_syntax::native_string::NativeStringProtocol;

    fn select(
        source: &[u8],
        version: TclVersion,
    ) -> Result<NativeRegexpInstruction, NativeCompilationSelection> {
        let profile = match version {
            TclVersion::V9_1 => "tcl9.1",
            TclVersion::V8_6 => "tcl8.6",
            TclVersion::V8_5 => "tcl8.5",
            _ => "tcl9.0",
        };
        let parsed = native_script_words_in(
            SourceImage::native(source),
            Span::new(0, u32::try_from(source.len()).unwrap()),
            LexerConfig::from_grammar(tcl_dialect::DialectProfile::find(profile).unwrap().grammar),
        )
        .unwrap();
        let words = NativeCompilerWords::capture(
            &parsed.commands[0].words,
            NativeStringProtocol::C(version),
        )
        .unwrap();
        let selected = select_original(&words, 1, version, SemanticOperationId::Invoke);
        let recipe = recipe(&words, 1, version);
        assert_eq!(
            matches!(selected, NativeCompilationSelection::Inline { .. }),
            recipe.is_ok(),
            "{}",
            String::from_utf8_lossy(source)
        );
        recipe
    }

    fn word(index: usize) -> NativeCompilerWordOperand {
        NativeCompilerWordOperand::Original(index)
    }

    fn glob(pattern: &[u8], nocase: bool) -> NativeRegexpMatcher {
        NativeRegexpMatcher::Glob {
            pattern: pattern.to_vec(),
            nocase,
        }
    }

    fn regexp(pattern: usize, nocase: bool) -> NativeRegexpMatcher {
        NativeRegexpMatcher::Regexp {
            pattern: word(pattern),
            nocase,
        }
    }

    // Each expectation is the tclsh 9.0.4 `disassemble lambda` listing.
    fn release_cases() -> [(&'static [u8], NativeRegexpMatcher, usize); 30] {
        use NativeRegexpMatcher::Equal;
        [
            // loadScalar re; loadScalar s; regexp +3
            (b"regexp -- $re $s", regexp(2, false), 3),
            (b"regexp $re $s", regexp(1, false), 2),
            // regexp +11
            (b"regexp -nocase $re $s", regexp(2, true), 3),
            (b"regexp -no -- $re $s", regexp(3, true), 4),
            // push "*abc*"; strmatch +0
            (b"regexp abc $s", glob(b"*abc*", false), 2),
            (b"regexp \"abc\" $s", glob(b"*abc*", false), 2),
            // push "^abc$" (two TEXT tokens); regexp +3
            (b"regexp ^abc$ $s", regexp(1, false), 2),
            (b"regexp \"a$\" $s", regexp(1, false), 2),
            // push "*"; strmatch +0: a lone `$` is one TEXT token.
            (b"regexp $ $s", glob(b"*", false), 2),
            (b"regexp {a$} $s", glob(b"*a", false), 2),
            // push "ax" (BS token); regexp +3
            (b"regexp a\\x $s", regexp(1, false), 2),
            // push "abc"; streq / strmatch +1
            (b"regexp {^abc$} $s", Equal(b"abc".to_vec()), 2),
            (b"regexp -nocase {^abc$} $s", glob(b"abc", true), 3),
            (b"regexp {^a.*b$} $s", glob(b"a*b", false), 2),
            (b"regexp {a+} $s", regexp(1, false), 2),
            (b"regexp {***=a*b} $s", glob(b"*a\\*b*", false), 2),
            (b"regexp {} $s", glob(b"*", false), 2),
            (b"regexp \"\" $s", glob(b"*", false), 2),
            (b"regexp -nocase {} $s", glob(b"*", true), 3),
            (b"regexp -- -abc $s", glob(b"*-abc*", false), 3),
            (b"regexp -- -- $s", glob(b"*--*", false), 3),
            (b"regexp -n abc $s", glob(b"*abc*", true), 3),
            (b"regexp {a\\.b} $s", glob(b"*a.b*", false), 2),
            (b"regexp {a.*b.*c} $s", regexp(1, false), 2),
            (b"regexp {a.+} $s", glob(b"*a?*", false), 2),
            // push "a b" (backslash-newline in braces); regexp +3
            (b"regexp {a\\\nb} $s", regexp(1, false), 2),
            // loadScalar re; push "abc"; regexp +3
            (b"regexp $re abc", regexp(1, false), 2),
            // push ""; streq
            (b"regexp {^$} $s", Equal(Vec::new()), 2),
            // push "a\*b"; strmatch +0
            (b"regexp {^a\\*b$} $s", glob(b"a\\*b", false), 2),
            (b"regexp {a.+b.+c} $s", regexp(1, false), 2),
        ]
    }

    #[test]
    fn c9_regexp_compiler_matches_the_release_disassembly() {
        let cases = release_cases();
        for version in [TclVersion::V9_0, TclVersion::V9_1] {
            for (source, matcher, subject) in &cases {
                let recipe = select(source, version)
                    .unwrap_or_else(|selection| panic!("{source:?}: {selection:?}"));
                assert_eq!(
                    &recipe.matcher,
                    matcher,
                    "{}",
                    String::from_utf8_lossy(source)
                );
                assert_eq!(recipe.subject, word(*subject));
            }
        }
    }

    // tclsh 9.0.4 invokes the command (`invokeStk1`) for each of these.
    #[test]
    fn c9_regexp_compiler_declines_where_the_release_invokes_the_command() {
        for source in [
            b"regexp -abc $s".as_slice(),
            b"regexp -nocase -abc $s",
            b"regexp -all abc $s",
            b"regexp abc $s m",
            b"regexp $opt abc $s",
            b"regexp -- $s",
            b"regexp -nocase -- $s",
            b"regexp $s",
            b"regexp {*}$args",
            b"regexp -nocasex abc $s",
            b"regexp -N abc $s",
            b"regexp - abc $s",
            b"regexp -- -nocase abc $s",
            b"regexp -noc\\x61se abc $s",
            b"regexp -n$ abc $s",
            // A backslash member keeps EXPAND_WORD: invokeExpanded.
            b"regexp {*}{a\\.b} $s",
        ] {
            assert_eq!(
                select(source, TclVersion::V9_0).unwrap_err(),
                NativeCompilationSelection::Generic,
                "{}",
                String::from_utf8_lossy(source)
            );
        }
    }

    #[test]
    fn parser_expanded_options_are_simple_words() {
        // push "*a*"; strmatch +1
        let recipe = select(b"regexp {*}{-nocase -- a} $s", TclVersion::V9_0).unwrap();
        assert_eq!(
            recipe.matcher,
            NativeRegexpMatcher::Glob {
                pattern: b"*a*".to_vec(),
                nocase: true
            }
        );
        assert_eq!(recipe.subject, word(2));
    }

    // C8.5 shares C9's compiler but pushes "1" for an empty simple pattern
    // without compiling the subject.
    #[test]
    fn c85_regexp_compiler_short_cuts_the_empty_pattern() {
        for (source, matcher, subject) in release_cases() {
            let recipe = select(source, TclVersion::V8_5)
                .unwrap_or_else(|selection| panic!("{source:?}: {selection:?}"));
            let empty = matches!(&matcher, NativeRegexpMatcher::Glob { pattern, .. } if pattern == b"*")
                && !source.ends_with(b"$ $s");
            let expected = if empty {
                NativeRegexpMatcher::Always
            } else {
                matcher
            };
            assert_eq!(
                recipe.matcher,
                expected,
                "{}",
                String::from_utf8_lossy(source)
            );
            assert_eq!(recipe.subject, word(subject));
            assert_eq!(
                recipe.original_operands().count(),
                match recipe.matcher {
                    NativeRegexpMatcher::Always => 0,
                    NativeRegexpMatcher::Regexp { .. } => 2,
                    _ => 1,
                }
            );
        }
        assert_eq!(
            select(b"regexp -abc $s", TclVersion::V8_5).unwrap_err(),
            NativeCompilationSelection::Generic
        );
    }

    #[test]
    fn regexp_flags_follow_the_release_immediate() {
        let plain = NativeRegexpMatcher::Regexp {
            pattern: word(1),
            nocase: false,
        };
        let nocase = NativeRegexpMatcher::Regexp {
            pattern: word(2),
            nocase: true,
        };
        assert_eq!(plain.regexp_flags(), Some(3));
        assert_eq!(nocase.regexp_flags(), Some(11));
        assert_eq!(NativeRegexpMatcher::Equal(Vec::new()).regexp_flags(), None);
    }
}
