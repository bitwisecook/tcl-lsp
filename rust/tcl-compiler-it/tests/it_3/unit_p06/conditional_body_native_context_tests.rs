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
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;
use tcl_names::origin::ExecutedScriptSource;

#[test]
fn restored_body_receipts_stay_in_original_namespace_context() {
    crate::install_surfaces();
    let source = "namespace eval a {expr {1 + 2}}; namespace eval b {expr {3 + 4}}";
    let bindings = SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::default(),
        &tcl_registry::CommandRegistry::build_default(),
    );
    let original =
        ExecutedScriptSource::contiguous(Arc::clone(bindings.source_origin().unwrap()), source, 0)
            .unwrap();
    let proofs = bindings.expression_preparations_for_script(&original);
    assert_eq!(proofs.len(), 2);
    assert_ne!(proofs[0].namespace_key, proofs[1].namespace_key);
    for proof in proofs {
        let mut script = tcl_compiler::ir::Script::new();
        script.executed_source = Some(Arc::new(original.clone()));
        script.namespace_context = Some(Box::new(proof.namespace_key.clone()));
        assert!(bindings.restore_script_bindings(&mut script));
        assert_eq!(script.expression_preparations, vec![proof.clone()]);
        let selected = bindings
            .selected_source_in_context(&original, &proof.namespace_key)
            .unwrap();
        assert_eq!(
            script.implicit_math_invocations,
            selected.implicit_math_invocations_for_script(&original)
        );
        assert_eq!(
            script.namespace_context.as_deref(),
            Some(&proof.namespace_key)
        );
    }
}
