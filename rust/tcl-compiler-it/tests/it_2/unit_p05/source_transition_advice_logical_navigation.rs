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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/logical_navigation.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::command_binding::*;
use tcl_compiler::registry_invocation::source_structure::source_logical_command_candidates_at;

fn query(
    source: &str,
    analysis: &tcl_compiler::analyser::AnalysisResult,
    needle: &str,
) -> Option<OriginalLogicalCommandCandidates> {
    source_logical_command_candidates_at(
        source,
        analysis,
        u32::try_from(source.find(needle)?).ok()?,
    )
}

fn logical_variable_analysis(source: &str) -> tcl_compiler::analyser::AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

#[test]
fn logical_variable_occurrences_keep_alias_and_local_frame_boundaries() {
    crate::install_surfaces();
    let source = "proc p {} {global shared; $dispatch $shared}; proc q {} {$dispatch $shared}";
    let analysis = logical_variable_analysis(source);
    let offsets: Vec<_> = source
        .match_indices("$shared")
        .map(|(offset, _)| u32::try_from(offset + 1).unwrap())
        .collect();
    let linked = analysis
        .original_variable_symbol_at_offset(offsets[0])
        .unwrap();
    let local = analysis
        .original_variable_symbol_at_offset(offsets[1])
        .unwrap();
    assert_eq!(
        linked.original_local_alias().unwrap().1.as_bytes(),
        b"shared"
    );
    assert!(linked.symbol().is_namespace());
    assert!(local.original_local_alias().is_none());
    assert!(!local.symbol().is_namespace());
    assert_ne!(linked.symbol(), local.symbol());
    for source in [
        "proc p {value value} {$dispatch $value}",
        "namespace eval $unknown {$dispatch $value}",
        "oo::class create C {method m {} {$dispatch $value}}",
        "set inert {$dispatch $value}",
    ] {
        let analysis = logical_variable_analysis(source);
        let offset = u32::try_from(source.rfind("$value").unwrap() + 1).unwrap();
        assert!(
            analysis
                .original_variable_symbol_at_offset(offset)
                .is_none(),
            "{source}"
        );
    }
    for source in [
        "proc p {} {global shared; namespace upvar ::other $unknown shared; $dispatch $shared}",
        "proc p {} {global shared; upvar 0 $unknown shared; $dispatch $shared}",
    ] {
        let analysis = logical_variable_analysis(source);
        let image = tcl_lexer::SourceImage::document(source);
        assert!(
            !analysis.original_variable_alias_source_is_complete(
                &image,
                analysis.body_lexer_config.unwrap(),
            ),
            "unrepresented dynamic alias target in {source}",
        );
        if let Some(read) = analysis.original_variable_symbol_at_offset(
            u32::try_from(source.rfind("$shared").unwrap() + 1).unwrap(),
        ) {
            assert!(!analysis.original_variable_rename_is_complete(read.symbol()));
        }
    }
}

#[test]
fn logical_occurrence_inventory_keeps_original_scopes_and_partial_coverage() {
    use tcl_compiler::registry_invocation::source_structure::source_logical_command_candidates;
    crate::install_surfaces();
    let source = "proc caller {} {namespace eval A {helper}; namespace eval B {helper}}; oo::class create C {method m {} {relative}}";
    let mut analysis = Analyser::new().analyse(source, "tcl");
    let inventory = source_logical_command_candidates(source, &analysis).unwrap();
    for offset in source.match_indices("helper").map(|(offset, _)| offset) {
        let offset = u32::try_from(offset).unwrap();
        let per_site = source_logical_command_candidates_at(source, &analysis, offset).unwrap();
        let held = inventory
            .iter()
            .find(|candidate| {
                candidate
                    .original_head()
                    .is_some_and(|head| head.span().start() == offset)
            })
            .unwrap();
        assert_eq!(held, &per_site);
    }
    let method = u32::try_from(source.find("relative").unwrap()).unwrap();
    assert!(!inventory.iter().any(|candidate| {
        candidate
            .original_head()
            .is_some_and(|head| head.span().start() == method)
    }));
    assert!(source_logical_command_candidates(&format!("{source} "), &analysis).is_none());
    let config = analysis.body_lexer_config.unwrap();
    analysis.body_lexer_config.as_mut().unwrap().strict_quoting = !config.strict_quoting;
    assert!(source_logical_command_candidates(source, &analysis).is_none());
    analysis.body_lexer_config = Some(config);
    analysis.resolved_input = None;
    assert!(source_logical_command_candidates(source, &analysis).is_none());
    let native = Analyser::new().analyse(source, "tcl8.6");
    assert!(source_logical_command_candidates(source, &native).is_none());
}

