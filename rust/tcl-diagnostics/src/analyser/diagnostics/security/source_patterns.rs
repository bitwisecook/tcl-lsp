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

//! Existing literal regex-shape advice at original selected pattern operands.

use crate::analyser::DiagnosticSubject;
use crate::analyser::diagnostic_registry::{
    OriginalDiagnosticInvocation, RegistrySourceDiagnosticKind, source_regex_pattern_arguments,
};
use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use tcl_core_types::DiagCode;
use tcl_registry::spec::CaseMatchMode;
use tcl_syntax::word_rules::OriginalSourceListElement;

struct OriginalPattern {
    argument: usize,
    path: Vec<usize>,
    value: String,
}

fn field_patterns(
    argument: usize,
    path: Vec<usize>,
    field: &OriginalSourceListElement,
    case: tcl_registry::CaseListSpec,
) -> Option<Vec<OriginalPattern>> {
    if case.pattern_is_list(field.value()) {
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
                    }
                })
                .collect(),
        );
    }
    Some(vec![OriginalPattern {
        argument,
        path,
        value: field.value().to_owned(),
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
    mode: CaseMatchMode,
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
    let mut patterns = Vec::new();
    for (ordinal, clause) in clauses.iter().enumerate() {
        if !clause.valid
            || clause.pattern.is_none()
            || clause.body.is_none()
                && !(case.allow_omitted_final_body && ordinal + 1 == clauses.len())
        {
            return None;
        }
        if !clause_is_regex(clause, value, case, mode)? {
            continue;
        }
        let field_index = clause.pattern_index?;
        let field = fields.get(field_index)?;
        if !case.is_keyword_pattern(field.value(), ordinal, clauses.len()) {
            patterns.extend(field_patterns(argument, vec![field_index], field, case)?);
        }
    }
    Some(patterns)
}

fn case_patterns(original: &OriginalDiagnosticInvocation) -> Option<Vec<OriginalPattern>> {
    let (case, layout) = original.with_schema(
        tcl_binding::registry_invocation::source_schema_queries::case_pattern_layout,
    )??;
    if let Some(argument) = layout.clause_list_index {
        return clause_list_patterns(original, argument, case, layout.mode);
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
        if case.pattern_is_list(value) {
            let fields = tcl_syntax::word_rules::original_static_word_list_elements(
                original.word(argument)?,
            )?;
            patterns.extend(
                fields
                    .into_iter()
                    .enumerate()
                    .map(|(index, field)| OriginalPattern {
                        argument,
                        path: vec![index],
                        value: field.value().to_owned(),
                    }),
            );
        } else {
            patterns.push(OriginalPattern {
                argument,
                path: Vec::new(),
                value: value.to_owned(),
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

fn native_redos_shape(
    pattern: &str,
    profile: &tcl_dialect::DialectProfile,
    mut flags: tcl_cmd_core::regex::RegexFlags,
) -> bool {
    use tcl_dialect::{TclVersion, model::Family};
    use tcl_syntax::native_regex::NativeRegexpRecipe;
    use tcl_syntax::native_tcl_utf::NativeCPlainChar;

    if !pattern.contains('\\') {
        return false;
    }
    match profile.runtime_core_family() {
        Some(Family::Jim) => tcl_regex::jim::Regex::components(
            pattern.as_bytes(),
            tcl_regex::cmd_core::jim_flags(flags),
        )
        .is_ok_and(|roles| {
            has_redos_shape(&roles, |at| {
                pattern.as_bytes().get(at).copied().map(u32::from)
            })
        }),
        Some(Family::Tcl) => {
            let versions = profile.runtime_version().map(|version| [version]);
            let versions = versions
                .as_ref()
                .map_or(&TclVersion::ALL[..], |only| &only[..]);
            versions.iter().all(|&version| {
                flags.z_anchor = version.regex_z_anchor();
                let recipe = NativeRegexpRecipe::for_version(version);
                let units = recipe.pattern_units(pattern.as_bytes(), NativeCPlainChar::Signed);
                tcl_regex::are_components(&units, tcl_regex::cmd_core::are_flags(flags))
                    .is_ok_and(|roles| has_redos_shape(&roles, |at| units.get(at).copied()))
            })
        }
        _ => false,
    }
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

fn pattern_diagnostics(
    original: &OriginalDiagnosticInvocation,
    profile: &tcl_dialect::DialectProfile,
) -> Vec<Diagnostic> {
    let flags = pattern_flags(original);
    original_patterns(original).into_iter().filter_map(|pattern| {
        if !native_redos_shape(&pattern.value, profile, flags) { return None; }
        let subject = pattern_subject(original, &pattern)?;
        Some(Diagnostic::new(DiagCode::W303, subject.span(),
            "A regular expression with repeated alternatives or nested repetition and a backreference can take substantially longer to reject some inputs (backtracking).".to_owned(),
            Severity::Warning).with_subject(DiagnosticSubject::RegistrySource(subject)))
    }).collect()
}

impl Analyser {
    /// W303 retains selected pattern syntax and the bounded literal shape
    /// detector. It grants no regex evaluation, runtime or matching behaviour.
    pub(in crate::analyser) fn emit_w303_redos(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
    ) {
        let Some(original) = original else { return };
        if original.matches_analysis(&self.result, &self.source) {
            self.result
                .diagnostics
                .extend(pattern_diagnostics(original, self.profile));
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
    ) {
        if written.words() != projected.words()
            || !written.matches_analysis(&self.result, &self.source)
            || !projected.matches_analysis(&self.result, &self.source)
        {
            return;
        }
        self.result.diagnostics.retain(|diagnostic| !(diagnostic.code == DiagCode::W303
            && matches!(diagnostic.subject(), Some(DiagnosticSubject::RegistrySource(subject))
                if subject.kind() == RegistrySourceDiagnosticKind::PatternShape && subject.words() == written.words())));
        self.result
            .diagnostics
            .extend(pattern_diagnostics(projected, self.profile));
    }
}
