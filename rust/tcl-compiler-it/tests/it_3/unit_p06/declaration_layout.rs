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

use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;

fn original_tokens(
    source: &str,
    body: &str,
    offset: usize,
) -> (
    tcl_compiler::command_binding::SourceCommandBindings,
    tcl_compiler::command_binding::ir::CommandTokens,
) {
    original_tokens_in("tcl8.6", source, body, offset)
}

fn original_tokens_in(
    profile: &str,
    source: &str,
    body: &str,
    offset: usize,
) -> (
    tcl_compiler::command_binding::SourceCommandBindings,
    tcl_compiler::command_binding::ir::CommandTokens,
) {
    original_tokens_in_image(
        profile,
        &tcl_lexer::SourceImage::document(source),
        body,
        offset,
    )
}

fn original_tokens_in_image(
    profile: &str,
    image: &tcl_lexer::SourceImage,
    body: &str,
    offset: usize,
) -> (
    tcl_compiler::command_binding::SourceCommandBindings,
    tcl_compiler::command_binding::ir::CommandTokens,
) {
    let dialect = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::of_dialect_name(Some(profile)).unwrap(),
    );
    original_tokens_in_image_with_config(
        profile,
        image,
        body,
        offset,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
    )
}

fn original_tokens_in_image_with_config(
    profile: &str,
    image: &tcl_lexer::SourceImage,
    body: &str,
    offset: usize,
    config: tcl_lexer::LexerConfig,
) -> (
    tcl_compiler::command_binding::SourceCommandBindings,
    tcl_compiler::command_binding::ir::CommandTokens,
) {
    let registry = tcl_registry::model::ingress::static_context_for(profile).commands();
    let dialect = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::of_dialect_name(Some(profile)).unwrap(),
    );
    let bindings =
        tcl_compiler::command_binding::SourceCommandBindings::analyse_image_in_frame_with_options(
            image,
            &tcl_names::variable::VariableExecutionFrame::Global,
            config,
            registry.facts(),
            tcl_compiler::command_binding::SourceAnalysisOptions {
                invocation_dialect: Some(dialect),
                native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(
                ),
                ..tcl_compiler::command_binding::SourceAnalysisOptions::default()
            },
        )
        .unwrap();
    let segment = tcl_source::segment::segment_commands_with_offset_and_config(
        body,
        u32::try_from(offset).unwrap(),
        config,
    )
    .remove(0);
    let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &image.source_map(),
        config,
        &segment,
    );
    bindings.stamp_original_tokens(&mut tokens);
    (bindings, tokens)
}

#[test]
fn original_variable_cursor_at_body_end_keeps_occurrence_membership_half_open() {
    crate::install_surfaces();
    // Implementation contract: naming.variable.original-body-cursor-frame
    // docs/design/analysis/name-resolution-proofs/original-body-cursor-frame.md
    let source = concat!(
        "set shared 1\n",
        "proc first {argument} {set local 1; global shared; upvar #0 shared link; puts $}\n",
        "proc second {argument} {set foreign 1; puts $}\n",
    );
    let mut analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    let image = tcl_lexer::SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    analysis.global_scope.variables.clear();
    analysis.all_procs.clear();
    let first_end = u32::try_from(source.find("puts $").unwrap() + "puts $".len()).unwrap();
    let second_end = u32::try_from(source.rfind("puts $").unwrap() + "puts $".len()).unwrap();
    let frame = |offset| analysis.original_variable_frame_in_source(&image, config, offset);
    let first = frame(first_end).expect("the cursor precedes the first authentic body closer");
    let second = frame(second_end).expect("the cursor precedes the second authentic body closer");
    assert_eq!(frame(first_end - 1), Some(first.clone()));
    assert_eq!(frame(second_end - 1), Some(second.clone()));
    assert_ne!(first, second);
    assert_eq!(frame(first_end + 1), None);
    assert_eq!(frame(second_end + 1), None);
    assert!(
        analysis
            .original_variable_frame_in_source(
                &tcl_lexer::SourceImage::document(&format!("{source} ")),
                config,
                first_end,
            )
            .is_none()
    );
    assert!(
        analysis
            .original_variable_frame_in_source(
                &image,
                tcl_lexer::LexerConfig {
                    expand_syntax: !config.expand_syntax,
                    ..config
                },
                first_end,
            )
            .is_none()
    );
}

