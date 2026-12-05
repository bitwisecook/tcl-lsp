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

//! Declaration queries: original procedure facts, `file_decls`, item signatures, project procedure names and the procedure stubs a document publishes.

use super::*;

#[test]
fn original_procedure_facts_retain_each_current_declaration_site() {
    use salsa::Setter as _;
    crate::common::install_surfaces();
    let mut db = TclDatabase::default();
    let source = "proc repeated {} {return FIRST}\nproc repeated {} {return SECOND}";
    let file = SourceFile::new(&db, source.to_owned(), "tcl8.6".to_owned(), None);
    let config = cfg(&db);
    let first = file_original_procedure_facts(&db, file, config).unwrap();
    assert_eq!(first.declarations().len(), 2);
    assert_ne!(
        first.declarations()[0].declaration_site(),
        first.declarations()[1].declaration_site()
    );
    for declaration in first.declarations() {
        assert_eq!(declaration.name_input().source_image(), first.image());
        assert_eq!(
            declaration.name_input().lexer_config(),
            first.input().lexer_config()
        );
    }
    assert!(Arc::ptr_eq(
        &first,
        &file_original_procedure_facts(&db, file, config).unwrap()
    ));
    file.set_text(&mut db).to(format!("{source}\n# new image"));
    let changed = file_original_procedure_facts(&db, file, config).unwrap();
    assert_ne!(first.image(), changed.image());
    assert!(
        changed
            .declarations()
            .iter()
            .all(|declaration| { declaration.name_input().source_image() == changed.image() })
    );
}

#[test]
fn project_procedure_facts_keep_missing_file_inputs_unavailable() {
    crate::common::install_surfaces();
    let db = TclDatabase::default();
    let first = SourceFile::new(
        &db,
        "proc first {} {return FIRST}".to_owned(),
        "tcl8.6".to_owned(),
        None,
    );
    let other = SourceFile::new(
        &db,
        "proc other {} {return OTHER}".to_owned(),
        "tcl8.6".to_owned(),
        None,
    );
    let config = cfg(&db);
    let standalone = Project::new(&db, vec![first, other]);
    assert!(project_original_procedure_facts(&db, standalone).is_empty());
    let partial =
        Project::with_token_configurations(&db, vec![first, other], Some(vec![(first, config)]));
    let facts = project_original_procedure_facts(&db, partial);
    assert_eq!(facts.len(), 1);
    assert!(facts[0].0 == first);
    assert_eq!(facts[0].1.declarations().len(), 1);
    assert!(facts.iter().all(|(file, _)| *file != other));
}

#[test]
fn file_decls_match_file_analysis() {
    use std::collections::BTreeSet;
    crate::common::install_surfaces();
    let db = TclDatabase::default();
    let src = "proc p {} {}\noo::class create K {}\nnamespace eval z { proc q {} {} }\n";
    let file = SourceFile::new(&db, src.to_owned(), "tcl".to_owned(), None);
    let decls = file_decls(&db, file);
    let analysis = file_analysis(&db, file, cfg(&db));
    let want_procs: BTreeSet<String> = analysis.all_procs.keys().cloned().collect();
    let want_classes: BTreeSet<String> = analysis.all_classes.keys().cloned().collect();
    let want_aliases: BTreeSet<String> = analysis.command_aliases.keys().cloned().collect();
    assert_eq!(decls.procs, want_procs);
    assert_eq!(decls.classes, want_classes);
    assert_eq!(decls.aliases, want_aliases);
    assert!(decls.namespaces.contains("::z"));
}

#[test]
fn item_sigs_track_signatures() {
    use tcl_compiler::analyser::ItemKind;
    crate::common::install_surfaces();
    let db = TclDatabase::default();
    let file = SourceFile::new(
        &db,
        "proc greet {name} {}\n".to_owned(),
        "tcl".to_owned(),
        None,
    );
    let sigs = item_sigs(&db, file);
    let greet = sigs
        .iter()
        .find(|s| s.id.kind == ItemKind::Proc && s.id.key == "::greet")
        .expect("greet item");
    assert_eq!(greet.params.len(), 1);
    assert_eq!(greet.params[0].name, "name");
    assert_eq!(greet.namespace, "::");
}

