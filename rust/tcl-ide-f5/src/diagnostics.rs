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

//! Convert F5 model diagnostics to the publication geometry shared by IDEs.

use core::str::FromStr;

use tcl_bigip::validator::{ConfigDiagnostic, DiagSeverity};
use tcl_core_types::{DiagCode, Severity, UnknownDiagCode};
use tcl_ide_diagnostics::diagnostic_policy::Finding;
use tcl_lexer::Span;
use tcl_model::diagnostic::{Diagnostic, Producer};

/// Project a BIG-IP configuration or iApp model diagnostic to the IDE report.
/// The model's inclusive end offset is converted to an exclusive byte span.
/// Model subjects remain in the domain report.
///
/// # Errors
///
/// Returns an error when the model reports a code outside the diagnostic catalogue.
pub fn configuration_finding(diagnostic: &ConfigDiagnostic) -> Result<Finding, UnknownDiagCode> {
    let code = DiagCode::from_str(&diagnostic.code)?;
    let start = diagnostic.range.start.offset;
    let end = diagnostic.range.end.offset.saturating_add(1).max(start);
    let severity = match diagnostic.severity {
        DiagSeverity::Warning => Severity::Warning,
        DiagSeverity::Hint => Severity::Hint,
    };
    Ok(Finding {
        diagnostic: Diagnostic::new(
            Producer::BigipModel,
            code,
            Span::new(start, end),
            diagnostic.message.clone(),
            severity,
        ),
        data: None,
    })
}
