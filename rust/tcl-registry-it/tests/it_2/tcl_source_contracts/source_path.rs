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

use tcl_registry::source_path::{SourcePathInvocation, SourcePathOperation};

#[test]
fn authored_source_path_operations_keep_selected_members_and_exact_effective_argv() {
    crate::install_surfaces();
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    let registry = tcl_registry::CommandRegistry::build_default();
    let query = |head: &str, args: &[&str]| {
        registry
            .resolve_invocation(head, args, None)?
            .authored_source_path_operation()
    };
    assert_eq!(
        query("file", &["join", "/ROOT", "sub"]),
        Some(SourcePathInvocation {
            operation: SourcePathOperation::Join,
            arguments: 1..3,
        })
    );
    assert_eq!(
        query("file", &["dirn", "/ROOT/sub"]),
        Some(SourcePathInvocation {
            operation: SourcePathOperation::Dirname,
            arguments: 1..2,
        })
    );
    assert_eq!(
        query("info", &["script"]),
        Some(SourcePathInvocation {
            operation: SourcePathOperation::ScriptPath,
            arguments: 1..1,
        })
    );
    assert_eq!(query("list", &["join", "/ROOT", "sub"]), None);
    assert_eq!(query("file", &["join"]), None);
    assert_eq!(query("info", &["script", "/override"]), None);
    let args = [
        tcl_registry::InvocationWord::Literal("join"),
        tcl_registry::InvocationWord::Expanded,
    ];
    let words = tcl_registry::InvocationWords::structured(
        tcl_registry::InvocationWord::Literal("file"),
        &args,
    );
    assert!(
        registry
            .resolve_structured_invocation(words, None)
            .resolved()
            .and_then(|invocation| invocation.authored_source_path_operation())
            .is_none()
    );
}
