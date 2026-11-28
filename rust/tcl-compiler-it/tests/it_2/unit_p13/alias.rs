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

//! Moved from `tcl-compiler/src/alias.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::alias::*;
use tcl_registry::CommandBindingTransition;
use tcl_registry::{CommandRegistry, TransitionSubject};

/// Test helper: the transitions a `head args…` source call establishes.
fn transitions(head: &str, args: &[&str]) -> Vec<CommandBindingTransition> {
    let registry = CommandRegistry::build_default();
    let owned: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    command_table_transitions(&registry, head, &owned)
        .command_bindings()
        .cloned()
        .collect()
}

fn literal(subject: &TransitionSubject) -> Option<&str> {
    subject.literal()
}

/// A `SpecTcl` pack may stamp `CommandTableEffect::CreatesAliases` on a
/// command whose words are nothing like `interp alias` — the tcllib draft
/// does it on `struct::tree` and `struct::graph`, which build their handle
/// through `interp alias` internally. The stock resolver must read that as
/// "no alias stated" rather than inventing one out of the command's own
/// arguments; before the shape guard the consumer-side detector aborted a
/// debug build outright (`tcl-spectcl-it/tests/spec_corpus.rs` caught it).
#[test]
fn a_call_that_is_not_interp_alias_shaped_states_no_alias() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for args in [
        vec![
            "myTree".to_string(),
            String::new(),
            "x".into(),
            String::new(),
        ],
        vec![
            "myGraph".to_string(),
            String::new(),
            "g".into(),
            String::new(),
            "puts".into(),
        ],
    ] {
        let stated = tcl_registry::CommandTableEffect::CreatesAliases
            .transitions()
            .resolve(tcl_registry::InvocationArguments::literals(
                &args.iter().map(String::as_str).collect::<Vec<_>>(),
            ));
        assert!(
            stated.command_bindings().next().is_none(),
            "a non-`interp alias`-shaped call states no alias: {args:?}",
        );
    }
    // And a genuinely unknown head states nothing at all.
    assert!(
        command_table_transitions(&registry, "myTree", &[String::new()])
            .command_bindings()
            .next()
            .is_none()
    );
}

#[test]
fn a_deleting_alias_in_a_foreign_interpreter_is_stated_as_foreign() {
    crate::install_surfaces();
    let facts = transitions("interp", &["alias", "slave", "bar", ""]);
    let [CommandBindingTransition::Delete { interpreter, name }] = facts.as_slice() else {
        panic!("one delete, got {facts:?}");
    };
    assert!(!is_current_interpreter(
        interpreter
            .as_ref()
            .expect("an alias delete names its interpreter")
    ));
    assert_eq!(literal(name), Some("bar"));
}

#[test]
fn a_dynamic_alias_name_is_a_typed_unknown() {
    crate::install_surfaces();
    let facts = transitions("interp", &["alias", "", "$name", "", "eval"]);
    let [CommandBindingTransition::Alias { alias, .. }] = facts.as_slice() else {
        panic!("one alias fact, got {facts:?}");
    };
    assert_eq!(literal(alias), None);
}

#[test]
fn a_dynamic_alias_target_is_a_typed_unknown_not_a_source_spelling() {
    crate::install_surfaces();
    // `interp alias {} myEval {} $target` — the true target isn't known
    // statically; the subject must never carry the literal string
    // `"$target"`, which would silently map `myEval` onto a
    // never-registered command name.
    let facts = transitions("interp", &["alias", "", "myEval", "", "$target"]);
    let [CommandBindingTransition::Alias { alias, target, .. }] = facts.as_slice() else {
        panic!("one alias fact, got {facts:?}");
    };
    assert_eq!(literal(alias), Some("myEval"));
    assert_eq!(literal(target), None);
}

#[test]
fn a_dynamic_rename_operand_is_a_typed_unknown_at_either_end() {
    crate::install_surfaces();
    // `rename $old eval` / `rename eval myEval[x]` — the true name isn't
    // known statically, so no consumer may read the source spelling as a
    // command name. A dynamic *source* still states the move (the
    // destination is known); a dynamic *destination* makes the whole
    // shape unknown, because an empty destination would have been a
    // deletion instead.
    let facts = transitions("rename", &["$old", "eval"]);
    let [CommandBindingTransition::Move { from, to }] = facts.as_slice() else {
        panic!("one move, got {facts:?}");
    };
    assert_eq!(literal(from), None);
    assert_eq!(literal(to), Some("eval"));

    let facts = transitions("rename", &["eval", "myEval[x]"]);
    let [CommandBindingTransition::Unknown { operands }] = facts.as_slice() else {
        panic!("one unknown, got {facts:?}");
    };
    assert_eq!(literal(&operands[0]), Some("eval"));
    assert_eq!(literal(&operands[1]), None);
}

