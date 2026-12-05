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

use salsa::Setter as _;
use std::sync::Arc;
use tcl_diagnostics::analyser::ItemTree;
use tcl_diagnostics::analyser::{AnalysisResult, InvocationCallbackSignature, NonAsciiMode};
use tcl_diagnostics::compiler_checks::DiagCode;
use tcl_lsp_db::*;

fn configuration(db: &TclDatabase, overlay: u64) -> AnalyserConfig {
    AnalyserConfig::new(
        db,
        Vec::new(),
        NonAsciiMode::Default,
        Vec::new(),
        None,
        None,
        overlay,
        Vec::new(),
        Vec::new(),
    )
}

fn assert_no_supplied_callback_source_arity(
    db: &TclDatabase,
    project: Project,
    source: &str,
    analysis: &AnalysisResult,
) {
    assert!(
        project_callback_diagnostics_for_analysis_with_inputs(
            db,
            project,
            source,
            analysis,
            |_| false,
        )
        .iter()
        .all(|row| row.callback_source_arity().is_none())
    );
}

fn has_procedure(tree: &ItemTree, name: &str) -> bool {
    tree.items.iter().any(|item| {
        item.sig.id.kind == tcl_diagnostics::analyser::ItemKind::Proc && item.sig.id.key == name
    })
}

#[test]
fn supplied_callback_headers_use_the_librarys_checked_input_and_body_free_signature() {
    crate::common::install_surfaces();
    // naming.database.original-project-callback-projection
    // docs/design/analysis/name-resolution-proofs/database-original-project-callback-projection.md
    // Header/count advice retains the original callback subject and no entry claim.
    let mut db = TclDatabase::default();
    let library_config = configuration(&db, 0);
    let caller_config = configuration(&db, 0);
    let library = SourceFile::new(
        &db,
        "proc external {one} {return FIRST}".to_owned(),
        "tcl9.0".to_owned(),
        None,
    );
    let source = "lsort -command ::external {2 1}";
    let caller = SourceFile::new(&db, source.to_owned(), "tcl9.0".to_owned(), None);
    let project = Project::with_token_configurations(
        &db,
        vec![library, caller],
        Some(vec![(library, library_config), (caller, caller_config)]),
    );
    let analysis = file_analysis_incremental(&db, caller, caller_config);
    assert!(
        analysis
            .command_invocations
            .iter()
            .any(|row| row.callback_signature_lookup().is_some())
    );
    let first = project_original_command_signatures_for_inputs(&db, project);
    assert_eq!(first.len(), 1);
    assert_eq!(
        first.values().next().unwrap()[0]
            .formal_count_projection()
            .arity(),
        tcl_registry::Arity::exact(1)
    );
    let diagnostics = project_callback_diagnostics_for_analysis_with_inputs(
        &db,
        project,
        source,
        &analysis,
        |_| false,
    );
    let subject = diagnostics
        .iter()
        .find_map(|row| row.callback_source_arity())
        .expect("current original library header");
    assert_eq!(
        subject.argument_counts(),
        &tcl_diagnostics::analyser::SourceCallbackArgumentCounts::Finite(vec![2])
    );
    assert!(
        diagnostics
            .iter()
            .any(|row| row.code == DiagCode::E003 && row.callback_source_arity().is_some())
    );
    library
        .set_text(&mut db)
        .to("proc external {one} {return LATER}".to_owned());
    assert_eq!(
        project_original_command_signatures_for_inputs(&db, project),
        first,
        "body-free signature equality"
    );
    library
        .set_text(&mut db)
        .to("proc external {one two} {return LATER}".to_owned());
    assert_no_supplied_callback_source_arity(&db, project, source, &analysis);

    library_config
        .set_spec_pack_key(&mut db)
        .to(u64::MAX - 1356);
    assert!(document_analysis_input(&db, library, library_config).is_err());
    assert!(document_analysis_input(&db, caller, caller_config).is_ok());
    assert!(project_original_command_signatures_for_inputs(&db, project).is_empty());
    assert_no_supplied_callback_source_arity(&db, project, source, &analysis);
    library_config.set_spec_pack_key(&mut db).to(0);
    for mapping in [
        None,
        Some(vec![(caller, caller_config)]),
        Some(vec![
            (library, library_config),
            (library, caller_config),
            (caller, caller_config),
        ]),
    ] {
        project.set_token_configurations(&mut db).to(mapping);
        assert!(project_original_command_signatures_for_inputs(&db, project).is_empty());
    }
}

