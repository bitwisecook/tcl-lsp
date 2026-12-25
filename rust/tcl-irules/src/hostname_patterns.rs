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
//! W316 for patterns that iRules match against a host value.

use tcl_diagnostics::rules::{UnitSource, host_pattern_diagnostics};
use tcl_model::diagnostic::Diagnostic;
use tcl_registry::facts::FactView;
use tcl_unit::api::CompilationUnit;
use tcl_unit::uri_split::{HostTarget, find_host_patterns};

pub(super) fn check(
    unit: &CompilationUnit,
    registry: FactView<'_>,
    source: &UnitSource<'_>,
    out: &mut Vec<Diagnostic>,
) {
    let target = HostTarget {
        release: source.library_versions.bigip_version.as_deref(),
        module: source.irule_module,
    };
    let dialect = tcl_dialect::DialectProfile::irules();
    for function in unit.analysable_functions() {
        for pattern in find_host_patterns(function, unit, registry, Some(dialect), target) {
            out.extend(host_pattern_diagnostics(&unit.source, &pattern, dialect));
        }
    }
}
