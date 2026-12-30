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
//! What a call that takes its input to pieces (`regexp`, `regsub`, `scan`,
//! `binary scan`) stores in the variables it names.
//!
//! The call returns a count, which says nothing of the stored text: that is a
//! piece of the input, as safe as the characters the pattern or the conversion
//! lets through.

use super::TaintColour;
use crate::arg_role::ArgRole;
use crate::patterns::FormatType;
use crate::registry::CommandRegistry;
use crate::types::VarWriteTyping;

/// The text a call stores in one of its variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredText {
    /// The words (indices into the arguments) it is taken from; empty where
    /// what is stored cannot be more than a number.
    pub words: Vec<usize>,
    /// What the pattern or the conversion proves of it.
    pub colours: TaintColour,
}

/// The characters some text may be made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Characters {
    /// Digits, signs and separators.
    Numeric,
    /// Those of [`Self::Numeric`], letters and `_`.
    Word,
    Any,
}

impl Characters {
    fn of(c: char) -> Self {
        match c {
            '0'..='9' | '.' | ',' | ':' | '+' | '-' => Self::Numeric,
            'a'..='z' | 'A'..='Z' | '_' => Self::Word,
            _ => Self::Any,
        }
    }

    /// The characters of `subject` that `admits` lets through.
    fn admitted(admits: impl Fn(char) -> bool) -> Self {
        ('\0'..='\u{17f}')
            .filter(|&c| admits(c))
            .map(Self::of)
            .max()
            .unwrap_or(Self::Numeric)
    }
}

/// What the call stores in `variable`; `None` for a call of another kind.
#[must_use]
pub fn stored_text(
    registry: &CommandRegistry,
    command: &str,
    args: &[&str],
    variable: &str,
) -> Option<StoredText> {
    let call = registry.resolve_call(command, args, None)?;
    let typing = call.var_write_typing();
    if !matches!(
        typing,
        VarWriteTyping::Destructured | VarWriteTyping::Fixed(_)
    ) {
        return None;
    }
    let role = |role| registry.arg_indices_for_role(command, args, role);
    let targets = role(ArgRole::VarWrite);
    let array = |name: &str| name.split_once('(').map(|(array, _)| array.to_owned());
    let stores: Vec<usize> = targets
        .iter()
        .enumerate()
        .filter(|&(_, &index)| {
            args.get(index)
                .is_some_and(|name| *name == variable || array(name).as_deref() == Some(variable))
        })
        .map(|(position, _)| position)
        .collect();
    let first = *targets.first().filter(|_| !stores.is_empty())?;
    let (words, characters): (Vec<usize>, Vec<Characters>) =
        if let Some(&format) = role(ArgRole::ScanFormat).first() {
            let text = args.get(format)?;
            let is_binary = call
                .sub
                .is_some_and(|sub| sub.format_string_type == Some(FormatType::Binary));
            let conversion = |&at: &usize| {
                if is_binary {
                    binary_field(text, at)
                } else {
                    conversion(text, at)
                }
            };
            (
                vec![format.checked_sub(1)?],
                stores.iter().map(conversion).collect(),
            )
        } else if let Some(&pattern) = role(ArgRole::Pattern).first() {
            let (options, text) = (args.get(..pattern)?, literal(args.get(pattern)?));
            // `-ind` is enough from Tcl 9.0.5.
            let stores_indices = options
                .iter()
                .any(|option| option.len() > 3 && "-indices".starts_with(option));
            let characters = if stores_indices {
                vec![Characters::Numeric]
            } else if options.contains(&"-expanded") {
                vec![Characters::Any]
            } else if typing == VarWriteTyping::Destructured {
                let groups = groups(text);
                let group = |&at: &usize| match &groups {
                    Some(groups) => groups.get(at).copied().unwrap_or(Characters::Numeric),
                    None => Characters::Any,
                };
                stores.iter().map(group).collect()
            } else {
                let replacement = args.get(pattern + 2).map_or("", |word| literal(word));
                let all = options.contains(&"-all") && !options.contains(&"-command");
                // `-line` and `-linestop` keep a dot from matching a newline.
                let stops = options.iter().any(|option| option.starts_with("-line"));
                let all = all && !(stops && text.starts_with('.'));
                vec![if all {
                    kept(text, replacement)
                } else {
                    Characters::Any
                }]
            };
            ((pattern + 1..first).collect(), characters)
        } else {
            return None;
        };
    let (words, colours) = match characters.into_iter().max()? {
        Characters::Numeric => (Vec::new(), TaintColour::empty()),
        Characters::Word => (words, TaintColour::CRLF_FREE | TaintColour::SHELL_ATOM),
        Characters::Any => (words, TaintColour::empty()),
    };
    Some(StoredText { words, colours })
}

