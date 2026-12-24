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

//! Literal regular-expression checks at original selected pattern operands.

use crate::analyser::DiagnosticSubject;
use crate::analyser::diagnostic_registry::{
    OriginalDiagnosticInvocation, RegistrySourceDiagnosticKind, source_format_arguments,
    source_regex_pattern_arguments,
};
use crate::analyser::diagnostics::regex::{
    LiteralSource, PatternRules, PatternSource, RegexUse, Shadowing, pattern_findings,
};
use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use std::collections::HashMap;
use tcl_core_types::DiagCode;
use tcl_lexer::Span;
use tcl_registry::FormatType;
use tcl_registry::hooks::ReturnTypeHookId;
use tcl_registry::spec::CaseMatchMode;
use tcl_syntax::word_rules::OriginalSourceListElement;

struct OriginalPattern {
    argument: usize,
    path: Vec<usize>,
    value: String,
    source: Option<PatternSource>,
    /// Whether the command tries this pattern only when the earlier ones miss.
    ordered: bool,
}

/// A list word whose elements are patterns.
struct PatternList<'a> {
    argument: usize,
    value: &'a str,
    source: Option<&'a PatternSource>,
    config: tcl_lexer::LexerConfig,
    ordered: bool,
}

impl PatternList<'_> {
    fn element_source(&self, element: &OriginalSourceListElement) -> Option<PatternSource> {
        self.source?.of_element(self.value, element, self.config)
    }
}

/// Where `argument`'s value was written. A proven value has no written form.
fn argument_source(
    original: &OriginalDiagnosticInvocation,
    argument: usize,
) -> Option<PatternSource> {
    PatternSource::of_word(original.word(argument)?, original.literal(argument)?)
}

/// Whether the command tries its patterns in order against one subject.
/// A computed subject before inline clauses may itself be an option, unless
/// `--` ended the options.
fn is_ordered(
    original: &OriginalDiagnosticInvocation,
    case: tcl_registry::CaseListSpec,
    layout: tcl_registry::spec::CaseInvocation,
) -> bool {
    let Some(subject) = layout.subject_index else {
        return false;
    };
    case.clause_flags.is_empty()
        && (layout.clause_list_index.is_some()
            || original.literal(subject).is_some()
            || original.with_schema(|schema| schema.option_effects().ended_by_marker) == Some(true))
}

fn field_patterns(
    list: &PatternList<'_>,
    path: Vec<usize>,
    field: &OriginalSourceListElement,
    case: tcl_registry::CaseListSpec,
) -> Option<Vec<OriginalPattern>> {
    let argument = list.argument;
    let source = list.element_source(field);
    if case.pattern_is_list(field.value()) {
        let inner = PatternList {
            value: field.value(),
            source: source.as_ref(),
            ..*list
        };
        return Some(
            field
                .elements()?
                .into_iter()
                .enumerate()
                .map(|(ordinal, child)| {
                    let mut path = path.clone();
                    path.push(ordinal);
                    OriginalPattern {
                        argument,
                        path,
                        value: child.value().to_owned(),
                        source: inner.element_source(&child),
                        ordered: list.ordered,
                    }
                })
                .collect(),
        );
    }
    Some(vec![OriginalPattern {
        argument,
        path,
        value: field.value().to_owned(),
        source,
        ordered: list.ordered,
    }])
}

/// The shared case parser owns flag geometry. Only the selected descriptor
/// interprets a resolved flag's mode and whether the next field is its value.
fn clause_is_regex(
    clause: &tcl_syntax::case_list::Clause,
    value: &str,
    case: tcl_registry::CaseListSpec,
    outer: CaseMatchMode,
) -> Option<bool> {
    let shape = tcl_syntax::case_list::CaseListShape {
        clause_flags: case.clause_flags,
        clause_value_flags: case.clause_value_flags,
    };
    let mut regexp = outer == CaseMatchMode::Regexp;
    let mut flags = clause.flags.iter();
    while let Some(flag) = flags.next() {
        let canonical = shape.resolve_flag(value.get(flag.content_range())?)?;
        regexp |= case.clause_regex_flag == Some(canonical);
        if shape.flag_takes_value(canonical) {
            flags.next()?;
        }
    }
    Some(regexp)
}

