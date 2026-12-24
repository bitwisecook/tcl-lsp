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

use bigip_conf::validator::{ConfigDiagnostic, DiagSeverity};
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

/// Default BIG-IP partition assumed when a config carries no explicit
/// one.
const BIGIP_DEFAULT_PARTITION: &str = "Common";

/// The BIG-IP config / iApp model validators' output as findings. A
/// [`bigip_conf::validator::ConfigDiagnostic`] carries an **inclusive** end
/// offset; the conversion makes it exclusive, as every other producer's is.
/// A spelling the catalogue lacks is a conversion failure and is dropped.
fn model_findings(diagnostics: &[bigip_conf::validator::ConfigDiagnostic]) -> Vec<Finding> {
    diagnostics
        .iter()
        .filter_map(|d| configuration_finding(d).ok())
        .collect()
}

/// BIG-IP config findings (`BIGIP6001`–
/// `BIGIP6012`).  BIG-IP `.conf` text is not Tcl source — it has its own
/// model-level validator
/// ([`bigip_conf::validator::validate_bigip_source`]). A conversion; the
/// policy step decides what shows.
#[must_use]
pub fn bigip_config_findings(text: &str) -> Vec<Finding> {
    model_findings(&bigip_conf::validator::validate_bigip_source(
        text,
        BIGIP_DEFAULT_PARTITION,
    ))
}

/// Complete signed data-group findings with typed workspace configuration keys.
pub fn refine_signed_data_group_diagnostics<'a>(
    diagnostics: &mut [tcl_diagnostics::analyser::Diagnostic],
    configuration_texts: impl Iterator<Item = &'a str>,
) {
    use std::fmt::Write as _;
    let configs: Vec<_> = configuration_texts
        .map(|text| {
            bigip_conf::parser::driver::parse_bigip_conf(
                &tcl_lexer::normalise_lone_cr(text),
                BIGIP_DEFAULT_PARTITION,
            )
        })
        .collect();
    if configs.is_empty() {
        return;
    }
    let groups = bigip_conf::model::DataGroupKeys::from_configs(&configs);
    for diagnostic in diagnostics {
        let Some(comparison) = &diagnostic.evidence.signed_data_group_comparison else {
            continue;
        };
        let Some(key) = groups.unsigned_key_in(
            &comparison.group,
            "",
            BIGIP_DEFAULT_PARTITION,
            &comparison.unsigned_keys,
        ) else {
            continue;
        };
        diagnostic.severity = tcl_diagnostics::analyser::Severity::Warning;
        let _ = write!(
            diagnostic.message,
            " Configured key {key} is outside the item's signed range."
        );
    }
}

/// A retained iApp implementation analysis for a presentation's sibling.
pub struct IappImplementationReferences(bigip_conf::apl::IappSourceReferences);

/// Analyse implementation references in the caller's selected iApp dialect.
#[must_use]
pub fn iapp_implementation_references(source: &str, dialect: &str) -> IappImplementationReferences {
    let environment = tcl_registry::model::ingress::resolve_environment(dialect);
    IappImplementationReferences(bigip_conf::apl::extract_iapp_var_refs_with_context(
        source,
        environment.analyser_profile(),
        environment.default_context_registry(),
        tcl_lexer::LexerConfig::from_grammar(environment.grammar()),
    ))
}

/// Validate an APL presentation against the complete sibling reference set.
#[must_use]
pub fn apl_presentation_findings(
    text: &str,
    implementation: Option<&IappImplementationReferences>,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<Finding> {
    let model = bigip_conf::apl::parse_apl(text);
    let references = implementation.and_then(|source| source.0.complete_references());
    model_findings(&bigip_conf::apl::validate_iapp_presentation(
        &model, references, dialect,
    ))
}
