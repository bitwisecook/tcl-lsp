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
use tcl_ide_model::oo_body::{HeadWords, next_definition_grammar, outer_definition_grammar};
use tcl_registry::CommandRegistry;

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
            outer_definition_grammar(name, &["create", "C", "{body}"], reg.facts()).is_some(),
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
            outer_definition_grammar(name, &["Name", "{body}"], reg.facts()).is_some(),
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
            outer_definition_grammar(cmd, &["Target", "{script}"], reg.facts()).is_some(),
            "{cmd} script form must be an outer definition body"
        );
        assert!(
            outer_definition_grammar(cmd, &["Target", "method", "m", "{}", "{body}"], reg.facts())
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
            outer_definition_grammar(name, &["a", "b"], reg.facts()).is_none(),
            "{name} must not be an outer definition command"
        );
    }
}

#[test]
fn context_transitions() {
    super::install_surfaces();
    let reg = registry();
    let tcloo = Some(tcl_registry::definer::tcloo_grammar().unwrap());
    // Entering an outer (metaclass create) body switches on.
    assert!(
        next_definition_grammar(
            HeadWords::plain("oo::class"),
            &["create", "C", "{b}"],
            None,
            reg.facts()
        )
        .is_some()
    );
    assert!(
        next_definition_grammar(
            HeadWords::plain("snit::type"),
            &["C", "{b}"],
            None,
            reg.facts()
        )
        .is_some()
    );
    // `oo::define` script form switches on; member form does not.
    assert!(
        next_definition_grammar(
            HeadWords::plain("oo::define"),
            &["C", "{script}"],
            None,
            reg.facts()
        )
        .is_some()
    );
    assert!(
        next_definition_grammar(
            HeadWords::plain("oo::define"),
            &["C", "method", "m", "{}", "{b}"],
            None,
            reg.facts()
        )
        .is_none()
    );
    // A method body inside a class body switches off.
    assert!(
        next_definition_grammar(
            HeadWords::plain("method"),
            &["m", "{}", "{b}"],
            tcloo,
            reg.facts()
        )
        .is_none()
    );
    // Control flow inherits.
    assert!(
        next_definition_grammar(HeadWords::plain("if"), &["{c}", "{b}"], tcloo, reg.facts())
            .is_some()
    );
    assert!(
        next_definition_grammar(HeadWords::plain("if"), &["{c}", "{b}"], None, reg.facts())
            .is_none()
    );
    // Inner commands at top level (no enclosing grammar) don't fire.
    assert!(
        next_definition_grammar(
            HeadWords::plain("method"),
            &["m", "{}", "{b}"],
            None,
            reg.facts()
        )
        .is_none()
    );
}

#[test]
fn wrapper_block_body_stays_in_definition_grammar() {
    super::install_surfaces();
    let reg = registry();
    let tcloo = Some(tcl_registry::definer::tcloo_grammar().unwrap());
    // The bare-block wrapper form `private { … }` / `self { … }` is a nested
    // definition script — the block keeps the enclosing grammar so its
    // members (`method`, `variable`, …) are still recognised.
    assert!(
        next_definition_grammar(
            HeadWords::plain("private"),
            &["{ method m {} {} }"],
            tcloo,
            reg.facts()
        )
        .is_some(),
        "private {{ … }} block keeps the class grammar",
    );
    assert!(
        next_definition_grammar(
            HeadWords::plain("self"),
            &["{ method m {} {} }"],
            tcloo,
            reg.facts()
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
            reg.facts()
        )
        .is_none(),
        "self method … body is ordinary Tcl",
    );
    assert!(
        next_definition_grammar(
            HeadWords::plain("private"),
            &["method", "m", "{}", "{b}"],
            tcloo,
            reg.facts()
        )
        .is_none(),
        "private method … body is ordinary Tcl",
    );
}

mod descriptor_indices {
    use tcl_dialect::model::Family;
    use tcl_dialect::model::SurfaceQuery;
    use tcl_ide_model::oo_body::{
        member_body_indices, member_body_indices_in, member_namespace_indices_in,
        member_option_indices_in, member_param_indices, member_var_indices,
    };

    #[test]
    fn tcloo_member_body_indices_cover_every_shape() {
        super::super::install_surfaces();
        let g = tcl_registry::definer::tcloo_grammar().unwrap();
        assert_eq!(
            member_body_indices(g, "constructor", &["{}", "body"]),
            vec![1]
        );
        assert_eq!(member_body_indices(g, "destructor", &["body"]), vec![0]);
        assert_eq!(member_body_indices(g, "initialise", &["body"]), vec![0]);
        assert_eq!(member_body_indices(g, "private", &["body"]), vec![0]);
        assert_eq!(
            member_body_indices(g, "method", &["n", "{}", "body"]),
            vec![2]
        );
        assert_eq!(
            member_body_indices(g, "method", &["n", "-private", "{}", "body"]),
            vec![3]
        );
        assert_eq!(
            member_body_indices(g, "classmethod", &["n", "{a}", "body"]),
            vec![2]
        );
        assert_eq!(
            member_body_indices(g, "self", &["constructor", "{}", "body"]),
            vec![2]
        );
        assert_eq!(
            member_body_indices(g, "self", &["destructor", "body"]),
            vec![1]
        );
        assert_eq!(
            member_body_indices(g, "self", &["method", "n", "{}", "body"]),
            vec![3]
        );
        assert_eq!(
            member_body_indices(g, "property", &["name", "-set", "s", "-get", "z"]),
            vec![2, 4]
        );
    }

