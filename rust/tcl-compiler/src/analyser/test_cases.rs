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

//! The record of every test a document writes ([`TestCase`]).

use tcl_lexer::{Span, Token, TokenType, word_span_at};
use tcl_registry::test_call::{TestPart, constraint_names};
use tcl_registry::{InvocationArguments, InvocationWord};

use super::commands::WordFacts;
use super::state::Analyser;
use super::types::{TestCase, TestWord};

impl Analyser {
    /// Record the call when `cmd_name` is a test-definition command.
    pub(super) fn record_test_case(
        &mut self,
        cmd_name: &str,
        args: &[String],
        tokens: &[Token],
        words: WordFacts<'_>,
        head: Token,
        scope_path: &[usize],
    ) {
        let imported = self.imported_registry_command(cmd_name, scope_path);
        let command = imported.as_deref().unwrap_or(cmd_name);
        let Some((command, spec)) = self
            .registry
            .as_deref()
            .and_then(|registry| registry.get(command))
            .and_then(|spec| Some((spec.name.to_owned(), spec.test_call?)))
        else {
            return;
        };
        let values: Vec<Option<String>> = args
            .iter()
            .zip(tokens)
            .enumerate()
            .map(|(index, (text, &token))| {
                let single = words.single.get(index).copied().unwrap_or(false);
                self.resolve_const_word(text, token, single, scope_path)
            })
            .collect();
        let read: Vec<InvocationWord<'_>> = values
            .iter()
            .enumerate()
            .map(|(index, value)| {
                if words.expanded.get(index) == Some(&true) {
                    InvocationWord::Expanded
                } else {
                    value
                        .as_deref()
                        .map_or(InvocationWord::Dynamic, InvocationWord::Literal)
                }
            })
            .collect();
        let call = spec.layout(InvocationArguments::structured(&read));
        let mut case = TestCase {
            command,
            span: Span::new(
                head.span.start(),
                word_span_at(&self.source, tokens.last().unwrap_or(&head).span).end(),
            ),
            namespace: self.command_resolution_namespace(scope_path),
            words: Vec::new(),
            call,
            constraints: Vec::new(),
            constraint_form: None,
        };
        if let Some(index) = call.and_then(|call| call.part(TestPart::Constraints))
            && let (Some(value), Some(&token)) = (&values[index], tokens.get(index))
        {
            let (form, names) = constraint_names(value);
            case.constraint_form = Some(form);
            case.constraints = names
                .into_iter()
                .map(|name| {
                    (
                        value[name.clone()].to_owned(),
                        self.part_of_word(token, value, name),
                    )
                })
                .collect();
        }
        case.words = values
            .into_iter()
            .zip(tokens)
            .enumerate()
            .map(|(index, (value, token))| TestWord {
                span: word_span_at(&self.source, token.span),
                value: value.filter(|_| !is_script(call, index)),
            })
            .collect();
        self.result.test_cases.push(case);
    }

    /// Where `range` of a word's value is written: that part of the word, or
    /// the whole word when the value is not written there letter by letter.
    fn part_of_word(&self, token: Token, value: &str, range: std::ops::Range<usize>) -> Span {
        let start = token.span.start() as usize + usize::from(token.content_offset);
        let written = matches!(token.kind, TokenType::Str | TokenType::Esc)
            && self.source.get(start..start + value.len()) == Some(value);
        let at = |offset: usize| u32::try_from(start + offset).ok();
        match (written, at(range.start), at(range.end)) {
            (true, Some(from), Some(to)) => Span::new(from, to),
            _ => word_span_at(&self.source, token.span),
        }
    }
}

fn is_script(call: Option<tcl_registry::test_call::TestCall>, index: usize) -> bool {
    call.is_some_and(|call| {
        call.parts()
            .any(|(part, word)| word == index && part.is_script())
    })
}

#[cfg(test)]
mod tests {
    use tcl_registry::test_call::{ConstraintForm, TestCallDefect, TestForm, TestPart};

    use super::super::state::Analyser;
    use super::TestCase;

    const IMPORT: &str = "package require tcltest\nnamespace import ::tcltest::*\n";

    fn cases(tests: &str) -> (String, Vec<TestCase>) {
        let source = format!("{IMPORT}{tests}");
        let cases = Analyser::new().analyse(&source, "tcl").test_cases;
        (source, cases)
    }

    fn at(source: &str, span: tcl_lexer::Span) -> &str {
        &source[span.start() as usize..span.end() as usize]
    }

    #[test]
    fn every_form_gives_the_same_facts() {
        for test in [
            "test a-1 {about a} -constraints {unix notRoot} -body {set x 1} -result 1",
            "test a-1 {about a} {-constraints {unix notRoot} -body {set x 1} -result 1}",
            "test a-1 {about a} {unix notRoot} {set x 1} 1",
            "::tcltest::test a-1 {about a} {unix notRoot} {set x 1} 1",
        ] {
            let (source, cases) = cases(test);
            let [case] = &cases[..] else {
                panic!("{test}: {cases:?}");
            };
            assert_eq!(case.command, "tcltest::test");
            let value = |word: Option<&super::TestWord>| word.and_then(|w| w.value.clone());
            assert_eq!(value(case.name()).as_deref(), Some("a-1"));
            assert_eq!(value(case.description()).as_deref(), Some("about a"));
            assert_eq!(value(case.part(TestPart::Result)).as_deref(), Some("1"));
            let body = case.part(TestPart::Body).expect("a body");
            assert_eq!(at(&source, body.span), "{set x 1}");
            assert_eq!(body.value, None);
            assert_eq!(case.constraint_form, Some(ConstraintForm::All));
            let names: Vec<_> = (case.constraints.iter())
                .map(|(name, span)| (name.as_str(), at(&source, *span)))
                .collect();
            assert_eq!(names, [("unix", "unix"), ("notRoot", "notRoot")]);
        }
    }

    #[test]
    fn a_variable_gives_its_constraints_where_it_is_read() {
        let (source, cases) = cases("set c {unix || win}\ntest a d -constraints $c -body {}");
        assert_eq!(cases[0].constraint_form, Some(ConstraintForm::Expression));
        assert_eq!(cases[0].constraints[1].0, "win");
        assert_eq!(at(&source, cases[0].constraints[1].1), "$c");
    }

    #[test]
    fn a_call_tcltest_refuses_is_recorded_with_its_defect() {
        let (_, cases) = cases("test a d -bdy {} -result 1");
        let call = cases[0].call.expect("a layout");
        assert_eq!(call.form, TestForm::Options);
        assert_eq!(call.defect, Some(TestCallDefect::UnknownOption(2)));
    }

    #[test]
    fn a_computed_layout_is_not_guessed_at() {
        for test in ["test a d {*}$options", "test a d $option {} -result 1"] {
            let (_, cases) = cases(test);
            assert_eq!(cases.len(), 1, "{test}");
            assert_eq!(cases[0].call, None, "{test}");
        }
    }

    #[test]
    fn a_test_in_a_procedure_is_the_same_from_the_incremental_pass() {
        let source = format!(
            "{IMPORT}proc check {{n}} {{\n    test p-1 d -constraints unix -body {{set n}} -result 1\n}}\ntest q d -body {{}}\n"
        );
        let whole = Analyser::new().analyse(&source, "tcl");
        let parts = Analyser::new().analyse_per_item(&source, "tcl");
        assert_eq!(whole.test_cases.len(), 2);
        assert_eq!(whole.test_cases, parts.test_cases);
        assert_eq!(whole.all_defined_symbols, parts.all_defined_symbols);
        assert_eq!(whole.global_scope, parts.global_scope);
    }
}