/// `word` without the braces around it.
fn literal(word: &str) -> &str {
    word.strip_prefix('{')
        .and_then(|word| word.strip_suffix('}'))
        .unwrap_or(word)
}

/// Whether the call returns what it converts (`scan $text %x`), and each
/// conversion gives a number.
pub(super) fn converts_to_numbers(
    registry: &CommandRegistry,
    command: &str,
    args: &[&str],
) -> bool {
    let role = |role| registry.arg_indices_for_role(command, args, role);
    let [format] = role(ArgRole::ScanFormat)[..] else {
        return false;
    };
    registry
        .resolve_call(command, args, None)
        .is_some_and(|call| call.sub.is_none())
        && role(ArgRole::VarWrite).is_empty()
        && args.get(format).is_some_and(|text| {
            conversions(text).is_some_and(|all| {
                all.iter()
                    .all(|&(_, characters)| characters == Characters::Numeric)
            })
        })
}

/// What the conversion of the `scan` format that stores in target `at` lets
/// through.
fn conversion(format: &str, at: usize) -> Characters {
    let found = conversions(format).and_then(|all| {
        let mut all = all.into_iter();
        all.find(|&(target, _)| target == at)
    });
    found.map_or(Characters::Any, |(_, characters)| characters)
}

/// The target of each conversion of a `scan` format and what it lets through;
/// `None` where the format is not all known.
fn conversions(format: &str) -> Option<Vec<(usize, Characters)>> {
    let format: Vec<char> = literal(format).chars().collect();
    let mut all = Vec::new();
    let mut i = 0;
    while i < format.len() {
        if matches!(format[i], '$' | '[') {
            return None;
        }
        i += 1;
        if format[i - 1] != '%' {
            continue;
        }
        let conversion = tcl_syntax::scan::parse_conversion(&format, &mut i).ok()?;
        if conversion.verb == '%' || conversion.suppress {
            continue;
        }
        let target = conversion.xpg_index.map_or(all.len(), |index| {
            usize::try_from(index).unwrap_or(0).saturating_sub(1)
        });
        let characters = match (conversion.verb, conversion.charset) {
            (_, Some(set)) => Characters::admitted(|c| set.matches(c)),
            ('s', _) => Characters::Any,
            _ => Characters::Numeric,
        };
        all.push((target, characters));
    }
    Some(all)
}

/// What the field of the `binary scan` format that stores in target `at` lets
/// through.
fn binary_field(format: &str, at: usize) -> Characters {
    let format = literal(format);
    if format.contains(['$', '[', '\\']) {
        return Characters::Any;
    }
    tcl_cmd_core::binary::specifiers(format.as_bytes(), true)
        .into_iter()
        .filter(|field| !matches!(field.letter, b'x' | b'X' | b'@'))
        .nth(at)
        .map_or(Characters::Any, |field| match field.letter {
            b'a' | b'A' => Characters::Any,
            // Hexadecimal digits are no more use to an attacker than others.
            _ => Characters::Numeric,
        })
}

