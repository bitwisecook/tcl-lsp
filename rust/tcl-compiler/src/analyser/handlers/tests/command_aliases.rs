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

//! `interp alias`, `rename` and the matching of computed command names against a moved command.

use super::*;

// handle_rename

#[test]
fn handle_rename_records_static_move() {
    let mut a = Analyser::new();
    let dynamic = a.handle_rename(
        &["target".to_string(), "target_orig".to_string()],
        &[],
        &[],
        &[],
        42,
    );
    assert!(!dynamic, "a fully static rename is not dynamic");
    assert_eq!(
        a.renamed_commands.get("::target_orig").map(String::as_str),
        Some("::target")
    );
    assert_eq!(
        a.result
            .renamed_commands
            .get("::target_orig")
            .map(String::as_str),
        Some("::target")
    );
    assert_eq!(a.rename_offsets.get("::target_orig"), Some(&42));
    // The old name is recorded as deleted from this offset —
    // confirmed against tclsh 9.0.4: `target` becomes an unknown
    // command, not still callable under its original arity.
    assert_eq!(a.deleted_commands.get("::target"), Some(&42));
}

#[test]
fn handle_rename_deletion_records_old_name_as_deleted() {
    // `rename OLD {}` deletes OLD — no new binding to record (it is
    // not a "dynamic" rename either, nothing to widen for), but OLD
    // itself must be recorded as gone (confirmed against tclsh
    // 9.0.4: also "invalid command name" afterwards).
    let mut a = Analyser::new();
    let dynamic = a.handle_rename(&["target".to_string(), String::new()], &[], &[], &[], 7);
    assert!(!dynamic);
    assert_eq!(a.renamed_commands.len(), 0);
    assert_eq!(a.deleted_commands.get("::target"), Some(&7));
}

#[test]
fn handle_rename_dynamic_old_name_reports_dynamic() {
    let mut a = Analyser::new();
    let dynamic = a.handle_rename(&["$x".to_string(), "y".to_string()], &[], &[], &[], 0);
    assert!(dynamic, "rename $x y cannot be resolved statically");
    assert_eq!(a.renamed_commands.len(), 0);
    assert_eq!(a.deleted_commands.len(), 0);
}

#[test]
fn handle_rename_dynamic_new_name_reports_dynamic() {
    let mut a = Analyser::new();
    let dynamic = a.handle_rename(&["x".to_string(), "y[z]".to_string()], &[], &[], &[], 0);
    assert!(dynamic, "rename x y[z] cannot be resolved statically");
    assert_eq!(a.renamed_commands.len(), 0);
    assert_eq!(a.deleted_commands.len(), 0);
}

#[test]
fn handle_rename_wrong_shape_no_op() {
    let mut a = Analyser::new();
    let dynamic = a.handle_rename(&["onlyone".to_string()], &[], &[], &[], 0);
    assert!(!dynamic);
    assert_eq!(a.renamed_commands.len(), 0);
    assert_eq!(a.deleted_commands.len(), 0);
}