#[test]
fn logical_external_headers_preserve_selected_source_occupants() {
    crate::install_surfaces();
    for (source, needle, allowed) in [
        ("missing ONE", "missing ONE", true),
        ("puts ONE", "puts ONE", false),
        ("proc helper {} {}; helper ONE", "helper ONE", false),
        (
            "interp alias {} helper {} puts; helper ONE",
            "helper ONE",
            false,
        ),
        ("rename puts {}; puts ONE", "puts ONE", false),
        (
            "namespace eval A {proc helper {} {}; proc caller {} {helper ONE}}",
            "helper ONE",
            false,
        ),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        let candidate = query(source, &analysis, needle).unwrap();
        assert_eq!(
            candidate.external_header_coordinates().is_some(),
            allowed,
            "{source}"
        );
    }
}

#[test]
fn possible_branch_definitions_keep_external_header_candidates() {
    crate::install_surfaces();
    // A proc created inside an entered body is a possible occupant of its
    // coordinate, never a selected cell that would withdraw the header.
    let source =
        "namespace eval A {proc helper {} {}}; namespace eval A {proc caller {} {helper ONE}}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let candidate = query(source, &analysis, "helper ONE").unwrap();
    assert_eq!(candidate.coordinates().len(), 2);
    assert_eq!(
        candidate.external_header_coordinates().map(<[_]>::len),
        Some(2)
    );
}

#[test]
fn logical_document_candidates_keep_root_source_recipe_and_original_cardinality() {
    crate::install_surfaces();
    let source = "namespace eval N {}; namespace path ::N; helper ONE; other {*}$arguments; set inert {helper TWO}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let helper = query(source, &analysis, "helper ONE").expect("actual root source command");
    let root = tcl_core_types::ByteNamespacePath::root();
    let namespace = tcl_syntax::naming::authored_source_namespace_path(&root, b"N").unwrap();
    assert_eq!(
        helper.coordinates(),
        tcl_syntax::naming::authored_source_command_candidates(&root, &[namespace], b"helper")
            .unwrap()
    );
    assert_eq!(helper.argument_count(), Some(1));
    assert!(!helper.has_lookup_operand_effects());
    for source in ["helper [namespace path ::Changed]", "helper $value"] {
        let analysis = Analyser::new().analyse(source, "tcl");
        let candidate = query(source, &analysis, "helper").unwrap();
        assert!(candidate.has_lookup_operand_effects());
    }
    let inert_source = "helper {[namespace path ::Changed]}";
    let inert_analysis = Analyser::new().analyse(inert_source, "tcl");
    assert!(
        !query(inert_source, &inert_analysis, "helper")
            .unwrap()
            .has_lookup_operand_effects()
    );
    assert_eq!(
        helper.original_head().unwrap().span().start(),
        u32::try_from(source.find("helper ONE").unwrap()).unwrap()
    );
    let expanded_source = "other {*}$arguments";
    let expanded_analysis = Analyser::new().analyse(expanded_source, "tcl");
    let expanded = query(expanded_source, &expanded_analysis, "other")
        .expect("actual expanded source argv before unknown prior effects");
    assert_eq!(expanded.argument_count(), None);
    assert!(query(source, &analysis, "helper TWO").is_none());
    let native = Analyser::new().analyse(source, "tcl8.6");
    assert!(query(source, &native, "helper ONE").is_none());
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(query(source, &missing, "helper ONE").is_none());
    assert!(query(&format!("{source} "), &analysis, "helper ONE").is_none());
}

