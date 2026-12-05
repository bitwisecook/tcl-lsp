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

//! Per-document diagnostics worker claims and trailing-edge debounce.

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::sync::Arc;

use ls_types::Uri;
use tokio::sync::Mutex;

use crate::admission::AnalysisAdmission;

/// Debounce interval before a scheduled diagnostics run starts work.  A burst
/// of keystrokes within this window collapses to a single analysis (the
/// generation check supersedes earlier scheduled runs).  Small enough that
/// diagnostics still feel immediate after typing stops.
const DIAGNOSTICS_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(50);

/// Per-URI worker claim and its latest analyser inputs.
pub struct DiagnosticSlot<I> {
    /// An edit arrived that the running worker has not yet analysed.  Just a
    /// flag: the worker reads the document's *current* state at drain time, so
    /// it is robust to out-of-order edit processing (a late, lower-version edit
    /// can't clobber a captured job — there is no captured job).
    pub dirty: bool,
    /// Advances whenever new work is scheduled.  The worker samples this
    /// before its debounce sleep and only starts analysis when the generation
    /// remains unchanged for the whole window, making the debounce trailing-
    /// edge rather than a fixed delay from the burst's first edit.
    pub generation: u64,
    /// A worker task is currently draining this document.
    pub running: bool,
    /// The freshest analyser inputs (registry + per-URI config toggles).  The
    /// worker reads this at drain time rather than a snapshot captured when it
    /// spawned, so a config change (optimiser / diagnostics toggle) that arrives
    /// while the worker is mid-flight is analysed under the *new* toggles, not
    /// the stale ones — otherwise a disabled optimiser would keep emitting
    /// O-codes until the next document edit.
    ///
    /// Resolving these is the expensive half of scheduling, so an ordinary edit
    /// reuses what is here rather than re-reading a dozen config mutexes per
    /// keystroke.  [`Self::inputs_epoch`] is what keeps that reuse honest.
    pub latest_inputs: Option<I>,
    /// The analyser-input epoch at which `latest_inputs` was resolved.
    ///
    /// The cache above may only be reused while the configuration it was read
    /// from is still current.  Without this stamp the edit path (which does not
    /// force a refresh) would silently analyse under whatever config was in
    /// force at the *previous* schedule.
    ///
    /// The scheduler admits the inputs when the epoch was the same before and
    /// after the resolve that produced `latest_inputs` (so the snapshot is not
    /// half from each side of an apply), and the pair only ever moves *forwards*
    /// (so a slow resolve landing after a faster one cannot stamp the slot back
    /// into the past). Without the second, the reuse check above would go on to
    /// call the older snapshot current.
    pub inputs_epoch: u64,
    /// The admission the worker waits on before it analyses; the process's
    /// shared one when the slot was not scheduled through a backend.
    pub admission: Option<Arc<AnalysisAdmission>>,
}

impl<I> Default for DiagnosticSlot<I> {
    fn default() -> Self {
        Self {
            dirty: false,
            generation: 0,
            running: false,
            latest_inputs: None,
            inputs_epoch: 0,
            admission: None,
        }
    }
}

impl<I> DiagnosticSlot<I> {
    /// Mark a new generation of pending work after a document edit.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.generation = self.generation.wrapping_add(1);
    }
}

/// Release the worker's claim on `uri`'s slot.
///
/// A slot whose `latest_inputs` were cleared belongs to a document that is no
/// longer open (closing the document clears them), so the slot
/// itself is dropped; an open document keeps its slot, with `running` cleared so
/// the next edit starts a fresh worker.
///
/// Dropping the slot is what bounds closed-file state: keeping one for every
/// URI ever scheduled would retain the analyser inputs — per-URI clones of the
/// disabled / extra-command / severity-override / entry-point sets — for the
/// process's life, so browsing a workspace would grow `diag_slots` without
/// limit.  Retaining it buys nothing: `did_open` re-resolves the inputs
/// unconditionally, so a reopened document never
/// reads them.
pub fn retire_slot<I>(slots: &mut HashMap<Uri, DiagnosticSlot<I>, impl BuildHasher>, uri: &Uri) {
    let Some(slot) = slots.get_mut(uri) else {
        return;
    };
    if slot.latest_inputs.is_none() {
        slots.remove(uri);
    } else {
        slot.running = false;
    }
}

/// Wait until `uri`'s scheduled diagnostics generation has stayed unchanged
/// for one full debounce window.  Returns that stable generation, or `None`
/// when the slot disappeared or no longer has work.
///
/// When no work remains, this retires the worker's slot while still holding
/// the slot-map lock.  That makes observing a clean slot and releasing its
/// worker claim one transition: an edit that follows either sees a removed /
/// non-running slot and starts a new worker, or is folded into the still-live
/// worker before it makes that decision.
pub async fn stable_diagnostics_generation<I>(
    slots: &Mutex<HashMap<Uri, DiagnosticSlot<I>, impl BuildHasher>>,
    uri: &Uri,
) -> Option<u64> {
    loop {
        let generation = {
            let mut guard = slots.lock().await;
            let (dirty, generation) = guard.get(uri).map(|slot| (slot.dirty, slot.generation))?;
            if !dirty {
                retire_slot(&mut guard, uri);
                return None;
            }
            generation
        };
        tcl_lsp_session::rt::sleep(DIAGNOSTICS_DEBOUNCE).await;
        let mut guard = slots.lock().await;
        let (dirty, current_generation) =
            guard.get(uri).map(|slot| (slot.dirty, slot.generation))?;
        if !dirty {
            retire_slot(&mut guard, uri);
            return None;
        }
        if current_generation == generation {
            return Some(generation);
        }
    }
}