#[test]
fn a_foreign_source_interpreter_is_stated_as_such() {
    crate::install_surfaces();
    // `interp alias slave x {} y` binds a name in a child interpreter;
    // the fact records which, and the consumer decides.
    let facts = transitions("interp", &["alias", "slave", "x", "", "y"]);
    let [
        CommandBindingTransition::Alias {
            source_interpreter, ..
        },
    ] = facts.as_slice()
    else {
        panic!("one alias fact, got {facts:?}");
    };
    assert!(!is_current_interpreter(source_interpreter));
}

#[test]
fn a_qualified_rename_target_keeps_its_global_root() {
    crate::install_surfaces();
    let facts = transitions("rename", &["eval", "::ns::myEval"]);
    let [CommandBindingTransition::Move { to, .. }] = facts.as_slice() else {
        panic!("one move, got {facts:?}");
    };
    assert_eq!(literal(to), Some("::ns::myEval"));
}

#[test]
fn a_wrong_arity_rename_states_nothing() {
    crate::install_surfaces();
    // Any arity but two is `wrong # args`, which moves nothing.
    assert_eq!(
        transitions("rename", &["eval"]),
        [] as [tcl_registry::CommandBindingTransition; 0]
    );
    assert_eq!(
        transitions("rename", &[]),
        [] as [tcl_registry::CommandBindingTransition; 0]
    );
    assert_eq!(
        transitions("rename", &["a", "b", "c"]),
        [] as [tcl_registry::CommandBindingTransition; 0]
    );
}

#[test]
fn interp_alias_creation_states_the_alias_with_its_baked_arguments() {
    crate::install_surfaces();
    let facts = transitions(
        "interp",
        &["alias", "", "myalias", "", "puts", "-nonewline"],
    );
    let [
        CommandBindingTransition::Alias {
            source_interpreter,
            alias,
            target_interpreter,
            target,
            arguments,
            ..
        },
    ] = facts.as_slice()
    else {
        panic!("one alias fact, got {facts:?}");
    };
    assert!(is_current_interpreter(source_interpreter));
    assert!(is_current_interpreter(target_interpreter));
    assert_eq!(literal(alias), Some("myalias"));
    assert_eq!(literal(target), Some("puts"));
    assert_eq!(arguments.len(), 1);
    assert_eq!(literal(&arguments[0]), Some("-nonewline"));
}

#[test]
fn rename_states_a_move_of_both_names() {
    crate::install_surfaces();
    let facts = transitions("rename", &["eval", "myEval"]);
    let [CommandBindingTransition::Move { from, to }] = facts.as_slice() else {
        panic!("one move, got {facts:?}");
    };
    assert_eq!(literal(from), Some("eval"));
    assert_eq!(literal(to), Some("myEval"));
}

#[test]
fn renaming_to_the_empty_name_is_a_deletion_not_a_move() {
    crate::install_surfaces();
    let facts = transitions("rename", &["eval", ""]);
    let [
        CommandBindingTransition::Delete {
            interpreter: None,
            name,
        },
    ] = facts.as_slice()
    else {
        panic!("one delete, got {facts:?}");
    };
    assert_eq!(literal(name), Some("eval"));
}

#[test]
fn the_four_word_alias_form_deletes_and_the_three_word_form_queries() {
    crate::install_surfaces();
    let facts = transitions("interp", &["alias", "", "bar", ""]);
    let [CommandBindingTransition::Delete { interpreter, name }] = facts.as_slice() else {
        panic!("one delete, got {facts:?}");
    };
    assert!(is_current_interpreter(
        interpreter
            .as_ref()
            .expect("an alias delete names its interpreter")
    ));
    assert_eq!(literal(name), Some("bar"));

    // Only two words after `alias` — a query, which deletes nothing.
    assert_eq!(
        transitions("interp", &["alias", "", "bar"]),
        [] as [tcl_registry::CommandBindingTransition; 0]
    );
    // Five words — a creation, not a deletion.
    assert!(matches!(
        transitions("interp", &["alias", "", "bar", "", "foo"]).as_slice(),
        [CommandBindingTransition::Alias { .. }]
    ));
}
