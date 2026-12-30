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
//! constraint counts as unknown only when every definition there can be is
//! known. A file that defines a name it computes or runs a script it is given
//! gets no report; for one that loads others, the workspace settles
//! [`AnalysisResult::undefined_test_names`].
//!
//! [`AnalysisResult::undefined_test_names`]: crate::analyser::types::AnalysisResult::undefined_test_names

use tcl_core_types::DiagCode;
use tcl_lexer::Span;
use tcl_registry::test_call::{ConstraintForm, TestCallDefect, TestCallSpec, TestPart};
use tcl_registry::{CommandRegistry, DefinedSymbolKind};

use crate::analyser::state::Analyser;
use crate::analyser::types::{
    CodeFix, Diagnostic, Severity, TestCase, TestWord, UndefinedTestName,
};
use crate::irules_checks::FixSafety;
use crate::text::{scaled_max_distance, suggest_similar};

impl Analyser {
    /// Report what is wrong with each recorded test call.
    pub(in crate::analyser) fn emit_test_call_diagnostics(&mut self, registry: &CommandRegistry) {
        let mut found = Vec::new();
        let mut patterns = Vec::new();
        let mut undefined = Vec::new();
        for case in &self.result.test_cases {
            let spec = registry.get(&case.command).and_then(|spec| spec.test_call);
            let (Some(spec), Some(call)) = (spec, case.call) else {
                continue;
            };
            if let Some(defect) = call.defect {
                found.extend(self.refused_call(case, spec, defect));
                continue;
            }
            undefined.extend(self.unknown_match_mode(case, spec));
            found.extend(self.unknown_return_codes(case, spec));
            undefined.extend(self.unknown_constraints(case, spec));
            patterns.extend(self.expected_patterns(case, spec));
        }
        undefined.retain(|name| !self.result.unlisted_definitions.contains(&name.kind));
        if !self.loads_other_files(registry) {
            found.extend(undefined.iter().map(|name| name.report(&[])));
        }
        self.result.undefined_test_names = undefined;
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

    /// **W155.** `-match` with a comparison this file does not define.
    fn unknown_match_mode(&self, case: &TestCase, spec: TestCallSpec) -> Option<UndefinedTestName> {
        let word = case.part(TestPart::Match)?;
        let mode = word.value.as_deref()?;
        let kind = DefinedSymbolKind::Matcher;
        let known = self.defined_names(kind, spec.match_modes);
        (!known.contains(&mode)).then(|| UndefinedTestName {
            kind,
            name: mode.to_owned(),
            span: word.span,
            written: self.written_part(word, mode, &(0..mode.len())),
            known: known.into_iter().map(str::to_owned).collect(),
        })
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

    /// **W157.** Constraints this file does not define, in a value that needs
    /// all of them.
    fn unknown_constraints(&self, case: &TestCase, spec: TestCallSpec) -> Vec<UndefinedTestName> {
        if case.constraint_form != Some(ConstraintForm::All) {
            return Vec::new();
        }
        let kind = DefinedSymbolKind::Constraint;
        let known = self.defined_names(kind, spec.constraints);
        (case.constraints.iter())
            .filter(|(name, _)| !known.contains(&name.as_str()))
            .map(|(name, span)| UndefinedTestName {
                kind,
                name: name.clone(),
                span: *span,
                written: (self.source_at(*span) == Some(name)).then_some(*span),
                known: known.iter().map(|&name| name.to_owned()).collect(),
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

    /// Whether the file loads code of the workspace, or code nobody knows.
    fn loads_other_files(&self, registry: &CommandRegistry) -> bool {
        !self.result.source_targets.is_empty()
            || (self.result.package_requires.iter())
                .any(|required| !registry.defines_no_test_names(&required.name))
    }

    /// Note the constraints and comparisons this file may define in a way that
    /// [`AnalysisResult::all_defined_symbols`] does not show.
    ///
    /// [`AnalysisResult::all_defined_symbols`]: crate::analyser::types::AnalysisResult::all_defined_symbols
    pub(in crate::analyser) fn record_unlisted_test_definitions(&mut self) {
        let Some(registry) = self.registry.clone() else {
            return;
        };
        let mut unlisted = std::mem::take(&mut self.result.unlisted_definitions);
        for spec in registry.test_calls() {
            let runs_unseen_code = self.result.has_dynamic_providers
                || !self.result.load_targets.is_empty()
                || spec.state.iter().any(|name| self.source.contains(name))
                || self.calls_any(spec.loaders);
            unlisted.extend(
                (spec.definers.iter())
                    .filter(|(definer, _)| runs_unseen_code || self.calls_unimported(definer))
                    .map(|&(_, kind)| kind),
            );
        }
        let mut seen = std::collections::HashSet::new();
        unlisted.retain(|&kind| seen.insert(kind));
        unlisted.sort_unstable_by_key(|kind| kind.label());
        self.result.unlisted_definitions = unlisted;
    }

    fn calls_any(&self, commands: &[&str]) -> bool {
        (self.result.command_invocations.iter()).any(|call| {
            let imported = self.imported_registry_command(&call.name, &[]);
            let name = imported.as_deref().unwrap_or(&call.name);
            commands.contains(&name.trim_start_matches(':'))
        })
    }

    /// Whether the file calls `command` by its bare name without an import of
    /// its own, as a helper does whose loader made the import.
    fn calls_unimported(&self, command: &str) -> bool {
        let bare = command.rsplit("::").next().unwrap_or(command);
        let described = (self.registry.as_deref())
            .is_some_and(|registry| registry.get(bare).is_some())
            || self.imported_registry_command(bare, &[]).is_some();
        !described && (self.result.command_invocations.iter()).any(|call| call.name == bare)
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

impl UndefinedTestName {
    /// The code of [`Self::report`].
    #[must_use]
    pub fn code(&self) -> DiagCode {
        if self.kind == DefinedSymbolKind::Matcher {
            DiagCode::W155
        } else {
            DiagCode::W157
        }
    }

    /// The finding, when the files that are loaded define only `loaded`.
    ///
    /// A constraint is a warning only when it is close to a defined name,
    /// which looks like a spelling mistake. Some suites switch a test off with
    /// a name nothing defines (`-constraints bug_3057639`), so any other one
    /// is a hint.
    #[must_use]
    pub fn report(&self, loaded: &[&str]) -> Diagnostic {
        let name = &self.name;
        let known = self.known.iter().map(String::as_str);
        let similar = similar(name, known.chain(loaded.iter().copied()));
        let hint = hint(similar);
        let (severity, message) = if self.kind == DefinedSymbolKind::Matcher {
            let message = format!(
                "Unknown match mode '{name}'{hint}. The test stops with an error and does not run."
            );
            (Severity::Warning, message)
        } else {
            let severity = if similar.is_some() {
                Severity::Warning
            } else {
                Severity::Hint
            };
            let message = format!(
                "Nothing defines the constraint '{name}'{hint}, so the test is skipped unless \
                 '-constraints' names it when the tests are run."
            );
            (severity, message)
        };
        let fixes = (self.written).map_or_else(Vec::new, |span| replace(span, similar));
        Diagnostic::new(self.code(), self.span, message, severity).with_fixes(fixes)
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
