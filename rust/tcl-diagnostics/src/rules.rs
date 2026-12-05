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

//! The rule interfaces a library contributes diagnostics through.
//!
//! A domain crate implements [`UnitRule`] for a check over a whole built
//! unit and [`SiteRule`] for a check at each command site of the analyser's
//! walk, and an entry point registers them as one [`RuleSet`] on the
//! [`Analyser`](crate::analyser::Analyser) with
//! [`with_rules`](crate::analyser::Analyser::with_rules). A rule reports
//! [`Diagnostic`]s; the analyser issues them with its own.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_lexer::Token;
use tcl_model::diagnostic::Diagnostic;
use tcl_model::host_event::HostEventContext;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::facts::FactView;

/// Names the rule group a [`UnitRule`] belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RuleSetId(pub &'static str);

/// A check over a whole built compilation unit.
pub trait UnitRule: Send + Sync {
    /// The rule group.
    fn id(&self) -> RuleSetId;
    /// Whether the rule runs under this resolved environment.
    fn applies(&self, environment: &ResolvedAnalysisInput) -> bool;
    /// Report the unit's diagnostics into `out`.
    fn check(&self, unit: &CompilationUnit, registry: FactView<'_>, out: &mut Vec<Diagnostic>);
}

/// A check at one command site of the analyser's walk.
pub trait SiteRule: Send + Sync {
    /// Whether the rule runs under this resolved environment.
    fn applies(&self, environment: &ResolvedAnalysisInput) -> bool;
    /// Report the site's diagnostics into `out`.
    fn check_site(&self, site: &SiteContext<'_>, out: &mut Vec<Diagnostic>);
}

/// One command site, as a [`SiteRule`] reads it.
#[derive(Debug, Clone, Copy)]
pub struct SiteContext<'a> {
    /// The command name as written.
    pub command: &'a str,
    /// The argument words' literal texts.
    pub args: &'a [String],
    /// The command-name token.
    pub command_token: Token,
    /// The argument tokens.
    pub tokens: &'a [Token],
    /// The enclosing host event, when the site is inside a handler.
    pub enclosing: Option<&'a HostEventContext>,
    /// The registry the walk resolves commands against.
    pub registry: FactView<'a>,
}

/// The unit and site rules one entry point registers.
#[derive(Default)]
pub struct RuleSet {
    /// Whole-unit rules.
    pub unit: Vec<Box<dyn UnitRule>>,
    /// Per-site rules.
    pub site: Vec<Box<dyn SiteRule>>,
}

impl std::fmt::Debug for RuleSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuleSet")
            .field(
                "unit",
                &self.unit.iter().map(|rule| rule.id()).collect::<Vec<_>>(),
            )
            .field("site", &self.site.len())
            .finish()
    }
}

impl RuleSet {
    /// Whether the set holds no rule.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.unit.is_empty() && self.site.is_empty()
    }

    /// The diagnostics of every site rule that applies under `environment`.
    #[must_use]
    pub fn check_site(
        &self,
        environment: &ResolvedAnalysisInput,
        site: &SiteContext<'_>,
    ) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for rule in self.site.iter().filter(|rule| rule.applies(environment)) {
            rule.check_site(site, &mut out);
        }
        out
    }

    /// The diagnostics of every unit rule that applies under `environment`.
    #[must_use]
    pub fn check_unit(
        &self,
        environment: &ResolvedAnalysisInput,
        unit: &CompilationUnit,
        registry: FactView<'_>,
    ) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for rule in self.unit.iter().filter(|rule| rule.applies(environment)) {
            rule.check(unit, registry, &mut out);
        }
        out
    }
}
