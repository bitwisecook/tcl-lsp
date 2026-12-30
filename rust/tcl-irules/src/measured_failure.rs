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
//! IRULE1001 for a command, and W123 for an expression function, that BIG-IP
//! accepts when it loads the rule and that was measured to fail when the event
//! runs.

use tcl_core_types::{DiagCode, Severity};
use tcl_diagnostics::rules::{MathFunctionCall, SiteContext};
use tcl_lexer::TokenType;
use tcl_model::diagnostic::{Diagnostic, Producer};
use tcl_registry::f5::IruleModule;
use tcl_registry::f5::dns_name::{DnsNameGetterValidity, dns_name_getter};
use tcl_registry::f5::measured_calls::{
    gtm_build, gtm_expression_function_failure, ltm_expression_function_failure,
    ltm_unknown_expression_function_build, rule_init_failure,
};
use tcl_syntax::expr::mathfunc::{MathFuncSince, added_in};

/// Returns whether a measurement answers for the call. The event tables then
/// have nothing to add.
pub(super) fn check(site: &SiteContext<'_>, event: &str, out: &mut Vec<Diagnostic>) -> bool {
    let answer = gtm_dns_name(site, event).or_else(|| {
        (event == "RULE_INIT")
            .then(|| rule_init(site))
            .flatten()
            .map(Measured::Fails)
    });
    if let Some(Measured::Fails(message)) = &answer {
        out.push(Diagnostic::new(
            Producer::Analyser,
            DiagCode::Irule1001,
            site.command_token.span,
            message.clone(),
            Severity::Warning,
        ));
    }
    answer.is_some()
}

enum Measured {
    Works,
    /// The message to report.
    Fails(String),
}

/// How a DNS name command behaves in a GTM event.
fn gtm_dns_name(site: &SiteContext<'_>, event: &str) -> Option<Measured> {
    if site.irule_module != Some(IruleModule::Gtm) {
        return None;
    }
    let release = site.library_versions.bigip_version.as_deref()?;
    let build = gtm_build(release, event)?;
    let (args, _) = literal_words(site)?;
    let command = site.original_invocation()?.command();
    match dns_name_getter(
        command,
        &args,
        Some(release),
        site.irule_module,
        Some(event),
    ) {
        DnsNameGetterValidity::Valid => Some(Measured::Works),
        DnsNameGetterValidity::Invalid => Some(Measured::Fails(format!(
            "The GTM rule loads with '{}'. The call fails at runtime in {event} on BIG-IP {} build {}.",
            site.command, build.release, build.build
        ))),
        DnsNameGetterValidity::Unknown | DnsNameGetterValidity::NotGetter => None,
    }
}

fn rule_init(site: &SiteContext<'_>) -> Option<String> {
    let release = site.library_versions.bigip_version.as_deref()?;
    let (args, braced) = literal_words(site)?;
    let command = site.original_invocation()?.command();
    let (build, failure) = rule_init_failure(release, command, &args, &braced)?;
    let load = failure.load_warning.map_or_else(
        || "without an mcpd warning".to_owned(),
        |warning| format!("with mcpd warning '{warning}'"),
    );
    Some(format!(
        "'{}' is accepted at load {load} and fails in RULE_INIT at runtime with {} on BIG-IP {} build {}.",
        site.command, failure.error, build.release, build.build
    ))
}

/// The argument words when all are literal, and which of them are braced.
fn literal_words<'a>(site: &SiteContext<'a>) -> Option<(Vec<&'a str>, Vec<usize>)> {
    let mut braced = Vec::new();
    for (index, (token, single)) in site.tokens.iter().zip(site.single).enumerate() {
        match token.kind {
            TokenType::Esc if *single => {}
            TokenType::Str if *single => braced.push(index),
            _ => return None,
        }
    }
    Some((site.args.iter().map(String::as_str).collect(), braced))
}

/// W123 for an expression function that BIG-IP does not have: one measured to
/// fail, or one that is not built into its Tcl 8.4 core. An iRule cannot
/// define its own.
pub(super) fn check_math_function(call: &MathFunctionCall<'_>) -> Option<Diagnostic> {
    let release = call.library_versions.bigip_version.as_deref();
    let gtm = call.irule_module == Some(IruleModule::Gtm);
    let evidence = if gtm {
        release.zip(call.event).and_then(|(release, event)| {
            let build = gtm_expression_function_failure(release, event, call.name)?;
            Some(format!(
                " A GTM probe on BIG-IP {} build {} loaded successfully and this function failed at evaluation in {event}.",
                build.release, build.build
            ))
        })
    } else {
        release
            .and_then(|release| ltm_expression_function_failure(release, call.name))
            .map(|build| {
                format!(
                    " The function was unavailable at evaluation inside catch on BIG-IP {} build {}.",
                    build.release, build.build
                )
            })
    };
    let unknown = added_in(call.name) != Some(MathFuncSince::V8_4);
    if evidence.is_none() && !unknown {
        return None;
    }
    let evidence = evidence
        .or_else(|| {
            let build = release
                .filter(|_| !gtm && added_in(call.name).is_none())
                .and_then(ltm_unknown_expression_function_build)?;
            Some(format!(
                " BIG-IP {} build {} rejected an unknown expression function during rule load. In the follow-up, caught calls loaded and failed at evaluation.",
                build.release, build.build
            ))
        })
        .unwrap_or_default();
    Some(Diagnostic::new(
        Producer::Analyser,
        DiagCode::W123,
        call.span,
        format!(
            "Unknown expression math function '{}'.{evidence}",
            call.name
        ),
        Severity::Hint,
    ))
}
