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

//! The native trace behind `tcl_precision` (C's `TclPrecTraceProc`,
//! `tclUtil.c`), on the releases that have the variable
//! ([`tcl_dialect::NumberSyntax::precision_variable`]).
//!
//! `Tcl_CreateInterp` traces the variable without defining it, and the trace
//! puts itself back when the variable is unset, so it needs no registration
//! here: any access that resolves to the global runs it.

use crate::interp::{obj_bytes, Interp};
use crate::namespace::GLOBAL;
use crate::vars::TraceHome;

pub(crate) const PRECISION: &[u8] = b"tcl_precision";
const GLOBAL_PRECISION: &[u8] = b"::tcl_precision";

impl Interp {
    pub(crate) fn precision_is_traced(&self) -> bool {
        self.runtime_version()
            .number_syntax()
            .precision_variable()
            .is_some()
    }

    /// Whether the access resolved to `home` reaches `tcl_precision`.
    pub(crate) fn precision_trace_reaches(&self, home: &TraceHome) -> bool {
        home.base == PRECISION
            && home.ns == Some(GLOBAL)
            && home.level.is_none()
            && self.precision_is_traced()
    }

    /// Run the trace for `op`: a read stores the printing precision in the
    /// variable, and a write adopts the new value, or puts the old one back
    /// and returns why it was refused.
    pub(crate) fn run_precision_trace(&mut self, op: &[u8]) -> Option<&'static str> {
        let current = self.precision().get().to_string();
        match op {
            b"read" => self.set_global_raw(GLOBAL_PRECISION, current.as_bytes()),
            b"write" => {
                let refused = if self.is_safe() {
                    "can't modify precision from a safe interpreter"
                } else {
                    let value = self.var_get_at(GLOBAL_PRECISION, 0).map(obj_bytes)?;
                    let syntax = self.runtime_version().number_syntax();
                    let parsed = std::str::from_utf8(&value)
                        .ok()
                        .and_then(|text| tcl_syntax::number::parse_precision(text, syntax));
                    if let Some(precision) = parsed {
                        self.precision().set(precision);
                        self.claim_print();
                        return None;
                    }
                    "improper value for precision"
                };
                self.set_global_raw(GLOBAL_PRECISION, current.as_bytes());
                return Some(refused);
            }
            _ => {}
        }
        None
    }
}