#[test]
fn item_tree_recomputes_on_edit() {
    use salsa::Setter as _;
    crate::common::install_surfaces();
    let mut db = TclDatabase::default();
    let file = SourceFile::new(&db, "proc a {} {}\n".to_owned(), "tcl".to_owned(), None);
    assert!(file_decls(&db, file).procs.contains("::a"));
    file.set_text(&mut db).to("proc b {} {}\n".to_owned());
    let after = file_decls(&db, file);
    assert!(after.procs.contains("::b"));
    assert!(!after.procs.contains("::a"));
}

/// Published argument counts follow the document's parameter grammar, as
/// C Tcl 8.4–9.1 and Jim bind them: `args` is a rest formal only when last
/// in C Tcl and anywhere in Jim, and C Tcl ignores a default before a
/// required formal.
#[test]
fn procedure_stubs_follow_the_documents_parameter_grammar() {
    crate::common::install_surfaces();
    let source = "proc last {a args} {}\nproc middle {name args body} {}\n\
                      proc named {a ARGS} {}\nproc gap {a {b B} c} {}\nproc tail {a {b B}} {}\n";
    let db = TclDatabase::default();
    let stubs = |dialect: &str| {
        let file = SourceFile::new(&db, source.to_owned(), dialect.to_owned(), None);
        (*world_preserving_procedure_stubs(&db, file)).clone()
    };
    assert_eq!(
        stubs("tcl8.6"),
        [
            "stub gap {a b c}",
            "stub middle {name args body}",
            "stub named {a ARGS}",
            "stub tail {a ?b?}"
        ]
    );
    assert_eq!(
        stubs("jim"),
        [
            "stub gap {a ?b? c}",
            "stub named {a ARGS}",
            "stub tail {a ?b?}"
        ]
    );
}

#[test]
fn a_sibling_procedure_declared_to_the_caller_keeps_it_proved() {
    use salsa::Setter as _;
    crate::common::install_surfaces();

    let mut db = TclDatabase::default();
    let cfg = cfg(&db);
    let lib = SourceFile::new(
        &db,
        "proc putz {a} { return $a }\n".to_owned(),
        "tcl8.6".to_owned(),
        None,
    );
    let caller = SourceFile::new(
        &db,
        "putz hi\nproc user {} { putz x; putb y }\n".to_owned(),
        "tcl8.6".to_owned(),
        None,
    );
    let stubs = world_preserving_procedure_stubs(&db, lib);
    assert_eq!(*stubs, vec!["stub putz {a}".to_owned()]);
    let surface =
        tcl_compiler::analyser::utils::workspace_procedure_declarations(&stubs.join("\n"));
    caller
        .set_workspace_declared_commands(&mut db)
        .to(Some(Arc::new(surface)));
    let unknown = |analysis: &AnalysisResult| {
        analysis
            .diagnostics
            .iter()
            .filter(|d| d.code == DiagCode::W123)
            .map(|d| {
                String::from_utf8(
                    d.unresolved_command()
                        .unwrap()
                        .name_input()
                        .bytes()
                        .to_vec(),
                )
                .unwrap()
            })
            .collect::<Vec<_>>()
    };
    let expected = vec!["putb".to_owned()];
    assert_eq!(unknown(&file_analysis(&db, caller, cfg)), expected);
    assert_eq!(
        unknown(&file_analysis_incremental(&db, caller, cfg)),
        expected
    );
}

/// The project proc-name set lifted into salsa
/// over `file_decls` must extend the signature firewall *across files* — a
/// body edit in any file recomputes **zero** `project_proc_names` (its
/// `file_decls` backdates), while a decl change (a new proc) recomputes it
/// exactly once.  This is the property that stops a keystroke in one file from
/// waking the whole workspace.
#[test]
fn project_proc_names_firewall() {
    use salsa::Setter as _;
    crate::common::install_surfaces();
    let mut db = TclDatabase::default();
    let a = SourceFile::new(
        &db,
        "proc a {} { set x 1 }\n".to_owned(),
        "tcl8.6".to_owned(),
        None,
    );
    let b = SourceFile::new(
        &db,
        "proc b {} { set y 2 }\n".to_owned(),
        "tcl8.6".to_owned(),
        None,
    );
    let project = Project::new(&db, vec![a, b]);

    assert_eq!(
        project_proc_names(&db, project).len(),
        2,
        "cold: union of both files' procs"
    );

    // BODY edit to `a` — `file_decls(a)` is byte-identical, so it backdates and
    // the project set does NOT recompute (the firewall, extended across files).
    a.set_text(&mut db)
        .to("proc a {} { set x 999 }\n".to_owned());
    let _ = project_proc_names(&db, project);

    // DECL change to `a` (add `proc c`) — `file_decls(a)` changes, so the
    // project set recomputes exactly once and gains the new proc.
    a.set_text(&mut db)
        .to("proc a {} { set x 999 }\nproc c {} {}\n".to_owned());
    let names = project_proc_names(&db, project);
    assert_eq!(names.len(), 3, "the new proc joins the project set");
}

