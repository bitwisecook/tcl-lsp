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

pub use crate::analyser::OriginalDiagnosticInvocation;
pub use crate::analyser::host_pattern_diagnostics;
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use tcl_core_types::DiagCode;
use tcl_lexer::Token;
use tcl_model::diagnostic::Diagnostic;
use tcl_model::host_event::HostEventContext;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::facts::FactView;
use tcl_unit::api::CompilationUnit;

/// Names the rule group a [`UnitRule`] belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RuleSetId(pub &'static str);

/// What whole-unit evidence says about a finding a [`SiteRule`] reported from
/// one command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision {
    /// The revised finding's code.
    pub code: DiagCode,
    /// The revised finding's span.
    pub span: tcl_lexer::Span,
    /// The more specific message, or `None` to withdraw the finding.
    pub message: Option<String>,
}

/// A check over a whole built compilation unit.
pub trait UnitRule: Send + Sync {
    /// The rule group.
    fn id(&self) -> RuleSetId;
    /// Whether the rule runs under this resolved environment.
    fn applies(&self, environment: &ResolvedAnalysisInput) -> bool;
    /// Report the unit's diagnostics into `out`.
    fn check(&self, unit: &CompilationUnit, registry: FactView<'_>, out: &mut Vec<Diagnostic>);

    /// Append compiler findings with typed evidence over the shared built unit.
    fn check_compiler(
        &self,
        _unit: &CompilationUnit,
        _registry: FactView<'_>,
        _dialect: Option<&'static tcl_dialect::DialectProfile>,
        _out: &mut Vec<crate::compiler_checks::Diagnostic>,
    ) {
    }

    /// Check a unit with additional source-walk facts when available.
    fn check_with_source(
        &self,
        unit: &CompilationUnit,
        registry: FactView<'_>,
        _source: &UnitSource<'_>,
        out: &mut Vec<Diagnostic>,
    ) {
        self.check(unit, registry, out);
    }

    /// Revise the findings this rule group's site rules reported. `reported`
    /// answers whether any finding has a code.
    fn revisions(
        &self,
        _unit: &CompilationUnit,
        _registry: FactView<'_>,
        _source: &UnitSource<'_>,
        _reported: &dyn Fn(DiagCode) -> bool,
    ) -> Vec<Revision> {
        Vec::new()
    }
}

/// A check at one command site of the analyser's walk.
pub trait SiteRule: Send + Sync {
    /// Whether the rule runs under this resolved environment.
    fn applies(&self, environment: &ResolvedAnalysisInput) -> bool;
    /// Report the site's diagnostics into `out`.
    fn check_site(&self, site: &SiteContext<'_>, out: &mut Vec<Diagnostic>);

    /// Report advice on one literal regular expression that the source matches
    /// with.
    fn check_pattern(&self, _pattern: &PatternSite<'_>, _out: &mut Vec<Diagnostic>) {}

    /// Optional advice on one math function call in a braced expression.
    fn check_math_function(&self, _call: &MathFunctionCall<'_>) -> Option<Diagnostic> {
        None
    }

    /// Optional advice for a direct, known source-procedure call.
    fn check_procedure_call(&self, _call: &ProcedureCall<'_>) -> Option<Diagnostic> {
        None
    }

    /// Optional advice when an authored loader refuses a written command.
    fn refused_command(&self, _head: &str, _span: tcl_lexer::Span) -> Option<Diagnostic> {
        None
    }

    /// Optional advice using the deprecated original command's descriptor.
    fn deprecated_command(&self, _command: &DeprecatedCommand<'_>) -> Option<Diagnostic> {
        None
    }

    /// Supplement visible built-in names with commands present at runtime.
    fn extend_builtin_names(&self, _names: &mut std::collections::HashSet<String>) {}

    /// Whether a dynamic-evaluation command can introduce hidden bindings here.
    fn dynamic_body_may_define_commands(&self, _command: &str) -> bool {
        false
    }

    /// Whether this rule's advisory context extends into the site's bodies.
    fn suppresses_in_bodies(&self, _site: &SiteContext<'_>) -> bool {
        false
    }
}

/// A math function call in a braced expression.
pub struct MathFunctionCall<'a> {
    /// The function's name as written.
    pub name: &'a str,
    /// The name's source.
    pub span: tcl_lexer::Span,
    /// The enclosing host event, when the call is inside a handler.
    pub event: Option<&'a str>,
    /// Target release overrides.
    pub library_versions: &'a tcl_dialect::LibraryVersionOverrides,
    /// The BIG-IP module that owns the iRule, when the caller knows it.
    pub irule_module: Option<tcl_registry::f5::IruleModule>,
}

/// A literal regular expression, parsed as the document's release reads it.
pub struct PatternSite<'a> {
    /// The enclosing host event, when the pattern is inside a handler.
    pub event: Option<&'a str>,
    /// The parsed pattern.
    pub facts: &'a tcl_regex::SyntaxFacts,
    /// What matches with the pattern.
    pub matcher: PatternMatcher,
    /// The complete pattern operand.
    pub operand: tcl_lexer::Span,
    /// Source of a part of the pattern, or the operand when that part has no
    /// source of its own.
    pub locate: &'a dyn Fn(tcl_regex::Span) -> tcl_lexer::Span,
}

/// What matches with a [`PatternSite`]'s pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternMatcher {
    /// A command whose result says whether the pattern matched.
    Predicate,
    /// An expression operator. The span covers the operator and its pattern
    /// when both are written in one braced expression.
    Operator(Option<tcl_lexer::Span>),
}

