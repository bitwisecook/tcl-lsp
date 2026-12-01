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

//! Moved from `tcl-compiler/src/registry_invocation/source_remote_first_operand.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::registry_invocation::source_structure::OriginalRegistrySource; // p07-parent-use
// p07-parent-use
use tcl_compiler::analyser::types::AnalysisResult; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::registry_invocation::*;

fn analyse(source: &str) -> AnalysisResult {
    tcl_compiler::analyser::Analyser::new().analyse(source, "f5-irules")
}

#[test]
fn vendor_source_effect_summary_keeps_native_dialect_unavailable() {
    crate::install_surfaces();
    let source = "when HTTP_REQUEST {set h [ILX::init p e]; ILX::call $h m; ILX::notify $h n}";
    let analysis = analyse(source);
    let words = tcl_compiler::registry_invocation::source_structure::source_registry_words_at(
        source, &analysis, 19,
    )
    .expect("actual original source setter");
    assert!(matches!(words.source(), OriginalRegistrySource::Vendor(_)));
    assert!(
        words.dialect().is_none(),
        "source profile is not a Native word dialect"
    );
    let calls = source_remote_first_operand_associations(source, &analysis).unwrap();
    assert_eq!(calls.len(), 1, "the later opaque notify is never rescued");
    assert!(calls[0].matches_source_analysis(source, &analysis));
    let mut changed_config = analysis.clone();
    let mut config = analysis.body_lexer_config.unwrap();
    config.irules_brace_separator = !config.irules_brace_separator;
    changed_config.body_lexer_config = Some(config);
    assert!(!calls[0].matches_source_analysis(source, &changed_config));
    assert!(source_remote_first_operand_associations(source, &changed_config).is_none());
    let foreign = analyse(source);
    assert!(!calls[0].matches_source_analysis(source, &foreign));
    let stale = source.replace(" p e", " q e");
    assert!(!calls[0].matches_source_analysis(&stale, &analysis));
    assert!(source_remote_first_operand_associations(&stale, &analysis).is_none());
    let plain = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    assert!(!calls[0].matches_source_analysis(source, &plain));
    assert!(source_remote_first_operand_associations(source, &plain).is_none());
    let mut mixed = analysis.clone();
    mixed.resolved_input = plain.resolved_input.clone();
    assert!(!calls[0].matches_source_analysis(source, &mixed));
    assert!(source_remote_first_operand_associations(source, &mixed).is_none());
}

#[test]
fn first_remote_operand_retains_exact_source_owners_and_stops_at_the_call() {
    crate::install_surfaces();
    let source = "when HTTP_REQUEST {set h [ILX::init p e]; ILX::call $h m; ILX::notify ${h} n}";
    let analysis = analyse(source);
    let calls = source_remote_first_operand_associations(source, &analysis).unwrap();
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert!(call.matches_source_analysis(source, &analysis));
    assert!(!call.matches_source_analysis(source, &analyse(source)));
    let binding = call.handle_binding();
    assert_eq!(
        binding.source_analysis_input(),
        analysis.resolved_input.as_ref().unwrap()
    );
    assert_eq!(
        binding.constructor().arguments()[0].literal_bytes(),
        Some(b"p".as_slice())
    );
    assert_eq!(
        binding.constructor().arguments()[1].literal_bytes(),
        Some(b"e".as_slice())
    );
    assert_eq!(binding.variable().home(), Some(binding.source_body()));
    assert_eq!(
        binding.original_operand().try_text().unwrap(),
        "[ILX::init p e]"
    );
    assert!(
        binding
            .source_body()
            .contains_cursor(call.handle_operand().span().start())
    );
    assert!(
        call.obligations()
            .contains(&RemoteResultSourceObligation::ConstructorEffectsUnavailable)
    );
    assert!(
        call.obligations()
            .contains(&RemoteResultSourceObligation::VariableCellAndObserversUnavailable)
    );
    assert!(call.invocation().original_argument_word(0).is_some());
    let mut unavailable = analysis.clone();
    unavailable.resolved_input = None;
    assert!(!call.matches_source_analysis(source, &unavailable));
    assert!(source_remote_first_operand_associations(source, &unavailable).is_none());
    assert!(
        source_remote_first_operand_associations(&source.replace(" p e", " q e"), &analysis)
            .is_none()
    );
}

