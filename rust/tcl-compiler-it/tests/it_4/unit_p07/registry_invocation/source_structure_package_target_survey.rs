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

use tcl_binding::registry_invocation::source_structure::OriginalRegistrySource;
use tcl_registry::CommandRegistry; // p07-parent-use // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_binding::registry_invocation::source_structure::*;
fn guard(source: &str) -> Option<OriginalPackageIndexTargetGuard> {
    let registry = CommandRegistry::build_default();
    let config =
        tcl_lexer::LexerConfig::for_profile(Some(tcl_dialect::DialectProfile::plain_tcl()));
    let survey = tcl_diagnostics::analyser::registry_context::capture_package_index_survey(
        source,
        registry.facts(),
        config,
    );
    let plan = tcl_lexer::native_script_words_in(
        survey.source_image().clone(),
        tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
        config,
    )
    .unwrap();
    survey.target_guard(plan.commands.last().unwrap(), 0)
}

#[test]
fn logical_target_guard_uses_actual_queries_without_native_string_protocol() {
    crate::install_surfaces();
    let receipt = guard("if {![package vsatisfies [package provide Tcl] 8.5 9]} {return}").unwrap();
    assert!(receipt.negated());
    assert_eq!(receipt.requirements(), &["8.5".to_owned(), "9".to_owned()]);
    assert!(receipt.subject_is_interpreter_release_in(tcl_dialect::TclVersion::V8_6));
    assert_eq!(
        receipt.argv_accepted_in(tcl_dialect::TclVersion::V8_4),
        Some(false)
    );
    assert_eq!(
        receipt.argv_accepted_in(tcl_dialect::TclVersion::V8_5),
        Some(true)
    );
    assert_eq!(
        receipt.argv_accepted_in(tcl_dialect::TclVersion::V9_1),
        Some(true)
    );
    let lower = guard("if {[package vsatisfies [package provide tcl] 9.0-]} {return}").unwrap();
    assert_eq!(
        lower.argv_accepted_in(tcl_dialect::TclVersion::V8_4),
        Some(true)
    );
    assert!(!lower.subject_is_interpreter_release_in(tcl_dialect::TclVersion::V8_6));
    assert!(lower.subject_is_interpreter_release_in(tcl_dialect::TclVersion::V9_0));
}

#[test]
fn target_model_retires_on_prior_source_and_package_history() {
    crate::install_surfaces();
    for prefix in [
        "package provide Tcl 7.0;",
        "package forget Tcl;",
        "package ifneeded Tcl 1.0 {source replacement.tcl};",
        "package unknown handler;",
        "mystery;",
        "source other.tcl;",
        "rename package oldPackage;",
        "proc package args {return 1};",
    ] {
        let source =
            format!("{prefix} if {{[package vsatisfies [package provide Tcl] 8.5]}} {{return}}");
        assert!(guard(&source).is_none(), "{source}");
    }
}

#[test]
fn source_query_algebra_refuses_other_subjects_loads_and_extra_expression_work() {
    crate::install_surfaces();
    for source in [
        "if {[package vsatisfies [package provide TclOO] 1.0]} {return}",
        "if {[package vsatisfies [package require Tcl] 8.5]} {return}",
        "if {[package vsatisfies [package provide Tcl] 8.5] && [mystery]} {return}",
        "if {[package vsatisfies [package provide Tcl] 8.5] trailing} {return}",
        "if {[package vsatisfies [package provide Tcl] $requirement]} {return}",
    ] {
        assert!(guard(source).is_none(), "{source}");
    }
}

#[test]
fn survey_source_advice_does_not_promote_the_general_lookup_flag() {
    crate::install_surfaces();
    let source = "if {1} {return}";
    let registry = CommandRegistry::build_default();
    let config = tcl_lexer::LexerConfig::default();
    let survey = tcl_diagnostics::analyser::registry_context::capture_package_index_survey(
        source,
        registry.facts(),
        config,
    );
    let segments = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
    let words = survey.words(&segments[0]).unwrap();
    assert!(matches!(
        words.source(),
        OriginalRegistrySource::SourceTransitions(_)
    ));
    assert!(!words.operands_preserve_source_lookup());
    assert_eq!(survey.editing_input().lexer_config(), config);
    assert!(
        tcl_native_model::InvocationDialect::of_profile(survey.editing_input().unit_profile())
            .native_source_string_protocol()
            .is_none()
    );
}
