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

//! Moved from `rust/tcl-compiler/src/lowering/authored_source_bodies.rs`'s `tests` module (item 264a, package P08).

#![allow(unused_imports)]
pub(crate) use super::*;
pub(crate) use super::{
    CommandTokens, IrulesExecutionContext, Lowerer, Procedure, SegmentedCommand, Statement,
};

mod tests {
    use tcl_compiler::command_binding::ir_facts::ModuleBinding;

    #[test]
    fn original_authored_reporting_labels_preserve_distinct_unpublished_body_ids() {
        crate::install_surfaces();
        let registry = tcl_registry::CommandRegistry::build_default();
        let module = tcl_compiler::lowering::lower_to_ir(
            "proc ::p {} {return FIRST}; proc ::p {} {return SECOND}",
            registry.facts(),
        );
        assert!(module.procedures.is_empty());
        assert!(
            module
                .facts
                .original_native_declaration_body_units
                .is_empty()
        );
        let bodies = module
            .original_source_procedure_bodies()
            .collect::<Vec<_>>();
        assert_eq!(bodies.len(), 2);
        assert_ne!(bodies[0].0, bodies[1].0);
        for (id, procedure) in bodies {
            assert!(module.procedure_ids.owns(*id));
            assert_eq!(procedure.qualified_name, "::p");
            assert_eq!(
                module.original_procedure_report_label(*id, registry.facts()),
                Some("::p")
            );
            assert!(procedure.publication.is_none());
            assert_eq!(
                procedure.body_kind,
                tcl_compiler::command_binding::ir::ProcedureBodyKind::OriginalDeclaration
            );
            assert!(procedure.body.executed_source.is_none());
            assert!(procedure.body.facts.native_compilation_admission.is_none());
        }
    }
}
