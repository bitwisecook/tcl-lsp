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

//! Moved from `tcl-compiler/src/registry_invocation/source_structure/package_target_survey.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_registry::CommandRegistry; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_binding::registry_invocation::source_structure::*;
fn capture(
    source: &str,
) -> (
    OriginalPackageIndexSourceSurvey,
    tcl_lexer::NativeScriptCommandWords,
) {
    let config =
        tcl_lexer::LexerConfig::for_profile(Some(tcl_dialect::DialectProfile::plain_tcl()));
    let survey = tcl_diagnostics::analyser::registry_context::capture_package_index_survey(
        source,
        CommandRegistry::build_default().facts(),
        config,
    );
    let plan = tcl_lexer::native_script_words_in(
        survey.source_image().clone(),
        tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
        config,
    )
    .unwrap();
    let command = plan.commands.last().unwrap().clone();
    (survey, command)
}

/// tclsh 8.4.20 to 9.1.0: `if 1 {set ::ran 1} else`, `… elseif` and
/// `… elseif 0` raise `wrong # args` before any clause runs, so `::ran`
/// stays unset; `… else {}` runs the first body. A malformed chain
/// therefore enters no body, while the complete chain does.
#[test]
fn malformed_first_match_chains_enter_no_body() {
    crate::install_surfaces();
    for (source, entered) in [
        ("if 1 {return} else", false),
        ("if 1 {return} elseif", false),
        ("if 1 {return} elseif 0", false),
        ("if 1 {return} else {}", true),
    ] {
        let (survey, command) = capture(source);
        assert_eq!(
            survey.retained_body(&command, 1).is_some(),
            entered,
            "{source}"
        );
    }
}

#[test]
fn retained_body_refuses_inert_dynamic_and_foreign_vectors() {
    crate::install_surfaces();
    for source in ["set x {return}", "if 1 $body"] {
        let (survey, command) = capture(source);
        assert!(survey.retained_body(&command, 1).is_none());
    }
    let (survey, _) = capture("if 1 {return}");
    let (_, foreign) = capture("if 1 {break}");
    assert!(survey.retained_body(&foreign, 1).is_none());
}
