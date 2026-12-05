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
use tcl_lsp_db::*;

fn configuration(db: &TclDatabase) -> AnalyserConfig {
    AnalyserConfig::new(
        db,
        Vec::new(),
        tcl_diagnostics::analyser::NonAsciiMode::Default,
        Vec::new(),
        None,
        None,
        0,
        Vec::new(),
        Vec::new(),
    )
}

#[test]
fn source_components_follow_selected_paths_and_dynamic_dispatch() {
    crate::common::install_surfaces();
    let mut db = TclDatabase::default();
    let config = configuration(&db);
    let library = SourceFile::new(
        &db,
        "proc helper {mode} {return $mode}".to_owned(),
        "tcl".to_owned(),
        Some("/project-call357/library.tcl".to_owned()),
    );
    let caller = SourceFile::new(
        &db,
        "source library.tcl\n::helper kept\nset command $unknown; $command changed".to_owned(),
        "tcl".to_owned(),
        Some("/project-call357/main.tcl".to_owned()),
    );
    let isolated = SourceFile::new(
        &db,
        "proc isolated {} {}".to_owned(),
        "tcl".to_owned(),
        Some("/project-call357/isolated.tcl".to_owned()),
    );
    let project = Project::with_token_configurations(
        &db,
        vec![library, caller, isolated],
        Some(vec![
            (library, config),
            (caller, config),
            (isolated, config),
        ]),
    );
    let evidence = file_external_call_sites_for_inputs(&db, library, project).unwrap();
    assert!(evidence.get("::helper").unwrap().opaque_caller);
    assert_eq!(
        evidence.get("::helper").unwrap().uniform_literal_at(0),
        None
    );
    assert!(
        file_external_call_sites_for_inputs(&db, isolated, project)
            .unwrap()
            .is_empty()
    );
    let targets = file_source_targets_for_inputs(&db, caller, project).unwrap();
    assert!(
        targets
            .iter()
            .any(|site| site.is_literal && site.raw_path == "library.tcl")
    );
    caller
        .set_text(&mut db)
        .to("source $path\n::helper kept".to_owned());
    assert!(
        file_source_targets_for_inputs(&db, caller, project)
            .unwrap()
            .iter()
            .any(|site| !site.is_literal)
    );
}

#[test]
fn checked_external_call_evidence_stays_stable_on_body_only_edits() {
    crate::common::install_surfaces();
    let mut db = TclDatabase::default();
    let config = configuration(&db);
    let library = SourceFile::new(
        &db,
        "proc helper {mode} {return FIRST}".to_owned(),
        "tcl".to_owned(),
        Some("/project-call357/library.tcl".to_owned()),
    );
    let caller = SourceFile::new(
        &db,
        "source library.tcl; $command VALUE".to_owned(),
        "tcl".to_owned(),
        Some("/project-call357/main.tcl".to_owned()),
    );
    let project = Project::with_token_configurations(
        &db,
        vec![library, caller],
        Some(vec![(library, config), (caller, config)]),
    );
    let first = file_external_call_sites_for_inputs(&db, library, project).unwrap();
    assert!(first.get("::helper").unwrap().opaque_caller);
    library
        .set_text(&mut db)
        .to("proc helper {mode} {return LATER}".to_owned());
    assert_eq!(
        file_external_call_sites_for_inputs(&db, library, project).unwrap(),
        first
    );
}

#[test]
fn project_source_facts_recompute_for_changed_images_and_withdraw_missing_inputs() {
    crate::common::install_surfaces();
    let mut db = TclDatabase::default();
    let config = configuration(&db);
    let file = SourceFile::new(
        &db,
        "proc helper {value} {return $value}".to_owned(),
        "tcl".to_owned(),
        None,
    );
    let project = Project::with_token_configurations(&db, vec![file], Some(vec![(file, config)]));
    let initial_facts = file_token_facts_for_config(&db, file, config);
    let initial_vars = project_proc_var_index_for_inputs(&db, project);
    assert!(initial_facts.class_cards.is_some() || !initial_vars.is_empty());

    file.set_text(&mut db)
        .to("proc helper {value} {set local $value; return $local}".to_owned());
    let changed_facts = file_token_facts_for_config(&db, file, config);
    let changed_vars = project_proc_var_index_for_inputs(&db, project);
    assert!(changed_facts != initial_facts);
    assert_ne!(changed_vars, initial_vars);

    config.set_spec_pack_key(&mut db).to(u64::MAX - 359);
    assert!(
        file_token_facts_for_config(&db, file, config)
            .class_cards
            .is_none()
    );
    assert!(project_proc_var_index_for_inputs(&db, project).is_empty());
}
