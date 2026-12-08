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

//! Source diagnostics for built-in iRules advisory command forms.

use super::CallWords;
use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, IrulesAdvisoryFinding, Severity};
use tcl_core_types::DiagCode;
use tcl_lexer::TokenType;
use tcl_registry::irules_advisories::{self, Applicability};

impl Analyser {
    pub(in crate::analyser) fn emit_irules_advisory(&mut self, call: CallWords<'_>) {
        if !self.profile.is_irules() {
            return;
        }
        let Some(advisory) = self
            .registry
            .as_deref()
            .and_then(|registry| registry.get(call.cmd_name))
            .and_then(|spec| irules_advisories::for_command(spec.name))
        else {
            return;
        };
        let qualified = self.resolve_command_qualified_name(call.cmd_name, call.scope_path);
        if self.result.all_procs.contains_key(&qualified)
            || self
                .result
                .all_procs
                .contains_key(&crate::naming::normalise_qualified_name(advisory.command))
        {
            return;
        }

        let (span, form) = if let Some(selector) = advisory.subcommand {
            let Some(&token) = call.arg_tokens.first() else {
                return;
            };
            if call.arg_single.first() != Some(&true)
                || call.arg_expand_in.get(1) == Some(&true)
                || !matches!(token.kind, TokenType::Str | TokenType::Esc)
            {
                return;
            }
            let map = self.cached_source_map();
            let value = crate::value_transfer::recorded_word_value(
                map.token_text(token),
                token.kind == TokenType::Str,
                &self.lexer_config(),
            );
            if value.as_deref() != Some(selector) {
                return;
            }
            (token.span, format!("{} {selector}", advisory.command))
        } else {
            (call.cmd_tok.span, advisory.command.to_owned())
        };

        let target = self.library_versions.bigip_version.as_deref();
        let applicability = advisory.applicability(target);
        let (severity, evidence) = match (applicability, target) {
            (Applicability::ConfirmedFix, _) => return,
            (Applicability::AffectedRelease, Some(target)) => (
                Severity::Warning,
                format!(
                    "BIG-IP {target} falls in an affected release range. Check the installed build and configuration."
                ),
            ),
            (_, Some(target)) => (
                Severity::Info,
                format!(
                    "Applicability to BIG-IP {target} requires verification against the installed build and configuration."
                ),
            ),
            (_, None) => (
                Severity::Info,
                "Check the installed BIG-IP build and configuration.".to_owned(),
            ),
        };
        let mut finding = Diagnostic::new(
            DiagCode::Irule2005,
            span,
            format!(
                "'{form}' is covered by F5 {} ({}). {evidence}",
                advisory.article, advisory.cve,
            ),
            severity,
        );
        finding.irules_advisory = Some(Box::new(IrulesAdvisoryFinding {
            advisory,
            applicability,
            target_version: target.map(str::to_owned),
        }));
        self.result.diagnostics.push(finding);
    }
}
