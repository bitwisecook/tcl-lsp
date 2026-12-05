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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/source_procedure.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::registry_invocation::source_structure::source_registered_instance_words_at;
use tcl_diagnostics::analyser::state::Analyser;

#[test]
fn source_procedure_calls_retain_actual_horizon_and_unentered_caller_body() {
    crate::install_surfaces();
    let source = "proc target {} {}; proc owner {} {target}; owner; rename target held";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let offset = u32::try_from(source.find("{target}").unwrap() + 1).unwrap();
    let call =
        tcl_binding::registry_invocation::source_structure::source_original_procedure_call_at(
            source, &analysis, offset,
        )
        .expect("actual source call before later rename");
    assert_eq!(
        call.declaration(&analysis).unwrap().name_input().bytes(),
        b"target"
    );
    assert_eq!(
        call.caller_declaration(&analysis)
            .unwrap()
            .name_input()
            .bytes(),
        b"owner"
    );
    let body = call
        .caller_body()
        .expect("authentic owner body without entry");
    assert_eq!(&source[body.content_span().as_range()], "target");
    assert_ne!(call.declaration_advice().obligations(), []);
    assert!(analysis.original_completed_command_world().is_none());
    assert!(
        tcl_binding::registry_invocation::source_structure::source_original_procedure_call_at(
            &source.replace("held", "gone"),
            &analysis,
            offset,
        )
        .is_none()
    );
    let independent = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    assert!(call.declaration(&independent).is_none());
    assert!(call.caller_declaration(&independent).is_none());
    let foreign = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl9.0");
    assert!(call.declaration(&foreign).is_none());
}

#[test]
fn original_future_procedure_joins_later_current_factory_with_authentic_parent_body() {
    crate::install_surfaces();
    // naming.source.original-future-procedure-body
    // docs/design/analysis/name-resolution-proofs/source-original-future-procedure-body.md
    for source in [
        "proc touch {} {.t bogus}; ttk::treeview .t; touch",
        "ttk::treeview .t; proc touch {} {.t bogus}; touch",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let offset = u32::try_from(source.find(".t bogus").unwrap()).unwrap();
        let receipt = source_registered_instance_words_at(source, &analysis, offset).expect(source);
        let body = receipt.source_body().expect("authentic deferred parent");
        assert_eq!(body.original_container().span().start(), offset - 1);
        assert_eq!(receipt.instance().factory().command(), "ttk::treeview");
        assert!(receipt.obligations().contains(&tcl_binding::command_binding::SourceCommandTransitionObligation::OriginalProcedureBodyApplicability));
        assert!(
            source_registered_instance_words_at(
                &source.replace("bogus", "other"),
                &analysis,
                offset
            )
            .is_none()
        );
    }
}

#[test]
fn original_uncalled_procedure_uses_authentic_final_source_graph_without_call_or_frame() {
    crate::install_surfaces();
    // naming.source.original-future-procedure-body
    // docs/design/analysis/name-resolution-proofs/source-original-future-procedure-body.md
    for source in [
        "proc p {} {C new one}; oo::class create C {constructor {x y} { }}",
        "oo::class create C {constructor {x y} { }}; proc p {} {C new one}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let offset = u32::try_from(source.find("C new one").unwrap()).unwrap();
        let call = tcl_binding::registry_invocation::source_structure::source_constructor_call_at(
            source, &analysis, offset,
        )
        .expect(source);
        assert!(call.original_source_body().is_some());
        assert!(call.obligations().contains(&tcl_binding::command_binding::SourceCommandTransitionObligation::FutureOriginalProcedureSourceApplicability));
        assert_eq!(
            call.class_declaration()
                .source_class(&analysis)
                .unwrap()
                .name_input()
                .bytes(),
            b"C"
        );
        assert_eq!(call.original_words()[0].span().start(), offset);
        assert_eq!(
            call.constructor_shape(&analysis)
                .unwrap()
                .constructor_args_from(),
            1
        );
    }
    for source in [
        "proc p {} {C new one}; oo::class create C {}; rename p {}",
        "proc p {} {C new one}; oo::class create C {}; proc p {} {}",
        "proc p {} {C new one}; oo::class create C {}; rename C {}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let offset = u32::try_from(source.find("C new one").unwrap()).unwrap();
        assert!(
            tcl_binding::registry_invocation::source_structure::source_constructor_call_at(
                source, &analysis, offset
            )
            .is_none(),
            "{source}"
        );
    }
}

#[test]
fn original_future_procedure_refuses_known_replacement_deletion_and_malformed_formals() {
    crate::install_surfaces();
    // naming.source.original-future-procedure-body
    // docs/design/analysis/name-resolution-proofs/source-original-future-procedure-body.md
    for source in [
        "proc touch {} {.t bogus}; ttk::treeview .t; proc touch {} {}; touch",
        "proc touch {} {.t bogus}; ttk::treeview .t; rename touch {}; touch",
        "proc touch {{a b c}} {.t bogus}; ttk::treeview .t; touch",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let offset = u32::try_from(source.find(".t bogus").unwrap()).unwrap();
        assert!(
            source_registered_instance_words_at(source, &analysis, offset).is_none(),
            "{source}"
        );
    }
}

#[test]
fn original_future_procedure_local_handle_does_not_borrow_parent_value_or_escape_branch() {
    crate::install_surfaces();
    // naming.source.original-future-procedure-body
    // docs/design/analysis/name-resolution-proofs/source-original-future-procedure-body.md
    let source = "package require Tk; set lb [listbox .l]; proc p {} {$lb bogus}; p";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let offset = u32::try_from(source.find("$lb bogus").unwrap()).unwrap();
    assert!(source_registered_instance_words_at(source, &analysis, offset).is_none());
    let source =
        "package require Tk; proc p {} {set local [listbox .new]; $local bogus}; p; $local bogus";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let inside = u32::try_from(source.find("$local bogus").unwrap()).unwrap();
    let outside = u32::try_from(source.rfind("$local bogus").unwrap()).unwrap();
    assert!(
        source_registered_instance_words_at(source, &analysis, inside)
            .unwrap()
            .source_body()
            .is_some()
    );
    assert!(source_registered_instance_words_at(source, &analysis, outside).is_none());
}
