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

//! Diagnostics over built compilation units.
//!
//! - [`analyser`] — the document analyser ([`analyser::Analyser`]) and its
//!   result ([`analyser::AnalysisResult`]), which implements binding's
//!   `BodyReport` read view.
//! - [`compiler_checks`] — the unit-level checks the compiler pipeline runs.
//! - [`rules`] — the unit and site rule interfaces a library contributes.
//! - [`auto_path_eval`] — the `auto_path` constant folding a result carries.
//!
//! The compilation unit, the whole-unit passes and the optimiser sit below
//! this crate; it reads them and none of them reads it.

#![recursion_limit = "256"]
#![deny(missing_docs)]

macro_rules! eprintln {
    ($($arg:tt)*) => {
        if ::tcl_runtime_api::diagnostic_output::host_diagnostics_enabled() {
            ::std::eprintln!($($arg)*);
        }
    };
}

pub mod analyser;
pub mod auto_path_eval;
pub mod compiler_checks;
pub mod dead_stores;
pub mod issued;
pub mod regex_source;
pub mod rules;
pub mod script_arg;
pub mod source_command_observation;
mod table_value_provenance;
#[cfg(test)]
mod test_oo_grammar;
