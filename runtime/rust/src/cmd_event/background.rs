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

//! Background errors: a callback's or destructor's failure waits for an idle
//! handler of its own interpreter, which hands it to `interp bgerror`'s prefix
//! or to `bgerror`.

use crate::interp::{new_string, Code, Interp};
use crate::obj::{self, TclObj};
use tcl_dialect::TclVersion;
use tcl_syntax::value::ValueOps;

/// One completion awaiting its interpreter's background-error handler.
pub(crate) struct BackgroundReport {
    code: Code,
    message: obj::Owned,
    options: obj::Owned,
    /// The trace, and the error code beside it; a code other than an error
    /// has them only where a frame was added.
    trace: Option<(Vec<u8>, Vec<u8>)>,
}

type Refusal = tcl_runtime_api::NativeExecutionError;

impl Interp {
    /// Report the current completion as `Tcl_BackgroundException` does.
    /// `frame` ends its trace.
    pub(crate) fn queue_background_error(&mut self, code: Code, frame: Option<&[u8]>) {
        let first = match self.background_report(code, frame) {
            Ok(report) => self.background_errors_mut().push(report),
            Err(first) => {
                self.refuse_native_execution(first);
                return;
            }
        };
        if first {
            let owner = self.downgrade();
            self.events_mut().push_background_errors(owner);
        }
    }

    fn background_report(
        &mut self,
        code: Code,
        frame: Option<&[u8]>,
    ) -> Result<BackgroundReport, Refusal> {
        if let Some(frame) = frame {
            self.append_frame_noline(frame);
            if let Some(first) = self.native_execution_refusal() {
                return Err(first);
            }
        }
        let message = obj::Owned::retain(self.get_obj_result());
        let mut options = obj::Owned::fresh(crate::cmd_error::completion_options(self, code)?);
        let mut trace = None;
        if code == Code::Error || frame.is_some() {
            let info = self.completion_error_info_bytes_checked()?;
            let error_code = self.error_code_bytes_checked()?;
            if code != Code::Error {
                options = self.with_trace_options(&options, &error_code, &info)?;
            }
            trace = Some((info, error_code));
        }
        self.publish_and_reset_error();
        Ok(BackgroundReport {
            code,
            message,
            options,
            trace,
        })
    }

    fn with_trace_options(
        &mut self,
        options: &obj::Owned,
        code: &[u8],
        info: &[u8],
    ) -> Result<obj::Owned, Refusal> {
        let mut words: Vec<obj::Owned> = self
            .list_elements(&options.as_ptr())
            .map_err(|error| self.refuse_completion_value_access(error))?
            .into_iter()
            .map(obj::Owned::retain)
            .collect();
        for text in [b"-errorcode".as_slice(), code, b"-errorinfo", info] {
            words.push(obj::Owned::fresh(new_string(text)));
        }
        Ok(self.list_of(&words))
    }

    fn list_of(&mut self, words: &[obj::Owned]) -> obj::Owned {
        obj::Owned::retain(self.new_list(words.iter().map(obj::Owned::as_ptr).collect()))
    }

    /// C's `HandleBgErrors`: hand every report to the handler, those the
    /// handler adds included, until one ends in `break`.
    pub(super) fn handle_background_errors(&mut self) {
        let prefixed = self.runtime_version() >= TclVersion::V8_5;
        loop {
            let Some(report) = self.background_errors_mut().next_report() else {
                return;
            };
            if !prefixed && self.is_deleted() {
                return;
            }
            let code = if prefixed {
                self.run_background_handler(report)
            } else {
                self.run_bgerror(&report)
            };
            if self.host_refusal_pending() {
                return;
            }
            self.publish_and_reset_error();
            if code == Code::Break {
                self.background_errors_mut().discard();
                return;
            }
        }
    }

