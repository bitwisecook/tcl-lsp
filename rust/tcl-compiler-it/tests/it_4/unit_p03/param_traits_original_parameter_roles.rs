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

//! Moved from `tcl-compiler/src/analyser/param_traits/tests/original_parameter_roles.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashMap;
use std::collections::HashSet;
use tcl_diagnostics::analyser::param_traits::TraitScanEnv;
use tcl_diagnostics::analyser::param_traits::infer_param_traits;
use tcl_diagnostics::analyser::param_traits::infer_param_traits_deep;
use tcl_lexer::LexerConfig;
use tcl_model::procedure::*;
use tcl_registry::CommandRegistry;
use tcl_registry::model::DocumentCommandSurface;
use tcl_source::segment::segment_commands_with_offset_and_config;

/// Retain an uncalled declaration with its exact formals and body source.
/// Successful own-body advice requires this receipt; no caller is invented.
fn infer(params: &[&str], body: &str) -> HashMap<String, HashSet<ProcArgTrait>> {
    infer_owned(params, body, false)
}

fn infer_owned(params: &[&str], body: &str, deep: bool) -> HashMap<String, HashSet<ProcArgTrait>> {
    with_receipt(params, body, |env| {
        if deep {
            infer_param_traits_deep(params, body, env)
        } else {
            infer_param_traits(params, body, env)
        }
    })
}

/// Run `scan` over the receipt [`infer`] retains for `body` declared with
/// exactly `params` as its formals.
fn with_receipt<R>(params: &[&str], body: &str, scan: impl FnOnce(TraitScanEnv<'_>) -> R) -> R {
    let registry = CommandRegistry::build_default();
    let formals = tcl_syntax::list::join_list(params);
    let source = tcl_syntax::list::join_list(["proc", "__trait_probe", &formals, body]);
    let identities = tcl_binding::realm::document_realm_bindings(
        &source,
        tcl_dialect::DialectProfile::find("tcl9.0").unwrap(),
        registry.facts(),
    );
    let command = segment_commands_with_offset_and_config(&source, 0, LexerConfig::default())
        .pop()
        .unwrap();
    let script = identities
        .executed_script_for_word(command.argv.last().unwrap().span)
        .unwrap();
    assert_eq!(script.text.try_text().unwrap(), body);
    scan(TraitScanEnv {
        surface: DocumentCommandSurface::new(registry.facts(), None),
        config: LexerConfig::default(),
        identities: &identities,
        executed_source: Some(script),
        original_logical_body: None,
    })
}

#[test]
fn original_logical_parameter_roles_preserve_actual_body_lookup_barriers() {
    crate::install_surfaces();
    for source in [
        "proc reader {name} {unknown_effect; set $name 1}",
        "proc set {args} {}; proc reader {name} {set $name 1}",
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
        let record = analysis
            .original_procedure_declarations()
            .find(|record| record.metadata().name == "reader")
            .unwrap();
        assert!(record.metadata().param_traits.is_empty(), "{source}");
    }
}

#[test]
fn replaced_formal_does_not_represent_its_incoming_value() {
    crate::install_surfaces();
    let replaced = infer(&["body"], "set body {}; eval $body");
    assert!(
        !replaced
            .get("body")
            .is_some_and(|traits| traits.contains(&ProcArgTrait::Eval))
    );
    let copied = infer(&["body"], "set local $body; set body {}; eval $local");
    assert!(
        copied
            .get("body")
            .is_some_and(|traits| traits.contains(&ProcArgTrait::Eval))
    );
}

#[test]
fn callback_mutations_follow_the_actual_selected_cell() {
    crate::install_surfaces();
    let helper = "proc replace {name} {upvar 1 $name local; set local {}};";
    let replaced = infer(
        &["body"],
        &format!("{helper} set local $body; replace local; eval $local"),
    );
    assert!(
        !replaced
            .get("body")
            .is_some_and(|traits| traits.contains(&ProcArgTrait::Eval))
    );
    let untouched = infer(
        &["body"],
        &format!("{helper} set local $body; replace body; eval $local"),
    );
    assert!(
        untouched
            .get("body")
            .is_some_and(|traits| traits.contains(&ProcArgTrait::Eval))
    );
}

#[test]
fn iteration_binding_retires_the_original_formal_input() {
    crate::install_surfaces();
    let replaced = infer_owned(&["body"], "foreach body {{}} {eval $body}", true);
    assert!(
        !replaced
            .get("body")
            .is_some_and(|traits| traits.contains(&ProcArgTrait::Eval))
    );
    let untouched = infer_owned(&["body"], "foreach other {{}} {eval $body}", true);
    assert!(
        untouched
            .get("body")
            .is_some_and(|traits| traits.contains(&ProcArgTrait::Eval))
    );
}

#[test]
fn original_formal_reads_preserve_literal_variable_names() {
    crate::install_surfaces();
    for (name, reference) in [("a$b", "${a$b}"), ("1", "$1"), ("é", "${é}")] {
        let body = format!("eval {reference}");
        let result = infer(&[name], &body);
        assert!(
            result
                .get(name)
                .is_some_and(|traits| traits.contains(&ProcArgTrait::Eval)),
            "{name:?}: {result:?}"
        );
    }
}

#[test]
fn nested_command_reads_do_not_name_the_outer_argument() {
    crate::install_surfaces();
    let result = infer(&["body"], "set [string length $body] 1");
    assert!(
        !result
            .get("body")
            .is_some_and(|traits| traits.contains(&ProcArgTrait::DynamicNameLocal))
    );
}
