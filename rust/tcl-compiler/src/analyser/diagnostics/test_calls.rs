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

//! Mistakes in the words of a test-definition command (**W154** to **W157**,
//! and **E208** for an expected value that is no regular expression).
//!
//! These read [`TestCase`], never the text of the call. A comparison or a
//! constraint counts as unknown only when this file shows every definition
//! there can be: one that sources a helper file, defines a name it computes or
//! runs a script it is given stays unreported.

use tcl_core_types::DiagCode;
use tcl_lexer::Span;
use tcl_registry::test_call::{ConstraintForm, TestCallDefect, TestCallSpec, TestPart};
use tcl_registry::{CommandRegistry, DefinedSymbolKind};

use crate::analyser::state::Analyser;
use crate::analyser::types::{CodeFix, Diagnostic, Severity, TestCase, TestWord};
use crate::irules_checks::FixSafety;
use crate::text::{scaled_max_distance, suggest_similar};

impl Analyser {
    /// Report what is wrong with each recorded test call.
    pub(in crate::analyser) fn emit_test_call_diagnostics(&mut self, registry: &CommandRegistry) {
        let mut found = Vec::new();
        let mut patterns = Vec::new();
        for case in &self.result.test_cases {
            let spec = registry.get(&case.command).and_then(|spec| spec.test_call);
            let (Some(spec), Some(call)) = (spec, case.call) else {
                continue;
            };
            if let Some(defect) = call.defect {
                found.extend(self.refused_call(case, spec, defect));
                continue;
            }
            found.extend(self.unknown_match_mode(case, spec, registry));
            found.extend(self.unknown_return_codes(case, spec));
            found.extend(self.unknown_constraints(case, spec, registry));
            patterns.extend(self.expected_patterns(case, spec));
        }
        self.result.diagnostics.extend(found);
        for (pattern, span) in patterns {
            self.check_stored_regex(&pattern, span);
        }
    }

    /// The expected values that tcltest compiles as regular expressions, each
    /// where it is written.
    fn expected_patterns(&self, case: &TestCase, spec: TestCallSpec) -> Vec<(String, Span)> {
        let mode = (case.part(TestPart::Match)).and_then(|word| word.value.as_deref());
        let own = self.defined_names(DefinedSymbolKind::Matcher, &[]);
        if mode != Some(spec.regexp_mode) || own.contains(&spec.regexp_mode) {
            return Vec::new();
        }
        (TestPart::ALL.into_iter())
            .filter(|part| part.is_compared())
            .filter_map(|part| {
                let word = case.part(part)?;
                let value = word.value.clone()?;
                let written = self.written_part(word, &value, &(0..value.len()));
                Some((value, written.unwrap_or(word.span)))
            })
            .collect()
    }

    /// **W154.** The command stops with an error before it runs the test.
    fn refused_call(
        &self,
        case: &TestCase,
        spec: TestCallSpec,
        defect: TestCallDefect,
    ) -> Option<Diagnostic> {
        let warn =
            |span, message| Diagnostic::new(DiagCode::W154, span, message, Severity::Warning);
        Some(match defect {
            TestCallDefect::UnknownOption(index) => {
                let word = case.words.get(index)?;
                let name = word.value.as_deref()?;
                let options = spec.options.iter().map(|&(option, _)| option);
                let similar = similar(name, options);
                let message = format!(
                    "Unknown test option '{name}'{}. The test stops with an error and does not run.",
                    hint(similar)
                );
                warn(word.span, message).with_fixes(self.replacement(word, name, similar))
            }
            TestCallDefect::MissingValue(index) => {
                let word = case.words.get(index)?;
                let name = word.value.as_deref()?;
                warn(
                    word.span,
                    format!(
                        "Test option '{name}' has no value. The test stops with an error and does not run."
                    ),
                )
            }
            TestCallDefect::WordCount => {
                let last = case.description()?;
                warn(
                    Span::new(case.span.start(), last.span.end()),
                    "Wrong number of words for a test without options, which has the form \
                     'name description ?constraints? body result'. The test stops with an \
                     error and does not run."
                        .to_owned(),
                )
            }
        })
    }

