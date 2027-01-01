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
use tcl_registry::test_call::{ConstraintForm, TestPart, constraint_names};
use tcl_registry::{DefinedSymbolKind, InvocationArguments, InvocationWord};

use super::commands::WordFacts;
use super::state::Analyser;
use super::types::{TestCase, TestNameUse, TestWord};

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
        let read = InvocationArguments::structured(&read);
        let packed = self.unpacked_heads.contains(&head.span.start());
        let call = if packed {
            spec.unpacked_layout(read)
        } else {
            spec.layout(read)
        };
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
            // The command evaluates it with `uplevel #0 expr`. The words of any
            // other but a braced one are substituted, and recorded, before.
            if form == ConstraintForm::Computed && token.kind == TokenType::Str {
                self.record_nested_expression(token, &[]);
            }
            for name in names.clone() {
                self.record_test_name(DefinedSymbolKind::Constraint, value, name, token, false);
            }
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
        if let Some(index) = call.and_then(|call| call.part(TestPart::Match))
            && let (Some(value), Some(&token)) = (&values[index], tokens.get(index))
        {
            let start = value.len() - value.trim_start().len();
            let range = start..start + value.trim().len();
            self.record_test_name(DefinedSymbolKind::Matcher, value, range, token, false);
        }
        case.words = values
            .into_iter()
            .zip(tokens)
            .enumerate()
            .map(|(index, (value, token))| TestWord {
                span: word_span_at(&self.source, token.span),
                value: value
                    .filter(|_| !is_script(call, index))
                    .map(|value| received(value, packed && index >= spec.first_part)),
            })
            .collect();
        self.result.test_cases.push(case);
    }

    /// Record that `range` of `value`, the value of the word `token`, names a
    /// test, a constraint or a match mode. An event is none of them.
    pub(super) fn record_test_name(
        &mut self,
        kind: DefinedSymbolKind,
        value: &str,
        range: std::ops::Range<usize>,
        token: Token,
        defines: bool,
    ) {
        let name = &value[range.clone()];
        if name.is_empty() || kind == DefinedSymbolKind::Event {
            return;
        }
        let span = self.part_of_word(token, value, range);
        self.result.test_names.push(TestNameUse {
            kind,
            name: name.to_owned(),
            spelled: self.source.get(span.start() as usize..span.end() as usize) == Some(name),
            span,
            defines,
        });
    }

    /// Record `element` of the array `base` when that is the array the test
    /// package keeps its constraints in. `at` is the word with the variable.
    pub(super) fn record_constraint_element(
        &mut self,
        base: &str,
        element: &str,
        at: Span,
        scope_path: &[usize],
        defines: bool,
    ) {
        if !base.contains("::") {
            return;
        }
        let array = crate::naming::qualify(&self.command_resolution_namespace(scope_path), base);
        let known = self
            .registry
            .as_deref()
            .is_some_and(|registry| registry.is_constraint_array(&array));
        if !known || !tcl_registry::test_call::is_constraint_name(element) {
            return;
        }
        let from = at.start() as usize;
        let written = format!("{base}({element})");
        let Some(offset) = self.source.get(from..).and_then(|rest| {
            // Only the sigil and the braces of the word stand before it.
            rest.find(&written).filter(|&offset| offset <= 2)
        }) else {
            return;
        };
        let start = from + offset + base.len() + 1;
        let (Ok(from), Ok(to)) = (u32::try_from(start), u32::try_from(start + element.len()))
        else {
            return;
        };
        let span = Span::new(from, to);
        if let Some(known) = self
            .result
            .test_names
            .iter_mut()
            .rev()
            .find(|n| n.span == span)
        {
            known.defines |= defines;
            return;
        }
        self.result.test_names.push(TestNameUse {
            kind: DefinedSymbolKind::Constraint,
            name: element.to_owned(),
            spelled: true,
            span,
            defines,
        });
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

/// A value as the command gets it: from a list in one word, without the white
/// space around it.
fn received(value: String, stripped: bool) -> String {
    let trimmed = value.trim_matches(|c: char| c.is_ascii_whitespace() || c == '\u{b}');
    if stripped && trimmed.len() < value.len() {
        trimmed.to_owned()
    } else {
        value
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
    fn a_computed_constraint_calls_and_reads_at_global_level() {
        let source = "package require tcltest\nset fast 1\nproc mk {} {return 1}\n\
             namespace eval n {tcltest::test a d -constraints {$fast && [mk]} -body {} }\n";
        let result = Analyser::new().analyse(source, "tcl9.0").clone();
        let call = (result.command_invocations.iter()).find(|call| call.name == "mk");
        let resolved = call.expect("the call").resolved_qualified_name.as_deref();
        assert_eq!(resolved, Some("::mk"));
        assert_eq!(result.global_scope.variables["fast"].references.len(), 1);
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
    fn options_in_one_word_are_read_as_tcltest_reads_them() {
        let result = |case: &TestCase| case.part(TestPart::Result).and_then(|w| w.value.clone());
        let (_, found) =
            cases("test a d {-body {} -result { a }}\ntest b d -body {} -result { a }");
        assert_eq!(result(&found[0]).as_deref(), Some("a"));
        assert_eq!(result(&found[1]).as_deref(), Some(" a "));

        // The list may end with an option: its value is empty then.
        let (_, found) = cases("test a d {-body {} -result}\ntest b d -body {} -result");
        let calls: Vec<_> = (found.iter())
            .map(|case| case.call.expect("a layout"))
            .collect();
        assert_eq!(
            (calls[0].form, calls[0].defect),
            (TestForm::PackedOptions, None)
        );
        assert_eq!(calls[1].defect, Some(TestCallDefect::MissingValue(4)));
    }

    #[test]
    fn an_odd_number_of_words_is_the_form_without_options() {
        let (_, found) = cases("test a d $c {set x 1} 1");
        let call = found[0].call.expect("a layout");
        assert_eq!(call.form, TestForm::Positional);
        assert_eq!(call.part(TestPart::Constraints), Some(2));
        assert_eq!(found[0].constraint_form, None);
    }

    #[test]
    fn a_computed_layout_is_not_guessed_at() {
        for test in ["test a d {*}$options", "test a d $option {}"] {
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
        assert_eq!(whole.test_names.len(), 3);
        assert_eq!(whole.test_names, parts.test_names);
        assert_eq!(whole.global_scope, parts.global_scope);
    }

    #[test]
    fn every_word_that_names_a_test_a_constraint_or_a_match_mode_is_recorded() {
        let source = format!(
            "{IMPORT}{}",
            concat!(
                "testConstraint {net} [catch {exit}]\n",
                "tcltest::customMatch near ::close\n",
                "if {[testConstraint net]} {puts up}\n",
                "test a-1 d -constraints {net && !slow} -match near -body {} -result 1\n",
                "test b-1 d {-match  near -constraints {net}}\n",
                "test c-1 d net {} 1\n",
                "set c net; testConstraint $c 1\n",
                "testConstraint $unknown 1\n",
            )
        );
        let found = Analyser::new().analyse(&source, "tcl").test_names;
        let read: Vec<_> = found
            .iter()
            .map(|name| {
                let span = name.span.start() as usize..name.span.end() as usize;
                (name.name.as_str(), &source[span], name.defines)
            })
            .collect();
        assert_eq!(
            read,
            [
                ("net", "net", true),
                ("near", "near", true),
                ("net", "net", false),
                ("a-1", "a-1", true),
                ("net", "net", false),
                ("slow", "slow", false),
                ("near", "near", false),
                ("b-1", "b-1", true),
                ("near", "near", false),
                ("net", "net", false),
                ("c-1", "c-1", true),
                ("net", "net", false),
                ("net", "$c", true),
            ]
        );
        assert!(
            found
                .iter()
                .all(|name| name.spelled == (name.span.end() - name.span.start() != 2))
        );
    }
}