fn clause_list_patterns(
    original: &OriginalDiagnosticInvocation,
    argument: usize,
    case: tcl_registry::CaseListSpec,
    layout: tcl_registry::spec::CaseInvocation,
) -> Option<Vec<OriginalPattern>> {
    let word = original.word(argument)?;
    let source_value = tcl_syntax::word_rules::original_static_word_source_bytes(word)?;
    let value = std::str::from_utf8(&source_value).ok()?;
    // A proven computed list has no original field positions. It cannot borrow
    // the written variable word as if its value occupied that source range.
    (original.literal(argument)? == value).then_some(())?;
    let fields = tcl_syntax::word_rules::original_static_word_list_elements(word)?;
    let shape = tcl_syntax::case_list::CaseListShape {
        clause_flags: case.clause_flags,
        clause_value_flags: case.clause_value_flags,
    };
    let clauses =
        tcl_syntax::case_list::split_case_list_with_syntax(value, &shape, word.config().list_parse);
    let source = argument_source(original, argument);
    let list = PatternList {
        argument,
        value,
        source: source.as_ref(),
        config: word.config(),
        ordered: is_ordered(original, case, layout),
    };
    let mut patterns = Vec::new();
    for (ordinal, clause) in clauses.iter().enumerate() {
        if !clause.valid
            || clause.pattern.is_none()
            || clause.body.is_none()
                && !(case.allow_omitted_final_body && ordinal + 1 == clauses.len())
        {
            return None;
        }
        if !clause_is_regex(clause, value, case, layout.mode)? {
            continue;
        }
        let field_index = clause.pattern_index?;
        let field = fields.get(field_index)?;
        if !case.is_keyword_pattern(field.value(), ordinal, clauses.len()) {
            patterns.extend(field_patterns(&list, vec![field_index], field, case)?);
        }
    }
    Some(patterns)
}

fn case_patterns(original: &OriginalDiagnosticInvocation) -> Option<Vec<OriginalPattern>> {
    let (case, layout) = original.with_schema(
        tcl_binding::registry_invocation::source_schema_queries::case_pattern_layout,
    )??;
    if let Some(argument) = layout.clause_list_index {
        return clause_list_patterns(original, argument, case, layout);
    }
    let start = layout.inline_clause_start?;
    let values = (0..original.words().arguments().len())
        .map(|index| original.literal(index))
        .collect::<Vec<_>>();
    let clauses = case.inline_clause_positions(&values, start)?;
    let mut patterns = Vec::new();
    for (ordinal, clause) in clauses.iter().enumerate() {
        if layout.mode != CaseMatchMode::Regexp && clause.mode != CaseMatchMode::Regexp {
            continue;
        }
        let argument = clause.pattern_index;
        let Some(value) = original.literal(argument) else {
            continue;
        };
        if case.is_keyword_pattern(value, ordinal, clauses.len()) {
            continue;
        }
        let source = argument_source(original, argument);
        let ordered = is_ordered(original, case, layout);
        if case.pattern_is_list(value) {
            let word = original.word(argument)?;
            let list = PatternList {
                argument,
                value,
                source: source.as_ref(),
                config: word.config(),
                ordered,
            };
            let fields = tcl_syntax::word_rules::original_static_word_list_elements(word)?;
            patterns.extend(
                fields
                    .into_iter()
                    .enumerate()
                    .map(|(index, field)| OriginalPattern {
                        argument,
                        path: vec![index],
                        value: field.value().to_owned(),
                        source: list.element_source(&field),
                        ordered,
                    }),
            );
        } else {
            patterns.push(OriginalPattern {
                argument,
                path: Vec::new(),
                value: value.to_owned(),
                source,
                ordered,
            });
        }
    }
    Some(patterns)
}

