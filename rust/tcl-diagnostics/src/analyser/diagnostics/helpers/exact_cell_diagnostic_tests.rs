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
use tcl_names::namespace::SourceNamespaceKey;
use tcl_names::variable::VariableCellKey;

fn namespace_cell(path: tcl_core_types::ByteNamespacePath) -> VariableCellKey {
    VariableCellKey::Namespace {
        identity: SourceNamespaceKey::Native(
            tcl_runtime_api::native_compilation::NativeNamespaceContext {
                interpreter: tcl_runtime_api::native_compilation::NativeInterpreterIdentity {
                    owner: 1,
                    interpreter: 1,
                },
                token: 1,
                path,
            },
        ),
        simple: "argv".into(),
    }
}

#[test]
fn startup_facts_require_exact_root_namespace_geometry() {
    let aliases = HashSet::from(["argv".to_owned()]);
    let root = namespace_cell(tcl_core_types::ByteNamespacePath::default());
    assert_eq!(startup_cell_binding(&root, false, &aliases), ("argv", true));
    let named = namespace_cell(tcl_core_types::ByteNamespacePath::default().with_child("::"));
    assert_eq!(
        startup_cell_binding(&named, true, &aliases),
        ("argv", false)
    );
    let local = VariableCellKey::Activation {
        identity: "actual-call".into(),
        simple: "argv".into(),
    };
    assert_eq!(startup_cell_binding(&local, true, &aliases), ("", false));
}