/// What `regsub -all` leaves where it replaces every character but some
/// (`regsub -all {[^0-9]} $x {} y`).
fn kept(pattern: &str, replacement: &str) -> Characters {
    if replacement.contains(['$', '[', '\\', '&']) {
        return Characters::Any;
    }
    let chars: Vec<char> = pattern
        .strip_suffix('+')
        .unwrap_or(pattern)
        .chars()
        .collect();
    match chars[..] {
        ['.'] | ['\\', 'D'] => Characters::Numeric,
        ['\\', 'W'] => Characters::Word,
        ['[', '^', ..] => {
            let mut at = 2;
            let left = members(&chars, &mut at);
            left.filter(|_| at == chars.len())
                .unwrap_or(Characters::Any)
        }
        _ => Characters::Any,
    }
}

/// The characters each group of `pattern` may match, the whole match first.
/// What the pattern spells out is its author's choice and counts as safe.
/// `None` where the pattern is not a literal, or says something not read here.
fn groups(pattern: &str) -> Option<Vec<Characters>> {
    let chars: Vec<char> = pattern.chars().collect();
    if chars.starts_with(&['*', '*', '*']) {
        return None;
    }
    let mut groups = vec![Characters::Numeric];
    // The capturing group each open parenthesis starts, if any.
    let mut open: Vec<Option<usize>> = Vec::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        i += 1;
        let matched = match c {
            '(' => {
                if chars.get(i) != Some(&'?') {
                    open.push(Some(groups.len()));
                    groups.push(Characters::Numeric);
                } else if matches!(chars.get(i + 1), Some(':' | '=' | '!')) {
                    open.push(None);
                    i += 2;
                } else {
                    return None;
                }
                continue;
            }
            ')' => {
                open.pop();
                continue;
            }
            '.' => Characters::Any,
            '[' if chars.get(i) == Some(&'^') => {
                i += 1;
                members(&chars, &mut i)?;
                Characters::Any
            }
            '[' => members(&chars, &mut i)?,
            // An anchor, or else the name of a variable.
            '$' if chars.get(i).is_none_or(|&next| matches!(next, ')' | '|')) => {
                continue;
            }
            '$' => return None,
            '\\' => {
                let escape = *chars.get(i)?;
                i += 1;
                match escape {
                    'd' => Characters::Numeric,
                    'w' => Characters::Word,
                    'm' | 'M' | 'y' | 'Y' | 'A' | 'Z' | '.' | '-' | '/' | ':' | '+' | '*' | '?'
                    | '(' | ')' | '|' | 't' | 'n' => continue,
                    _ => Characters::Any,
                }
            }
            _ => continue,
        };
        for group in open.iter().flatten().copied().chain([0]) {
            groups[group] = groups[group].max(matched);
        }
    }
    Some(groups)
}

