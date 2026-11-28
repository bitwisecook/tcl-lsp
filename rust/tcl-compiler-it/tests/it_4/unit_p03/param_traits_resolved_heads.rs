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

//! Moved from `tcl-compiler/src/analyser/param_traits/tests/resolved_heads.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashMap;
use std::collections::HashSet;
use tcl_compiler::analyser::param_traits::TraitScanEnv;
use tcl_compiler::analyser::param_traits::infer_param_traits;
use tcl_compiler::analyser::types::*;
use tcl_dialect::model::Provenance;
use tcl_lexer::LexerConfig;
use tcl_registry::ArgRole;
use tcl_registry::CommandRegistry;
use tcl_registry::model::DocumentCommandSurface;
use tcl_registry::model::{DeclaredArgument, DeclaredCommand, DeclaredSurface};
use tcl_source::segment::segment_commands_with_offset_and_config;

fn traits_under(prelude: &str, body: &str) -> HashMap<String, HashSet<ProcArgTrait>> {
    let registry = CommandRegistry::build_default();
    let (identities, body_span) = realm_for_body(prelude, body);
    infer_param_traits(
        &["body", "v"],
        body,
        TraitScanEnv {
            surface: DocumentCommandSurface::new(&registry, None),
            config: LexerConfig::default(),
            identities: &identities,
            executed_source: identities.executed_script_for_word(body_span),
            original_logical_body: None,
        },
    )
}

fn is_eval(traits: &HashMap<String, HashSet<ProcArgTrait>>) -> bool {
    traits
        .get("body")
        .is_some_and(|s| s.contains(&ProcArgTrait::Eval))
}

fn assert_trait(
    traits: &HashMap<String, HashSet<ProcArgTrait>>,
    param: &str,
    expected: ProcArgTrait,
) {
    let set = traits
        .get(param)
        .unwrap_or_else(|| panic!("no traits for {param}"));
    assert!(
        set.contains(&expected),
        "{param}: expected {expected:?}, got {set:?}",
    );
}

fn make_declarations(commands: Vec<DeclaredCommand>) -> DeclaredSurface {
    let mut surface = DeclaredSurface::new();
    for command in commands {
        surface.declare(command);
    }
    surface
}

fn stub_sig(name: &str, args: &[(&str, ArgRole)]) -> DeclaredCommand {
    DeclaredCommand::new(
        name.to_string(),
        args.iter()
            .map(|(n, r)| DeclaredArgument {
                name: (*n).to_string(),
                role: *r,
                optional: false,
            })
            .collect(),
        Provenance::Document,
    )
}

/// Trait inference must resolve a command head's *effective identity*, not
/// its written spelling.
///
/// tclsh oracle (8.6.16 and 9.0.4, byte-identical): `interp alias {} run
/// {} eval` makes `run $body` evaluate `$body`; `rename eval run` moves it
/// and leaves `eval` gone; a top-level `proc eval …` takes the name over,
/// so `eval $body` no longer evaluates anything.
///
/// The environment carries the *document's* facts while the scan reads a
/// *proc body*, which is exactly the shape the analyser threads.
fn realm_for_body(
    prelude: &str,
    body: &str,
) -> (tcl_compiler::realm::CommandBindingRealm, tcl_lexer::Span) {
    let source = format!("{prelude}proc __trait_probe {{body v}} {{{body}}}");
    let registry = CommandRegistry::build_default();
    let identities = tcl_compiler::realm::document_realm_bindings(
        &source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        &registry,
    );
    let segments = segment_commands_with_offset_and_config(&source, 0, LexerConfig::default());
    let body_span = segments.last().unwrap().argv.last().unwrap().span;
    (identities, body_span)
}

#[test]
fn declarations_shallow_surface_the_declared_body_role() {
    crate::install_surfaces();
    // `my_eval` isn't in the catalogue, but the document
    // declares its arg-0 as `body`.  An invocation
    // `my_eval $script` should therefore surface `Body` on
    // the `script` param.
    let declared = make_declarations(vec![stub_sig("my_eval", &[("script", ArgRole::Body)])]);
    let registry = CommandRegistry::build_default();
    let traits = infer_param_traits(
        &["script"],
        "my_eval $script",
        TraitScanEnv {
            surface: DocumentCommandSurface::new(&registry, Some(&declared)),
            config: LexerConfig::default(),
            identities: tcl_compiler::realm::CommandBindingRealm::none(),
            executed_source: None,
            original_logical_body: None,
        },
    );
    assert_trait(&traits, "script", ProcArgTrait::Body);
}