    fn run_background_handler(&mut self, report: BackgroundReport) -> Code {
        let prefix = match self.bgerror_apply(None) {
            Ok(prefix) => prefix,
            Err(error) => return self.report_cmd_error(error),
        };
        let mut words: Vec<obj::Owned> = match self.list_elements(&prefix.as_ptr()) {
            Ok(words) => words.into_iter().map(obj::Owned::retain).collect(),
            Err(error) => return self.report_cmd_error(error.into()),
        };
        let deleted = self.is_deleted();
        let mut exceeded = None;
        if !deleted && self.is_default_handler(&words) {
            exceeded = self.check_script_limits();
            if exceeded.is_none() {
                return self.run_bgerror(&report);
            }
        }
        words.push(report.message);
        words.push(report.options);
        let code = if deleted {
            self.error(b"attempt to call eval in deleted interpreter")
        } else {
            exceeded.unwrap_or_else(|| self.invoke_at_global(&words))
        };
        let silent = exceeded.is_some() && self.runtime_version() < TclVersion::V8_6;
        if code == Code::Error && !silent && !self.host_refusal_pending() && !self.is_safe() {
            let command = self.list_of(&words);
            let shown = crate::interp::obj_bytes(command.as_ptr());
            self.log_evaluated_command_bytes(1, &shown);
            if let Ok(info) = self.completion_error_info_bytes_checked() {
                let report = tcl_cmd_core::event::failed_handler_report(&info);
                self.report_to_stderr(&report);
            }
        }
        code
    }

    /// Whether `prefix` is `::tcl::Bgerror`, with no command of a script's own
    /// under that name.
    fn is_default_handler(&mut self, prefix: &[obj::Owned]) -> bool {
        let [head] = prefix else { return false };
        crate::interp::obj_bytes(head.as_ptr()) == b"::tcl::Bgerror"
            && !self.global_command_exists(head.as_ptr())
    }

    fn global_command_exists(&mut self, head: *mut TclObj) -> bool {
        match self.resolve_original_command_at(crate::namespace::GLOBAL, head) {
            Ok(found) => found.is_some(),
            Err(error) => {
                self.report_cmd_error(error.into());
                false
            }
        }
    }

    fn invoke_at_global(&mut self, words: &[obj::Owned]) -> Code {
        let words: Vec<_> = words.iter().map(obj::Owned::as_ptr).collect();
        self.with_event_global_frame(|interp| interp.dispatch(&words))
    }

    /// C's `TclDefaultBgErrorHandlerObjCmd`, 8.4's only handler: publish the
    /// error and call the application's `bgerror`.
    fn run_bgerror(&mut self, report: &BackgroundReport) -> Code {
        let mut message = report.message.clone();
        let mut trace = report.trace.clone();
        if self.runtime_version() >= TclVersion::V8_5 {
            if let Some(text) = tcl_cmd_core::event::background_message(report.code) {
                if let Some((info, _)) = &mut trace {
                    info.splice(..0, text.bytes());
                }
                message = obj::Owned::fresh(new_string(text.as_bytes()));
            }
        }
        if let Some((info, code)) = &trace {
            for (name, bytes) in [(b"::errorInfo", info), (b"::errorCode", code)] {
                let value = obj::Owned::fresh(new_string(bytes));
                let _ = self.var_set_at(name, value.as_ptr(), 0);
            }
        }
        let words = [obj::Owned::fresh(new_string(b"bgerror")), message];
        let text = crate::interp::obj_bytes(words[1].as_ptr());
        if !self.global_command_exists(words[0].as_ptr()) {
            self.report_to_stderr(trace.as_ref().map_or(&text, |(info, _)| info));
            return Code::Ok;
        }
        let code = self.invoke_at_global(&words);
        if code != Code::Error {
            return code;
        }
        if let Ok(failure) = self.completion_result_bytes_checked() {
            let report = tcl_cmd_core::event::failed_bgerror_report(&text, &failure);
            self.report_to_stderr(&report);
        }
        Code::Ok
    }

    fn report_to_stderr(&self, bytes: &[u8]) {
        if self.is_safe() || self.host_refusal_pending() {
            return;
        }
        let host = self.host();
        host.stdio().write_stderr(bytes);
        host.stdio().write_stderr(b"\n");
    }

    /// Jim's `Jim_EvalObjBackground`: call `bgerror` at once.
    pub(super) fn report_jim_background_error(&mut self) {
        let message = obj::Owned::retain(self.get_obj_result());
        let handler = obj::Owned::fresh(new_string(b"bgerror"));
        match self.resolve_original_command_at(self.current_ns(), handler.as_ptr()) {
            Ok(Some(_)) => {
                let _ = self.dispatch(&[handler.as_ptr(), message.as_ptr()]);
            }
            Ok(None) => {}
            Err(error) => {
                self.report_cmd_error(error.into());
            }
        }
    }
}
