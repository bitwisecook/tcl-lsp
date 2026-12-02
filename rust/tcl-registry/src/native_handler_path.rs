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

//! Original nested ensemble dependencies of a reached normal value handler.

use crate::{InvocationArguments, native_compilation::NativeCompilerImplementationLookup};

/// Exact frozen operand selecting one audited nested native dispatch path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NativeHandlerLookupPaths {
    /// Operand relative to the selected semantic subcommand's argument view.
    pub argument: usize,
    /// Authored literal selections. Missing or unknown values supply no path.
    pub alternatives: &'static [NativeHandlerLookupPath],
}

/// One original public-to-private dispatch chain, in actual lookup order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NativeHandlerLookupPath {
    /// Exact frozen selector value; abbreviations require separate evidence.
    pub value: &'static str,
    /// Each intermediate ensemble and terminal worker must independently match.
    pub lookups: &'static [NativeCompilerImplementationLookup],
}

impl NativeHandlerLookupPaths {
    /// Select descriptor dependencies without proving any live implementation.
    /// Dynamic values, expansion or unlisted selections retain uncertainty.
    #[must_use]
    pub fn select(
        &'static self,
        arguments: InvocationArguments<'_>,
        argument_offset: usize,
    ) -> Option<&'static [NativeCompilerImplementationLookup]> {
        arguments.exact_argv_len()?;
        let value = arguments.literal_at(argument_offset.checked_add(self.argument)?)?;
        let mut paths = self.alternatives.iter().filter(|path| path.value == value);
        let selected = paths.next()?;
        paths.next().is_none().then_some(selected.lookups)
    }
}
