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

//! Moved from `tcl-unit/src/command_binding/source_transition_advice/registered_instance.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::registry_invocation::source_structure::source_registered_handle_binding_at;
use tcl_binding::registry_invocation::source_structure::source_registered_instance_words_at;
use tcl_diagnostics::analyser::state::Analyser;

fn at(source: &str, marker: &str) -> u32 {
    u32::try_from(source.rfind(marker).unwrap()).unwrap()
}

#[test]
fn optional_named_factory_source_requires_its_present_original_operand() {
    crate::install_surfaces();
    for package in ["struct::graph", "struct::tree"] {
        let method = if package == "struct::graph" {
            "walk root -command ::cb"
        } else {
            "walkproc root ::cb"
        };
        for (name, head, expected) in [
            ("owned", "owned", b"owned".as_slice()),
            ("{}", "::", b"".as_slice()),
            ("{$literal}", "{$literal}", b"$literal".as_slice()),
        ] {
            let source = format!(
                "# tcl-lsp: requires {package}\npackage require {package}\nproc cb {{}} {{}}\n{package} {name}\n{head} {method}"
            );
            let analysis = Analyser::new().analyse(&source, "tcl9.0");
            let words = source_registered_instance_words_at(
                &source,
                &analysis,
                at(&source, &format!("{head} {method}")),
            )
            .expect(&source);
            assert_eq!(
                words.instance().name_input().unwrap().bytes(),
                expected,
                "{source}"
            );
            assert_eq!(words.instance().factory().command(), package);
            assert!(words.obligations().contains(
                &tcl_binding::command_binding::SourceCommandTransitionObligation::RegisteredFactoryApplicability
            ));
        }
        for constructor in [
            package.to_owned(),
            format!("{package} $computed"),
            format!("{package} {{*}}{{owned}}"),
            format!("{package} owned; rename owned {{}}"),
            format!("proc owned args {{}}; {package} owned"),
        ] {
            let source = format!(
                "# tcl-lsp: requires {package}\npackage require {package}\n{constructor}\nowned {method}"
            );
            let analysis = Analyser::new().analyse(&source, "tcl9.0");
            assert!(
                source_registered_instance_words_at(
                    &source,
                    &analysis,
                    at(&source, &format!("owned {method}"))
                )
                .is_none(),
                "{source}"
            );
        }
    }
}

#[test]
fn original_registered_handle_retains_whole_setter_and_factory_without_value_grant() {
    crate::install_surfaces();
    // naming.source.original-registered-instance-words
    // docs/design/analysis/name-resolution-proofs/source-original-registered-instance-words.md
    let source = "package require Tk; ::set lb [listbox .l]; $lb curselection extra";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let handle = source_registered_handle_binding_at(source, &analysis, at(source, "::set"))
        .expect("whole original setter");
    assert_eq!(handle.variable_input().bytes(), b"lb");
    assert_eq!(handle.setter().original_words().len(), 3);
    assert_eq!(handle.instance().factory().original_words().len(), 2);
    assert_eq!(
        handle
            .original_operand()
            .executable_parts()
            .all_parts()
            .filter(|part| matches!(part.part, tcl_lexer::ExecutablePart::Command { .. }))
            .count(),
        1
    );
    let words = source_registered_instance_words_at(source, &analysis, at(source, "$lb"))
        .expect("same actual handle source binding");
    let context = analysis.resolved_input.as_ref().unwrap().context_registry();
    assert_eq!(words.handle_binding(), Some(&handle));
    assert_eq!(
        words.with_source_schema(&context, |schema| schema
            .facts()
            .arity_accepts_frozen_arguments()),
        Some(Some(false))
    );
    assert!(words.obligations().contains(
        &tcl_binding::command_binding::SourceCommandTransitionObligation::RegisteredHandleBindingApplicability
    ));
}

