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

//! Moved from `tcl-compiler/src/var_resolve/original_bytes.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::var_resolve::ResolveContext;
use tcl_compiler::var_resolve::*;
use tcl_dialect::TclVersion;
use tcl_names::namespace::SourceNamespaceKey;
use tcl_names::place::PlaceKind;
use tcl_registry::CommandRegistry;
use tcl_registry::TraceOperation;
use tcl_syntax::naming::ExecutionNamePolicy;
use tcl_syntax::naming::NamePolicyProtocol;
use tcl_syntax::naming::NativeNameProtocol;
use tcl_syntax::naming::NativeVariableInputForm;

fn context(version: TclVersion) -> ResolveContext {
    let mut context = ResolveContext::for_function("::f");
    context.execution_name_policy = Some(ExecutionNamePolicy::NativeRecipe(
        NamePolicyProtocol::authored_tcl(version),
    ));
    context.invocation_dialect = Some(tcl_native_model::InvocationDialect::for_version(version));
    context.retain_namespace_world(
        SourceNamespaceKey::authored("::"),
        [SourceNamespaceKey::authored("::")],
        Some(NativeNameProtocol::C(version)),
    );
    context
}

#[test]
// Implementation contract: naming.variable.byte-cell-correspondence
// docs/design/analysis/name-resolution-proofs/variable.byte-cell-correspondence.md
fn counted_runtime_roots_indices_aliases_and_observers_share_one_cell_owner() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for version in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let mut context = context(version);
        let root = b"v\xed\xa0\x80";
        let input = NativeVariableInputForm::Separate {
            root,
            element: Some(b"k\xed\xa0\x81"),
        };
        let indexed = resolve_evaluated_variable_input(
            input,
            &context,
            false,
            registry.facts(),
            TraceOperation::Read,
        );
        assert_eq!(indexed.kind, PlaceKind::ArrayElem);
        assert_eq!(indexed.cell.as_ref().unwrap().name.as_bytes(), root);
        assert_eq!(
            indexed.index.as_ref().unwrap().value.as_bytes(),
            b"k\xed\xa0\x81"
        );
        let exact = cell_key(&indexed);
        context.trace_registrations.insert(
            exact.clone(),
            vec![(vec![TraceOperation::Write], "watch".into())],
        );
        assert!(
            !resolve_evaluated_variable_input(
                input,
                &context,
                false,
                registry.facts(),
                TraceOperation::Read
            )
            .observed
        );
        assert!(
            resolve_evaluated_variable_input(
                input,
                &context,
                false,
                registry.facts(),
                TraceOperation::Write
            )
            .observed
        );
        let target = resolve_evaluated_variable_input(
            NativeVariableInputForm::Separate {
                root: b"other\xff",
                element: None,
            },
            &context,
            false,
            registry.facts(),
            TraceOperation::Read,
        );
        context.alias_bindings.insert(exact, target.clone());
        let alias = resolve_evaluated_variable_input(
            NativeVariableInputForm::Separate {
                root,
                element: None,
            },
            &context,
            false,
            registry.facts(),
            TraceOperation::Read,
        );
        assert_eq!(cell_key(&alias), cell_key(&target));
    }
}

// Implementation contract: naming.variable.byte-cell-correspondence
// docs/design/analysis/name-resolution-proofs/variable.byte-cell-correspondence.md
#[test]
fn counted_runtime_input_rejects_missing_or_conflicting_recipe_and_preserves_extent() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for version in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let mut context = context(version);
        let input = NativeVariableInputForm::Separate {
            root: b"v\0tail",
            element: Some(b"k\0tail"),
        };
        let exact = resolve_evaluated_variable_input(
            input,
            &context,
            false,
            registry.facts(),
            TraceOperation::Read,
        );
        assert_eq!(
            exact.cell.as_ref().unwrap().name.as_bytes(),
            if version == TclVersion::V8_4 {
                b"v".as_slice()
            } else {
                b"v\0tail".as_slice()
            }
        );
        // Separate array-element operands have a distinct version-selected extent.
        assert_eq!(
            exact.index.as_ref().unwrap().value.as_bytes(),
            if version == TclVersion::V8_4 {
                b"k".as_slice()
            } else {
                b"k\0tail".as_slice()
            }
        );
        context.execution_name_policy = None;
        assert_eq!(
            resolve_evaluated_variable_input(
                input,
                &context,
                false,
                registry.facts(),
                TraceOperation::Read
            )
            .kind,
            PlaceKind::Unknown
        );
        context.execution_name_policy = Some(ExecutionNamePolicy::NativeRecipe(
            NamePolicyProtocol::authored_jim084(),
        ));
        assert_eq!(
            resolve_evaluated_variable_input(
                input,
                &context,
                false,
                registry.facts(),
                TraceOperation::Read
            )
            .kind,
            PlaceKind::Unknown
        );
    }
}
