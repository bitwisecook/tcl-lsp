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

//! `proc` declarations: defining namespaces, formal parameters, qualified names and dynamic names and bodies.

use super::*;

#[test]
fn proc_body_namespace_peels_the_names_own_qualifier() {
    // Unit-level: the helper is the inverse of `qualify_proc_name`.
    assert_eq!(proc_body_namespace("::a::outer", "::"), "::a");
    assert_eq!(proc_body_namespace("::b::c::o2", "::"), "::b::c");
    assert_eq!(proc_body_namespace("::plain", "::ignored"), "::");
    // A bare (unrooted) key can't come out of `qualify_proc_name`, but the
    // fallback must not manufacture an empty namespace if it ever did.
    assert_eq!(proc_body_namespace("plain", "::lex"), "::lex");
}

#[test]
fn original_formal_name_headers_use_selected_grammar_and_keep_activation_separate() {
    // naming.variable.original-readonly-formal-topology
    // docs/design/analysis/name-resolution-proofs/original-readonly-formal-topology.md
    let tcl = Some(tcl_dialect::ParameterGrammar::Tcl);
    let jim = Some(tcl_dialect::ParameterGrammar::Jim);
    assert_eq!(parse_formal_param_names("{a::b}", FOLD_RULES, tcl), None);
    assert_eq!(
        parse_formal_param_names("{a::b}", LITERAL_RULES, jim),
        Some(vec!["a::b".to_owned()])
    );
    assert_eq!(parse_formal_param_names("{a(1)}", FOLD_RULES, tcl), None);
    assert_eq!(
        parse_formal_param_names("{a(1)}", LITERAL_RULES, jim),
        Some(vec!["a(1)".to_owned()])
    );
    // Name-only headers retain original link spelling. They cannot claim
    // the ordinary local storage name or manufacture a caller-link frame.
    assert_eq!(
        parse_formal_param_names("&a {&b default}", LITERAL_RULES, jim),
        Some(vec!["&a".to_owned(), "&b".to_owned()])
    );
    assert_eq!(
        parse_formal_param_names("args args", LITERAL_RULES, jim),
        None
    );
    assert_eq!(
        parse_formal_param_names("args args", FOLD_RULES, tcl),
        Some(vec!["args".to_owned(), "args".to_owned()])
    );
    assert_eq!(parse_formal_param_names("a b", FOLD_RULES, None), None);
}

#[test]
fn formal_param_names_take_the_specifier_name_only() {
    assert_eq!(
        parse_formal_param_names(
            "a b c",
            FOLD_RULES,
            Some(tcl_dialect::ParameterGrammar::Tcl)
        )
        .unwrap(),
        vec!["a", "b", "c"],
    );
    assert_eq!(
        parse_formal_param_names(
            "{x default} y",
            FOLD_RULES,
            Some(tcl_dialect::ParameterGrammar::Tcl)
        )
        .unwrap(),
        vec!["x", "y"]
    );
    assert_eq!(
        parse_formal_param_names("", FOLD_RULES, Some(tcl_dialect::ParameterGrammar::Tcl)).unwrap(),
        [] as [std::string::String; 0]
    );
    // A wrapped parameter list collapses its continuation before splitting.
    assert_eq!(
        parse_formal_param_names(
            "a b\\\n    c",
            FOLD_RULES,
            Some(tcl_dialect::ParameterGrammar::Tcl)
        )
        .unwrap(),
        vec!["a", "b", "c"]
    );
}

#[test]
fn formal_param_names_reject_what_tcl_rejects() {
    // Tcl refuses to create these procedures, so lowering declines too.
    assert_eq!(
        parse_formal_param_names(
            "{a b c}",
            FOLD_RULES,
            Some(tcl_dialect::ParameterGrammar::Tcl)
        ),
        None
    );
    assert_eq!(
        parse_formal_param_names(
            "{a::b}",
            FOLD_RULES,
            Some(tcl_dialect::ParameterGrammar::Tcl)
        ),
        None
    );
    assert_eq!(
        parse_formal_param_names(
            "{a(1)}",
            FOLD_RULES,
            Some(tcl_dialect::ParameterGrammar::Tcl)
        ),
        None
    );
    assert_eq!(
        parse_formal_param_names("{a", FOLD_RULES, Some(tcl_dialect::ParameterGrammar::Tcl)),
        None
    );
}

#[test]
fn var_list_names_keep_grouped_elements_whole() {
    assert_eq!(
        parse_var_list_names("a b", FOLD_RULES).unwrap(),
        vec!["a", "b"]
    );
    // tclsh 9.0: both spellings bind the one variable named `a b`.
    assert_eq!(
        parse_var_list_names("{a b}", FOLD_RULES).unwrap(),
        vec!["a b"]
    );
    assert_eq!(
        parse_var_list_names("a\\ b", FOLD_RULES).unwrap(),
        vec!["a b"]
    );
    assert_eq!(
        parse_var_list_names("", FOLD_RULES).unwrap(),
        [] as [std::string::String; 0]
    );
    assert_eq!(
        parse_var_list_names("a b\\\n    c", FOLD_RULES).unwrap(),
        vec!["a", "b", "c"]
    );
    // Unbalanced — no binding can be named, so the caller barriers.
    assert_eq!(parse_var_list_names("{a", FOLD_RULES), None);
}

#[test]
fn qualify_proc_name_global() {
    assert_eq!(qualify_proc_name("::", "foo"), "::foo");
}

#[test]
fn qualify_proc_name_nested() {
    assert_eq!(qualify_proc_name("::ns", "bar"), "::ns::bar");
}

#[test]
fn qualify_proc_name_already_qualified() {
    assert_eq!(qualify_proc_name("::ns", "::abs"), "::abs");
}

#[test]
fn qualify_proc_name_preserves_colon_named_namespace_keys() {
    assert_eq!(qualify_proc_name(":::", ":"), "::::::");
    assert_eq!(qualify_proc_name("::a", "a:::b"), "::a::a::b");
    assert_eq!(tcl_syntax::naming::key_holder_and_tail("::::::").0, ":::");
}
