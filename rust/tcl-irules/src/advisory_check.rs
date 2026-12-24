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

//! IRULE2005: a command form that an F5 security advisory covers.

use std::collections::BTreeMap;

use tcl_core_types::{DiagCode, Severity};
use tcl_diagnostics::rules::SiteContext;
use tcl_model::diagnostic::{Diagnostic, DiagnosticReference, Producer};
use tcl_registry::f5::advisories::{self, Applicability};

pub(super) fn check(site: &SiteContext<'_>) -> Option<Diagnostic> {
    let original = site.original_invocation()?;
    let advisory = advisories::for_command(original.command())?;
    let (span, form) = match advisory.subcommand {
        None => (site.command_token.span, advisory.command.to_owned()),
        Some(selector) => {
            let selected = original.with_schema(|schema| {
                schema
                    .words
                    .arguments()
                    .get(0)?
                    .literal()
                    .map(str::to_owned)
            })??;
            if selected != selector {
                return None;
            }
            let span = site.tokens.first()?.span;
            (span, format!("{} {selector}", advisory.command))
        }
    };
    let target = site.library_versions.bigip_version.as_deref();
    let applicability = advisory.applicability(target);
    let (severity, evidence) = match (applicability, target) {
        (Applicability::ConfirmedFix, _) => return None,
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
    let mut details = BTreeMap::from([
        ("cve", advisory.cve.to_owned()),
        ("article", advisory.article.to_owned()),
        ("applicability", applicability.as_str().to_owned()),
    ]);
    details.extend(target.map(|target| ("targetVersion", target.to_owned())));
    Some(
        Diagnostic::new(
            Producer::Analyser,
            DiagCode::Irule2005,
            span,
            format!(
                "'{form}' is covered by F5 {} ({}). {evidence}",
                advisory.article, advisory.cve
            ),
            severity,
        )
        .with_reference(DiagnosticReference {
            url: advisory.article_url(),
            details,
        }),
    )
}
