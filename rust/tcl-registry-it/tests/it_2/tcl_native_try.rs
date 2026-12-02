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
use tcl_registry::native_compilation::*;
use tcl_registry::{InvocationWords, SemanticOperationId};

#[test]
fn try_compiler_shares_clauses_and_protected_child_contexts() {
    super::install_surfaces();
    let dialect = InvocationDialect::for_version(TclVersion::V8_6);
    let spec = NativeCompilationSpec {
        grammar: tcl_registry::native_compilation::NativeCompilationGrammar::Try,
        operation: SemanticOperationId::StructuredLowering(
            tcl_registry::hooks::LoweringHookId::Try,
        ),
        body: NativeBodyCompilation::Inherit,
    };
    let context = NativeCompilationContext {
        mode: NativeCompilationMode::BytecodeObject,
        frame: NativeCompilationFrame::ProcedureCode,
        catch_depth: Some(2),
        loop_depth: 0,
    };
    let args = [
        "expr {1+2}",
        "on",
        "error",
        "m o",
        "set m handled",
        "finally",
        "set done 1",
    ];
    let words = InvocationWords::literals("try", &args).with_dialect(dialect);
    let shapes = [NativeCompilationWordShape::BracedLiteral; 7];
    let selection = spec.select(words, &shapes, Some(dialect), context);
    assert!(matches!(
        selection,
        NativeCompilationSelection::Inline { .. }
    ));
    let registry = tcl_registry::CommandRegistry::build_default();
    let facts = registry
        .resolve_structured_invocation(words, dialect.authoring_query())
        .resolved()
        .expect("installed try descriptor")
        .facts();
    let NativeCompiledBodies::Known(bodies) =
        spec.compiled_bodies(selection, words, &shapes, &facts, Some(dialect))
    else {
        panic!("closed clauses");
    };
    assert_eq!(
        bodies.iter().map(|body| body.argument).collect::<Vec<_>>(),
        [0, 4, 6]
    );
    assert!(
        bodies
            .iter()
            .all(|body| body.entered_context(context).unwrap().catch_depth == Some(3))
    );
    assert_eq!(
        spec.select(
            words,
            &shapes,
            Some(dialect),
            NativeCompilationContext {
                frame: NativeCompilationFrame::ScriptCode,
                ..context
            }
        ),
        NativeCompilationSelection::Generic
    );
    let finally = InvocationWords::literals("try", &["return value", "finally", "set done 1"])
        .with_dialect(dialect);
    assert!(matches!(
        spec.select(
            finally,
            &shapes[..3],
            Some(dialect),
            NativeCompilationContext {
                frame: NativeCompilationFrame::ScriptCode,
                ..context
            }
        ),
        NativeCompilationSelection::Inline { .. }
    ));
}
