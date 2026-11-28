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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/produced_prefix.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;

use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::analyser::types::AnalysisResult;
use tcl_compiler::registry_invocation::source_structure::OriginalRegistrySource;
use tcl_compiler::registry_invocation::source_structure::source_produced_command_prefix_words;

fn builder(source: &str, analysis: &AnalysisResult) -> tcl_source::segment::SegmentedCommand {
    let config = analysis.body_lexer_config.unwrap();
    let image = tcl_lexer::SourceImage::document(source);
    let plan = tcl_lexer::native_script_words_in(
        image,
        tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
        config,
    )
    .unwrap();
    let body = plan
        .commands
        .iter()
        .flat_map(|command| &command.words)
        .find_map(|word| {
            word.executable_parts()
                .all_parts()
                .find_map(|part| match part.part {
                    tcl_lexer::ExecutablePart::Command { body } => Some(body),
                    _ => None,
                })
        })
        .unwrap();
    tcl_source::segment::segment_commands_with_offset_and_config(
        &source[body.as_range()],
        body.start(),
        config,
    )
    .remove(0)
}

#[test]
fn authored_prefix_data_keeps_builder_point_without_a_deferred_parent() {
    crate::install_surfaces();
    // naming.source.original-authored-command-prefix-data
    // docs/design/analysis/name-resolution-proofs/source-original-authored-command-prefix-data.md
    // Software source/data correspondence; no result object or future dispatch.
    use tcl_compiler::registry_invocation::source_structure::source_authored_command_prefix;
    let source = "set cb [list upvar #0 originalName localName]; after idle $cb";
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        config,
    );
    let mut analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name);
    let segment = builder(source, &analysis);
    let prefix = source_authored_command_prefix(source, &analysis, &segment).unwrap();
    let context = analysis.resolved_input.as_ref().unwrap().context_registry();
    assert_eq!(
        prefix.producer().site().offset,
        segment.argv[0].span.start()
    );
    assert_eq!(
        prefix.roles(),
        Some([(2, tcl_registry::ArgRole::VarWrite)].as_slice())
    );
    assert_eq!(prefix.original_argument(2).unwrap().bytes(), b"localName");
    assert_eq!(
        prefix.argument_origin(2),
        Some(tcl_compiler::registry_invocation::InvocationWordOrigin::Written(4))
    );
    assert!(prefix.obligations().contains(
        &tcl_compiler::command_binding::SourceCommandTransitionObligation::AuthoredCommandPrefixApplicability
    ));
    assert!(!prefix.obligations().contains(
        &tcl_compiler::command_binding::SourceCommandTransitionObligation::ProducedCommandPrefixApplicability
    ));
    assert!(source_produced_command_prefix_words(source, &analysis, &segment).is_none());
    assert_eq!(
        prefix.with_source_schema(&context, |schema| schema.semantics.lowering_hook),
        Some(Some(tcl_registry::hooks::LoweringHookId::Upvar))
    );
    let foreign = tcl_registry::model::ingress::context_for_profile(profile);
    assert!(prefix.with_source_schema(&foreign, |_| ()).is_none());
    let mut changed = segment.clone();
    changed.texts[1] = "set".to_owned();
    assert!(source_authored_command_prefix(source, &analysis, &changed).is_none());
    analysis.resolved_input = None;
    assert!(source_authored_command_prefix(source, &analysis, &segment).is_none());
}

#[test]
fn authored_prefix_keeps_alias_origins_and_known_target_barriers() {
    crate::install_surfaces();
    // naming.source.original-authored-command-prefix-data
    // docs/design/analysis/name-resolution-proofs/source-original-authored-command-prefix-data.md
    use tcl_compiler::registry_invocation::source_structure::source_authored_command_prefix;
    let source =
        "interp alias {} sourceList {} list upvar #0 originalName; set cb [sourceList localName]";
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        config,
    );
    let analysis = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, profile.name);
    let segment = builder(source, &analysis);
    let prefix = source_authored_command_prefix(source, &analysis, &segment).unwrap();
    assert_eq!(
        prefix.original_head().original_word().unwrap().bytes(),
        b"upvar"
    );
    assert!(
        prefix
            .original_head()
            .original_word()
            .unwrap()
            .span()
            .start()
            < segment.span.start()
    );
    assert_eq!(
        prefix.argument_origin(0),
        Some(tcl_compiler::registry_invocation::InvocationWordOrigin::BindingPrefix(1))
    );
    assert_eq!(
        prefix.argument_origin(2),
        Some(tcl_compiler::registry_invocation::InvocationWordOrigin::Written(1))
    );
    assert_eq!(prefix.original_argument(2).unwrap().bytes(), b"localName");
    assert_ne!(prefix.producer().lineage(), []);
    for source in [
        "proc list args {}; set cb [list upvar #0 originalName localName]",
        "proc upvar args {}; set cb [list upvar #0 originalName localName]",
        "rename upvar {}; set cb [list upvar #0 originalName localName]",
        "set cb [list $unknown #0 originalName localName]",
    ] {
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, profile.name);
        assert!(
            source_authored_command_prefix(source, &analysis, &builder(source, &analysis))
                .is_none(),
            "{source}"
        );
    }
}

