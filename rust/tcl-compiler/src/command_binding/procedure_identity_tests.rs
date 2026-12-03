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

//! Tests of procedure identity in the IR as binding fills it.

use super::ir::*;
use crate::command_binding::ir::{Module, Script};

fn body(display: &str, text: &str) -> Procedure {
    Procedure {
        name: "p".into(),
        qualified_name: display.into(),
        publication: None,
        declaration_site: None,
        body_kind: ProcedureBodyKind::Named,
        params: vec![],
        span: tcl_lexer::Span::new(0, 0),
        body: Script::default(),
        params_raw: String::new(),
        body_source: Some(text.into()),
        body_offset: 0,
        namespace_scoped: false,
        base_priority: 500,
    }
}

#[test]
fn repeated_displays_retain_both_bodies_and_refuse_label_selection() {
    let mut module = Module::default();
    let first = module.retain_procedure(body("::a:::p", "return LEFT"));
    let second = module.retain_procedure(body("::a:::p", "return RIGHT"));
    assert_ne!(first, second);
    assert_eq!(module.procedures.len(), 2);
    assert_eq!(
        module
            .procedures
            .get(&first)
            .unwrap()
            .body_source
            .as_deref(),
        Some("return LEFT")
    );
    assert_eq!(
        module
            .procedures
            .get(&second)
            .unwrap()
            .body_source
            .as_deref(),
        Some("return RIGHT")
    );
    assert!(module.procedures.unique_display("::a:::p").is_none());
    assert!(
        !module
            .procedures
            .unique_displays()
            .any(|name| name == "::a:::p")
    );
}

#[test]
fn cloned_module_retains_existing_ids_and_issues_distinct_new_bodies() {
    let mut module = Module::default();
    let existing = module.retain_procedure(body("::p", "return FIRST"));
    let mut clone = module.clone();
    assert!(clone.procedures.get(&existing).is_some());
    let left = module.retain_procedure(body("::left", "return LEFT"));
    let right = clone.retain_procedure(body("::right", "return RIGHT"));
    assert_ne!(left, right);
    assert!(module.procedures.get(&right).is_none());
    assert!(clone.procedures.get(&left).is_none());
    let foreign = Module::default().retain_procedure(body("::p", "return FIRST"));
    assert!(module.procedures.get(&foreign).is_none());
}