#[test]
fn supplied_project_headers_keep_unavailable_members_as_lookup_barriers() {
    crate::common::install_surfaces();
    let mut db = TclDatabase::default();
    let library_config = configuration(&db, 0);
    let other_config = configuration(&db, 0);
    let caller_config = configuration(&db, 0);
    let library = SourceFile::new(
        &db,
        "proc external {one} {}".to_owned(),
        "tcl9.0".to_owned(),
        None,
    );
    let other = SourceFile::new(&db, String::new(), "tcl9.0".to_owned(), None);
    let source = "lsort -command ::external {2 1}";
    let caller = SourceFile::new(&db, source.to_owned(), "tcl9.0".to_owned(), None);
    let project = Project::with_token_configurations(
        &db,
        vec![library, other, caller],
        Some(vec![
            (library, library_config),
            (other, other_config),
            (caller, caller_config),
        ]),
    );
    let analysis = file_analysis_incremental(&db, caller, caller_config);
    assert!(
        project_callback_diagnostics_for_analysis_with_inputs(
            &db,
            project,
            source,
            &analysis,
            |_| false,
        )
        .iter()
        .any(|row| row.code == DiagCode::E003 && row.callback_source_arity().is_some())
    );
    other_config.set_spec_pack_key(&mut db).to(u64::MAX - 4356);
    assert!(document_analysis_input(&db, other, other_config).is_err());
    assert!(project_original_command_signatures_for_inputs(&db, project).is_empty());
    assert!(
        project_callback_diagnostics_for_analysis_with_inputs(
            &db,
            project,
            source,
            &analysis,
            |_| false,
        )
        .iter()
        .all(|row| row.callback_source_arity().is_none())
    );
    other_config.set_spec_pack_key(&mut db).to(0);
    project.set_token_configurations(&mut db).to(Some(vec![
        (library, library_config),
        (caller, caller_config),
    ]));
    assert!(project_original_command_signatures_for_inputs(&db, project).is_empty());
    assert!(
        project_callback_diagnostics_for_analysis_with_inputs(
            &db,
            project,
            source,
            &analysis,
            |_| false,
        )
        .iter()
        .all(|row| row.callback_source_arity().is_none())
    );
}

#[test]
fn supplied_factory_oracles_require_current_file_inputs_without_a_derived_query_cycle() {
    crate::common::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Conditional class-manufacturer hints are independent of Native allocation.
    let mut db = TclDatabase::default();
    let config = configuration(&db, 0);
    let unavailable = configuration(&db, u64::MAX - 2356);
    let library = SourceFile::new(&db,
        "oo::class create ::Meta {superclass oo::class; self method create {name body} {next $name $body}}".to_owned(), "tcl".to_owned(), None);
    let consumer = SourceFile::new(
        &db,
        "::Meta create ::Made {}".to_owned(),
        "tcl".to_owned(),
        None,
    );
    let project = Project::with_token_configurations(
        &db,
        vec![library, consumer],
        Some(vec![(library, config), (consumer, config)]),
    );
    let first = project_class_factories_for_inputs(&db, project);
    assert!(first.contains_key("::Meta"));
    for file in [library, consumer] {
        file.set_workspace_class_factories(&mut db)
            .to(Some(Arc::clone(&first)));
    }
    assert_eq!(
        project_class_factories_for_inputs(&db, project),
        first,
        "the oracle is an input, not a recursive project query"
    );
    project
        .set_token_configurations(&mut db)
        .to(Some(vec![(library, unavailable), (consumer, config)]));
    assert!(
        project_class_factories_for_inputs(&db, project).is_empty(),
        "the old oracle cannot recreate a withdrawn declaration"
    );
    project.set_token_configurations(&mut db).to(None);
    assert!(project_class_factories_for_inputs(&db, project).is_empty());
}

#[test]
fn supplied_factory_hints_require_every_members_source_owner() {
    crate::common::install_surfaces();
    let mut db = TclDatabase::default();
    let config = configuration(&db, 0);
    let other_config = configuration(&db, 0);
    let library = SourceFile::new(
        &db,
        "oo::class create ::Meta {superclass oo::class; self method create {name body} {next $name $body}}".to_owned(),
        "tcl".to_owned(),
        None,
    );
    let other = SourceFile::new(&db, String::new(), "tcl".to_owned(), None);
    let project = Project::with_token_configurations(
        &db,
        vec![library, other],
        Some(vec![(library, config), (other, other_config)]),
    );
    assert!(project_class_factories_for_inputs(&db, project).contains_key("::Meta"));
    other_config.set_spec_pack_key(&mut db).to(u64::MAX - 6356);
    assert!(document_analysis_input(&db, other, other_config).is_err());
    assert!(project_class_factories_for_inputs(&db, project).is_empty());
    other_config.set_spec_pack_key(&mut db).to(0);
    project
        .set_token_configurations(&mut db)
        .to(Some(vec![(library, config)]));
    assert!(project_class_factories_for_inputs(&db, project).is_empty());
}