fn original_patterns(original: &OriginalDiagnosticInvocation) -> Vec<OriginalPattern> {
    let mut patterns = original
        .with_schema(source_regex_pattern_arguments)
        .flatten()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|argument| {
            Some(OriginalPattern {
                argument,
                path: Vec::new(),
                value: original.literal(argument)?.to_owned(),
                source: argument_source(original, argument),
                ordered: false,
            })
        })
        .collect::<Vec<_>>();
    patterns.extend(case_patterns(original).unwrap_or_default());
    patterns.sort_by(|a, b| (a.argument, &a.path).cmp(&(b.argument, &b.path)));
    patterns.dedup_by(|a, b| a.argument == b.argument && a.path == b.path);
    patterns
}

fn has_redos_shape(
    roles: &[tcl_regex::PatternComponent],
    unit_at: impl Fn(usize) -> Option<u32>,
) -> bool {
    use tcl_regex::PatternRole;
    if !roles
        .iter()
        .any(|part| part.role == PatternRole::Backreference)
    {
        return false;
    }
    let repeats = |component: &tcl_regex::PatternComponent| {
        component.role == PatternRole::Quantifier
            && unit_at(component.range.start)
                .is_some_and(|unit| [u32::from(b'+'), u32::from(b'*')].contains(&unit))
    };
    let mut groups = Vec::<bool>::new();
    for (index, component) in roles.iter().enumerate() {
        match component.role {
            PatternRole::CaptureOpen
            | PatternRole::NoncaptureOpen
            | PatternRole::PositiveLookahead
            | PatternRole::NegativeLookahead => groups.push(false),
            PatternRole::GroupClose => {
                let risky = groups.pop().unwrap_or_default();
                if risky
                    && roles.get(index + 1).is_some_and(|next| {
                        next.range.start == component.range.end && repeats(next)
                    })
                {
                    return true;
                }
            }
            PatternRole::Alternation | PatternRole::Quantifier
                if component.role == PatternRole::Alternation || repeats(component) =>
            {
                if let Some(group) = groups.last_mut() {
                    *group = true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Jim's backtracking engine has no syntax inspection, so only its reported
/// components are read.
fn jim_redos_shape(pattern: &str, flags: tcl_cmd_core::regex::RegexFlags) -> bool {
    tcl_regex::jim::Regex::components(pattern.as_bytes(), tcl_regex::cmd_core::jim_flags(flags))
        .is_ok_and(|roles| {
            has_redos_shape(&roles, |at| {
                pattern.as_bytes().get(at).copied().map(u32::from)
            })
        })
}

fn pattern_flags(original: &OriginalDiagnosticInvocation) -> tcl_cmd_core::regex::RegexFlags {
    original
        .with_schema(crate::analyser::diagnostic_registry::source_diagnostic_options)
        .flatten()
        .map_or_else(tcl_cmd_core::regex::RegexFlags::default, |scan| {
            let mut flags = tcl_cmd_core::regex::RegexFlags::default();
            for option in scan
                .options
                .iter()
                .filter(|option| option.available && option.values.is_some())
            {
                flags.apply_compile_option(option.option.name);
            }
            flags
        })
}

/// Whether the pattern compiles only where `\z` is an end-of-string anchor
/// (Tcl 9.1, [`tcl_dialect::TclVersion::regex_z_anchor`]).
fn needs_z_anchor(
    pattern: &str,
    profile: &tcl_dialect::DialectProfile,
    flags: tcl_cmd_core::regex::RegexFlags,
) -> bool {
    use tcl_dialect::{TclVersion, model::Family};
    use tcl_syntax::native_regex::NativeRegexpRecipe;
    use tcl_syntax::native_tcl_utf::NativeCPlainChar;

    if !pattern.contains("\\z") || profile.runtime_core_family() != Some(Family::Tcl) {
        return false;
    }
    let units = NativeRegexpRecipe::for_version(TclVersion::V9_1)
        .pattern_units(pattern.as_bytes(), NativeCPlainChar::Signed);
    let compiles = |z_anchor| {
        let flags = tcl_cmd_core::regex::RegexFlags { z_anchor, ..flags };
        tcl_regex::Regex::compile(&units, tcl_regex::cmd_core::are_flags(flags)).is_ok()
    };
    !compiles(false) && compiles(true)
}

fn pattern_subject(
    original: &OriginalDiagnosticInvocation,
    pattern: &OriginalPattern,
) -> Option<std::sync::Arc<crate::analyser::diagnostic_registry::RegistrySourceDiagnosticSubject>> {
    let subject = if pattern.path.is_empty() {
        original.subject(
            RegistrySourceDiagnosticKind::PatternShape,
            Some(pattern.argument),
        )
    } else {
        original.list_element_subject(
            RegistrySourceDiagnosticKind::PatternShape,
            pattern.argument,
            &pattern.path,
        )
    }?;
    let DiagnosticSubject::RegistrySource(subject) = subject else {
        return None;
    };
    Some(subject)
}

/// The template a replacing command substitutes into each match.
fn replacement_argument(original: &OriginalDiagnosticInvocation) -> Option<usize> {
    original
        .with_schema(source_format_arguments)??
        .into_iter()
        .find(|format| format.kind == FormatType::Regsub)
        .map(|format| format.index)
}

/// How a command that replaces nothing uses its pattern.
fn plain_use(original: &OriginalDiagnosticInvocation) -> RegexUse<'static> {
    original
        .with_schema(|schema| {
            let hook = schema
                .authored_source_descriptors()
                .command
                .return_type_hook;
            if hook != Some(ReturnTypeHookId::Regexp) {
                RegexUse::Match
            } else if schema.option_effects().reserved_trailing_words() == Some(1) {
                RegexUse::CompileOnly
            } else {
                RegexUse::Predicate
            }
        })
        .unwrap_or(RegexUse::Match)
}

fn pattern_diagnostics(
    original: &OriginalDiagnosticInvocation,
    profile: &tcl_dialect::DialectProfile,
    definition: &dyn Fn(Span, &str) -> Option<PatternSource>,
    rules: &PatternRules<'_>,
) -> Vec<Diagnostic> {
    let patterns = original_patterns(original);
    if patterns.is_empty() {
        return Vec::new();
    }
    let flags = pattern_flags(original);
    let template = replacement_argument(original).and_then(|argument| {
        Some(LiteralSource {
            value: original.literal(argument)?,
            source: argument_source(original, argument),
            whole: original.word(argument)?.span(),
        })
    });
    let use_site = template
        .as_ref()
        .map_or_else(|| plain_use(original), RegexUse::Replace);
    let jim = profile.runtime_core_family() == Some(tcl_dialect::model::Family::Jim);
    let mut shadowing = Shadowing::default();
    let mut out = Vec::new();
    for pattern in patterns {
        let Some(subject) = pattern_subject(original, &pattern) else {
            continue;
        };
        let literal = LiteralSource {
            value: &pattern.value,
            source: pattern
                .source
                .or_else(|| definition(subject.span(), &pattern.value)),
            whole: subject.span(),
        };
        let mut found = Vec::new();
        if jim {
            if jim_redos_shape(&pattern.value, flags) {
                found.push(Diagnostic::new(
                    DiagCode::W303,
                    subject.span(),
                    "A regular expression with repeated alternatives or nested repetition and a backreference can take substantially longer to reject some inputs (backtracking).",
                    Severity::Warning,
                ));
            }
        } else {
            let (findings, facts) = pattern_findings(&literal, profile, flags, use_site, rules);
            found = findings;
            if pattern.ordered
                && let Some(facts) = facts
            {
                found.extend(shadowing.check(&literal, &facts));
            }
        }
        out.extend(found.into_iter().map(|diagnostic| {
            diagnostic.with_subject(DiagnosticSubject::RegistrySource(subject.clone()))
        }));
    }
    out
}

impl Analyser {
    /// E208, W303 and W316 to W320 over each literal pattern the selected
    /// command compiles. They grant no regex evaluation or matching behaviour.
    pub(in crate::analyser) fn emit_regex_pattern_findings(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
    ) {
        let Some(original) = original else { return };
        if original.matches_analysis(&self.result, &self.source) {
            let written = original.with_source_literals();
            let original = written.as_ref().unwrap_or(original);
            let found = pattern_diagnostics(original, self.profile, &|_, _| None, &|site| {
                self.pattern_rule_findings(site)
            });
            self.result.diagnostics.extend(found);
        }
    }

    /// Buffer a W137 gate for each literal pattern that uses `\z`, which only
    /// Tcl 9.1 reads as an anchor; the post-walk pass compares it with the
    /// document's release.
    pub(in crate::analyser) fn record_regex_z_anchor_gates(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
    ) {
        let Some(original) = original else { return };
        if !original.matches_analysis(&self.result, &self.source) {
            return;
        }
        let flags = pattern_flags(original);
        for pattern in original_patterns(original) {
            if !needs_z_anchor(&pattern.value, self.profile, flags) {
                continue;
            }
            let Some(subject) = pattern_subject(original, &pattern) else {
                continue;
            };
            let span = subject.span();
            if self
                .dsl_gate_sites
                .iter()
                .any(|site| site.span == span && site.code == DiagCode::W137)
            {
                continue;
            }
            self.dsl_gate_sites
                .push(crate::analyser::diagnostics::version_gate::DslGateSite {
                    span,
                    code: DiagCode::W137,
                    what: "regular expression escape '\\z'".to_owned(),
                    min: tcl_dialect::TclVersion::V9_1,
                });
        }
    }

    /// The full-CU value owner may resolve an option that selects a still
    /// literal pattern elsewhere. Its original field geometry is independent
    /// of the proven option's extent; no generic token-span filter can join it.
    pub(in crate::analyser) fn refine_original_pattern_arguments(
        &mut self,
        written: &OriginalDiagnosticInvocation,
        projected: &OriginalDiagnosticInvocation,
        definitions: &HashMap<Span, Span>,
    ) {
        if written.words() != projected.words()
            || !written.matches_analysis(&self.result, &self.source)
            || !projected.matches_analysis(&self.result, &self.source)
        {
            return;
        }
        self.result.diagnostics.retain(|diagnostic| {
            !matches!(
                diagnostic.subject(),
                Some(DiagnosticSubject::RegistrySource(subject))
                    if subject.kind() == RegistrySourceDiagnosticKind::PatternShape
                        && subject.words() == written.words()
            )
        });
        let mut found = pattern_diagnostics(
            projected,
            self.profile,
            &|span, value| self.definition_source(*definitions.get(&span)?, value),
            &|site| self.pattern_rule_findings(site),
        );
        for diagnostic in &mut found {
            if let Some(DiagnosticSubject::RegistrySource(subject)) = diagnostic.subject()
                && self.line_suppresses(subject.span(), diagnostic.code)
            {
                diagnostic.span = subject.span();
            }
        }
        self.result.diagnostics.extend(found);
    }

    /// The pattern as its defining word spells it, when that spelling is the
    /// value itself.
    fn definition_source(&self, definition: Span, value: &str) -> Option<PatternSource> {
        let word = self.source.get(definition.as_range())?;
        let start = match word.strip_prefix(['{', '"']) {
            Some(inner) if inner.strip_suffix(['}', '"']) == Some(value) => definition.start() + 1,
            _ if word == value => definition.start(),
            _ => return None,
        };
        Some(PatternSource::at(start))
    }

    /// Whether a directive suppresses `code` on `span`'s line. A finding moved
    /// to its definition would leave that directive behind.
    fn line_suppresses(&self, span: Span, code: DiagCode) -> bool {
        let line = self.cached_source_map().position_at(span.start()).line;
        i32::try_from(line)
            .ok()
            .and_then(|line| self.result.suppressed_lines.get(&line))
            .is_some_and(|codes| codes.contains("*") || codes.contains(code.as_str()))
    }
}