    /// `TclOO`'s `private` (and `self`) accept both the prefix-wrapper form
    /// (`private method m {} {…}`) and the bare script-block form
    /// (`private { … }`).  The wrapper must recurse into the inner member's
    /// roles for the former and treat arg 0 as the body for the latter
    /// (issue 157).
    #[test]
    fn tcloo_private_wrapper_and_block_forms() {
        super::super::install_surfaces();
        let g = tcl_registry::definer::tcloo_grammar().unwrap();
        // Prefix-wrapper form: body/params/name come from the inner `method`,
        // shifted past the `private` word — NOT arg 0 (`method`) as a script.
        assert_eq!(
            member_body_indices(g, "private", &["method", "m", "{a}", "body"]),
            vec![3]
        );
        assert_eq!(
            member_param_indices(g, "private", &["method", "m", "{a}", "body"]),
            vec![2]
        );
        // `private variable a b c` — the inner unbounded `variable` form: every
        // trailing word is a declared name (shifted past `private`).
        assert_eq!(
            member_var_indices(g, "private", &["variable", "a", "b", "c"]),
            vec![1, 2, 3]
        );
        // Bare script-block form: arg 0 is the definition-script body.
        assert_eq!(member_body_indices(g, "private", &["{body}"]), vec![0]);
        assert_eq!(
            member_param_indices(g, "private", &["{body}"]),
            [] as [usize; 0]
        );
        // `self` shares the same dual shape.
        assert_eq!(
            member_body_indices(g, "self", &["method", "m", "{}", "body"]),
            vec![3]
        );
        assert_eq!(member_body_indices(g, "self", &["{body}"]), vec![0]);
    }

    #[test]
    fn tcloo_member_param_indices() {
        super::super::install_surfaces();
        let g = tcl_registry::definer::tcloo_grammar().unwrap();
        assert_eq!(
            member_param_indices(g, "method", &["n", "{a}", "b"]),
            vec![1]
        );
        assert_eq!(
            member_param_indices(g, "method", &["n", "-unexport", "{a}", "b"]),
            vec![2]
        );
        assert_eq!(
            member_param_indices(g, "constructor", &["{a}", "b"]),
            vec![0]
        );
        assert_eq!(
            member_param_indices(g, "self", &["method", "n", "{a}", "b"]),
            vec![2]
        );
        assert_eq!(
            member_param_indices(g, "destructor", &["b"]),
            [] as [usize; 0]
        );
    }

    #[test]
    fn tcloo_definitionnamespace_roles_are_exposed_to_lsp_consumers() {
        super::super::install_surfaces();
        let g = tcl_registry::definer::tcloo_grammar().unwrap();
        assert_eq!(
            member_option_indices_in(g, "definitionnamespace", &["-instance", "::defs"], None),
            vec![0]
        );
        assert_eq!(
            member_namespace_indices_in(g, "definitionnamespace", &["-instance", "::defs"], None),
            vec![1]
        );
        assert_eq!(
            member_namespace_indices_in(g, "definitionnamespace", &["::defs"], None),
            vec![0]
        );
    }

    #[test]
    fn tcloo_method_option_layout_is_profile_aware() {
        super::super::install_surfaces();
        let g = tcl_registry::definer::tcloo_grammar().unwrap();
        let args = ["m", "-private", "{x}", "body"];
        assert_eq!(
            member_body_indices_in(
                g,
                "method",
                &args,
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            ),
            [] as [usize; 0]
        );
        assert_eq!(
            member_body_indices_in(
                g,
                "method",
                &args,
                Some(SurfaceQuery::core(Family::Tcl, "9.0")),
            ),
            vec![3]
        );
    }

    #[test]
    fn snit_member_shapes() {
        super::super::install_surfaces();
        let g = tcl_registry::definer::named_grammar("snit").expect("installed Snit grammar");
        assert_eq!(
            member_body_indices(g, "typemethod", &["n", "{a}", "body"]),
            vec![2]
        );
        assert_eq!(
            member_param_indices(g, "typemethod", &["n", "{a}", "b"]),
            vec![1]
        );
        assert_eq!(
            member_body_indices(g, "typeconstructor", &["body"]),
            vec![0]
        );
        assert_eq!(
            member_body_indices(g, "onconfigure", &["-o", "vv", "body"]),
            vec![2]
        );
        assert_eq!(
            member_var_indices(g, "onconfigure", &["-o", "vv", "body"]),
            vec![1]
        );
        assert_eq!(member_body_indices(g, "oncget", &["-o", "body"]), vec![1]);
        assert_eq!(member_var_indices(g, "typevariable", &["v"]), vec![0]);
        assert_eq!(member_var_indices(g, "component", &["c"]), vec![0]);
    }

    #[test]
    fn tcloo_variable_marks_every_name() {
        super::super::install_surfaces();
        let g = tcl_registry::definer::tcloo_grammar().unwrap();
        assert_eq!(
            member_var_indices(g, "variable", &["a", "b", "c"]),
            vec![0, 1, 2]
        );
    }

    #[test]
    fn member_indices_reject_short_forms() {
        super::super::install_surfaces();
        let g = tcl_registry::definer::tcloo_grammar().unwrap();
        assert_eq!(member_body_indices(g, "method", &["n"]), [] as [usize; 0]);
        assert_eq!(member_body_indices(g, "destructor", &[]), [] as [usize; 0]);
        assert_eq!(member_body_indices(g, "set", &["x", "1"]), [] as [usize; 0]);
    }
}
