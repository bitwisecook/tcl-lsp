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

use tcl_registry::InvocationArguments;
use tcl_registry::variable_output::*;
use tcl_registry::{InvocationWord, InvocationWords};

fn outputs(
    environment: &str,
    command: &str,
    values: &[InvocationWord<'_>],
) -> Option<Vec<(usize, VariableOutputCommitment)>> {
    let dialect = tcl_native_model::InvocationDialect::of_profile(
        tcl_registry::model::ingress::resolve_environment(environment).unit_profile(),
    );
    let registry = tcl_registry::CommandRegistry::build_default();
    let arguments = InvocationArguments::structured(values).with_dialect(dialect);
    let facts = registry
        .resolve_structured_invocation(
            InvocationWords::from_arguments(InvocationWord::Literal(command), arguments),
            None,
        )
        .resolved()?
        .facts();
    facts.successful_variable_output_commitments(arguments)
}

#[test]
fn literal_capture_groups_preserve_selected_successful_output_stores() {
    super::install_surfaces();
    use InvocationWord::Literal as L;
    use VariableOutputCommitment::{Unchanged, Written};
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        assert_eq!(
            outputs(
                environment,
                "regexp",
                &[L("-nocase"), L("(x)"), L("X"), L("->"), L("v"), L("extra")]
            ),
            Some(vec![(3, Written), (4, Written), (5, Written)]),
            "{environment}"
        );
        assert_eq!(
            outputs(environment, "regexp", &[L("(x)"), L("Y"), L("->"), L("v")]),
            Some(vec![(2, Unchanged), (3, Unchanged)])
        );
        assert_eq!(
            outputs(environment, "regexp", &[L("x"), L("x\0tail"), L("v")]),
            None
        );
        for pattern in ["(x)?", "(x|y)", "[a-z]", "(x", "x\0tail"] {
            assert_eq!(
                outputs(environment, "regexp", &[L(pattern), L("X"), L("v")]),
                None
            );
        }
    }
}

#[test]
fn tcl_word_run_outputs_follow_the_known_match() {
    super::install_surfaces();
    use InvocationWord::Literal as L;
    use VariableOutputCommitment::{Unchanged, Written};
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for (subject, commitment) in [("word", Written), ("---", Unchanged)] {
            assert_eq!(
                outputs(
                    environment,
                    "regexp",
                    &[L(r"(\w+)"), L(subject), L("->"), L("m")]
                ),
                Some(vec![(2, commitment), (3, commitment)]),
            );
        }
    }
    assert_eq!(
        outputs("jim", "regexp", &[L(r"(\w+)"), L("word"), L("m")]),
        None
    );
}

#[test]
fn native_literal_matching_refines_only_proved_successful_stores() {
    super::install_surfaces();
    use InvocationWord::{Dynamic, Expanded, Literal as L};
    use VariableOutputCommitment::{Unchanged, Written};
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        assert_eq!(
            outputs(environment, "scan", &[L("42"), L("%d"), L("n")]),
            Some(vec![(2, Written)])
        );
        assert_eq!(
            outputs(environment, "scan", &[L("20"), L("%s"), L("n")]),
            Some(vec![(2, Written)])
        );
        assert_eq!(
            outputs(environment, "scan", &[Dynamic, L("%d"), L("n")]),
            None
        );
        assert_eq!(
            outputs(environment, "scan", &[L("42"), L("%5d"), L("n")]),
            None
        );
        assert_eq!(
            outputs(environment, "scan", &[L("42"), L("%d %d"), L("n"), L("m")]),
            None
        );
        assert_eq!(
            outputs(
                environment,
                "regexp",
                &[L("-nocase"), L("x"), L("X"), L("v")]
            ),
            Some(vec![(3, Written)])
        );
        assert_eq!(
            outputs(environment, "regexp", &[L("x"), L("y"), L("v")]),
            Some(vec![(2, Unchanged)])
        );
        assert_eq!(
            outputs(environment, "regexp", &[L("[a-z]"), L("x"), L("v")]),
            None
        );
        assert_eq!(
            outputs(environment, "regexp", &[Dynamic, L("x"), L("v")]),
            None
        );
        assert_eq!(
            outputs(environment, "regexp", &[Expanded, L("x"), L("v")]),
            None
        );
    }
}
