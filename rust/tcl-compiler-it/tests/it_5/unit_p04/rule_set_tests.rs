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

//! A library's rules reach the analyser's diagnostics through the `RuleSet`
//! an entry point registers (item 257; item 285 registers the iRules set).

use std::sync::Arc;

use tcl_core_types::{DiagCode, Severity};
use tcl_diagnostics::analyser::Analyser;
use tcl_diagnostics::rules::{RuleSet, RuleSetId, SiteContext, SiteRule, UnitRule};
use tcl_model::diagnostic::{Diagnostic, Producer};
use tcl_model::input::ResolvedAnalysisInput;

/// Reports each `probe` site with the enclosing event in its message.
struct Probe {
    applies: bool,
}

impl SiteRule for Probe {
    fn applies(&self, _environment: &ResolvedAnalysisInput) -> bool {
        self.applies
    }

    fn check_site(&self, site: &SiteContext<'_>, out: &mut Vec<Diagnostic>) {
        if site.command == "probe" {
            let event = site.enclosing.map_or("-", |event| event.event());
            out.push(Diagnostic::new(
                Producer::Analyser,
                DiagCode::Irule4001,
                site.command_token.span,
                format!("{event} {}", site.args.join(" ")),
                Severity::Warning,
            ));
        }
    }
}

/// Reports each unit once.
struct EveryUnit;

impl UnitRule for EveryUnit {
    fn id(&self) -> RuleSetId {
        RuleSetId("every-unit")
    }

    fn applies(&self, _environment: &ResolvedAnalysisInput) -> bool {
        true
    }

    fn check(
        &self,
        _unit: &tcl_unit::compilation_unit::CompilationUnit,
        _registry: tcl_registry::facts::FactView<'_>,
        out: &mut Vec<Diagnostic>,
    ) {
        out.push(Diagnostic::new(
            Producer::Analyser,
            DiagCode::Irule4002,
            tcl_lexer::Span::new(0, 0),
            "unit",
            Severity::Hint,
        ));
    }
}

fn messages(rules: RuleSet, source: &str, dialect: &str, code: DiagCode) -> Vec<String> {
    tcl_irules::analyser()
        .with_rules(Arc::new(rules))
        .analyse(source, dialect)
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == code)
        .map(|diagnostic| diagnostic.message.clone())
        .collect()
}

#[test]
fn a_registered_site_rule_reports_at_its_command() {
    crate::install_surfaces();
    let rules = RuleSet {
        unit: Vec::new(),
        site: vec![Box::new(Probe { applies: true })],
    };
    let found = messages(rules, "probe a b\nset x 1\n", "tcl8.6", DiagCode::Irule4001);
    assert_eq!(found, vec!["- a b"]);
}

#[test]
fn a_site_rule_reads_the_enclosing_event() {
    crate::install_surfaces();
    let rules = RuleSet {
        unit: Vec::new(),
        site: vec![Box::new(Probe { applies: true })],
    };
    let source = "when HTTP_REQUEST { probe x }\n";
    let found = messages(rules, source, "f5-irules", DiagCode::Irule4001);
    assert_eq!(found, vec!["HTTP_REQUEST x"]);
}

#[test]
fn a_rule_that_does_not_apply_reports_nothing() {
    crate::install_surfaces();
    let rules = RuleSet {
        unit: Vec::new(),
        site: vec![Box::new(Probe { applies: false })],
    };
    assert_eq!(
        messages(rules, "probe a\n", "tcl8.6", DiagCode::Irule4001),
        Vec::<String>::new()
    );
}

#[test]
fn a_registered_unit_rule_reports_with_the_analysis() {
    crate::install_surfaces();
    let rules = RuleSet {
        unit: vec![Box::new(EveryUnit)],
        site: Vec::new(),
    };
    let found = messages(
        rules,
        "proc p {} { return 1 }\np\n",
        "tcl8.6",
        DiagCode::Irule4002,
    );
    assert_ne!(found, Vec::<String>::new());
}