#[test]
fn repeated_declarations_keep_original_compilers_separate_from_body_allocations() {
    crate::install_surfaces();
    let body = "expr {$n + 1}";
    let source = "foreach generation {A B} {proc p {n} {expr {$n + 1}}}; p 1; p 2";
    let (_, tokens) = original_tokens(source, body, source.find(body).unwrap());
    let binding = tokens.source_binding().unwrap();
    let original = binding
        .admitted_inline_invocation()
        .expect("unchanged original expression compiler registration");
    assert!(original.target.registry_backed);
    assert!(original.target.implementation_allocation.is_none());
    assert_eq!(
        original.operation,
        tcl_registry::SemanticOperationId::StructuredLowering(
            tcl_registry::hooks::LoweringHookId::Expr,
        )
    );
    assert_eq!(
        binding.native_compilation_admission_selection(),
        tcl_registry::native_compilation::NativeCompilationSelection::Inline {
            operation: original.operation,
            guard: tcl_registry::native_compilation::NativeCompilationGuard::BeforeArguments,
        }
    );
    let mut changed = tokens.clone();
    changed.word_exprs.pop();
}

#[test]
fn replaced_declaration_handler_withdraws_original_layout_advice() {
    crate::install_surfaces();
    let body = "expr {$n + 1}";
    let source = "proc expr args {return CUSTOM}; proc p {n} {expr {$n + 1}}; p 1; p 2";
    let (_, tokens) = original_tokens(source, body, source.find(body).unwrap());
    let binding = tokens.source_binding().unwrap();
    let replacement = binding
        .proved_execution_target()
        .expect("known replacement procedure");
    assert!(!replacement.registry_backed);
    assert!(replacement.matches_authored_implementation(source, 0));
    assert_eq!(
        binding.native_compilation_admission_selection(),
        tcl_registry::native_compilation::NativeCompilationSelection::Generic
    );
}

#[test]
fn declaration_read_occurrences_keep_missing_reads_without_physical_ssa() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Alias exclusion requires complete original body ownership, not an
    // installed alias, entered variable frame or successful read.
    let source = "proc p {} {namespace upvar ::ns a alias; return $missing}";
    let (_, tokens) = original_tokens(source, "return $missing", source.find("return").unwrap());
    assert!(tokens.source_binding().unwrap().execution_is_unknown());
    let mut changed = tokens.clone();
    changed.facts.variable_accesses[0].original_spelling = "$different".to_owned();
    for source in [
        "proc p {missing} {return $missing}",
        "proc p {} {global missing; return $missing}",
        "proc p {} {namespace upvar ::ns a missing; return $missing}",
    ] {
        let (_, _tokens) =
            original_tokens(source, "return $missing", source.find("return").unwrap());
    }
    let replaced = "proc return args {}; proc p {} {return $missing}";
    let (_, _tokens) = original_tokens(
        replaced,
        "return $missing",
        replaced.rfind("return").unwrap(),
    );
}

#[test]
fn conditional_index_layout_keeps_native_compiler_capture_independent() {
    crate::install_surfaces();
    // Native original pair: C8.6 compiles lsetList before the unknown argv
    // substitution; Jim retains its generic script dispatch. Both bodies
    // fail at the unknown child, without entering the outer lset handler.
    // Evidence: .proofs/2286-command-declaration-graph/native-lset-pair.json.
    let source = "proc p {j v} {lset l $j [unknown]}";
    for (profile, normal) in [("jim", false), ("tcl8.6", true)] {
        let (_bindings, tokens) = original_tokens_in(
            profile,
            source,
            "lset l $j [unknown]",
            source.find("lset").unwrap(),
        );
        let registry = tcl_registry::model::ingress::static_context_for(profile).commands();
        assert_eq!(
            tcl_compiler::registry_invocation::normal_representation_invocation(
                registry.facts(),
                None,
                &tokens
            )
            .is_some(),
            normal,
            "{profile}"
        );
    }
    let replaced = "proc lset args {}; proc p {j v} {lset l $j $v}";
    let (_, _tokens) = original_tokens(replaced, "lset l $j $v", replaced.rfind("lset").unwrap());
}

#[test]
fn declaration_layout_keeps_its_original_table_without_a_compiler_visit() {
    crate::install_surfaces();
    let source = "proc p {mode} {switch -- $mode {a {puts A} default {puts D}}}";
    let body = "switch -- $mode {a {puts A} default {puts D}}";
    let (_bindings, tokens) = original_tokens(source, body, source.find("switch").unwrap());
    let binding = tokens.source_binding().unwrap();
    assert!(!binding.execution_is_unknown());
    assert_eq!(
        binding.runtime_reachability(),
        tcl_compiler::command_binding::SourceRuntimeReachability::Reached
    );
    assert_eq!(
        binding
            .proved_execution_target()
            .map(|target| target.command.as_str()),
        Some("::switch")
    );
    let mut changed = tokens.clone();
    changed.synthetic =
        Some(tcl_compiler::command_binding::ir::SyntheticMarker::IterationBindings(None));
    let source = "proc switch args {}; proc p {mode} {switch -- $mode {a {puts A}}}";
    let (_bindings, _tokens) = original_tokens(
        source,
        "switch -- $mode {a {puts A}}",
        source.rfind("switch").unwrap(),
    );
}
