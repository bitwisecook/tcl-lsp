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

//! Errors that a test asks for.
//!
//! `test x {} -body {set} -returnCodes error` exists to provoke that very
//! error, and so does a `catch` in any script of a test. What predicts the
//! error there is a note, not a defect (#3599).

use tcl_binding::registry_invocation::source_structure::OriginalRegistryWords;
use tcl_lexer::{Span, Token, TokenType};
use tcl_registry::InvocationArguments;
use tcl_registry::body_execution::{BodyExecutionSelection, BodyExecutionSpec};

use crate::analyser::Analyser;
use crate::analyser::types::Severity;

/// What runs a script, as far as its errors go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Runner {
    Test,
    TestOfAnError,
    Catch,
}

/// A literal script and what runs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::analyser) struct WrittenScript {
    pub(in crate::analyser) span: Span,
    runner: Runner,
}

impl Analyser {
    /// Notes the scripts at `bodies` that a test runs.
    pub(super) fn note_test_scripts(
        &mut self,
        source_words: Option<&OriginalRegistryWords>,
        (cmd_name, args, arg_tokens): (&str, &[String], &[Token]),
        bodies: &[usize],
    ) {
        let context = self.analysis_context();
        let registry = context.commands().facts();
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let execution = source_words
            .and_then(|source| {
                let input = self.result.resolved_input.as_ref()?;
                source.with_source_schema(&input.context_registry(), |schema| {
                    schema.semantics.body_execution
                })
            })
            .flatten()
            .or_else(|| {
                registry
                    .resolve_invocation(cmd_name, &words, registry.own_surface_query())?
                    .semantics
                    .body_execution
            });
        let Some(BodyExecutionSpec::CapturedLifecycle(contract)) = execution else {
            return;
        };
        let arguments = InvocationArguments::literals(&words);
        let BodyExecutionSelection::CapturedLifecycle(phases) = contract.select(arguments) else {
            return;
        };
        let subject = phases
            .body
            .filter(|_| contract.admits_error(arguments))
            .map(|body| body.argument);
        for &index in bodies {
            let runner = if subject == Some(index) {
                Runner::TestOfAnError
            } else {
                Runner::Test
            };
            if let Some(&token) = arg_tokens.get(index) {
                self.note_written_script(token, runner);
            }
        }
    }

    /// Notes that a `catch` runs the script `token`.
    pub(in crate::analyser) fn note_caught_script(&mut self, token: Token) {
        self.note_written_script(token, Runner::Catch);
    }

    /// What builds a computed script runs ahead of it, so only a braced one
    /// counts.
    fn note_written_script(&mut self, token: Token, runner: Runner) {
        if token.kind == TokenType::Str {
            self.written_scripts.push(WrittenScript {
                span: token.span,
                runner,
            });
        }
    }

    /// Shows what predicts an error that a test asks for as a hint.
    pub(in crate::analyser) fn demote_expected_failures(&mut self) {
        let holds =
            |outer: Span, inner: Span| outer.start() <= inner.start() && inner.end() <= outer.end();
        let scripts = &self.written_scripts;
        let expected: Vec<Span> = scripts
            .iter()
            .filter(|script| match script.runner {
                Runner::Test => false,
                Runner::TestOfAnError => true,
                Runner::Catch => scripts
                    .iter()
                    .any(|test| test.runner != Runner::Catch && holds(test.span, script.span)),
            })
            .map(|script| script.span)
            .collect();
        for diagnostic in &mut self.result.diagnostics {
            if diagnostic.code.predicts_runtime_error()
                && diagnostic.severity != Severity::Hint
                && expected
                    .iter()
                    .any(|script| holds(*script, diagnostic.span))
            {
                diagnostic.severity = Severity::Hint;
                diagnostic
                    .message
                    .push_str(" (expected: the enclosing test accepts an error from this script)");
            }
        }
    }
}