/// A call to an analysed procedure declared in source.
pub struct ProcedureCall<'a> {
    /// The original call head.
    pub command: &'a str,
    /// The call's operand texts.
    pub args: &'a [String],
    /// The call head's token.
    pub token: Token,
    /// Whether the call is in a host event or procedure body.
    pub in_callable_body: bool,
}

/// A command for which the registry declares a replacement.
pub struct DeprecatedCommand<'a> {
    /// The authoring surface of the selected original invocation.
    pub authoring_query: tcl_dialect::model::SurfaceQuery<'a>,
    /// The original command name.
    pub command: &'a str,
    /// The command head's original span.
    pub span: tcl_lexer::Span,
    /// The recommended replacement name.
    pub replacement: &'a str,
    /// A complete proposed source rewrite when the original words permit it.
    pub proposal: Option<String>,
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
    /// Whether each argument is a single token.
    pub single: &'a [bool],
    /// The complete document source.
    pub source: &'a str,
    /// Number of enclosing script bodies.
    pub body_depth: u32,
    /// Whether a procedure body owns the site.
    pub in_procedure: bool,
    /// Whether this walk supplies whole-document evidence to site rules.
    pub whole_document: bool,
    /// Whether an enclosing site suppressed this rule's advisory.
    pub suppressed: bool,
    /// The attested command generation.
    pub generation: &'a Arc<tcl_registry::model::ContextRegistry>,
    /// The source-positioned binding facts.
    pub bindings: &'a tcl_binding::realm::CommandBindingRealm,
    /// Lexer configuration at this site.
    pub lexer_config: tcl_lexer::LexerConfig,
    /// Lexer configuration of the complete document.
    pub file_lexer_config: tcl_lexer::LexerConfig,
    /// The resolved source dialect.
    pub profile: &'static tcl_dialect::DialectProfile,
    /// Target release overrides.
    pub library_versions: &'a tcl_dialect::LibraryVersionOverrides,
    /// The BIG-IP module that owns the iRule, when the caller knows it.
    pub irule_module: Option<tcl_registry::f5::IruleModule>,
    pub(crate) original: Option<&'a OriginalDiagnosticInvocation>,
    pub(crate) memo: &'a RefCell<SiteMemo>,
}

pub(crate) type SiteMemo = HashMap<TypeId, Arc<dyn Any + Send + Sync>>;

