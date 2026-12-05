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
fn caller_ssa_read_key_uses_typed_activation_identity() {
    // Implementation contract: naming.variable.invocation-caller-ssa-frame
    // docs/design/analysis/name-resolution-proofs/variable-invocation-caller-ssa-frame.md
    let context = ResolveContext::default().in_frame(
        &tcl_names::variable::VariableExecutionFrame::Procedure {
            namespace: "::".to_owned(),
            identity: "caller".to_owned(),
        },
    );
    let caller = VariableCellKey::Activation {
        identity: "caller".to_owned(),
        simple: "shared".into(),
    }
    .with_lifetime(11)
    .with_index("member");
    let foreign = VariableCellKey::Activation {
        identity: "callee".to_owned(),
        simple: "local".into(),
    };
    assert_eq!(
        invocation_read_key_in_context(caller.clone(), &context),
        Some(caller)
    );
    assert!(invocation_read_key_in_context(foreign.clone(), &context).is_none());
    assert!(
        invocation_read_key_in_context(
            foreign.clone(),
            &ResolveContext::default()
                .in_frame(&tcl_names::variable::VariableExecutionFrame::Global)
        )
        .is_none()
    );
    let written = VariableCellKey::Authored(foreign.compatibility_name());
    assert_eq!(
        invocation_read_key_in_context(written.clone(), &context),
        Some(written)
    );
    let shared = VariableCellKey::Namespace {
        identity: tcl_names::namespace::SourceNamespaceKey::authored("::"),
        simple: "shared".into(),
    };
    assert_eq!(
        invocation_read_key_in_context(shared.clone(), &context),
        Some(shared)
    );
}
