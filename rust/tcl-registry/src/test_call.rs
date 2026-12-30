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

//! What the words of a test-definition command mean.
//!
//! `tcltest::test` can be written with options, with one word that holds all
//! the options, or in the older form without option names. [`TestCallSpec`]
//! states these forms as data, and [`TestCallSpec::layout`] reads a call into
//! one [`TestCall`], so that no consumer has to know them.

use crate::InvocationArguments;
use crate::spec::OrderedCallerScripts;
use crate::symbol_def::DefinedSymbolKind;

/// A part of a test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TestPart {
    /// Runs first, in the caller's frame, and has to succeed.
    Setup,
    /// Runs next; the test is about how this ends.
    Body,
    /// Runs last, whatever happened before it.
    Cleanup,
    /// The conditions under which the test runs at all.
    Constraints,
    /// The name of the comparison for the three expected values.
    Match,
    /// The completion codes the body may end with.
    ReturnCodes,
    /// The pattern the body's error code has to match.
    ErrorCode,
    /// The expected result of the body.
    Result,
    /// What the test is expected to write to standard output.
    Output,
    /// What the test is expected to write to standard error.
    ErrorOutput,
}

impl TestPart {
    /// Every part, in the order they matter to a run.
    pub const ALL: [Self; 10] = [
        Self::Constraints,
        Self::Setup,
        Self::Body,
        Self::Cleanup,
        Self::Match,
        Self::ReturnCodes,
        Self::ErrorCode,
        Self::Result,
        Self::Output,
        Self::ErrorOutput,
    ];

    /// Whether the part is an expected value, which the comparison reads.
    #[must_use]
    pub const fn is_compared(self) -> bool {
        matches!(self, Self::Result | Self::Output | Self::ErrorOutput)
    }

    /// Whether the part is a script the test runs.
    #[must_use]
    pub const fn is_script(self) -> bool {
        matches!(self, Self::Setup | Self::Body | Self::Cleanup)
    }
}

/// The forms of a test-definition command. Arguments count from 0, after the
/// command name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TestCallSpec {
    /// The argument that names the test.
    pub name: usize,
    /// The argument that describes it.
    pub description: usize,
    /// The first argument after the name and the description.
    pub first_part: usize,
    /// The options that give each part.
    pub options: &'static [(&'static str, TestPart)],
    /// The parts of a call without options, by their number.
    pub positional: &'static [&'static [TestPart]],
    /// Whether a call with one word at `first_part` holds all its options in
    /// that word, as a list.
    pub packed: bool,
    /// The constraints the package defines itself.
    pub constraints: &'static [&'static str],
    /// The comparisons the package defines itself.
    pub match_modes: &'static [&'static str],
    /// The one of them that reads the expected values as regular expressions.
    pub regexp_mode: &'static str,
    /// The names of completion codes, read without regard to case. A code can
    /// also be written as its number.
    pub code_names: &'static [&'static str],
    /// The variables that hold the constraints and the comparisons. A file
    /// that uses them itself can define names that no command shows.
    pub state: &'static [&'static str],
    /// The commands that define a constraint or a comparison.
    pub definers: &'static [(&'static str, DefinedSymbolKind)],
    /// Extensions that come with Tcl, have no command specs here, and define
    /// none of these names.
    pub unrelated_packages: &'static [&'static str],
    /// The commands that run a script given outside the file, which can
    /// define constraints and comparisons too.
    pub loaders: &'static [&'static str],
    /// The array with the value of each constraint, without its namespace. A
    /// script can use it in place of the command.
    pub constraint_array: &'static str,
    /// The settings that choose tests by patterns of their names. Each is an
    /// option of the configuration command, a command and a variable.
    pub name_filters: &'static [&'static str],
}

/// How a call was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestForm {
    /// `test name description -body … -result …`
    Options,
    /// `test name description {-body … -result …}`: the options are a list in
    /// one word. The command substitutes each value in its caller's frame and
    /// strips the white space around it, and gives an option at the end of the
    /// list an empty value.
    PackedOptions,
    /// `test name description ?constraints? body result`
    Positional,
}

