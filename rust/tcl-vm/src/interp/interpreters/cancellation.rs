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

//! `interp cancel`: the request, its propagation to child interpreters, and
//! the points where a running evaluation notices it.

use crate::interp::{InterpId, InterpState, Vm, ok};
use crate::value::Value;
use tcl_runtime_api::Completion;

impl Vm {
    /// Cancel interpreter `id` and its descendants. A script that cancels
    /// itself fails at once.
    pub(crate) fn cancel_interpreter(
        &mut self,
        id: InterpId,
        unwind: bool,
        message: Vec<u8>,
    ) -> Completion<Value> {
        self.in_interp(id, |target| {
            target.cancellation.request(unwind, message);
            target.update_descendants(|state| state.cancellation.mark(unwind));
        });
        if id == self.cur_interp()
            && let Some(completion) = self.poll_cancellation()
        {
            self.finish_cancellation();
            return completion;
        }
        ok(Value::empty())
    }

    fn update_descendants(&mut self, update: impl Fn(&mut InterpState)) {
        let mut pending: Vec<_> = self.children.values().copied().collect();
        while let Some(id) = pending.pop() {
            if let Some(state) = self.interps[id.0].parked.as_deref_mut() {
                update(state);
                pending.extend(state.children.values().copied());
            }
        }
    }

    /// `interp eval` clears the requests of descendants that run nothing.
    pub(crate) fn reset_idle_descendant_cancellations(&mut self) {
        self.update_descendants(|state| {
            if state.evaluation_depth == 0 {
                state.cancellation.reset();
            }
        });
    }

    /// An evaluation has ended: the outermost one clears the request.
    pub(crate) fn finish_cancellation(&mut self) {
        let idle = self.evaluation_depth == 0;
        self.cancellation.finish_evaluation(idle);
    }

    /// The error of a pending cancellation, consuming a request that is not
    /// `-unwind`.
    pub(crate) fn poll_cancellation(&mut self) -> Option<Completion<Value>> {
        let (message, code) = self.cancellation.error()?;
        Some(crate::command::err_with_code(message, &code))
    }
}