impl SiteContext<'_> {
    /// The selected original invocation when source ownership is established.
    #[must_use]
    pub fn original_invocation(&self) -> Option<&OriginalDiagnosticInvocation> {
        self.original
    }

    /// Cache a rule's document-wide calculation by its private result type.
    #[must_use]
    pub fn memo<T: Any + Send + Sync>(&self, compute: impl FnOnce() -> T) -> Arc<T> {
        let key = TypeId::of::<T>();
        let cached = self.memo.borrow().get(&key).cloned();
        if let Some(cached) = cached {
            debug_assert!(cached.is::<T>(), "rule memo type matches its key");
            if let Ok(value) = cached.downcast() {
                return value;
            }
        }
        let value = Arc::new(compute());
        self.memo.borrow_mut().insert(key, value.clone());
        value
    }
}

/// Source-level facts available to a unit rule when run by the analyser.
pub struct UnitSource<'a> {
    /// The analysis command generation.
    pub generation: &'a tcl_registry::model::ContextRegistry,
    /// The configured diagnostic suppressions.
    pub disabled: &'a std::collections::HashSet<String>,
    /// Target release overrides.
    pub library_versions: &'a tcl_dialect::LibraryVersionOverrides,
    /// The BIG-IP module that owns the iRule, when the caller knows it.
    pub irule_module: Option<tcl_registry::f5::IruleModule>,
    /// The original source word of an assignment target.
    pub assigned_name_span: &'a dyn Fn(tcl_lexer::Span) -> Option<tcl_lexer::Span>,
}

/// The rules one entry point registers.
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
    pub(crate) fn check_walk_site(
        &self,
        environment: &ResolvedAnalysisInput,
        site: &SiteContext<'_>,
        suppressed: &[usize],
    ) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for (index, rule) in self
            .site
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.applies(environment))
        {
            let site = SiteContext {
                suppressed: suppressed.contains(&index),
                ..*site
            };
            rule.check_site(&site, &mut out);
        }
        out
    }

    /// The advice of every site rule that applies under `environment`.
    pub(crate) fn check_pattern(
        &self,
        environment: &ResolvedAnalysisInput,
        pattern: &PatternSite<'_>,
    ) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for rule in self.site.iter().filter(|rule| rule.applies(environment)) {
            rule.check_pattern(pattern, &mut out);
        }
        out
    }

    /// The advice of every site rule that applies under `environment`.
    pub(crate) fn check_math_function(
        &self,
        environment: &ResolvedAnalysisInput,
        call: &MathFunctionCall<'_>,
    ) -> Vec<Diagnostic> {
        self.site
            .iter()
            .filter(|rule| rule.applies(environment))
            .filter_map(|rule| rule.check_math_function(call))
            .collect()
    }

    /// The diagnostics of every site rule that applies under `environment`.
    #[must_use]
    pub fn check_site(
        &self,
        environment: &ResolvedAnalysisInput,
        site: &SiteContext<'_>,
    ) -> Vec<Diagnostic> {
        self.check_walk_site(environment, site, &[])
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

    /// The diagnostics of every unit rule that applies under `environment`.
    #[must_use]
    pub(crate) fn check_unit_with_source(
        &self,
        environment: &ResolvedAnalysisInput,
        unit: &CompilationUnit,
        registry: FactView<'_>,
        source: &UnitSource<'_>,
    ) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for rule in self.unit.iter().filter(|rule| rule.applies(environment)) {
            rule.check_with_source(unit, registry, source, &mut out);
        }
        out
    }

    /// Every revision of a reported finding that applies under `environment`.
    #[must_use]
    pub(crate) fn revisions(
        &self,
        environment: &ResolvedAnalysisInput,
        unit: &CompilationUnit,
        registry: FactView<'_>,
        source: &UnitSource<'_>,
        reported: &dyn Fn(DiagCode) -> bool,
    ) -> Vec<Revision> {
        self.unit
            .iter()
            .filter(|rule| rule.applies(environment))
            .flat_map(|rule| rule.revisions(unit, registry, source, reported))
            .collect()
    }
}
