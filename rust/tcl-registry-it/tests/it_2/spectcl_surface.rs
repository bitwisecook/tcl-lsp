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

//! The `SpecTcl` surface's own rows and declaration grammars, through
//! `tcl_lib_spectcl`'s public grammars and the registry's invocation
//! resolution.

use tcl_registry::arg_role::ArgRole;

#[test]
fn case_list_block_grammar_names_every_loader_row() {
    let grammar = &tcl_lib_spectcl::SPECTCL_CASE_LIST_GRAMMAR;
    for name in [
        "subject_args",
        "two_arg_optionless_surface",
        "fallthrough_body",
        "value_options_require_regex",
        "special_match_options",
        "clause_flags",
        "clause_regex_flag",
        "clause_value_flags",
        "clause_end_options_flag",
        "clause_force_inline_flag",
        "clause_force_list_flag",
        "clause_force_list_shape",
        "allow_omitted_final_body",
        "keyword_patterns",
        "exhaustive_keyword_patterns",
        "optional_subject_separator",
        "warn_unbraced_bodies",
        "default_mode",
        "pattern_words",
    ] {
        assert!(
            grammar.member(name).is_some(),
            "missing case_list row {name}"
        );
    }
    // Match-mode, case-folding and terminator switches are command
    // option effects, independent of the case-list data grammar.
    for option_field in [
        "exact_option",
        "glob_option",
        "regex_option",
        "nocase_option",
        "end_options_option",
    ] {
        assert!(grammar.member(option_field).is_none());
    }
    assert_eq!(grammar.members.len(), 19);
}

/// `object_class NAME ?options? ?{ … }?`: the name is the first word and the
/// block, when present, the last, however many option words sit between. The
/// spectcl environment's own package words resolve under the registry's own
/// surface query.
#[test]
fn object_class_body_role_follows_its_option_values() {
    crate::install_surfaces();
    let registry = tcl_registry::model::static_context_for("spectcl").commands();
    let roles = |args: &[&str]| {
        registry
            .resolve_invocation("object_class", args, registry.own_surface_query())
            .expect("object_class is a spectcl word")
            .arg_roles()
    };
    assert_eq!(
        roles(&["C", "-superclass", "{A B}"]),
        Some(vec![(0, ArgRole::Name), (2, ArgRole::Value)])
    );
    assert_eq!(
        roles(&["C", "-superclass", "{A B}", "{method m {} {}}"]),
        Some(vec![
            (0, ArgRole::Name),
            (2, ArgRole::Value),
            (3, ArgRole::Body)
        ])
    );
    assert_eq!(roles(&["C", "-mystery", "x"]), None);
    assert_eq!(roles(&["C", "-superclass"]), None);
}

#[test]
fn omitted_invocation_query_includes_the_registry_profiles_packages() {
    crate::install_surfaces();
    let registry = tcl_registry::model::static_context_for("spectcl").commands();
    let args = ["C", "-superclass", "{A B}", "{method m {} {}}"];
    let selected = registry
        .resolve_invocation("object_class", &args, None)
        .unwrap();
    assert_eq!(selected.canonical_command, "object_class");
    assert_eq!(
        selected.arg_roles(),
        Some(vec![
            (0, ArgRole::Name),
            (2, ArgRole::Value),
            (3, ArgRole::Body),
        ])
    );
    let without_packages = registry
        .profile()
        .unwrap()
        .surface_query()
        .with_packages(&[]);
    assert!(
        registry
            .resolve_invocation("object_class", &args, Some(without_packages))
            .is_none()
    );
    assert!(
        registry
            .resolve_invocation("speclib", &["package", "1.0", "{}"], None)
            .is_some()
    );

    let sslictcl = tcl_registry::model::static_context_for("sslictcl").commands();
    assert!(
        sslictcl
            .resolve_invocation("endpoint", &["example", "{}"], None)
            .is_some()
    );
}

#[test]
fn original_document_member_grammar_keeps_source_vocabulary_separate_from_execution() {
    crate::install_surfaces();
    // Implementation contract: naming.consumer.typed-spec-pack-notice-actions
    // docs/design/analysis/name-resolution-proofs/typed-spec-pack-notice-actions.md
    let context = tcl_registry::model::static_context_for("spectcl");
    let registry = context.commands();
    let document = registry.document_grammar().unwrap();
    let pack = registry
        .authored_document_member_grammar(document, "speclib")
        .unwrap();
    let command = registry
        .authored_document_member_grammar(pack, "command")
        .unwrap();
    assert!(
        command
            .members
            .iter()
            .any(|member| member.keyword == "arity")
    );
    assert!(
        registry
            .authored_document_member_grammar(document, "command")
            .is_none()
    );
    assert!(
        registry
            .authored_document_member_grammar(command, "pool")
            .is_none()
    );
    let native = tcl_registry::model::static_context_for("tcl8.6").commands();
    assert!(
        native
            .authored_document_member_grammar(document, "speclib")
            .is_none()
    );
    let other = tcl_registry::model::static_context_for("sslictcl").commands();
    assert!(
        other
            .authored_document_member_grammar(document, "speclib")
            .is_none()
    );
}
