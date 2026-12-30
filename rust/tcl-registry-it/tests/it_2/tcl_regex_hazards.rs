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

//! Registry queries over installed Tcl surfaces.

use tcl_registry::InvocationWord::{Dynamic, Expanded, KnownBytes, Literal};
use tcl_registry::{InvocationArguments, InvocationWord, registry::CommandRegistry};

fn possible(environment: &str, name: &str, words: &[InvocationWord<'_>]) -> Option<Vec<usize>> {
    let profile = tcl_registry::model::ingress::resolve_environment(environment).unit_profile();
    CommandRegistry::build_default().possible_pattern_argument_indices_words(
        name,
        InvocationArguments::structured(words)
            .with_dialect(tcl_native_model::InvocationDialect::of_profile(profile)),
    )
}

#[test]
fn unknown_prefix_preserves_possible_patterns_without_guaranteed_roles() {
    super::install_surfaces();
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let words = [Dynamic, Dynamic, Dynamic];
        assert_eq!(
            possible(environment, "regexp", &words),
            Some(if environment == "jim" {
                vec![0, 1]
            } else {
                vec![0, 1, 2]
            })
        );
        let registry = CommandRegistry::build_default();
        let arguments = InvocationArguments::structured(&words).with_dialect(
            tcl_native_model::InvocationDialect::of_profile(
                tcl_registry::model::ingress::resolve_environment(environment).unit_profile(),
            ),
        );
        assert!(
            registry
                .arg_role_assignments_consensus(
                    "regexp",
                    arguments,
                    &[],
                    &[tcl_registry::ArgRole::Pattern]
                )
                .is_none()
        );
        assert_eq!(possible(environment, "regsub", &words), Some(vec![0]));
    }
}

#[test]
fn invalid_counts_and_missing_option_values_have_no_possible_pattern() {
    super::install_surfaces();
    for environment in ["tcl8.6", "tcl9.0", "jim"] {
        assert_eq!(
            possible(environment, "regexp", &[Literal("-start")]),
            Some(vec![])
        );
        assert_eq!(
            possible(environment, "regsub", &[Dynamic, Dynamic]),
            Some(vec![])
        );
        assert_eq!(
            possible(
                environment,
                "regexp",
                &[Literal("-inline"), Literal("pattern"), Dynamic, Dynamic]
            ),
            Some(vec![])
        );
        assert_eq!(
            possible(
                environment,
                "regsub",
                &[Literal("-start"), Dynamic, Dynamic, Dynamic]
            ),
            Some(vec![])
        );
        assert!(possible(environment, "regexp", &[Expanded, Dynamic]).is_none());
    }
}

/// iRules words arrive as bytes: `regexp -- $pattern $text` has one pattern.
#[test]
fn an_end_of_options_word_given_as_bytes_leaves_one_pattern() {
    super::install_surfaces();
    for marker in [Literal("--"), KnownBytes(b"--")] {
        assert_eq!(
            possible("f5-irules", "regexp", &[marker, Dynamic, Dynamic]),
            Some(vec![1])
        );
    }
    assert_eq!(
        possible("f5-irules", "regexp", &[KnownBytes(b"a+"), Dynamic]),
        Some(vec![0])
    );
}