    /// **W155.** `-match` with a comparison nothing defines.
    fn unknown_match_mode(
        &self,
        case: &TestCase,
        spec: TestCallSpec,
        registry: &CommandRegistry,
    ) -> Option<Diagnostic> {
        let word = case.part(TestPart::Match)?;
        let mode = word.value.as_deref()?;
        let known = self.defined_names(DefinedSymbolKind::Matcher, spec.match_modes);
        if known.contains(&mode)
            || self.may_define_unseen(DefinedSymbolKind::Matcher, spec, registry)
        {
            return None;
        }
        let similar = similar(mode, known.into_iter());
        let message = format!(
            "Unknown match mode '{mode}'{}. The test stops with an error and does not run.",
            hint(similar)
        );
        Some(
            Diagnostic::new(DiagCode::W155, word.span, message, Severity::Warning)
                .with_fixes(self.replacement(word, mode, similar)),
        )
    }

    /// **W156.** `-returnCodes` with a word that is no completion code.
    fn unknown_return_codes(&self, case: &TestCase, spec: TestCallSpec) -> Vec<Diagnostic> {
        let Some(word) = case.part(TestPart::ReturnCodes) else {
            return Vec::new();
        };
        let value = word.value.as_deref().unwrap_or_default();
        spec.unknown_codes(value)
            .into_iter()
            .map(|range| {
                let code = &value[range.clone()];
                let similar = similar(code, spec.code_names.iter().copied());
                let message = format!(
                    "'{code}' is not a return code, so no result of the body matches it{}.",
                    hint(similar)
                );
                let span = self.written_part(word, value, &range);
                let fixes = span.map_or_else(Vec::new, |span| replace(span, similar));
                Diagnostic::new(
                    DiagCode::W156,
                    span.unwrap_or(word.span),
                    message,
                    Severity::Warning,
                )
                .with_fixes(fixes)
            })
            .collect()
    }

    /// **W157.** A constraint that nothing defines, in a value that needs all
    /// of its constraints. Some suites switch a test off this way on purpose
    /// (`-constraints bug_3057639`), so only a name close to a defined one,
    /// which looks like a spelling mistake, is more than a hint.
    fn unknown_constraints(
        &self,
        case: &TestCase,
        spec: TestCallSpec,
        registry: &CommandRegistry,
    ) -> Vec<Diagnostic> {
        if case.constraint_form != Some(ConstraintForm::All) {
            return Vec::new();
        }
        let known = self.defined_names(DefinedSymbolKind::Constraint, spec.constraints);
        let mut unknown = (case.constraints.iter())
            .filter(|(name, _)| !known.contains(&name.as_str()))
            .peekable();
        if unknown.peek().is_none()
            || self.may_define_unseen(DefinedSymbolKind::Constraint, spec, registry)
        {
            return Vec::new();
        }
        unknown
            .map(|(name, span)| {
                let similar = similar(name, known.iter().copied());
                let message = format!(
                    "Nothing defines the constraint '{name}'{}, so the test is skipped unless \
                     '-constraints' names it when the tests are run.",
                    hint(similar)
                );
                let severity = if similar.is_some() {
                    Severity::Warning
                } else {
                    Severity::Hint
                };
                let fixes = if self.source_at(*span) == Some(name) {
                    replace(*span, similar)
                } else {
                    Vec::new()
                };
                Diagnostic::new(DiagCode::W157, *span, message, severity).with_fixes(fixes)
            })
            .collect()
    }

