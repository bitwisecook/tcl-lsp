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

use std::sync::{Arc, OnceLock};
use tcl_core_types::{DiagCode, Severity};
use tcl_diagnostics::rules::{
    DeprecatedCommand, MathFunctionCall, PatternSite, ProcedureCall, Revision,
};
use tcl_diagnostics::rules::{RuleSet, RuleSetId, SiteContext, SiteRule, UnitRule, UnitSource};
use tcl_model::diagnostic::{CodeFix, Diagnostic, Producer};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::f5::IruleModule;
use tcl_registry::facts::FactView;
use tcl_unit::api::CompilationUnit;

struct Irules;

fn applies(environment: &ResolvedAnalysisInput) -> bool {
    environment.analyser_profile().is_irules()
}

impl SiteRule for Irules {
    fn applies(&self, environment: &ResolvedAnalysisInput) -> bool {
        applies(environment)
    }

    fn check_site(&self, site: &SiteContext<'_>, out: &mut Vec<Diagnostic>) {
        super::irules_event_checks::check(site, out);
        out.extend(super::advisory_check::check(site));
    }

    fn check_pattern(&self, pattern: &PatternSite<'_>, out: &mut Vec<Diagnostic>) {
        out.extend(super::pattern_advice::check(pattern));
    }

    fn check_math_function(&self, call: &MathFunctionCall<'_>) -> Option<Diagnostic> {
        super::measured_failure::check_math_function(call)
    }

    fn check_procedure_call(&self, call: &ProcedureCall<'_>) -> Option<Diagnostic> {
        if !call.in_callable_body {
            return None;
        }
        let command = call.command;
        let suffix = if call.args.is_empty() {
            String::new()
        } else {
            format!(" {}", call.args.join(" "))
        };
        let span = call.token.span;
        Some(
            Diagnostic::new(
                Producer::Analyser,
                DiagCode::Irule5005,
                span,
                format!("iRules procs must be invoked with 'call': call {command}{suffix}"),
                Severity::Error,
            )
            .with_fixes(vec![CodeFix::review(
                span,
                format!("call {command}"),
                format!("Use 'call {command}'"),
            )]),
        )
    }

    fn refused_command(&self, head: &str, span: tcl_lexer::Span) -> Option<Diagnostic> {
        Some(Diagnostic::new(
            Producer::Analyser,
            DiagCode::Irule2004,
            span,
            format!(
                "'{head}' is refused by the authored iRules rule-loader surface when written literally in rule source."
            ),
            Severity::Warning,
        ))
    }

    fn deprecated_command(&self, command: &DeprecatedCommand<'_>) -> Option<Diagnostic> {
        if command
            .authoring_query
            .core
            .nearest()
            .is_none_or(|(family, _)| family != tcl_dialect::model::Family::F5Irules)
        {
            return None;
        }
        let DeprecatedCommand {
            command: name,
            span,
            replacement,
            proposal,
            ..
        } = command;
        let fixes = proposal
            .as_ref()
            .map(|text| {
                CodeFix::review(*span, text.clone(), format!("Replace with '{replacement}'"))
            })
            .into_iter()
            .collect();
        Some(
            Diagnostic::new(
                Producer::Analyser,
                DiagCode::Irule2002,
                *span,
                format!("'{name}' is deprecated in iRules. Use '{replacement}' instead."),
                Severity::Warning,
            )
            .with_fixes(fixes),
        )
    }

    fn extend_builtin_names(&self, names: &mut std::collections::HashSet<String>) {
        names.extend(
            tcl_registry::irules_policy::compiler_refused_commands()
                .iter()
                .map(|&name| name.to_owned()),
        );
    }

    fn dynamic_body_may_define_commands(&self, command: &str) -> bool {
        tcl_registry::irules_policy::irules_disabled_class(command).is_none()
    }

    fn suppresses_in_bodies(&self, site: &SiteContext<'_>) -> bool {
        super::irules_event_checks::suppresses_in_bodies(site)
    }
}

impl UnitRule for Irules {
    fn id(&self) -> RuleSetId {
        RuleSetId("f5-irules")
    }