/// The characters in the bracket expression whose members start at `at`, which
/// is left behind it. `None` where nothing ends it.
fn members(chars: &[char], at: &mut usize) -> Option<Characters> {
    let mut all = Characters::Numeric;
    let mut first = true;
    loop {
        let c = *chars.get(*at)?;
        *at += 1;
        let next = chars.get(*at).copied();
        let member = match (c, next) {
            (']', _) if !first => break,
            ('[', Some(':')) => {
                let name: String = chars[*at + 1..].iter().take_while(|c| **c != ':').collect();
                *at += name.len() + 3;
                match name.as_str() {
                    "digit" => Characters::Numeric,
                    "alpha" | "alnum" | "upper" | "lower" | "xdigit" => Characters::Word,
                    _ => Characters::Any,
                }
            }
            ('\\', Some(escape)) => {
                *at += 1;
                match escape {
                    'd' => Characters::Numeric,
                    'w' => Characters::Word,
                    '.' | '-' => Characters::of(escape),
                    _ => Characters::Any,
                }
            }
            (_, Some('-')) if chars.get(*at + 1).is_some_and(|&end| end != ']') => {
                let end = chars[*at + 1];
                *at += 2;
                Characters::admitted(|other| (c..=end).contains(&other))
            }
            // `[pattern]` may be a command.
            _ if c.is_ascii_alphabetic() => Characters::Any,
            _ => Characters::of(c),
        };
        all = all.max(member);
        first = false;
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(call: &str, variable: &str) -> Option<(Vec<usize>, bool)> {
        let registry = CommandRegistry::build_default();
        let words = tcl_syntax::list::split_list(call).unwrap();
        let words: Vec<&str> = words.iter().map(AsRef::as_ref).collect();
        stored_text(&registry, words[0], &words[1..], variable)
            .map(|text| (text.words, text.colours.contains(TaintColour::SHELL_ATOM)))
    }

    #[test]
    fn text_comes_from_the_subject() {
        for (call, words) in [
            ("regexp .* {$a} b", vec![1]),
            ("regexp -nocase -- (.*) {$a} -> b", vec![3]),
            ("regexp {$re} {$a} b", vec![1]),
            (r"regexp {(\\d+)} {$a} b", vec![1]),
            ("regexp {[pattern]} {$a} b", vec![1]),
            (r"regexp {(\d+)(\S+)} {$a} - c b", vec![1]),
            ("regsub x {$a} {} b", vec![1, 2]),
            ("regsub -all {[0-9]} {$a} {} b", vec![2, 3]),
            (r"regsub -all {[^0-9]} {$a} {$c} b", vec![2, 3]),
            ("regsub -all -line . {$a} { } b", vec![3, 4]),
            ("regsub -all . {$a} & b", vec![2, 3]),
            ("scan {$a} %s b", vec![0]),
            ("scan {$a} {%d %s} c b", vec![0]),
            (r"scan {$a} {%[^\n]} b", vec![0]),
            ("scan {$a} {$f} b", vec![0]),
            ("binary scan {$a} a* b", vec![1]),
            ("binary scan {$a} cx2a4 c b", vec![1]),
        ] {
            assert_eq!(of(call, "b"), Some((words, false)), "{call}");
        }
        assert_eq!(of("regexp .* {$a} b(1)", "b"), Some((vec![1], false)));
    }

    #[test]
    fn numbers_and_spelt_out_words_are_safe() {
        for call in [
            r"regexp {^\d+$} {$a} b",
            "regexp {^([0-9.]+) (.*)$} {$a} - b",
            "regexp {^(get|put)$} {$a} -> b",
            "regexp -indices .* {$a} b",
            "regsub -all {[^0-9]} {$a} {} b",
            r"regsub -all {\D+} {$a} {} b",
            "regsub -all . {$a} { } b",
            "scan {$a} %d b",
            "scan {$a} {%s %x} c b",
            "scan {$a} {%2$d %1$s} c b",
            "scan {$a} {%[0-9]} b",
            "binary scan {$a} H* b",
            "binary scan {$a} a4xS c b",
        ] {
            assert_eq!(of(call, "b"), Some((vec![], false)), "{call}");
        }
    }

    #[test]
    fn words_have_no_special_characters() {
        for call in [
            r"regexp {(\w+)} {$a} b",
            "regexp {^[a-zA-Z_][[:alnum:]_]*$} {$a} b",
            "regsub -all {[^a-z0-9]} {$a} _ b",
            r"regsub -all {\W} {$a} {} b",
            "scan {$a} {%[a-z]} b",
        ] {
            assert!(of(call, "b").is_some_and(|text| text.1), "{call}");
        }
    }

    #[test]
    fn other_calls_are_not_judged() {
        for call in [
            "set b {$a}",
            "gets stdin b",
            "regexp .* {$a}",
            "lassign {$a} b",
        ] {
            assert_eq!(of(call, "b"), None, "{call}");
        }
    }
}