#[test]
fn declarations_shallow_surface_the_declared_var_write_role() {
    crate::install_surfaces();
    // A declared `VarWrite` on a bare `$param` substitution
    // surfaces the callee-local DynamicNameLocal refinement.
    let declared = make_declarations(vec![stub_sig(
        "with_var",
        &[("varName", ArgRole::VarWrite), ("value", ArgRole::Value)],
    )]);
    let registry = CommandRegistry::build_default();
    let traits = infer_param_traits(
        &["v"],
        "with_var $v 42",
        TraitScanEnv {
            surface: DocumentCommandSurface::new(&registry, Some(&declared)),
            config: LexerConfig::default(),
            identities: tcl_compiler::realm::CommandBindingRealm::none(),
            executed_source: None,
            original_logical_body: None,
        },
    );
    // A declared `VarWrite` role on a bare `$v` substitution is the same
    // callee-local dynamic-name shape as `set $v …` — refined to
    // DynamicNameLocal (+ VarRead), not a caller-frame VarWrite.
    assert_trait(&traits, "v", ProcArgTrait::DynamicNameLocal);
    assert_trait(&traits, "v", ProcArgTrait::VarRead);
}

#[test]
fn param_traits_follow_an_aliased_head() {
    crate::install_surfaces();
    assert!(is_eval(&traits_under(
        "interp alias {} run {} eval\n",
        "run $body"
    )));
    // The `::`-qualified spelling of the alias classifies alike.
    assert!(is_eval(&traits_under(
        "interp alias {} run {} eval\n",
        "::run $body"
    )));
    // Guard: an unbound `run` evaluates nothing.
    assert!(!is_eval(&traits_under("set y 1\n", "run $body")));
}

#[test]
fn param_traits_follow_a_renamed_head() {
    crate::install_surfaces();
    assert!(is_eval(&traits_under("rename eval run\n", "run $body")));
    assert!(
        !is_eval(&traits_under("rename eval run\n", "eval $body")),
        "a renamed-away `eval` must not keep the built-in's grammar"
    );
}

#[test]
fn param_traits_abstain_for_a_builtin_shadowed_by_a_user_proc() {
    crate::install_surfaces();
    assert!(
        !is_eval(&traits_under("proc eval {s} { return $s }\n", "eval $body")),
        "a user `proc eval` takes the name over; its argument is not a script"
    );
    // Guard: the unshadowed built-in still records the trait.
    assert!(is_eval(&traits_under("set y 1\n", "eval $body")));
}

#[test]
fn param_traits_abstain_for_a_dynamic_binding() {
    crate::install_surfaces();
    assert!(
        !is_eval(&traits_under("rename $old run\n", "run $body")),
        "a dynamic rename must not make `run` an evaluator"
    );
    assert!(
        !is_eval(&traits_under("rename $old run\n", "eval $body")),
        "the unknown source may be eval, so its later evaluator identity is unresolved"
    );
    assert!(
        is_eval(&traits_under("rename puts output\n", "eval $body")),
        "a proved unrelated rename preserves the evaluator binding"
    );
}

#[test]
fn conditional_own_body_traits_reach_whole_and_per_item_proc_consumers() {
    crate::install_surfaces();
    let source = "proc p {body} {set local $body; eval $local}";
    let mut analyser = tcl_compiler::analyser::Analyser::new();
    let whole = analyser.analyse(source, "tcl8.6");
    let mut analyser = tcl_compiler::analyser::Analyser::new();
    let per_item = analyser.analyse_per_item(source, "tcl8.6");
    for result in [whole, per_item] {
        let procedure = result.all_procs.get("::p").expect("original declaration");
        assert_trait(&procedure.param_traits, "body", ProcArgTrait::Eval);
        assert!(procedure.caller_frame_params.is_empty());
        assert!(procedure.caller_frame_literals.is_empty());
    }
}

#[test]
fn declared_roles_cannot_restore_a_replaced_or_opaque_slot() {
    crate::install_surfaces();
    let declared = make_declarations(vec![stub_sig("my_eval", &[("script", ArgRole::Body)])]);
    let registry = CommandRegistry::build_default();
    for prelude in [
        "proc my_eval args {return ordinary};",
        "rename $old output;",
    ] {
        let body = "my_eval $body";
        let (identities, span) = realm_for_body(prelude, body);
        let traits = infer_param_traits(
            &["body"],
            body,
            TraitScanEnv {
                surface: DocumentCommandSurface::new(&registry, Some(&declared)),
                config: LexerConfig::default(),
                identities: &identities,
                executed_source: identities.executed_script_for_word(span),
                original_logical_body: None,
            },
        );
        assert!(
            !traits
                .get("body")
                .is_some_and(|traits| traits.contains(&ProcArgTrait::Body)),
            "{prelude}"
        );
    }
}
