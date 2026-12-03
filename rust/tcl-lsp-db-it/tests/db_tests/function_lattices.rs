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

use std::sync::Arc;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_lsp_db::*;

const THROW_SOURCE: &str =
    "proc throw {} {return ok}\nproc subject {} {throw; set after_throw 1}\n";

#[test]
fn tcl84_user_throw_call_falls_through_in_the_document_unit() {
    crate::common::install_surfaces();
    let db = TclDatabase::default();
    let file = SourceFile::new(&db, THROW_SOURCE.to_owned(), "tcl8.4".to_owned(), None);
    let unit = document_compilation_unit(&db, file);
    let subject_id =
        super::tests::original_test_body_id(&unit, THROW_SOURCE.find("proc subject").unwrap());
    let subject = unit.procedures.get(&subject_id).expect("subject procedure");
    assert!(subject.cfg.blocks.values().any(|block| {
        block.statements.iter().any(|statement| {
            matches!(
                statement,
                tcl_compiler::command_binding::ir::Statement::AssignConst { name, .. }
                    if name == "after_throw"
            )
        })
    }));
}

#[test]
fn irules_event_body_keeps_its_source_frame_and_never_claims_execution() {
    crate::common::install_surfaces();
    let source = "when HTTP_REQUEST {set local 1}";
    let db = TclDatabase::default();
    let file = SourceFile::new(&db, source.to_owned(), "f5-irules".to_owned(), None);
    let unit: Arc<CompilationUnit> = document_compilation_unit(&db, file);
    let (&body_id, event) = unit
        .ir_module
        .irules_event_bodies
        .iter()
        .next()
        .expect("source event body");
    let function = unit.procedures.get(&body_id).expect("lowered event body");
    assert_eq!(event.event(), "HTTP_REQUEST");
    assert!(event.matches_source(
        &tcl_lexer::SourceImage::document(source),
        unit.ir_module.lexer_config
    ));
    let (&block, _) = function
        .cfg
        .blocks
        .iter()
        .find(|(_, block)| !block.statements.is_empty())
        .expect("nonempty event body CFG");
    let point = function
        .ssa
        .point_contexts
        .as_ref()
        .expect("event frame context")
        .context_before(block, 0)
        .expect("first event body statement");
    assert_eq!(
        point.frame_kind,
        tcl_compiler::var_resolve::VariableFrameKind::Local
    );
    assert_eq!(
        point.hosted_execution_context,
        Some(tcl_registry::f5::BigIpExecutionContext::TmmIRule)
    );
    assert_eq!(point.execution, None);
}
