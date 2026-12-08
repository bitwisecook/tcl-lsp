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

//! Check measured request-side pending collection behaviour on plain HTTP virtuals.

use tcl_irules::response_commitment::{
    CollectionConflict, ResponseHandler, find_collection_conflicts,
};

use super::{
    ConfigDiagnostic, ConfigDiagnosticSubject, DiagCode, DiagSeverity, RuleDiagnosticSink,
    RuleDocuments,
};
use crate::model::{BigipRule, BigipVirtualServer};

pub(super) fn check(
    server: &BigipVirtualServer,
    rules: &[&BigipRule],
    handlers: &[&[ResponseHandler]],
    documents: &RuleDocuments<'_>,
    emit: &mut RuleDiagnosticSink<'_>,
) {
    for finding in find_collection_conflicts(handlers) {
        if let Some(diagnostic) = diagnostic(server, rules, documents, &finding) {
            emit(&rules[finding.consumer].full_path, diagnostic);
        }
    }
}

fn diagnostic(
    server: &BigipVirtualServer,
    rules: &[&BigipRule],
    documents: &RuleDocuments<'_>,
    finding: &CollectionConflict,
) -> Option<ConfigDiagnostic> {
    let origin = rules[finding.origin];
    let consumer = documents.ranges(rules[finding.consumer])?;
    let origin_range = documents.ranges(origin)?;
    let line = origin_range
        .range(
            finding.pending.start() as usize,
            finding.pending.end() as usize,
        )
        .start
        .line
        + 1;
    let reach = if finding.certain {
        "raises"
    } else {
        "can raise"
    };
    let consequence = if finding.caught {
        "The call is caught and the four-byte collection stays pending."
    } else {
        "The uncaught error resets the request."
    };
    Some(ConfigDiagnostic {
        code: DiagCode::Bigip6042.as_str().to_owned(),
        message: format!(
            "On virtual server '{}' (BIG-IP 21.1.0.1), HTTP::collect {} {reach} ERR_ARG while HTTP::collect {} from '{}' (line {line}) is pending. {consequence}",
            server.full_path, finding.attempted, finding.pending_threshold, origin.full_path,
        ),
        severity: if finding.caught || !finding.certain {
            DiagSeverity::Hint
        } else {
            DiagSeverity::Warning
        },
        subject: ConfigDiagnosticSubject::IRule,
        range: consumer.range(
            finding.collect.start() as usize,
            finding.collect.end() as usize,
        ),
    })
}