#[test]
fn original_produced_prefix_keeps_logical_context_capture_and_terminal_refusals() {
    crate::install_surfaces();
    // naming.source.original-produced-command-prefix
    // docs/design/analysis/name-resolution-proofs/original-produced-command-prefix.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        context.clone(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let source = "interp alias {} thunk {} apply {{x} {puts $x}}; after idle [list thunk 5]";
    let analysis = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, profile.name);
    let segment = builder(source, &analysis);
    let words = source_produced_command_prefix_words(source, &analysis, &segment)
        .expect("selected original alias prefix");
    let OriginalRegistrySource::ProducedPrefix(prefix) = words.source() else {
        panic!("missing producer");
    };
    assert_eq!(prefix.parent().logical_source_input(), Some(&input));
    assert_ne!(prefix.lineage(), []);
    assert!(
        words.operands()[0].is_none(),
        "captured lambda cannot borrow the later list source anchor"
    );
    assert!(matches!(
        words.origins()[1],
        tcl_compiler::registry_invocation::InvocationWordOrigin::BindingPrefix(_)
    ));
    for source in [
        "set data [list apply {{x} {puts $x}} 5]",
        "apply [list upvar {puts ignored}]",
        "apply [list apply {{x} {puts $x}} 5]",
        "after idle [list $head {{x} {puts $x}} 5]",
        "after idle [list apply {{x} {puts $x}} 5; list noop]",
        "proc list args {}; after idle [list apply {{x} {puts $x}} 5]",
        "proc apply args {}; after idle [list apply {{x} {puts $x}} 5]",
    ] {
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, profile.name);
        assert!(
            source_produced_command_prefix_words(source, &analysis, &builder(source, &analysis))
                .is_none(),
            "{source}"
        );
    }
    let old_context =
        tcl_registry::model::ingress::resolve_environment("tcl8.4").default_context_registry();
    let old_input = ResolvedAnalysisInput::new(profile, profile, old_context, input.lexer_config());
    let modern = "after idle [list apply {{x} {puts $x}} 5]";
    let old = Analyser::new()
        .with_resolved_input(old_input)
        .analyse(modern, profile.name);
    assert!(source_produced_command_prefix_words(modern, &old, &builder(modern, &old)).is_none());
    let mut foreign = analysis.clone();
    foreign.resolved_input = Some(ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::new(context.with_command_store(context.commands().snapshot().shared_registry())),
        input.lexer_config(),
    ));
    assert!(source_produced_command_prefix_words(source, &foreign, &segment).is_none());
    let config = tcl_lexer::LexerConfig {
        expand_syntax: true,
        ..input.lexer_config()
    };
    let expanded_input = ResolvedAnalysisInput::new(profile, profile, context, config);
    let source = "after idle [list {*}$head {{x} {puts $x}} 5]";
    let expanded = Analyser::new()
        .with_resolved_input(expanded_input)
        .analyse(source, profile.name);
    assert!(
        source_produced_command_prefix_words(source, &expanded, &builder(source, &expanded))
            .is_none()
    );
}

#[test]
fn logical_produced_prefix_retains_consensus_roles_without_an_entered_frame() {
    crate::install_surfaces();
    // naming.source.original-produced-command-prefix
    // docs/design/analysis/name-resolution-proofs/original-produced-command-prefix.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let source = "uplevel #0 [list upvar #0 originalName localName]";
    let analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name);
    let segment = builder(source, &analysis);
    let words = source_produced_command_prefix_words(source, &analysis, &segment).unwrap();
    let OriginalRegistrySource::ProducedPrefix(prefix) = words.source() else {
        panic!("missing own list-built prefix");
    };
    assert_eq!(
        prefix.parent().logical_source_input(),
        analysis.resolved_input.as_ref()
    );
    assert_eq!(
        words.operands()[2]
            .as_ref()
            .unwrap()
            .word()
            .unwrap()
            .bytes(),
        b"localName"
    );
    assert!(!words.operands_preserve_source_lookup());
    let context = analysis.resolved_input.as_ref().unwrap().context_registry();
    assert!(!prefix.matches_source_context(
        &tcl_lexer::SourceImage::native(source.as_bytes()),
        analysis.body_lexer_config.unwrap(),
        &context,
    ));
}
