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

use tcl_dialect::model::{Family, SurfaceLayer};
use tcl_lsp_core::oo_body::{HeadWords, next_definition_grammar, outer_definition_grammar};
use tcl_registry::{CommandRegistry, definer::TCLOO_GRAMMAR};

fn registry() -> CommandRegistry {
    let mut r = CommandRegistry::build_default();
    r.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    r
}

#[test]
fn metaclass_create_bodies_are_outer() {
    super::install_surfaces();
    let reg = registry();
    for name in [
        "oo::class",
        "oo::configurable",
        "oo::abstract",
        "oo::singleton",
    ] {
        assert!(
            outer_definition_grammar(name, &["create", "C", "{body}"], &reg).is_some(),
            "{name} create body must be an outer definition body"
        );
    }
}

#[test]
fn snit_definers_are_outer() {
    super::install_surfaces();
    let reg = registry();
    for name in ["snit::type", "snit::widget", "snit::widgetadaptor"] {
        assert!(
            outer_definition_grammar(name, &["Name", "{body}"], &reg).is_some(),
            "{name} body must be an outer definition body"
        );
    }
}

#[test]
fn oo_define_script_form_is_outer_but_member_form_is_not() {
    super::install_surfaces();
    let reg = registry();
    for cmd in ["oo::define", "oo::objdefine"] {
        assert!(
            outer_definition_grammar(cmd, &["Target", "{script}"], &reg).is_some(),
            "{cmd} script form must be an outer definition body"
        );
        assert!(
            outer_definition_grammar(cmd, &["Target", "method", "m", "{}", "{body}"], &reg)
                .is_none(),
            "{cmd} member form must not be an outer definition body"
        );
    }
}

#[test]
fn ordinary_commands_are_not_outer() {
    super::install_surfaces();
    let reg = registry();
    for name in ["proc", "set", "if", "namespace", "method"] {
        assert!(
            outer_definition_grammar(name, &["a", "b"], &reg).is_none(),
            "{name} must not be an outer definition command"
        );
    }
}

#[test]
fn context_transitions() {
    super::install_surfaces();
    let reg = registry();
    let tcloo = Some(&TCLOO_GRAMMAR);
    // Entering an outer (metaclass create) body switches on.
    assert!(
        next_definition_grammar(
            HeadWords::plain("oo::class"),
            &["create", "C", "{b}"],
            None,
            &reg
        )
        .is_some()
    );
    assert!(
        next_definition_grammar(HeadWords::plain("snit::type"), &["C", "{b}"], None, &reg)
            .is_some()
    );
    // `oo::define` script form switches on; member form does not.
    assert!(
        next_definition_grammar(
            HeadWords::plain("oo::define"),
            &["C", "{script}"],
            None,
            &reg
        )
        .is_some()
    );
    assert!(
        next_definition_grammar(
            HeadWords::plain("oo::define"),
            &["C", "method", "m", "{}", "{b}"],
            None,
            &reg
        )
        .is_none()
    );
    // A method body inside a class body switches off.
    assert!(
        next_definition_grammar(HeadWords::plain("method"), &["m", "{}", "{b}"], tcloo, &reg)
            .is_none()
    );
    // Control flow inherits.
    assert!(
        next_definition_grammar(HeadWords::plain("if"), &["{c}", "{b}"], tcloo, &reg).is_some()
    );
    assert!(next_definition_grammar(HeadWords::plain("if"), &["{c}", "{b}"], None, &reg).is_none());
    // Inner commands at top level (no enclosing grammar) don't fire.
    assert!(
        next_definition_grammar(HeadWords::plain("method"), &["m", "{}", "{b}"], None, &reg)
            .is_none()
    );
}

#[test]
fn wrapper_block_body_stays_in_definition_grammar() {
    super::install_surfaces();
    let reg = registry();
    let tcloo = Some(&TCLOO_GRAMMAR);
    // The bare-block wrapper form `private { … }` / `self { … }` is a nested
    // definition script — the block keeps the enclosing grammar so its
    // members (`method`, `variable`, …) are still recognised.
    assert!(
        next_definition_grammar(
            HeadWords::plain("private"),
            &["{ method m {} {} }"],
            tcloo,
            &reg
        )
        .is_some(),
        "private {{ … }} block keeps the class grammar",
    );
    assert!(
        next_definition_grammar(
            HeadWords::plain("self"),
            &["{ method m {} {} }"],
            tcloo,
            &reg
        )
        .is_some(),
        "self {{ … }} block keeps the class grammar",
    );
    // But the wrapper form that nests an inner member (`self method …`,
    // `private method …`) is an ordinary member body and drops out.
    assert!(
        next_definition_grammar(
            HeadWords::plain("self"),
            &["method", "m", "{}", "{b}"],
            tcloo,
            &reg
        )
        .is_none(),
        "self method … body is ordinary Tcl",
    );
    assert!(
        next_definition_grammar(
            HeadWords::plain("private"),
            &["method", "m", "{}", "{b}"],
            tcloo,
            &reg
        )
        .is_none(),
        "private method … body is ordinary Tcl",
    );
}
