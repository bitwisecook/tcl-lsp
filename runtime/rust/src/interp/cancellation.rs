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

use super::{Code, Interp, InterpState};
use crate::obj::TclObj;

impl Interp {
    /// Cancel this interpreter and mark its descendants, which report their own
    /// cancellation result.
    pub(crate) fn request_cancellation(&self, unwind: bool, message: Vec<u8>) {
        self.cancellation.borrow_mut().request(unwind, message);
        self.update_descendants(|state| state.cancellation.borrow_mut().mark(unwind));
    }

    /// `interp eval` clears the requests of descendants that run nothing.
    pub(crate) fn reset_idle_descendant_cancellations(&self) {
        self.update_descendants(|state| {
            if state.eval_depth.get() == 0 {
                state.cancellation.borrow_mut().reset();
            }
        });
    }

    fn update_descendants(&self, update: impl Fn(&InterpState)) {
        let mut pending: Vec<_> = self.children.borrow().values().cloned().collect();
        while let Some(child) = pending.pop() {
            update(&child);
            pending.extend(child.children.borrow().values().cloned());
        }
    }

    /// Raise a pending cancellation, consuming a request that is not `-unwind`.
    pub(super) fn poll_cancellation(&mut self) -> Option<Code> {
        let (message, code) = self
            .cancellation
            .borrow_mut()
            .error()
            .map(|(message, code)| (message.to_vec(), code))?;
        Some(self.error_with_code(&message, &code))
    }

    /// A command has completed with `code`. Its success exposes a pending
    /// cancellation; an exception outside a compiled handler stands for it.
    pub(super) fn settle_cancellation(&mut self, code: Code) -> Code {
        let code = if code == Code::Ok {
            self.poll_cancellation().unwrap_or(code)
        } else {
            if matches!(code, Code::Error | Code::Return | Code::Other(_))
                && self.cancellation_handler_frame.get() != Some(self.cmd_frames.borrow().len())
            {
                self.cancellation.borrow_mut().discard_once();
            }
            code
        };
        self.cancellation
            .borrow_mut()
            .finish_evaluation(self.eval_depth.get() == 0);
        code
    }

    /// Evaluate a `catch` or `try` body, and say whether its completion passes
    /// the compiled exception range that covers it. An inline literal shares
    /// that range; a substituted script runs in its own bytecode unit first.
    pub(crate) fn eval_exception_body(
        &mut self,
        body: *mut TclObj,
        literal_if_compiled: Option<bool>,
    ) -> (Code, bool) {
        // Compiling a script object starts at line 1; a literal body of a
        // compiled command is compiled with its caller.
        if literal_if_compiled != Some(true) {
            self.error_line.set(1);
        }
        let depth = self.cmd_frames.borrow().len();
        let shares_frame = depth > 0 && self.in_proc() && self.arg_loc(body).is_some();
        self.with_exception_range(
            literal_if_compiled,
            depth + usize::from(!shares_frame),
            |interp| interp.eval_control_body(body),
        )
    }

    /// Run `body` in an exception range, whose inline commands run in the frame
    /// numbered `frame`: `literal_if_compiled` says whether the script of a
    /// range the release compiles is literal, and is `None` without one.
    pub(super) fn with_exception_range(
        &mut self,
        literal_if_compiled: Option<bool>,
        frame: usize,
        body: impl FnOnce(&mut Self) -> Code,
    ) -> (Code, bool) {
        let handler_frame = (literal_if_compiled == Some(true)).then_some(frame);
        let enclosing = self.cancellation_handler_frame.replace(handler_frame);
        let saved_skip = self.skip_inline_handlers.replace(false);
        let code = body(self);
        let nested_skip = self.skip_inline_handlers.replace(saved_skip);
        self.cancellation_handler_frame.set(enclosing);

        if literal_if_compiled.is_none() || code == Code::Ok {
            return (code, false);
        }
        let canceled_loop = matches!(code, Code::Break | Code::Continue)
            .then(|| self.poll_cancellation())
            .flatten();
        let completion = match canceled_loop {
            Some(canceled) => (canceled, true),
            None => (
                code,
                nested_skip || self.cancellation.borrow_mut().skip_exception_handler(),
            ),
        };
        if completion.1 && enclosing == Some(self.cmd_frames.borrow().len()) {
            self.skip_inline_handlers.set(true);
        }
        completion
    }
}
