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

//! Operational interruption of an owned analysis, independent of source facts.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// Reached compiler work, not an execution or source-authority claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisCheckpoint {
    /// Before starting an owned analysis.
    Start,
    /// Before constructing a command realm.
    Realm,
    /// Before analysing an original command.
    Command,
    /// Before analysing a body.
    Body,
    /// Before another analysis iteration.
    Fixpoint,
    /// Before collecting diagnostics.
    Diagnostics,
}
/// No complete result was produced; no partial result may be published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnalysisInterrupted {
    /// The checkpoint at which the host requested interruption.
    pub checkpoint: AnalysisCheckpoint,
}
/// A non-reentrant host scheduling probe. `true` requests interruption.
#[derive(Clone)]
pub struct AnalysisControl(Arc<dyn Fn(AnalysisCheckpoint) -> bool + Send + Sync>);
impl AnalysisControl {
    /// The callback must not consume or dispatch input or re-enter analysis.
    pub fn new(probe: impl Fn(AnalysisCheckpoint) -> bool + Send + Sync + 'static) -> Self {
        Self(Arc::new(probe))
    }
}
struct Active {
    control: AnalysisControl,
    interrupted: Cell<Option<AnalysisCheckpoint>>,
}
thread_local! { static ACTIVE: RefCell<Vec<Rc<Active>>> = const { RefCell::new(Vec::new()) }; }
struct Scope(usize);
impl Drop for Scope {
    fn drop(&mut self) {
        ACTIVE.with(|active| active.borrow_mut().truncate(self.0));
    }
}
fn interruption() -> Option<AnalysisCheckpoint> {
    ACTIVE.with(|active| {
        active
            .borrow()
            .iter()
            .find_map(|scope| scope.interrupted.get())
    })
}
/// Probe every active scheduling owner at `at`; `true` once any owner has
/// stopped the enclosing jobs. A probe may also unwind instead of answering.
#[must_use]
pub fn checkpoint(at: AnalysisCheckpoint) -> bool {
    if interruption().is_some() {
        return true;
    }
    // An inner owned job cannot mask an active outer scheduling owner. Scopes
    // are read one at a time so a probe on the hot path never allocates.
    let mut index = 0;
    while let Some(scope) = ACTIVE.with(|active| active.borrow().get(index).cloned()) {
        if (scope.control.0)(at) {
            // No enclosing owned job may publish after a nested job stopped,
            // even when its caller chooses to ignore that nested Err.
            ACTIVE.with(|active| {
                for enclosing in active.borrow().iter() {
                    enclosing.interrupted.set(Some(at));
                }
            });
            return true;
        }
        index += 1;
    }
    false
}
/// A stop point inside work that cannot publish a partial result. Probes may
/// unwind here (a host cancelling the whole job), but a `true` answer is
/// deliberately ignored: nothing is marked interrupted, so the work completes
/// exactly as it would have without this point.
pub fn unwind_point(at: AnalysisCheckpoint) {
    let mut index = 0;
    while let Some(scope) = ACTIVE.with(|active| active.borrow().get(index).cloned()) {
        let _ = (scope.control.0)(at);
        index += 1;
    }
}
/// Whether a checkpoint on this thread has stopped the active analysis.
#[must_use]
pub fn interrupted() -> bool {
    interruption().is_some()
}
/// Run `operation` under `control`; `Err` when any checkpoint stopped it.
pub fn run<T>(
    control: AnalysisControl,
    operation: impl FnOnce() -> T,
) -> Result<T, AnalysisInterrupted> {
    let active = Rc::new(Active {
        control,
        interrupted: Cell::new(None),
    });
    let depth = ACTIVE.with(|stack| {
        let mut stack = stack.borrow_mut();
        let depth = stack.len();
        stack.push(Rc::clone(&active));
        depth
    });
    let scope = Scope(depth);
    let result = operation();
    let stopped = interruption();
    drop(scope);
    match stopped {
        Some(checkpoint) => Err(AnalysisInterrupted { checkpoint }),
        None => Ok(result),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unwind_point_never_marks_the_job_interrupted() {
        let probes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = std::sync::Arc::clone(&probes);
        let job = run(
            AnalysisControl::new(move |_| {
                seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                true
            }),
            || {
                unwind_point(AnalysisCheckpoint::Body);
                interrupted()
            },
        );
        assert_eq!(job, Ok(false), "a `true` probe answer is ignored here");
        assert_eq!(probes.load(std::sync::atomic::Ordering::Relaxed), 1);
    }
}