/// Something wrong with the words of a call, for which the command stops with
/// an error. The numbers are arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestCallDefect {
    /// Not one of the options.
    UnknownOption(usize),
    /// An option at the end, without its value, where the options are words.
    MissingValue(usize),
    /// Too many or too few words for the form without options.
    WordCount,
}

/// The words of one call, by meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TestCall {
    /// How the call is written.
    pub form: TestForm,
    /// The argument that names the test.
    pub name: usize,
    /// The argument that describes it.
    pub description: usize,
    parts: [Option<usize>; TestPart::ALL.len()],
    /// Why the command refuses the call.
    pub defect: Option<TestCallDefect>,
}

impl TestCall {
    /// The argument that gives `part`. Of an option written twice the last one
    /// counts.
    #[must_use]
    pub fn part(&self, part: TestPart) -> Option<usize> {
        self.parts[part as usize]
    }

    /// The parts written, with their arguments.
    pub fn parts(&self) -> impl Iterator<Item = (TestPart, usize)> + '_ {
        TestPart::ALL
            .into_iter()
            .filter_map(|part| Some((part, self.part(part)?)))
    }
}

impl TestCallSpec {
    /// The argument that holds all the options in one word, in a call with
    /// `words` arguments.
    #[must_use]
    pub fn packed_at(&self, words: usize) -> Option<usize> {
        (self.packed && words == self.first_part + 1).then_some(self.first_part)
    }

    /// Read a call. `None` when a word that decides the layout is not known,
    /// and for a call with its options in one word, which has to be unpacked
    /// first and read with [`Self::unpacked_layout`].
    #[must_use]
    pub fn layout(&self, args: InvocationArguments<'_>) -> Option<TestCall> {
        let words = args.exact_argv_len()?;
        let tail = words.checked_sub(self.first_part)?;
        if tail == 0 {
            return Some(self.empty_call(TestForm::Options));
        }
        if self.packed_at(words).is_some() {
            return None;
        }
        let has_options = match args.literal_at(self.first_part) {
            Some(word) => word.starts_with('-'),
            // Options come in pairs, so an odd number of words that the
            // command accepts has none.
            None if tail % 2 == 1 && self.positional_parts(tail).is_some() => false,
            None => return None,
        };
        if has_options {
            return self.options(args, TestForm::Options);
        }
        let mut call = self.empty_call(TestForm::Positional);
        match self.positional_parts(tail) {
            Some(parts) => {
                for (offset, &part) in parts.iter().enumerate() {
                    call.parts[part as usize] = Some(self.first_part + offset);
                }
            }
            None => call.defect = Some(TestCallDefect::WordCount),
        }
        Some(call)
    }

    /// Read a call whose options were in one word and are words of their own
    /// in `args`.
    #[must_use]
    pub fn unpacked_layout(&self, args: InvocationArguments<'_>) -> Option<TestCall> {
        self.options(args, TestForm::PackedOptions)
    }