    /// The names of `kind`: the package's own, and those this file defines.
    fn defined_names<'a>(&'a self, kind: DefinedSymbolKind, own: &[&'a str]) -> Vec<&'a str> {
        let here = (self.result.all_defined_symbols.iter())
            .filter(|symbol| symbol.kind == kind)
            .map(|symbol| symbol.name.as_str());
        own.iter().copied().chain(here).collect()
    }

    /// Whether a definition of `kind` can exist that this file does not show.
    fn may_define_unseen(
        &self,
        kind: DefinedSymbolKind,
        spec: TestCallSpec,
        registry: &CommandRegistry,
    ) -> bool {
        let result = &self.result;
        result.has_dynamic_providers
            || !result.source_targets.is_empty()
            || !result.load_targets.is_empty()
            || result.computed_definitions.contains(&kind)
            || (result.package_requires.iter()).any(|required| {
                !registry.provides_package(&required.name)
                    && !registry.interpreter_provides_package(&required.name)
            })
            || spec.state.iter().any(|name| self.source.contains(name))
            || (result.command_invocations.iter()).any(|call| {
                let imported = self.imported_registry_command(&call.name, &[]);
                let name = imported.as_deref().unwrap_or(&call.name);
                spec.loaders.contains(&name.trim_start_matches(':'))
            })
    }

    fn source_at(&self, span: Span) -> Option<&str> {
        self.source.get(span.start() as usize..span.end() as usize)
    }

    /// Where `range` of a word's value is written, when it is written letter
    /// by letter.
    fn written_part(
        &self,
        word: &TestWord,
        value: &str,
        range: &std::ops::Range<usize>,
    ) -> Option<Span> {
        let start = word.span.start() as usize + self.source_at(word.span)?.find(value)?;
        Some(Span::new(
            u32::try_from(start + range.start).ok()?,
            u32::try_from(start + range.end).ok()?,
        ))
    }

    fn replacement(&self, word: &TestWord, value: &str, similar: Option<&str>) -> Vec<CodeFix> {
        self.written_part(word, value, &(0..value.len()))
            .map_or_else(Vec::new, |span| replace(span, similar))
    }
}

fn similar<'a>(name: &str, known: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    suggest_similar(name, known, 1, scaled_max_distance(name)).pop()
}

fn hint(similar: Option<&str>) -> String {
    similar.map_or_else(String::new, |name| format!(" (did you mean '{name}'?)"))
}

