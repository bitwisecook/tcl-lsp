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

//! Typed cancellation evidence scoped to one actual direct provider pass.
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum ReadFailure {
    #[default]
    Unobserved,
    PendingWriteOnly,
    Terminal,
}

/// Collect cancellation outcomes for one direct diagnostic provider pass.
#[derive(Clone, Default)]
pub struct DiagnosticReadCancellations(Arc<Mutex<ReadFailure>>);

impl DiagnosticReadCancellations {
    /// Record the cancellation from a failed database read.
    pub fn observe(&self, reason: &salsa::Cancelled) {
        let next = match reason {
            // `Local` is raised only when a live publication drains the
            // snapshot census: like a pending write, the revision moved on.
            salsa::Cancelled::PendingWrite | salsa::Cancelled::Local => {
                ReadFailure::PendingWriteOnly
            }
            _ => ReadFailure::Terminal,
        };
        if let Ok(mut state) = self.0.lock() {
            *state = if *state == ReadFailure::Terminal || next == ReadFailure::Terminal {
                ReadFailure::Terminal
            } else {
                next
            };
        }
    }

    /// Record a producer failure that prevents pending-write recovery.
    pub fn terminal(&self) {
        if let Ok(mut state) = self.0.lock() {
            *state = ReadFailure::Terminal;
        }
    }

    /// Whether at least one read was cancelled and every failure is recoverable.
    #[must_use]
    pub fn pending_write_only(&self) -> bool {
        self.0
            .lock()
            .is_ok_and(|state| *state == ReadFailure::PendingWriteOnly)
    }
}

/// Record a cancelled read when this pass tracks cancellations.
pub fn observe(scope: Option<&DiagnosticReadCancellations>, reason: &salsa::Cancelled) {
    if let Some(scope) = scope {
        scope.observe(reason);
    }
}

/// Record a terminal failure when this pass tracks cancellations.
pub fn terminal(scope: Option<&DiagnosticReadCancellations>) {
    if let Some(scope) = scope {
        scope.terminal();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_actual_pending_write_is_recoverable() {
        for (reason, pending) in [
            (salsa::Cancelled::PendingWrite, true),
            (salsa::Cancelled::Local, true),
            (salsa::Cancelled::PropagatedPanic, false),
        ] {
            let scope = DiagnosticReadCancellations::default();
            assert!(!scope.pending_write_only());
            let result: Result<(), salsa::Cancelled> = Err(reason);
            assert!(
                result
                    .inspect_err(|reason| observe(Some(&scope), reason))
                    .ok()
                    .is_none()
            );
            assert_eq!(scope.pending_write_only(), pending);
        }
    }

    #[test]
    fn terminal_joined_producers_dominate_in_either_order_and_scopes_are_independent() {
        for terminal_reason in [salsa::Cancelled::PropagatedPanic] {
            for terminal_first in [false, true] {
                let scope = DiagnosticReadCancellations::default();
                if terminal_first {
                    scope.observe(&terminal_reason);
                }
                scope.observe(&salsa::Cancelled::PendingWrite);
                if !terminal_first {
                    scope.observe(&terminal_reason);
                }
                assert!(!scope.pending_write_only());
                let independent = DiagnosticReadCancellations::default();
                independent.observe(&salsa::Cancelled::PendingWrite);
                assert!(independent.pending_write_only());
                independent.terminal();
                assert!(!independent.pending_write_only());
            }
        }
    }
}
