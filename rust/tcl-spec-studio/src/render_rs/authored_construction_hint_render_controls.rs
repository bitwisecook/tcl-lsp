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

use super::*;

#[test]
fn construction_hint_survives_studio_projection_and_rust_source_rendering() {
    use tcl_registry::definer::{
        BareWordConstructionSourceHint, DefinerFamily, DefinitionBodyGrammar, SNIT_PROFILE,
    };
    let grammar = DefinitionBodyGrammar {
        family: DefinerFamily::Snit,
        profile: SNIT_PROFILE,
        members: &[],
        implicit_vars: &[],
        implicit_receiver_vars: &[],
        member_body_namespace_path: &[],
        builtin_type_methods: &[],
        builtin_object_methods: &[],
        builtin_terminating_methods: &[],
        member_body_commands: &[],
        bare_word_construction: true,
        bare_word_construction_hint: None,
        bare_word_construction_source_hint: Some(BareWordConstructionSourceHint {
            values: &["%AUTO%"],
            prefixes: &["."],
        }),
        dynamic_method_dispatch: false,
        manufacturers: &[],
        unknown_dispatch_method: None,
        property_accessor_methods: &[],
    };
    let value = crate::draft::definition_body_block(&grammar);
    assert_eq!(
        value["bare_word_construction_source_hint"]["values"],
        serde_json::json!(["%AUTO%"])
    );
    assert_eq!(
        value["bare_word_construction_source_hint"]["prefixes"],
        serde_json::json!(["."])
    );
    let rendered = definition_body_expr(&value, "").unwrap();
    assert!(rendered.contains(
        "bare_word_construction_source_hint: Some(tcl_registry::definer::BareWordConstructionSourceHint"
    ));
    assert!(rendered.contains("values: &[\"%AUTO%\"]"));
    assert!(rendered.contains("prefixes: &[\".\"]"));
    let mut wrong = value;
    wrong["bare_word_construction_source_hint"]["prefixes"] = serde_json::json!([""]);
    assert!(definition_body_expr(&wrong, "").is_none());
}
