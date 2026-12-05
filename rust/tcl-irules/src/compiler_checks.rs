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

//! Whole-unit iRules compiler findings and their typed source advice.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_core_types::{DiagCode, Severity};
use tcl_diagnostics::compiler_checks::{
    CheckEvidence, CheckPayload, Diagnostic, DiagnosticSourceContext,
};
use tcl_diagnostics::issued::Issued;
use tcl_lexer::Span;
use tcl_model::diagnostic::{Category, CodeFix, Producer};
use tcl_registry::facts::FactView;

use super::irules_checks::{
    IrulesCheckWarning, find_conditional_collection_source_pairing_advice,
    find_generic_static_name_warnings, find_hoistable_set_warnings,
};

struct CheckFields {
    span: Span,
    code: DiagCode,
    category: Category,
    severity: Severity,
    message: String,
    fixes: Vec<CodeFix>,
    replacement: Option<String>,
    payload: CheckPayload,
}

fn issue(mut fields: CheckFields) -> Diagnostic {
    if let Some(replacement) = fields.replacement {
        fields.fixes.push(CodeFix::review(
            fields.span,
            replacement,
            fields.message.clone(),
        ));
    }
    Issued {
        diagnostic: tcl_model::diagnostic::Diagnostic {
            code: fields.code,
            span: fields.span,
            severity: fields.severity,
            message: fields.message,
            fixes: fields.fixes,
            producer: Producer::CompilerCheck(fields.category),
        },
        evidence: CheckEvidence {
            source_context: None,
            payload: fields.payload,
        },
    }
}

fn from_conditional_collection_source_pairing(
    advice: &super::irules_checks::ConditionalCollectionSourcePairingAdvice<'_>,
    pairing: &super::irules_checks::ConditionalCollectionSourcePairing,
) -> Option<Diagnostic> {
    let (unit, registry) = advice.diagnostic_source_owner_for(pairing)?;
    let mut diagnostic = from_conditional_irule_source(
        unit,
        registry,
        pairing.span(),
        pairing.code(),
        pairing.message(),
        pairing.payload(),
    )?;
    if matches!(pairing.code(), DiagCode::Irule1005 | DiagCode::Irule1006) {
        diagnostic.evidence.source_context = diagnostic
            .evidence
            .source_context
            .take()
            .map(|context| context.conditional_source(true));
    }
    Some(diagnostic)
}

fn from_conditional_irule_source_flow(
    advice: &super::irules_checks::ConditionalIruleSourceFlowAdvice<'_>,
    finding: &super::irules_checks::ConditionalIruleSourceFlowFinding,
) -> Option<Diagnostic> {
    let (unit, registry) = advice.diagnostic_source_owner_for(finding)?;
    from_conditional_irule_source(
        unit,
        registry,
        finding.span(),
        finding.code(),
        finding.message(),
        finding.payload(),
    )
}

fn from_conditional_irule_source(
    unit: &CompilationUnit,
    registry: FactView<'_>,
    span: Span,
    code: DiagCode,
    message: &str,
    payload: &super::irules_checks::IrulesCheckPayload,
) -> Option<Diagnostic> {
    let context = DiagnosticSourceContext::for_unit(unit, registry)?.conditional_source(false);
    let mut diagnostic = issue(CheckFields {
        span,
        code,
        category: Category::Irules,
        severity: Severity::Warning,
        message: message.to_owned(),
        replacement: None,
        fixes: Vec::new(),
        payload: CheckPayload::Library(payload.library_payload()),
    });
    diagnostic.evidence.source_context = Some(context);
    Some(diagnostic)
}

fn from_irules_check(w: &IrulesCheckWarning) -> Diagnostic {
    issue(CheckFields {
        span: w.span,
        code: w.code,
        category: Category::Irules,
        // IRULE1007/1008 (collect-without-release / release-without-
        // collect) are hard connection-state errors; IRULE4004 is
        // informational. Everything else is a Warning.
        severity: match w.code.as_str() {
            "IRULE1007" | "IRULE1008" => Severity::Error,
            "IRULE4004" => Severity::Info,
            _ => Severity::Warning,
        },
        message: w.message.clone(),
        replacement: w.replacement.clone(),
        fixes: w.fixes.clone(),
        payload: CheckPayload::Library(w.payload.library_payload()),
    })
}

pub(super) fn check(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    generic_patterns: Option<&[String]>,
    out: &mut Vec<Diagnostic>,
) {
    if !tcl_compiler::taint::is_irules_dialect(dialect) {
        return;
    }
    for fu in cu.analysable_body_function_units() {
        for warning in tcl_compiler::uri_split::find_uri_split_suggestions(
            &fu.cfg,
            &fu.ssa,
            Some(&fu.sccp.values),
            &fu.sccp.executable_blocks,
            registry,
            dialect,
        ) {
            let mut diagnostic = Diagnostic::from_taint(&warning);
            diagnostic.diagnostic.span = fu.abs_span(diagnostic.diagnostic.span);
            for fix in &mut diagnostic.diagnostic.fixes {
                fix.span = fu.abs_span(fix.span);
            }
            out.push(diagnostic);
        }
    }
    // Every iRules security/flow check receives the resolved availability
    // fact, so an aliased spelling cannot be treated differently by a later
    // pass.
    let dialect = dialect.map(tcl_dialect::DialectProfile::surface_query);
    if let Some(advice) = find_conditional_collection_source_pairing_advice(cu, registry, dialect) {
        if let Some(flow) = advice.conditional_source_flow() {
            for finding in flow.findings() {
                if let Some(diagnostic) = from_conditional_irule_source_flow(&flow, finding) {
                    out.push(diagnostic);
                }
            }
        }
        for pairing in advice.pairings() {
            if let Some(diagnostic) = from_conditional_collection_source_pairing(&advice, pairing) {
                out.push(diagnostic);
            }
        }
    }
    for w in find_hoistable_set_warnings(cu, dialect) {
        out.push(from_irules_check(&w));
    }
    for w in find_generic_static_name_warnings(cu, dialect, generic_patterns) {
        out.push(from_irules_check(&w));
    }
}
