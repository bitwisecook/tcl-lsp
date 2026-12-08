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

//! Apply the measured timer callback context to attached HTTP iRules.

use std::collections::HashMap;

use tcl_irules::timer_context::{TimerHttpReadKind, timer_http_reads};

use super::response_commitment::{attachments, measured_builtin_profiles};
use super::{
    ConfigDiagnostic, ConfigDiagnosticSubject, DiagCode, DiagSeverity, ModelView,
    RuleDiagnosticSink, RuleDocuments,
};

pub(super) fn check(
    view: &ModelView<'_>,
    documents: &RuleDocuments<'_>,
    emit: &mut RuleDiagnosticSink<'_>,
) {
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let mut cache = HashMap::new();
    for (_, server) in view.virtual_servers.iter() {
        if !measured_builtin_profiles(view, server) {
            continue;
        }
        let Some(rules) = attachments(view, server) else {
            continue;
        };
        for rule in rules {
            let Some(ranges) = documents.ranges(rule) else {
                continue;
            };
            let reads = cache.entry(rule.full_path.as_str()).or_insert_with(|| {
                timer_http_reads(&tcl_lexer::normalise_lone_cr(&rule.source), registry)
            });
            for read in reads {
                let getter = match read.kind {
                    TimerHttpReadKind::Uri => "HTTP::uri",
                    TimerHttpReadKind::HeaderValue => "HTTP::header value",
                };
                emit(
                    &rule.full_path,
                    ConfigDiagnostic {
                        code: DiagCode::Bigip6041.as_str().to_owned(),
                        message: format!(
                            "On virtual server '{}' (BIG-IP 21.1.0.1), this deferred {getter} read fails if the timer fires because the callback has no cached HTTP header.",
                            server.full_path,
                        ),
                        severity: DiagSeverity::Hint,
                        subject: ConfigDiagnosticSubject::IRule,
                        range: ranges.range(read.span.start() as usize, read.span.end() as usize),
                    },
                );
            }
        }
    }
}
