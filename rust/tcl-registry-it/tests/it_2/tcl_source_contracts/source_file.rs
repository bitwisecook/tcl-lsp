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

use tcl_dialect::TclVersion;
use tcl_native_model::InvocationDialect;
use tcl_native_model::source_file::SourceFileGrammar;
use tcl_registry::{InvocationWord, InvocationWords};

fn inspect_layout(
    version: TclVersion,
    head: &str,
    words: &[InvocationWord<'_>],
    check: impl FnOnce(&tcl_registry::ResolvedInvocation<'_, '_>),
) {
    let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
    let context = tcl_registry::model::ingress::static_context_for_profile(profile);
    let resolution =
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            context.commands().facts(),
            Some(context.context()),
            InvocationWords::structured(InvocationWord::Literal(head), words)
                .with_dialect(InvocationDialect::for_version(version)),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        );
    check(&resolution.resolved().unwrap());
}

#[test]
fn authored_invalid_layout_retains_recipe_and_actual_grammar() {
    crate::install_surfaces();
    let encoding = [
        InvocationWord::Literal("-encoding"),
        InvocationWord::Literal("utf-8"),
        InvocationWord::Dynamic,
    ];
    for version in TclVersion::ALL {
        inspect_layout(version, "source", &encoding, |selected| {
            let receipt = selected.authored_source_file_layout_abstention();
            if version == TclVersion::V8_4 {
                let receipt = receipt.unwrap();
                assert_eq!(receipt.grammar(), SourceFileGrammar::Filename);
                assert!(receipt.matches_invocation(selected));
            } else {
                assert!(receipt.is_none(), "{version:?}");
            }
        });
        for words in [
            &[InvocationWord::Dynamic][..],
            &[InvocationWord::Expanded][..],
        ] {
            inspect_layout(version, "source", words, |selected| {
                assert!(selected.authored_source_file_layout_abstention().is_none());
            });
        }
        inspect_layout(version, "list", &encoding, |selected| {
            assert!(selected.authored_source_file_layout_abstention().is_none());
        });
    }
}

#[test]
fn authored_invalid_layout_refuses_unknown_selector_and_other_query() {
    crate::install_surfaces();
    let encoding = [
        InvocationWord::Literal("-encoding"),
        InvocationWord::Literal("utf-8"),
        InvocationWord::Dynamic,
    ];
    let mut receipt = None;
    inspect_layout(TclVersion::V8_4, "source", &encoding, |selected| {
        receipt = selected.authored_source_file_layout_abstention();
    });
    let receipt = receipt.unwrap();
    inspect_layout(TclVersion::V8_5, "source", &encoding, |selected| {
        assert!(!receipt.matches_invocation(selected));
    });
    let dynamic = [
        InvocationWord::Dynamic,
        InvocationWord::Dynamic,
        InvocationWord::Dynamic,
    ];
    inspect_layout(TclVersion::V8_5, "source", &dynamic, |selected| {
        assert!(selected.authored_source_file_layout_abstention().is_none());
    });
    inspect_layout(TclVersion::V8_4, "source", &dynamic, |selected| {
        assert!(!receipt.matches_invocation(selected));
    });
    let context = tcl_registry::model::ingress::static_context_for("tcl8.4");
    let unknown = InvocationDialect {
        tcl_version: None,
        ..InvocationDialect::for_version(TclVersion::V8_4)
    };
    let resolution =
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            context.commands().facts(),
            Some(context.context()),
            InvocationWords::structured(InvocationWord::Literal("source"), &encoding)
                .with_dialect(unknown),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        );
    let selected = resolution.resolved().unwrap();
    assert!(selected.authored_source_file_layout_abstention().is_none());
    assert!(!receipt.matches_invocation(&selected));
}