/// The workspace sync reads every file's stubs from a structure-only walk, so
/// no closed file keeps a compilation unit's IR resident. The walk must report
/// exactly the procedures the unit's retained bindings do.
#[test]
fn procedure_stubs_from_the_structure_walk_match_the_compilation_unit() {
    use tcl_binding::command_binding::ir_facts::ModuleBinding as _;
    crate::common::install_surfaces();
    let mut sources = vec![
        "proc a {x} {return $x}\nproc b {} {proc c {} {}}\nproc d {args} {a 1}\n".to_owned(),
        "namespace eval ns {proc p {x {y 1}} {set z $x}}\nproc q {} {rename q {}}\n".to_owned(),
        "proc r {cmd} {eval $cmd}\nproc s {} {interp alias {} t {} r}\n".to_owned(),
        "# tcl-lsp: stubs-begin\n# tcl-lsp: stub ext {x}\n# tcl-lsp: stubs-end\n\
         proc u {x} {ext $x}\nproc v {} {ext 1; proc w {} {}}\n"
            .to_owned(),
    ];
    let library =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/tk9.0.4/library");
    for name in [
        "bgerror.tcl",
        "button.tcl",
        "dialog.tcl",
        "focus.tcl",
        "safetk.tcl",
    ] {
        if let Ok(text) = std::fs::read_to_string(library.join(name)) {
            sources.push(text);
        }
    }
    let db = TclDatabase::default();
    let mut stubbed = 0;
    for (dialect, source) in sources.iter().flat_map(|s| [("tcl8.6", s), ("jim", s)]) {
        let file = SourceFile::new(&db, source.clone(), dialect.to_owned(), None);
        let unit = tcl_lsp_db::document_compilation_unit(&db, file);
        let expected = match (
            unit.ir_module.facts.retained_source_bindings.as_deref(),
            unit.ir_module.parameter_grammar(),
        ) {
            (Some(bindings), Some(grammar)) => {
                tcl_lsp_db::procedure_stub_lines(bindings.world_preserving_procedures(), grammar)
            }
            _ => Arc::default(),
        };
        stubbed += usize::from(!expected.is_empty());
        assert_eq!(
            world_preserving_procedure_stubs(&db, file),
            expected,
            "{dialect}: {}",
            &source[..source.len().min(80)]
        );
    }
    assert!(stubbed > 0, "no case declared a world-preserving procedure");
}

/// The per-file deep tiers are LRU-capped on the premise that a closed file
/// never builds one. The workspace sync asks every file for its stubs, so a
/// stub query that built a unit would memoise one per workspace file.
#[test]
fn procedure_stubs_for_every_workspace_file_build_no_compilation_unit() {
    crate::common::install_surfaces();
    let mut db = TclDatabase::default();
    let files = (0..8)
        .map(|n| {
            SourceFile::new(
                &db,
                format!("proc p{n} {{x}} {{return $x}}\nproc q{n} {{}} {{p{n} 1}}\n"),
                "tcl8.6".to_owned(),
                None,
            )
        })
        .collect::<Vec<_>>();
    for &file in &files {
        assert!(!world_preserving_procedure_stubs(&db, file).is_empty());
    }
    let units = |db: &mut TclDatabase| {
        <dyn salsa::Database>::memory_usage(db)
            .queries
            .into_iter()
            .filter(|(name, info)| name.contains("compilation_unit") && info.count() > 0)
            .map(|(name, info)| (name, info.count()))
            .collect::<Vec<_>>()
    };
    let built = units(&mut db);
    assert!(built.is_empty(), "stub queries memoised units: {built:?}");
    let _ = tcl_lsp_db::document_compilation_unit(&db, files[0]);
    assert!(
        !units(&mut db).is_empty(),
        "the census must see a unit memo"
    );
}