#[test]
fn first_remote_operand_in_setter_rhs_precedes_outer_store_and_later_opaque_call() {
    crate::install_surfaces();
    for first in [
        "ILX::call $h m",
        "set reply [ILX::call $h m]",
        "ILX::call $h m [HTTP::uri]",
        "set reply [ILX::call $h m [HTTP::uri]]",
    ] {
        let source =
            format!("when HTTP_REQUEST {{set h [ILX::init p e]; {first}; ILX::notify $h later}}");
        let analysis = analyse(&source);
        let calls = source_remote_first_operand_associations(&source, &analysis).unwrap();
        assert_eq!(calls.len(), 1, "{first}");
        let first_offset = u32::try_from(source.find("ILX::call").unwrap()).unwrap();
        let current =
            tcl_compiler::registry_invocation::source_structure::source_registry_words_at(
                &source,
                &analysis,
                first_offset,
            )
            .unwrap();
        assert_eq!(calls[0].invocation(), &current);
        assert!(calls[0].matches_source_analysis(&source, &analysis));
        assert!(
            calls[0].handle_operand().span().start()
                < u32::try_from(source.find("ILX::notify").unwrap()).unwrap()
        );
        assert_eq!(calls[0].obligations().len(), 5);
    }
    for middle in [
        "unknown_command; set reply [ILX::call $h m]",
        "set reply prefix[ILX::call $h m]",
        "set reply [unknown_command; ILX::call $h m]",
        "set $receiver [ILX::call $h m]",
        "set reply {*}[ILX::call $h m]",
    ] {
        let source = format!("when HTTP_REQUEST {{set h [ILX::init p e]; {middle}}}");
        let analysis = analyse(&source);
        assert!(
            source_remote_first_operand_associations(&source, &analysis)
                .unwrap()
                .is_empty(),
            "{middle}"
        );
    }
}

#[test]
fn first_remote_operand_preserves_supported_true_same_frame_source_body() {
    crate::install_surfaces();
    for source in [
        "when HTTP_REQUEST {set h [ILX::init p e]; if {1} {ILX::call $h m}}",
        "when HTTP_REQUEST {if {1} {set h [ILX::init p e]; ILX::notify $h m}}",
        "proc invoke {} {set h [ILX::init p e]; ILX::call $h m}",
    ] {
        let analysis = analyse(source);
        let calls = source_remote_first_operand_associations(source, &analysis).unwrap();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].matches_source_analysis(source, &analysis));
    }
}

#[test]
fn first_remote_operand_withdraws_opaque_observer_write_and_foreign_body_paths() {
    crate::install_surfaces();
    for middle in [
        "ILX::call $h earlier;",
        "ILX::notify $h earlier;",
        "unknown_command;",
        "return;",
        "break;",
        "continue;",
        "set h other;",
        "unset h;",
        "incr h;",
        "set $which other;",
        "trace add variable h read hook;",
        "upvar 0 other h;",
        "if {$condition} {set h other};",
        "set other [unknown_command];",
        "rename ILX::call other;",
        "string length $trigger;",
    ] {
        let source =
            format!("when HTTP_REQUEST {{set h [ILX::init p e]; {middle} ILX::call $h m}}");
        let calls = source_remote_first_operand_associations(&source, &analyse(&source)).unwrap();
        if middle.starts_with("ILX::") {
            assert_eq!(calls.len(), 1);
            assert!(
                calls[0].handle_operand().span().start()
                    < u32::try_from(source.rfind("ILX::call $h m").unwrap()).unwrap()
            );
        } else {
            assert!(calls.is_empty(), "{middle}");
        }
    }
    for source in [
        "when HTTP_REQUEST {unknown_command; set h [ILX::init p e]; ILX::call $h m}",
        "when HTTP_REQUEST {trace add variable h write hook; set h [ILX::init p e]; ILX::call $h m}",
        "when RULE_INIT {set h [ILX::init p e]}; when HTTP_REQUEST {ILX::call $h m}",
        "set h [ILX::init p e]; when HTTP_REQUEST {ILX::call $h m}",
        "when HTTP_REQUEST {set h prefix[ILX::init p e]; ILX::call $h m}",
        "when HTTP_REQUEST {set h [ILX::init p e; unknown_command]; ILX::call $h m}",
        "when HTTP_REQUEST {set h [ILX::init {*}$labels]; ILX::call $h m}",
        "when HTTP_REQUEST {set h [ILX::init $plugin e]; ILX::call $h m}",
        "when HTTP_REQUEST {set h [ILX::init p e]; ILX::call $a(h) m}",
        "when HTTP_REQUEST {set a(h) [ILX::init p e]; ILX::call $a(h) m}",
        "when HTTP_REQUEST {set h [ILX::init p e]; ILX::call prefix$h m}",
    ] {
        assert!(
            source_remote_first_operand_associations(source, &analyse(source))
                .unwrap()
                .is_empty(),
            "{source}"
        );
    }
}