#[test]
fn project_factory_hints_preserve_duplicate_provider_ambiguity_in_every_order() {
    crate::common::install_surfaces();
    let db = TclDatabase::default();
    let config = configuration(&db, 0);
    let source = "oo::class create ::Meta {superclass oo::class; self method create {name body} {next $name $body}}";
    let first = SourceFile::new(&db, source.to_owned(), "tcl".to_owned(), None);
    let second = SourceFile::new(&db, source.to_owned(), "tcl".to_owned(), None);
    let third = SourceFile::new(&db, source.to_owned(), "tcl".to_owned(), None);
    let distinct = SourceFile::new(
        &db,
        "oo::class create ::Other {superclass oo::class; self method create {name body} {next $name $body}}".to_owned(),
        "tcl".to_owned(),
        None,
    );
    let single = Project::with_token_configurations(&db, vec![first], Some(vec![(first, config)]));
    assert!(project_class_factories_for_inputs(&db, single).contains_key("::Meta"));
    let repeated_owner =
        Project::with_token_configurations(&db, vec![first, first], Some(vec![(first, config)]));
    assert_eq!(
        project_class_factories_for_inputs(&db, repeated_owner),
        project_class_factories_for_inputs(&db, single)
    );
    assert_eq!(
        project_class_factories(&db, repeated_owner),
        project_class_factories(&db, single)
    );
    for files in [
        vec![first, second, third, distinct],
        vec![distinct, third, second, first],
    ] {
        let mappings = files.iter().map(|&file| (file, config)).collect();
        let project = Project::with_token_configurations(&db, files, Some(mappings));
        let supplied = project_class_factories_for_inputs(&db, project);
        assert!(!supplied.contains_key("::Meta"));
        assert!(supplied.contains_key("::Other"));
        assert_eq!(project_class_factories(&db, project), supplied);
    }
}

#[test]
fn configured_project_headers_and_factories_preserve_the_structure_tier_firewall() {
    crate::common::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let mut db = TclDatabase::default();
    let config = configuration(&db, 0);
    let file = SourceFile::new(
        &db,
        "proc kept {one} {return FIRST}\noo::class create ::Meta {superclass oo::class}".to_owned(),
        "tcl9.0".to_owned(),
        None,
    );
    let project = Project::with_token_configurations(&db, vec![file], Some(vec![(file, config)]));
    let signatures = item_sigs_for_config(&db, file, config);
    assert!(has_procedure(
        &item_tree_for_config(&db, file, config),
        "::kept"
    ));
    let _ = project_original_command_signatures_for_inputs(&db, project);
    let factories = project_class_factories_for_inputs(&db, project);
    file.set_text(&mut db).to(
        "proc kept {one} {return LATER}\noo::class create ::Meta {superclass oo::class}".to_owned(),
    );
    assert_eq!(item_sigs_for_config(&db, file, config), signatures);
    let _ = project_original_command_signatures_for_inputs(&db, project);
    assert_eq!(project_class_factories_for_inputs(&db, project), factories);
}

#[test]
fn configured_project_diagnostics_do_not_default_missing_native_members() {
    crate::common::install_surfaces();
    let db = TclDatabase::default();
    let config = configuration(&db, 0);
    let library = SourceFile::new(
        &db,
        "proc external {one} {}".to_owned(),
        "tcl9.0".to_owned(),
        None,
    );
    let caller = SourceFile::new(
        &db,
        "external ONE TWO".to_owned(),
        "tcl9.0".to_owned(),
        None,
    );
    for (members, expected) in [
        (vec![(library, config), (caller, config)], true),
        (vec![(caller, config)], false),
    ] {
        let project = Project::with_token_configurations(&db, vec![library, caller], Some(members));
        let supplied = project_diagnostics_for_inputs(&db, caller, config, project);
        assert_eq!(
            supplied
                .iter()
                .any(|diagnostic| diagnostic.code == DiagCode::E003),
            expected,
            "{supplied:?}"
        );
        assert_eq!(
            supplied
                .iter()
                .any(|diagnostic| diagnostic.code == DiagCode::W123),
            !expected,
            "{supplied:?}"
        );
        assert!(
            project_diagnostics(&db, caller, config, project)
                .iter()
                .any(|diagnostic| diagnostic.code == DiagCode::E003)
        );
    }
}

#[test]
fn factory_header_census_retains_blockers_and_distinct_documents_without_an_oracle() {
    crate::common::install_surfaces();
    let mut db = TclDatabase::default();
    let config = configuration(&db, 0);
    let source = "proc ::Meta {} {}";
    let first = SourceFile::new(&db, source.to_owned(), "tcl".to_owned(), None);
    let second = SourceFile::new(&db, source.to_owned(), "tcl".to_owned(), None);
    let project = Project::with_token_configurations(
        &db,
        vec![first, second],
        Some(vec![(first, config), (second, config)]),
    );
    let initial = project_factory_header_census_for_inputs(&db, project).unwrap();
    assert_eq!(initial.len(), 2);
    assert_ne!(initial[0].0, initial[1].0);
    assert_eq!(
        project_factory_header_census_for_inputs(&db, project).unwrap(),
        initial
    );
    second.set_text(&mut db).to(String::new());
    assert_ne!(
        project_factory_header_census_for_inputs(&db, project).unwrap(),
        initial
    );
    project.set_token_configurations(&mut db).to(None);
    assert!(project_factory_header_census_for_inputs(&db, project).is_none());
}