#[test]
fn logical_candidate_queries_retain_body_bounds_and_require_an_exact_original_head() {
    use tcl_compiler::registry_invocation::source_structure::source_logical_callback_candidates_at;
    crate::install_surfaces();
    let source = "proc caller {} {namespace eval A {helper}; after 1 {handler ARG}}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let helper = u32::try_from(source.find("helper").unwrap()).unwrap();
    let candidate = source_logical_command_candidates_at(source, &analysis, helper)
        .expect("original body command before its closing delimiter");
    let root = tcl_core_types::ByteNamespacePath::root();
    let namespace = tcl_syntax::naming::authored_source_namespace_path(&root, b"A").unwrap();
    assert_eq!(
        candidate.coordinates().first().unwrap().namespace,
        namespace
    );
    assert_eq!(
        candidate.coordinates().first().unwrap().simple.as_bytes(),
        b"helper"
    );
    let installer = u32::try_from(source.find("after").unwrap()).unwrap();
    let callbacks = source_logical_callback_candidates_at(source, &analysis, installer)
        .expect("original installer vector before its enclosing closing delimiter");
    assert_eq!(callbacks.len(), 1);
    assert_eq!(callbacks[0].head().value().as_bytes(), b"handler");
    for offset in [helper + 1, helper + 6, installer + 1] {
        assert!(source_logical_command_candidates_at(source, &analysis, offset).is_none());
        assert!(source_logical_callback_candidates_at(source, &analysis, offset).is_none());
    }
    let mut missing = analysis.clone();
    missing.body_lexer_config = None;
    assert!(source_logical_command_candidates_at(source, &missing, helper).is_none());
    assert!(source_logical_callback_candidates_at(source, &missing, installer).is_none());
    assert!(
        source_logical_command_candidates_at(&format!("{source} "), &analysis, helper).is_none()
    );
    assert!(
        source_logical_callback_candidates_at(&format!("{source} "), &analysis, installer)
            .is_none()
    );
}

#[test]
fn logical_navigation_candidates_keep_each_original_namespace_occurrence_and_current_input() {
    crate::install_surfaces();
    let source = "proc caller {} {namespace eval A {helper}; namespace eval B {helper}}";
    let mut analysis = Analyser::new().analyse(source, "tcl");
    let first = query(source, &analysis, "helper").unwrap();
    let offset = u32::try_from(source.rfind("helper").unwrap()).unwrap();
    let second = source_logical_command_candidates_at(source, &analysis, offset).unwrap();
    let root = tcl_core_types::ByteNamespacePath::root();
    let a = tcl_syntax::naming::authored_source_namespace_path(&root, b"A").unwrap();
    let b = tcl_syntax::naming::authored_source_namespace_path(&root, b"B").unwrap();
    assert_eq!(
        first.coordinates(),
        tcl_syntax::naming::authored_source_command_candidates(&a, &[], b"helper").unwrap()
    );
    assert_eq!(
        second.coordinates(),
        tcl_syntax::naming::authored_source_command_candidates(&b, &[], b"helper").unwrap()
    );
    assert_ne!(first.coordinates(), second.coordinates());
    assert!(query(&format!("{source}\n# changed"), &analysis, "helper").is_none());
    let config = analysis.body_lexer_config.unwrap();
    analysis.body_lexer_config.as_mut().unwrap().strict_quoting = !config.strict_quoting;
    assert!(query(source, &analysis, "helper").is_none());
    analysis.body_lexer_config = Some(config);
    analysis.resolved_input = None;
    assert!(query(source, &analysis, "helper").is_none());
}

