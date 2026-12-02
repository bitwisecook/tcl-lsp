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

//! The itcl surface's definer grammar, through `tcl_lib_itcl`'s public
//! `ITCL_GRAMMAR`.

use tcl_lib_itcl::ITCL_GRAMMAR;
use tcl_registry::InvocationArguments;
use tcl_registry::definer::{DeclaredMemberVisibility, DefinitionBodyGrammar, MemberReceiver};

#[test]
fn receiver_variables_require_the_explicit_role_and_implicit_binding() {
    const CUSTOM: DefinitionBodyGrammar = DefinitionBodyGrammar {
        implicit_vars: &["receiver", "options"],
        implicit_receiver_vars: &["receiver", "hidden"],
        ..ITCL_GRAMMAR
    };
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for name in ["snit::type", "snit::widget"] {
        let grammar = registry
            .get(name)
            .and_then(|spec| spec.definition_body)
            .expect("installed Snit definer");
        assert!(grammar.is_implicit_receiver_variable("self"));
        for name in ["selfns", "type", "options", "win", "hull", "this"] {
            assert!(!grammar.is_implicit_receiver_variable(name));
        }
    }
    assert!(ITCL_GRAMMAR.is_implicit_receiver_variable("this"));
    assert!(!ITCL_GRAMMAR.is_implicit_receiver_variable("self"));
    assert!(
        !tcl_registry::definer::tcloo_grammar()
            .unwrap()
            .is_implicit_receiver_variable("self")
    );
    assert!(CUSTOM.is_implicit_receiver_variable("receiver"));
    for name in ["options", "hidden", "this", "self"] {
        assert!(!CUSTOM.is_implicit_receiver_variable(name));
    }
}

/// itcl's access modifiers declare visibility and have no block form.
#[test]
fn member_row_reads_itcl_members() {
    let itcl = |words: &[&str]| {
        ITCL_GRAMMAR
            .member_row(0, InvocationArguments::literals(words), None)
            .expect("an itcl member row")
    };
    let protected = itcl(&["protected", "method", "m", "", ""]);
    assert_eq!(protected.visibility, DeclaredMemberVisibility::Unexported);
    assert_eq!(protected.keyword_index, 1);
    let common = itcl(&["public", "common", "shared"]);
    assert_eq!(common.receiver, MemberReceiver::Both);
    assert_eq!(common.visibility, DeclaredMemberVisibility::Public);
    assert_eq!(
        ITCL_GRAMMAR.member_row(0, InvocationArguments::literals(&["public", "{x}"]), None),
        None,
        "itcl's modifiers have no block form"
    );
}

#[test]
fn snit_has_no_tcloo_property_accessor_layout() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let grammar = registry
        .get("snit::type")
        .and_then(|spec| spec.definition_body)
        .expect("installed Snit definer");
    for version in [tcl_dialect::TclVersion::V9_0, tcl_dialect::TclVersion::V9_1] {
        let recipe = tcl_syntax::naming::NativeNameProtocol::C(version);
        assert!(
            grammar
                .source_property_accessor_layout(b"configure", recipe, 1)
                .is_none()
        );
    }
}