    fn applies(&self, environment: &ResolvedAnalysisInput) -> bool {
        applies(environment)
    }

    fn check(&self, unit: &CompilationUnit, registry: FactView<'_>, out: &mut Vec<Diagnostic>) {
        if let Some(input) = unit.top_level.source_metadata_input() {
            let source = UnitSource {
                generation: input.borrowed_context_registry(),
                disabled: &std::collections::HashSet::new(),
                library_versions: &tcl_dialect::LibraryVersionOverrides::default(),
                irule_module: None,
                assigned_name_span: &|_| None,
            };
            self.check_with_source(unit, registry, &source, out);
        }
    }

    fn check_compiler(
        &self,
        unit: &CompilationUnit,
        registry: FactView<'_>,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
        out: &mut Vec<tcl_diagnostics::compiler_checks::Diagnostic>,
    ) {
        super::compiler_checks::check(unit, registry, dialect, None, out);
    }

    fn check_with_source(
        &self,
        unit: &CompilationUnit,
        registry: FactView<'_>,
        source: &UnitSource<'_>,
        out: &mut Vec<Diagnostic>,
    ) {
        super::irules_cells::check(unit, registry, source, out);
        super::hostname_patterns::check(unit, registry, source, out);
    }

    fn revisions(
        &self,
        unit: &CompilationUnit,
        registry: FactView<'_>,
        source: &UnitSource<'_>,
        reported: &dyn Fn(DiagCode) -> bool,
    ) -> Vec<Revision> {
        if !reported(DiagCode::Irule3102) {
            return Vec::new();
        }
        let logged = super::irules_checks::logged_getters(unit, registry)
            .into_iter()
            .map(|span| (span, None));
        // Only an LTM rule was measured.
        let decoded = (source.irule_module != Some(IruleModule::Gtm))
            .then(|| super::irules_checks::decoded_path_advice(unit, registry))
            .into_iter()
            .flatten()
            .map(|(span, message)| (span, Some(message)));
        logged
            .chain(decoded)
            .map(|(span, message)| Revision {
                code: DiagCode::Irule3102,
                span,
                message,
            })
            .collect()
    }
}

/// The iRules rules. Each rule checks the resolved input before running.
#[must_use]
pub fn rules() -> Arc<RuleSet> {
    static RULES: OnceLock<Arc<RuleSet>> = OnceLock::new();
    RULES
        .get_or_init(|| {
            Arc::new(RuleSet {
                unit: vec![Box::new(Irules)],
                site: vec![Box::new(Irules)],
            })
        })
        .clone()
}

/// Append the registered iRules compiler findings to the generic findings.
pub fn append_compiler_checks(
    unit: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    patterns: Option<&[String]>,
    out: &mut Vec<tcl_diagnostics::compiler_checks::Diagnostic>,
) {
    if let Some(patterns) = patterns {
        super::compiler_checks::check(unit, registry, dialect, Some(patterns), out);
    } else {
        for rule in &rules().unit {
            rule.check_compiler(unit, registry, dialect, out);
        }
    }
}

/// Produce the generic and iRules compiler findings for a document.
#[must_use]
pub fn compiler_check_report(
    unit: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    patterns: Option<&[String]>,
) -> tcl_diagnostics::compiler_checks::CompilerCheckReport {
    let mut report =
        tcl_diagnostics::compiler_checks::compiler_check_report(unit, registry, dialect);
    append_compiler_checks(unit, registry, dialect, patterns, &mut report.diagnostics);
    tcl_diagnostics::compiler_checks::retain_diagnostic_source_context(
        unit,
        registry,
        &mut report.diagnostics,
    );
    tcl_diagnostics::compiler_checks::sort_diagnostics(&mut report.diagnostics);
    report
}

/// Produce the generic and iRules compiler diagnostics with default options.
#[must_use]
pub fn run_all_checks(
    unit: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<tcl_diagnostics::compiler_checks::Diagnostic> {
    compiler_check_report(unit, registry, dialect, None).diagnostics
}