    fn positional_parts(&self, tail: usize) -> Option<&'static [TestPart]> {
        (self.positional.iter().copied()).find(|parts| parts.len() == tail)
    }

    const fn empty_call(&self, form: TestForm) -> TestCall {
        TestCall {
            form,
            name: self.name,
            description: self.description,
            parts: [None; TestPart::ALL.len()],
            defect: None,
        }
    }

    fn options(&self, args: InvocationArguments<'_>, form: TestForm) -> Option<TestCall> {
        let words = args.exact_argv_len()?;
        let mut call = self.empty_call(form);
        for option in (self.first_part..words).step_by(2) {
            let flag = args.literal_at(option)?;
            let Some(&(_, part)) = self.options.iter().find(|(name, _)| *name == flag) else {
                call.defect
                    .get_or_insert(TestCallDefect::UnknownOption(option));
                continue;
            };
            if option + 1 < words {
                call.parts[part as usize] = Some(option + 1);
            } else if form == TestForm::PackedOptions {
                call.parts[part as usize] = None;
            } else {
                call.defect
                    .get_or_insert(TestCallDefect::MissingValue(option));
            }
        }
        Some(call)
    }

    /// The words of a completion codes value that no script can end with, by
    /// their place in the value.
    #[must_use]
    pub fn unknown_codes(&self, value: &str) -> Vec<std::ops::Range<usize>> {
        let known = |word: &str| {
            (self.code_names.iter()).any(|name| name.eq_ignore_ascii_case(word))
                || word
                    .parse::<i32>()
                    .is_ok_and(|code| code.to_string() == word)
        };
        // A value with quoting is not taken apart.
        if value.contains(['{', '}', '"', '\\']) {
            return Vec::new();
        }
        value
            .split_ascii_whitespace()
            .filter(|word| !known(word))
            .map(|word| {
                let start = word.as_ptr() as usize - value.as_ptr() as usize;
                start..start + word.len()
            })
            .collect()
    }

    /// The scripts a call runs in its caller's frame, and the word that can
    /// skip them all. `None` when the layout is not known or is an error.
    #[must_use]
    pub fn scripts(&self, args: InvocationArguments<'_>) -> Option<OrderedCallerScripts> {
        let call = self.layout(args).filter(|call| call.defect.is_none())?;
        Some(OrderedCallerScripts {
            setup: call.part(TestPart::Setup),
            body: call.part(TestPart::Body),
            cleanup: call.part(TestPart::Cleanup),
            guard: call
                .part(TestPart::Constraints)
                .filter(|&word| args.literal_at(word) != Some("")),
        })
    }
}

/// How the value of a test's constraints is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstraintForm {
    /// `{unix notRoot}`: the test runs when every one of them holds.
    All,
    /// `{unix || win}`: an expression over names of constraints.
    Expression,
    /// `{$tcl_version > 8.5}` or `{[cmd]}`: an expression over other things,
    /// in which no word is known to name a constraint.
    Computed,
}

/// The form of a constraints value, and where in it each name stands.
#[must_use]
pub fn constraint_names(value: &str) -> (ConstraintForm, Vec<std::ops::Range<usize>>) {
    if value.contains(['$', '[']) {
        return (ConstraintForm::Computed, Vec::new());
    }
    let in_expression = |c: char| c == '.' || c == '_' || c.is_alphanumeric();
    let all = value.chars().all(|c| {
        matches!(c, '.' | ':' | '_' | ' ' | '\n' | '\r' | '\t') || c.is_ascii_alphanumeric()
    });
    let mut names = Vec::new();
    let mut start = None;
    for (at, c) in value.char_indices().chain([(value.len(), ' ')]) {
        let inside = at < value.len()
            && if all {
                !c.is_whitespace()
            } else {
                in_expression(c)
            };
        if inside {
            start.get_or_insert(at);
        } else if let Some(start) = start.take() {
            names.push(start..at);
        }
    }
    let form = if all {
        ConstraintForm::All
    } else {
        ConstraintForm::Expression
    };
    (form, names)
}

#[cfg(test)]
mod tests {
    use super::{ConstraintForm, TestCall, TestCallDefect, TestForm, TestPart, constraint_names};
    use crate::InvocationArguments;

    fn read(words: &[&str]) -> Option<TestCall> {
        let registry =
            crate::model::ingress::static_context_for(tcl_dialect::model::DEFAULT_ENVIRONMENT_ID)
                .commands();
        registry
            .get("tcltest::test")
            .and_then(|spec| spec.test_call)
            .expect("tcltest declares its test command")
            .layout(InvocationArguments::literals(words))
    }