#[test]
fn original_registered_instance_refuses_known_replacement_deletion_and_unowned_factory() {
    crate::install_surfaces();
    // naming.source.original-registered-instance-words
    // docs/design/analysis/name-resolution-proofs/source-original-registered-instance-words.md
    for source in [
        "package require Tk; proc ttk::treeview {args} {}; ttk::treeview .t; .t bogus",
        "package require Tk; ttk::treeview .t; proc .t {args} {}; .t bogus",
        "package require Tk; ttk::treeview .t; rename .t {}; .t bogus",
        "package require Tk; ttk::treeview $name; .t bogus",
        "package require Tk; set lb [listbox .l]; set lb other; $lb bogus",
        "package require Tk; interp alias {} keep {} set lb [listbox .l]; keep; $lb bogus",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let offset = source.rfind(';').unwrap() + 2;
        assert!(
            source_registered_instance_words_at(source, &analysis, u32::try_from(offset).unwrap())
                .is_none(),
            "{source}"
        );
    }
    let source = "package require Tk; ttk::treeview .t; .t {*}$method";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let words =
        source_registered_instance_words_at(source, &analysis, at(source, ".t {*}")).unwrap();
    let context = analysis.resolved_input.as_ref().unwrap().context_registry();
    assert!(words.method_selection(&context).is_none());
    assert!(words.exact_argument_count().is_none());
}
#[test]
fn original_registered_instance_unknown_mutation_retains_only_conditional_factory_advice() {
    crate::install_surfaces();
    // naming.source.original-registered-instance-words
    // docs/design/analysis/name-resolution-proofs/source-original-registered-instance-words.md
    // The original factory remains source advice; no current widget or command is proved.
    let source = "package require Tk; ttk::treeview .t; eval $script; .t bogus";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let words = source_registered_instance_words_at(source, &analysis, at(source, ".t bogus"))
        .expect("conditional original factory survives unknown source widening");
    assert_eq!(words.instance().factory().command(), "ttk::treeview");
    assert_eq!(words.instance().name_input().unwrap().bytes(), b".t");
    assert_eq!(words.original_words().len(), 2);
    assert!(words.handle_binding().is_none());
    assert!(words.obligations().contains(
        &tcl_binding::command_binding::SourceCommandTransitionObligation::UnknownEarlierMutation
    ));
    assert!(words.obligations().contains(
        &tcl_binding::command_binding::SourceCommandTransitionObligation::UnavailableActualLookup
    ));
    let source = "package require Tk; set lb [listbox .l]; eval $script; $lb bogus";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert!(
        source_registered_instance_words_at(source, &analysis, at(source, "$lb bogus")).is_none()
    );
}

#[test]
fn original_registered_instance_keeps_factory_argv_alias_move_and_method_prefix() {
    crate::install_surfaces();
    // naming.source.original-registered-instance-words
    // docs/design/analysis/name-resolution-proofs/source-original-registered-instance-words.md
    let source = "package require Tk; rename ttk::treeview make; make .t; rename .t .held; interp alias {} dispatch {} .held; dispatch mov onlyone";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let words = source_registered_instance_words_at(source, &analysis, at(source, "dispatch mov"))
        .expect("selected actual source factory");
    let context = analysis.resolved_input.as_ref().unwrap().context_registry();
    assert_eq!(words.instance().factory().command(), "ttk::treeview");
    assert_eq!(words.instance().name_input().unwrap().bytes(), b".t");
    assert_eq!(
        words.instance().source_slot().unwrap().simple.as_bytes(),
        b".held"
    );
    assert_eq!(words.instance().lineage().len(), 2);
    assert_eq!(words.original_words().len(), 3);
    assert_eq!(words.argument_bytes(0), Some(&b"mov"[..]));
    assert_eq!(
        words.method_selection(&context).unwrap().unique(),
        Some("move")
    );
    assert_eq!(
        words.with_source_schema(&context, |schema| schema
            .facts()
            .arity_accepts_frozen_arguments()),
        Some(Some(false))
    );
    assert!(
        words.obligations().contains(
            &tcl_binding::command_binding::SourceCommandTransitionObligation::RegisteredFactoryApplicability
        )
    );
    assert!(
        source_registered_instance_words_at(
            &source.replace("onlyone", "other"),
            &analysis,
            at(source, "dispatch mov")
        )
        .is_none()
    );
    let mut changed = words.original_words().to_vec();
    changed.pop();
}