#[test]
fn logical_navigation_candidates_use_the_original_path_and_refuse_unowned_heads() {
    crate::install_surfaces();
    let source =
        "namespace eval B {}; namespace eval A {namespace path {::B}; proc caller {} {helper}}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let request = query(source, &analysis, "helper").unwrap();
    let root = tcl_core_types::ByteNamespacePath::root();
    let a = tcl_syntax::naming::authored_source_namespace_path(&root, b"A").unwrap();
    let b = tcl_syntax::naming::authored_source_namespace_path(&root, b"B").unwrap();
    assert_eq!(
        request.coordinates(),
        tcl_syntax::naming::authored_source_command_candidates(&a, &[b], b"helper").unwrap()
    );
    for (source, needle) in [
        ("proc caller {} {$head}", "$head"),
        ("proc caller {} {{*}$heads}", "{*}"),
        ("proc caller {} {puts {helper}}", "helper"),
        (
            "namespace eval A {namespace path $paths; proc caller {} {helper}}",
            "helper",
        ),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        assert!(query(source, &analysis, needle).is_none(), "{source}");
    }
    let source = "proc caller {} {helper}";
    let native = Analyser::new().analyse(source, "tcl8.6");
    assert!(query(source, &native, "helper").is_none());
}
#[test]
fn logical_callback_candidates_retain_selected_prefix_and_source_scope() {
    use tcl_compiler::registry_invocation::source_structure::source_logical_callback_candidates_at;
    crate::install_surfaces();
    let source = "namespace eval A {proc caller {} {lsort -command {helper baked} {a b}}}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let offset = u32::try_from(source.find("lsort").unwrap()).unwrap();
    let callbacks = source_logical_callback_candidates_at(source, &analysis, offset).unwrap();
    assert_eq!(callbacks.len(), 1);
    let callback = &callbacks[0];
    let root = tcl_core_types::ByteNamespacePath::root();
    let a = tcl_syntax::naming::authored_source_namespace_path(&root, b"A").unwrap();
    assert_eq!(
        callback.coordinates(),
        tcl_syntax::naming::authored_source_command_candidates(&a, &[], b"helper").unwrap()
    );
    assert_eq!(callback.head().value(), "helper");
    assert_eq!(callback.baked_argument_count(), 1);
    assert_eq!(
        callback
            .appended_arity()
            .exact_counts()
            .unwrap()
            .collect::<Vec<_>>(),
        vec![2]
    );
    assert_eq!(
        callback.registration().original_words()[0].span().start(),
        offset
    );
    let extent = callback.head().source_span().unwrap();
    assert_eq!(
        &source[extent.start() as usize..extent.end() as usize],
        "helper"
    );
    assert!(
        source_logical_callback_candidates_at(&format!("{source}\n# changed"), &analysis, offset)
            .is_none()
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(source_logical_callback_candidates_at(source, &missing, offset).is_none());
    let native = Analyser::new().analyse(source, "tcl8.6");
    assert!(source_logical_callback_candidates_at(source, &native, offset).is_none());
}

#[test]
fn logical_deferred_global_script_keeps_only_single_original_static_head() {
    use tcl_compiler::registry_invocation::source_structure::source_logical_callback_candidates_at;
    crate::install_surfaces();
    for source in [
        "proc p {} {}; after 0 p",
        "proc p {} {}; after 0 {p}",
        "proc p {} {}; after idle p",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        let offset = u32::try_from(source.find("after").unwrap()).unwrap();
        let callbacks = source_logical_callback_candidates_at(source, &analysis, offset).unwrap();
        assert_eq!(callbacks.len(), 1, "{source}");
        let head = callbacks[0].head();
        assert_eq!(head.value(), "p");
        let span = head.source_span().unwrap();
        assert_eq!(&source[span.as_range()], "p");
        assert!(callbacks[0].procedure_declaration(&analysis).is_some());
        assert_eq!(
            callbacks[0].appended_arity(),
            tcl_registry::AppendedArity::Exactly(0)
        );
        assert!(
            source_logical_callback_candidates_at(&format!("{source} "), &analysis, offset)
                .is_none()
        );
    }
    for source in [
        "proc p {} {}; after 0 {p; other}",
        "proc p {} {}; after 0 {p arg}",
        "proc p {} {}; after 0 p extra",
        "proc p {} {}; after 0 $callback",
        "proc p {} {}; after 0 {*}$callback",
        "proc p {} {}; after cancel p",
        "proc p {} {}; proc after args {}; after 0 p",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        let offset = u32::try_from(source.rfind("after ").unwrap()).unwrap();
        assert!(
            source_logical_callback_candidates_at(source, &analysis, offset)
                .is_none_or(|callbacks| callbacks.is_empty()),
            "{source}"
        );
    }
}

#[test]
fn logical_callback_candidates_refuse_computed_expanded_and_unowned_method_frames() {
    use tcl_compiler::registry_invocation::source_structure::source_logical_callback_candidates_at;
    crate::install_surfaces();
    for source in [
        "proc caller {} {lsort -command $prefix {a b}}",
        "proc caller {} {lsort {*}{-command helper} {a b}}",
        "oo::class create C {method m {} {lsort -command helper {a b}}}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        let offset = u32::try_from(source.find("lsort").unwrap()).unwrap();
        assert!(
            source_logical_callback_candidates_at(source, &analysis, offset)
                .is_none_or(|candidates| candidates.is_empty()),
            "{source}"
        );
    }
    let source = "lsort -command {helper baked} {a b}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let callbacks = source_logical_callback_candidates_at(source, &analysis, 0).unwrap();
    assert_eq!(callbacks.len(), 1);
    assert_eq!(
        callbacks[0].coordinates(),
        tcl_syntax::naming::authored_source_command_candidates(
            &tcl_core_types::ByteNamespacePath::root(),
            &[],
            b"helper"
        )
        .unwrap()
    );
}

#[test]
fn logical_external_headers_skip_deleted_local_slots_and_refuse_unknown_paths() {
    crate::install_surfaces();
    let source =
        "namespace eval A {proc helper {} {}; rename helper {}; proc caller {} {helper ONE}}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let candidate = query(source, &analysis, "helper ONE").unwrap();
    assert_eq!(candidate.coordinates().len(), 2);
    assert!(!candidate.has_earlier_unknown_mutations());
    let source = "namespace eval A {namespace path $paths; proc caller {} {helper ONE}}";
    let analysis = Analyser::new().analyse(source, "tcl");
    assert!(query(source, &analysis, "helper ONE").is_none());
}

#[test]
fn logical_absolute_method_heads_keep_original_body_purpose_without_a_namespace_recipe() {
    use tcl_compiler::registry_invocation::source_structure::source_logical_absolute_command_candidate_at;
    crate::install_surfaces();
    let source = "oo::class create C {method m {} {::helper; relative; puts {::inert}}}";
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let analysis = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, profile.name);
    let offset = u32::try_from(source.find("::helper").unwrap()).unwrap();
    let candidate = source_logical_absolute_command_candidate_at(source, &analysis, offset)
        .expect("literal absolute original member-body command");
    assert!(candidate.matches_source(&tcl_lexer::SourceImage::document(source), &input));
    assert!(
        source_logical_command_candidates_at(source, &analysis, offset).is_none(),
        "absolute syntax grants no unknown method namespace"
    );
    for needle in ["relative", "::inert"] {
        assert!(
            source_logical_absolute_command_candidate_at(
                source,
                &analysis,
                u32::try_from(source.find(needle).unwrap()).unwrap()
            )
            .is_none()
        );
    }
    assert!(source_logical_absolute_command_candidate_at(source, &analysis, offset + 1).is_none());
    assert!(
        source_logical_absolute_command_candidate_at(&format!("{source} "), &analysis, offset)
            .is_none()
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(source_logical_absolute_command_candidate_at(source, &missing, offset).is_none());
    let native = Analyser::new().analyse(source, "tcl8.6");
    assert!(source_logical_absolute_command_candidate_at(source, &native, offset).is_none());
}
