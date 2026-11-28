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

//! Traits through declared stubs and resolved heads: document declarations, aliases, renames, shadowed built-ins and positioned bodies.

use super::*;

#[test]
pub(super) fn declarations_deep_recurse_through_declared_body_args() {
    // The document declares `my_loop`'s arg-1 as a body.
    // Without the declaration the deep pass can't see that
    // `my_loop { uplevel 1 $body }` carries an Eval inside.
    // With it the pass descends into the brace and surfaces
    // the Eval.
    let declared = make_declarations(vec![stub_sig(
        "my_loop",
        &[("count", ArgRole::Value), ("body", ArgRole::Body)],
    )]);
    let registry = CommandRegistry::build_default();
    let body = "my_loop 5 { uplevel 1 $script }";
    // Sanity: without the declaration, the deep pass misses
    // the nested Eval because `my_loop` isn't recognised.
    let undeclared = infer_param_traits_deep(
        &["script"],
        body,
        env_for(&registry, LexerConfig::default()),
    );
    assert!(
        !undeclared
            .get("script")
            .is_some_and(|s| s.contains(&ProcArgTrait::Eval)),
        "undeclared, my_loop's body shouldn't be recognised, got {undeclared:?}",
    );
    // With the declaration, the recursion fires.
    let with_declaration = infer_param_traits_deep(
        &["script"],
        body,
        TraitScanEnv {
            surface: DocumentCommandSurface::new(&registry, Some(&declared)),
            config: LexerConfig::default(),
            identities: crate::realm::CommandBindingRealm::none(),
            executed_source: None,
            original_logical_body: None,
        },
    );
    assert_trait(&with_declaration, "script", ProcArgTrait::Eval);
}

#[test]
fn declarations_do_not_disturb_catalogue_resolution() {
    // A declaration covering `my_thing` mustn't shadow any
    // catalogue command.  A shipped `foreach` invocation
    // still records its `LoopList` / `Body` traits through the
    // catalogue path even when an unrelated document
    // declaration is active.
    let declared = make_declarations(vec![stub_sig("my_thing", &[("a", ArgRole::Body)])]);
    let registry = CommandRegistry::build_default();
    let traits = infer_param_traits(
        &["items", "body"],
        "foreach x $items $body",
        env_with_declarations(&registry, &declared),
    );
    assert_trait(&traits, "items", ProcArgTrait::LoopList);
    assert_trait(&traits, "body", ProcArgTrait::Body);
}

#[test]
fn no_declarations_matches_an_empty_declaration_set() {
    // An empty declaration set should produce the same result as
    // `None` — a document that declares nothing is exactly the
    // catalogue.
    let registry = CommandRegistry::build_default();
    let body = "foreach x {1 2 3} $body";
    let none = infer_param_traits(&["body"], body, env_for(&registry, LexerConfig::default()));
    let declared = DeclaredSurface::new();
    let empty = infer_param_traits(&["body"], body, env_with_declarations(&registry, &declared));
    assert_eq!(none, empty);
}

#[test]
fn positioned_own_body_tracks_local_symbolic_copy_without_a_caller() {
    let source = "proc p {body} {set local $body; eval $local}";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let identities = crate::realm::document_realm_bindings(
        source,
        tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
        registry,
    );
    let command = segment_commands_with_offset_and_config(source, 0, LexerConfig::default())
        .pop()
        .unwrap();
    let script = identities
        .executed_script_for_word(command.argv.last().unwrap().span)
        .unwrap();
    let env = TraitScanEnv {
        surface: DocumentCommandSurface::new(registry, None),
        config: LexerConfig::default(),
        identities: &identities,
        executed_source: Some(script),
        original_logical_body: None,
    };
    let traits = infer_param_traits(&["body"], script.try_text().unwrap(), env);
    assert_trait(&traits, "body", ProcArgTrait::Eval);
    assert!(caller_frame_upvar_params(&["body"], script.try_text().unwrap(), env).is_empty());
    assert!(caller_frame_literal_targets(script.try_text().unwrap(), env).is_empty());
    let bare = infer_param_traits(
        &["body"],
        script.try_text().unwrap(),
        env_for(registry, LexerConfig::default()),
    );
    assert!(
        !bare
            .get("body")
            .is_some_and(|traits| traits.contains(&ProcArgTrait::Eval))
    );
}

#[test]
fn declaration_retains_symbolic_caller_name_without_caller_identity() {
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let declaration = "proc p {v} {upvar 1 $v alias; set alias 1}";
    for (called, source) in [
        (false, declaration.to_owned()),
        (true, format!("{declaration}; p target")),
    ] {
        let identities = crate::realm::document_realm_bindings(
            &source,
            tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
            registry,
        );
        let commands = segment_commands_with_offset_and_config(&source, 0, LexerConfig::default());
        let script = identities
            .executed_script_for_word(commands[0].argv.last().unwrap().span)
            .unwrap();
        let env = TraitScanEnv {
            surface: DocumentCommandSurface::new(registry, None),
            config: LexerConfig::default(),
            identities: &identities,
            executed_source: Some(script),
            original_logical_body: None,
        };
        assert!(caller_frame_upvar_params(&["v"], script.try_text().unwrap(), env).contains("v"));
        assert_eq!(env.has_actual_procedure_entry(), called);
        assert!(caller_frame_literal_targets(script.try_text().unwrap(), env).is_empty());
    }
}