fn replace(span: Span, similar: Option<&str>) -> Vec<CodeFix> {
    similar
        .map(|name| CodeFix {
            span,
            new_text: name.to_owned(),
            description: format!("Replace with '{name}'"),
            safety: FixSafety::RequiresReview,
        })
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::super::state::Analyser;

    const IMPORT: &str = "package require tcltest\nnamespace import ::tcltest::*\n";

    /// The code, the reported text and the offered replacement of each
    /// finding of this module, the same from both ways to drive the walk.
    fn found(source: &str) -> Vec<(String, String, Option<String>)> {
        let read = |result: crate::analyser::types::AnalysisResult| {
            (result.diagnostics.into_iter())
                .filter(|diag| {
                    ["W154", "W155", "W156", "W157", "E208"].contains(&diag.code.as_str())
                })
                .map(|diag| {
                    let span = diag.span.start() as usize..diag.span.end() as usize;
                    let fix = diag.fixes.into_iter().next().map(|fix| fix.new_text);
                    (diag.code.as_str().to_owned(), source[span].to_owned(), fix)
                })
                .collect::<Vec<_>>()
        };
        let whole = read(Analyser::new().analyse(source, "tcl"));
        let parts = read(Analyser::new().analyse_per_item(source, "tcl"));
        assert_eq!(whole, parts, "{source}");
        whole
    }

    fn reports(tests: &str, expected: &[(&str, &str, Option<&str>)]) {
        let source = format!("{IMPORT}{tests}");
        let found = found(&source);
        let found: Vec<_> = (found.iter())
            .map(|(code, text, fix)| (code.as_str(), text.as_str(), fix.as_deref()))
            .collect();
        assert_eq!(found, expected, "{tests}");
    }

    #[test]
    fn a_call_tcltest_refuses() {
        let body = Some("-body");
        reports(
            "test a d -bdy {set x 1} -result 1",
            &[("W154", "-bdy", body)],
        );
        // tcltest reads the options before it looks at the constraints.
        reports(
            "test a d -constraints nope -bdy {set x 1}",
            &[("W154", "-bdy", body)],
        );
        reports(
            "test a d {-body {set x 1} -reslt 1}",
            &[("W154", "-reslt", Some("-result"))],
        );
        reports("test a d -body {} -result", &[("W154", "-result", None)]);
        reports("test a d x y z w", &[("W154", "test a d", None)]);
        for fine in [
            "test a d",
            "test a d {-body {} -result}",
            "test a d {*}$options",
            "test a d {set x 1} 1",
        ] {
            reports(fine, &[]);
        }
    }

    #[test]
    fn a_match_mode_nothing_defines() {
        reports(
            "test a d -match globb -body {}",
            &[("W155", "globb", Some("glob"))],
        );
        for fine in [
            "test a d -match regexp -body {}",
            "test a d -match $mode -body {}",
            "proc go {} {test a d -match close -body {}}\ncustomMatch close {apply {{e a} {expr 1}}}",
            "customMatch $mode cmp\ntest a d -match close -body {}",
            "source helpers.tcl\ntest a d -match close -body {}",
        ] {
            reports(fine, &[]);
        }
    }

    #[test]
    fn an_expected_value_that_is_no_regular_expression() {
        reports(
            "test a d -match regexp -body {} -result {a(b}",
            &[("E208", "(", None)],
        );
        reports(
            "test a d {-match regexp -body {} -output { *a }}",
            &[("E208", "*", None)],
        );
        for fine in [
            "test a d -match regexp -body {} -result {a(b)}",
            "test a d -match glob -body {} -result {a(b}",
            "test a d -match regexp -body {} -result $pattern",
            "customMatch regexp {string equal}\ntest a d -match regexp -body {} -result {a(b}",
        ] {
            reports(fine, &[]);
        }
    }

    #[test]
    fn a_return_code_no_script_ends_with() {
        reports(
            "test a d -returnCodes {ok eror} -body {}",
            &[("W156", "eror", Some("error"))],
        );
        reports("test a d -returnCodes 01 -body {}", &[("W156", "01", None)]);
        for fine in ["{OK Error 7}", "normal", "$codes", "{}"] {
            reports(&format!("test a d -returnCodes {fine} -body {{}}"), &[]);
        }
    }

    #[test]
    fn a_constraint_nothing_defines() {
        let unixx = [("W157", "unixx", Some("unix"))];
        reports("test a d -constraints unixx -body {}", &unixx);
        reports("test a d {unix unixx} {set x 1} 1", &unixx);
        reports("test a d {-constraints {unix unixx} -body {}}", &unixx);
        reports(
            "proc run {} {\n    test a d -constraints hasGit -body {}\n}",
            &[("W157", "hasGit", None)],
        );
        for fine in [
            "testConstraint hasGit 0",
            "foreach c {hasGit hasHg} {testConstraint $c 1}",
            "proc need {c} {testConstraint $c 1}\nneed hasGit",
            "set ::tcltest::testConstraints(hasGit) 1",
            "loadTestedCommands",
            "source [file join [pwd] helpers.tcl]",
            "load ./libgit.so",
            "package require myTestSupport",
        ] {
            reports(
                &format!("{fine}\ntest a d -constraints hasGit -body {{}}"),
                &[],
            );
        }
        reports("test a d -constraints {unix || hasGit} -body {}", &[]);
        reports("test a d -constraints {[hasGit]} -body {}", &[]);
    }

    #[test]
    fn another_test_command_is_not_tcltests() {
        reports(
            "proc test {args} {}\ntest a d -bdy 1 -constraints hasGit",
            &[],
        );
        assert_eq!(found("test a d -bdy 1 -constraints hasGit\n"), []);
    }

    #[test]
    fn a_test_about_the_error_keeps_only_a_hint() {
        let source = format!(
            "{IMPORT}test a d -body {{test b d -bdy 1}} -returnCodes error -match glob -result *"
        );
        let result = Analyser::new().analyse(&source, "tcl");
        let diag = (result.diagnostics.iter())
            .find(|diag| diag.code.as_str() == "W154")
            .expect("the inner call is reported");
        assert_eq!(diag.severity, super::Severity::Hint);
    }
}
