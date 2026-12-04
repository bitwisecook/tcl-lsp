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

//! Join provider completion with the session's typed cancellation evidence.

pub(super) use tcl_lsp_session::diagnostic_read_cancellation::{
    DiagnosticReadCancellations, observe, terminal,
};

pub(super) fn terminal_if_context(
    scope: Option<&DiagnosticReadCancellations>,
    completion: Result<(), super::DiagnosticUnavailable>,
) {
    if matches!(completion, Err(super::DiagnosticUnavailable::Context)) {
        terminal(scope);
    }
}

#[cfg(test)]
mod tests {
    use tcl_compiler::analysis_control::{AnalysisCheckpoint, checkpoint};
    use tcl_lsp_session::tracked_locks::{SnapshotCancellation, cancellable_catch};

    use super::*;

    #[test]
    fn actual_unavailable_provider_completion_prevents_pending_write_recovery() {
        use std::ops::ControlFlow;
        let uri = "file:///typed-pending-write.tcl".parse().unwrap();
        for cross_file in [false, true] {
            let scope = DiagnosticReadCancellations::default();
            let db = tcl_lsp_db::TclDatabase::default();
            db.snapshot_cancellation().unwrap().cancel();
            let reason = cancellable_catch(&db, || checkpoint(AnalysisCheckpoint::Command))
                .expect_err("a cancelled read stops at its next checkpoint");
            scope.observe(&reason);
            assert!(scope.pending_write_only());
            let completion = super::super::deep_provider_completion(
                &uri,
                cross_file,
                None,
                &ControlFlow::Continue(None),
                &ControlFlow::Continue(None),
            );
            assert!(matches!(
                completion,
                Err(super::super::DiagnosticUnavailable::Context)
            ));
            terminal_if_context(Some(&scope), completion);
            assert!(!scope.pending_write_only());
        }
    }
}