    #[test]
    fn both_forms_give_the_same_parts() {
        let options = read(&[
            "n",
            "d",
            "-constraints",
            "unix",
            "-body",
            "b",
            "-result",
            "r",
        ])
        .expect("a call");
        let positional = read(&["n", "d", "unix", "b", "r"]).expect("a call");
        assert_eq!(options.form, TestForm::Options);
        assert_eq!(positional.form, TestForm::Positional);
        let parts = |call: &TestCall| call.parts().map(|(part, _)| part).collect::<Vec<_>>();
        assert_eq!(parts(&options), parts(&positional));
        assert_eq!(options.part(TestPart::Body), Some(5));
        assert_eq!(positional.part(TestPart::Body), Some(3));
    }

    #[test]
    fn the_last_of_a_repeated_option_counts() {
        let call = read(&["n", "d", "-body", "a", "-body", "b"]).expect("a call");
        assert_eq!(call.part(TestPart::Body), Some(5));
    }

    #[test]
    fn what_the_command_refuses_is_a_defect() {
        for (words, defect) in [
            (
                &["n", "d", "-bdy", "a", "-result", "b"][..],
                TestCallDefect::UnknownOption(2),
            ),
            (
                &["n", "d", "-body", "a", "-result"],
                TestCallDefect::MissingValue(4),
            ),
            (&["n", "d", "a", "b", "c", "e"], TestCallDefect::WordCount),
        ] {
            assert_eq!(read(words).expect("a call").defect, Some(defect));
        }
    }

    #[test]
    fn a_computed_word_leaves_the_odd_form_known() {
        use crate::InvocationWord::{Dynamic, Literal};
        let registry =
            crate::model::ingress::static_context_for(tcl_dialect::model::DEFAULT_ENVIRONMENT_ID)
                .commands();
        let spec = registry
            .get("tcltest::test")
            .and_then(|spec| spec.test_call)
            .expect("tcltest declares its test command");
        let read = |words: &[crate::InvocationWord<'_>]| {
            spec.layout(InvocationArguments::structured(words))
        };
        let (n, body) = (Literal("n"), Literal("b"));
        let odd = read(&[n, n, Dynamic, body, body]).expect("a call");
        assert_eq!(odd.part(TestPart::Body), Some(3));
        assert_eq!(read(&[n, n, Dynamic, body]), None);
        assert_eq!(read(&[n, n, Dynamic, body, body, body, body]), None);
    }

    #[test]
    fn a_completion_code_is_a_name_or_a_number() {
        let registry =
            crate::model::ingress::static_context_for(tcl_dialect::model::DEFAULT_ENVIRONMENT_ID)
                .commands();
        let spec = (registry.get("tcltest::test"))
            .and_then(|spec| spec.test_call)
            .expect("tcltest declares its test command");
        for value in ["ok error", "Error", "normal 2", "1", "17 -3", "", "{ok}"] {
            assert_eq!(spec.unknown_codes(value), [], "{value}");
        }
        assert_eq!(spec.unknown_codes("ok  eror 01"), [4..8, 9..11]);
    }

    #[test]
    fn options_in_one_word_are_not_guessed_at() {
        assert_eq!(read(&["n", "d", "-body b"]), None);
        assert!(read(&["n", "d"]).is_some_and(|call| call.parts().count() == 0));
    }

    #[test]
    fn constraints_are_read_as_tcltest_reads_them() {
        for (value, form, names) in [
            (
                "unix  notRoot",
                ConstraintForm::All,
                &["unix", "notRoot"][..],
            ),
            (
                "unix || !(a.b && c)",
                ConstraintForm::Expression,
                &["unix", "a.b", "c"],
            ),
            ("$x > 1", ConstraintForm::Computed, &[]),
            ("", ConstraintForm::All, &[]),
        ] {
            let (read, spans) = constraint_names(value);
            assert_eq!(read, form, "{value}");
            let read: Vec<_> = spans.into_iter().map(|span| &value[span]).collect();
            assert_eq!(read, names, "{value}");
        }
    }
}
