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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/native_baseline.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::registry_invocation::source_structure::OriginalRegistrySource;
use tcl_compiler::registry_invocation::source_structure::source_registry_words;

fn native_analysis(
    source: &str,
) -> crate::unit_support::native_entry::RetainedNativeFixture<tcl_compiler::analyser::AnalysisResult>
{
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let (owner, entry) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let analysis = Analyser::new()
        .with_source_analysis_entry(std::sync::Arc::from(
            tcl_compiler::command_binding::SourceAnalysisEntry {
                native_entry: Some(std::sync::Arc::new(entry)),
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(
                ),
                ..Default::default()
            },
        ))
        .analyse(source, profile.name);
    crate::unit_support::native_entry::RetainedNativeFixture::new(analysis, owner)
}

#[test]
fn native_baseline_source_roles_keep_unknown_actual_lookup_independent() {
    crate::install_surfaces();
    // naming.source.native-baseline-conditional-source-roles
    // docs/design/analysis/name-resolution-proofs/native-baseline-conditional-source-roles.md
    let source = "unavailable\ninfo body missing";
    let analysis = native_analysis(source);
    let config = analysis.body_lexer_config.unwrap();
    let segment = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
        .pop()
        .unwrap();
    let realm = analysis.retained_command_realm().unwrap();
    let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        &segment,
    );
    realm.stamp_original_tokens(&mut tokens);
    let before = tokens.source_binding().unwrap().clone();
    assert!(before.execution_is_unknown());
    assert!(before.proved_execution_target().is_none());
    let words = source_registry_words(source, &*analysis, &segment).unwrap();
    assert_eq!(
        words.written_argument_roles(),
        [(1, tcl_registry::ArgRole::CommandName)]
    );
    assert!(!words.operands_preserve_source_lookup());
    let OriginalRegistrySource::SourceTransitions(advice) = words.source() else {
        panic!("actual native inventory supplies its own conditional source receipt");
    };
    assert!(advice.obligations().contains(
        &tcl_compiler::command_binding::SourceCommandTransitionObligation::NativeBaselineSourceApplicability,
    ));
    assert!(advice.obligations().contains(
        &tcl_compiler::command_binding::SourceCommandTransitionObligation::UnknownEarlierMutation,
    ));
    let registry = analysis.resolved_registry().unwrap();
    assert_eq!(
        tcl_compiler::registry_invocation::invocation_argument_role_consensus(
            registry,
            tcl_registry::model::semantic::SemanticContext::for_environment("tcl8.6"),
            &tokens,
        ),
        [] as [(usize, tcl_registry::ArgRole); 0]
    );
    assert_eq!(tokens.source_binding(), Some(&before));
    assert!(source_registry_words(&format!("#{source}"), &*analysis, &segment).is_none());
}

#[test]
fn native_baseline_source_roles_refuse_original_shadows_and_deletions() {
    crate::install_surfaces();
    // naming.source.native-baseline-conditional-source-roles
    // docs/design/analysis/name-resolution-proofs/native-baseline-conditional-source-roles.md
    for source in [
        "proc info args {}; info body missing",
        "rename info {}; info body missing",
        "proc info args {}; unavailable; info body missing",
        "rename info {}; unavailable; info body missing",
    ] {
        let analysis = native_analysis(source);
        let config = analysis.body_lexer_config.unwrap();
        let segment =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
                .pop()
                .unwrap();
        assert!(
            source_registry_words(source, &*analysis, &segment).is_none(),
            "{source}"
        );
    }
}
