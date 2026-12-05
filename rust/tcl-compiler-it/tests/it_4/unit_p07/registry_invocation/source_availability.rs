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

//! Moved from `tcl-compiler/src/registry_invocation/source_availability.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::types::AnalysisResult; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_lexer::SourceImage; // p07-parent-use
// p07-parent-use
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::registry_invocation::*;
use tcl_model::input::ResolvedAnalysisInput;

fn last_receipt(
    source: &str,
    analysis: &AnalysisResult,
) -> Option<OriginalSourceCommandAvailability> {
    let config = analysis.resolved_input.as_ref()?.lexer_config();
    let segment =
        tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config).pop()?;
    let mut tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        &segment,
    );
    analysis
        .retained_command_realm()?
        .stamp_original_tokens(&mut tokens);
    original_source_command_availability(source, analysis, &tokens)
}

#[test]
fn unavailable_command_source_owns_native_words_context_and_shadow_barriers() {
    crate::install_surfaces();
    // naming.diagnostic.original-command-source-unavailability
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-command-source-unavailability.md
    let source = "::dict get {a 1} a";
    let mut analysis = tcl_irules::analyser().analyse(source, "tcl8.4");
    let receipt = last_receipt(source, &analysis).unwrap();
    assert_eq!(receipt.domain(), CommandSourceAvailabilityDomain::Native);
    assert_eq!(receipt.descriptor().command(), "dict");
    assert!(receipt.native_lookup().is_some());
    assert_eq!(receipt.original_head().try_text().unwrap(), "::dict");
    assert!(receipt.matches_analysis(&analysis));
    analysis.command_invocations.clear();
    analysis.all_procs.clear();
    analysis.diagnostics.clear();
    assert!(receipt.matches_analysis(&analysis));
    assert!(last_receipt(source, &analysis).is_some());
    assert!(
        !receipt.matches_source_input(&SourceImage::native(source.as_bytes()), receipt.input())
    );
    assert!(!receipt.matches_source_input(
        &SourceImage::document("::dict get {a 2} a"),
        receipt.input()
    ));
    let mut config = receipt.input().lexer_config();
    config.strict_quoting = !config.strict_quoting;
    let foreign = ResolvedAnalysisInput::new(
        receipt.input().analyser_profile(),
        receipt.input().unit_profile(),
        receipt.input().context_registry(),
        config,
    );
    assert!(!receipt.matches_source_input(receipt.original_head().image(), &foreign));
    let profile = tcl_dialect::DialectProfile::find("tcl8.4").unwrap();
    let foreign = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        receipt.input().lexer_config(),
    );
    assert!(!receipt.matches_source_input(receipt.original_head().image(), &foreign));
    for source in ["dict get {a 1} a", "::dict get {a 1} a"] {
        assert!(last_receipt(source, &tcl_irules::analyser().analyse(source, "tcl8.6")).is_none());
    }
    for source in [
        "proc dict {args} {}; dict get {a 1} a",
        "rename set dict; dict x",
        "set cmd dict; $cmd get {a 1} a",
    ] {
        assert!(
            last_receipt(source, &tcl_irules::analyser().analyse(source, "tcl8.4")).is_none(),
            "{source}"
        );
    }
}

#[test]
fn unavailable_hosted_literal_retains_source_policy_and_separate_loader_metadata() {
    crate::install_surfaces();
    // naming.diagnostic.original-command-source-unavailability
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-command-source-unavailability.md
    let source = "rename a b";
    let analysis = tcl_irules::analyser().analyse(source, "f5-irules");
    let receipt = last_receipt(source, &analysis).unwrap();
    assert_eq!(receipt.domain(), CommandSourceAvailabilityDomain::Hosted);
    assert!(receipt.native_lookup().is_none());
    assert!(receipt.hosted_input().is_some());
    assert_eq!(
        receipt.descriptor().kind(),
        tcl_registry::model::CommandSourceUnavailabilityKind::RuleLoaderRefused
    );
    assert!(receipt.matches_analysis(&analysis));
    assert!(last_receipt(source, &tcl_irules::analyser().analyse(source, "f5-iapps")).is_none());
    let nested = "when RULE_INIT {rename a b}";
    let analysis = tcl_irules::analyser().analyse(nested, "f5-irules");
    let diagnostic = analysis
        .diagnostics
        .iter()
        .find(|d| d.code == tcl_core_types::DiagCode::Irule2004)
        .unwrap();
    let receipt = diagnostic.command_availability().unwrap();
    assert_eq!(receipt.original_head().try_text().unwrap(), "rename");
    assert_eq!(receipt.domain(), CommandSourceAvailabilityDomain::Hosted);
    assert!(receipt.matches_analysis(&analysis));
}

#[test]
fn unavailable_logical_source_requires_its_complete_positive_domain() {
    crate::install_surfaces();
    // naming.diagnostic.original-command-source-unavailability
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-command-source-unavailability.md
    let profile = tcl_dialect::DialectProfile::projected_from_point(
        "logical-unavailability-advice",
        &[],
        "Logical source availability",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
    )
    .intern();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl8.4").default_context_registry(),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    let source = "dict get {a 1} a";
    let analysis = tcl_irules::analyser()
        .with_resolved_input(input.clone())
        .analyse(source, profile.name);
    let receipt = last_receipt(source, &analysis).unwrap();
    assert_eq!(receipt.domain(), CommandSourceAvailabilityDomain::Logical);
    assert!(receipt.native_lookup().is_none());
    assert!(receipt.hosted_input().is_none());
    assert_eq!(receipt.input(), &input);
    assert!(receipt.matches_analysis(&analysis));
    let config = input.lexer_config();
    let segment = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
        .pop()
        .unwrap();
    let realm = analysis.retained_command_realm().unwrap();
    let mut tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        &segment,
    );
    realm.stamp_original_tokens(&mut tokens);
    let binding = tokens.source_binding().unwrap();
    assert_ne!(&realm.invocation_at_source("", 0), binding);
    assert!(original_source_command_availability(source, &analysis, &tokens).is_some());
    let foreign = tcl_irules::analyser()
        .with_resolved_input(input.clone())
        .analyse(source, profile.name);
    assert!(original_source_command_availability(source, &foreign, &tokens).is_none());
    assert!(!receipt.matches_analysis(&foreign));
    tokens.facts.source_binding = Some(realm.invocation_at_source("", 0));
    assert!(original_source_command_availability(source, &analysis, &tokens).is_none());
    let unknown = tcl_irules::analyser().analyse(source, "unknown-unavailability-domain");
    assert!(last_receipt(source, &unknown).is_none());
}
