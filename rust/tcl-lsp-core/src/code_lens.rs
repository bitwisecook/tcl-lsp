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

//! Source declaration reference lenses.
//!
//! Native source analysis enumerates genuine declarations through
//! `original_declaration::declarations` and retains each sealed readonly
//! identity. Local counts use the same canonical original reference kernel;
//! indexed command counts remain retained source advice. The server resolves
//! the identity against independently current participating documents before
//! publishing its reference locations and final count. Optional labels and
//! `qname` fields are presentation and cannot reissue the identity.
//!
//! A source declaration or count supplies no native dispatch, object lifetime
//! or edit permission. Missing complete source/configuration correspondence
//! withdraws original advice. Equal bytes in independent URI owners remain
//! independent candidates.
//!
//! Logical source lenses enumerate actual retained procedure headers (including
//! superseded declarations), completed class snapshots and original member
//! vectors. Their distinct opaque identity survives the Server's actual source,
//! input, provider, publication and index lease. Display labels and old client
//! ranges never select a declaration. Reference reports retain partial positive
//! call/class-command occurrences; unsupported property/lifecycle, captured and
//! noncall references remain debt rather than a complete reference census.
//!
//! Every clickable resolved lens uses the same location set for its title and
//! reference command. [`reference_count_title`] renders the count only.

use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::LineIndex;

use crate::definition::LspRange;

mod logical_source;
pub use logical_source::{
    LogicalLensIdentity, LogicalLensReferenceAdvice, LogicalSourceLens,
    logical_lens_reference_advice, logical_source_lenses,
};

/// One code-lens entry — anchor range plus a command label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeLens {
    /// Independent current Logical source selection; never a Native identity.
    pub logical_identity: Option<LogicalLensIdentity>,
    /// Sealed readonly declaration for current source and wire resolution.
    pub identity: Option<crate::original_declaration::OriginalDeclarationIdentity>,
    /// Conditional source-reference availability, separate from its positive count.
    pub reference_coverage: Option<crate::original_declaration::ReadonlyReferenceCoverage>,
    /// Anchor range for the lens.
    pub range: LspRange,
    /// Command label shown to the user.
    pub command_title: String,
    /// Command identifier sent on click.
    pub command: String,
    /// Qualified name of the symbol the lens annotates (`::greet`),
    /// surfaced in the LSP lens `data` for the references-jump command.
    pub qname: String,
}

/// Render positive counts without presenting an unknown source census as absence.
#[must_use]
pub fn readonly_reference_count_title(
    count: usize,
    coverage: crate::original_declaration::ReadonlyReferenceCoverage,
) -> String {
    use crate::original_declaration::ReadonlyReferenceCoverage;
    match coverage {
        ReadonlyReferenceCoverage::ExistingInventory
        | ReadonlyReferenceCoverage::CompleteSourceOccurrenceCensus => reference_count_title(count),
        ReadonlyReferenceCoverage::Partial if count > 0 => {
            format!("at least {}", reference_count_title(count))
        }
        ReadonlyReferenceCoverage::Partial | ReadonlyReferenceCoverage::Unavailable => {
            "References unavailable".to_owned()
        }
    }
}

/// Compute code lenses for the document.
///
/// `analysis` is the analyser result for the document; when
/// `None`, returns an empty vector (preserves the stub call
/// shape for callers that haven't yet plumbed analysis
/// through).  `workspace` / `current_uri`, when provided, add
/// cross-document call sites to the proc / class reference
/// counts so the lens reflects workspace-wide usage.
#[must_use]
pub fn code_lenses(
    source: &str,
    _dialect: &'static tcl_dialect::DialectProfile,
    analysis: Option<&AnalysisResult>,
    workspace: Option<&crate::workspace_index::WorkspaceIndex>,
    current_uri: &str,
) -> Vec<CodeLens> {
    let Some(analysis) = analysis else {
        return Vec::new();
    };
    let Some(current) = crate::original_context::CurrentSourceContext::capture(source, analysis)
    else {
        return Vec::new();
    };
    let _dialect = current.profile();
    if !analysis.allows_lexical_declaration_advice() {
        let Some(identities) =
            crate::original_declaration::declarations(current_uri, source, analysis)
        else {
            return Vec::new();
        };
        let index = LineIndex::new(source);
        return identities.into_iter().filter(|identity| !matches!(identity.role(),
            crate::original_declaration::OriginalDeclarationRole::Document))
            .filter_map(|identity| {
                let report = crate::original_declaration::readonly_reference_report(&identity, source, analysis, true)?;
                let mut count = report.spans().len();
                if let Some(workspace) = workspace {
                    let declaration = identity.procedure_metadata(analysis).map(tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata::name)
                        .or_else(|| identity.class_metadata(analysis).filter(|_| identity.role() == crate::original_declaration::OriginalDeclarationRole::Class).map(tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata::name));
                    if let Some(name) = declaration {
                        let owners = workspace.original_procedure_declarations().map(|(_, row)| row.name())
                            .chain(workspace.original_class_declarations().map(|(_, row)| row.name()))
                            .filter(|row| *row == name).count();
                        if owners == 1 { count += workspace.original_invocations_of(name, current_uri, true).len(); }
                    }
                }
                Some(CodeLens { logical_identity: None, range: crate::definition::span_to_range(source, &index, identity.span()),
                    command_title: readonly_reference_count_title(count, report.coverage()), command: String::new(), qname: crate::original_declaration::OriginalDeclarationIdentity::reporting_key(&identity, analysis).unwrap_or_else(|| identity.label()), identity: Some(identity), reference_coverage: Some(report.coverage()) })
            }).collect();
    }
    let documents = [crate::original_declaration::OriginalDeclarationDocument {
        uri: current_uri,
        source,
        analysis,
    }];
    logical_source_lenses(current_uri, &documents)
        .into_iter()
        .flatten()
        .map(|lens| {
            let report = logical_lens_reference_advice(lens.identity(), &documents);
            let coverage = report.as_ref().map_or(
                crate::original_declaration::ReadonlyReferenceCoverage::Unavailable,
                LogicalLensReferenceAdvice::coverage,
            );
            let count = report
                .as_ref()
                .map_or(0, |report| report.possible_source_targets().len());
            CodeLens {
                logical_identity: Some(lens.identity().clone()),
                identity: None,
                reference_coverage: Some(coverage),
                range: lens.range(),
                command_title: readonly_reference_count_title(count, coverage),
                command: String::new(),
                qname: lens.label().to_owned(),
            }
        })
        .collect()
}

/// The lens label for `count` call sites — `"0 references"` /
/// `"1 reference"` / `"N references"`.
///
/// Public so the server can relabel a lens at `codeLens/resolve` time from
/// the workspace-wide site set it resolves there: the count
/// shown and the locations the click opens are then one number by
/// construction, not two independently-derived ones.
#[must_use]
pub fn reference_count_title(count: usize) -> String {
    match count {
        0 => "0 references".to_string(),
        1 => "1 reference".to_string(),
        n => format!("{n} references"),
    }
}

/// Match emitted labels and compatibility keys from current declaration records.
/// This presentation query grants no original declaration or invocation identity.
#[must_use]
pub fn lens_qname_exists(analysis: &AnalysisResult, qname: &str) -> bool {
    if !analysis.allows_lexical_declaration_advice() {
        return analysis
            .retained_command_realm()
            .and_then(|realm| realm.original_source_image())
            .and_then(|image| image.try_text().ok())
            .and_then(|source| crate::original_declaration::declarations("", source, analysis))
            .is_some_and(|identities| {
                identities.iter().any(|identity| {
                    identity.label() == qname
                        || identity.reporting_key(analysis).as_deref() == Some(qname)
                        || identity.class_reports_member_key(analysis, qname)
                })
            });
    }
    if analysis.all_procs.contains_key(qname) || analysis.all_classes.contains_key(qname) {
        return true;
    }
    analysis.all_classes.iter().any(|(class_q, class_def)| {
        class_def.methods.iter().any(|(name, member)| {
            !member.name_span.is_empty()
                && tcl_model::class_members::class_member_key(class_q, name, false) == qname
        }) || class_def.class_methods.iter().any(|(name, member)| {
            !member.name_span.is_empty()
                && tcl_model::class_members::class_member_key(class_q, name, true) == qname
        }) || class_def.properties.iter().any(|(name, member)| {
            !member.name_span.is_empty()
                && tcl_model::class_members::class_property_key(class_q, name) == qname
        }) || (class_def
            .constructors
            .last()
            .is_some_and(|member| !member.name_span.is_empty())
            && tcl_model::class_members::class_constructor_key(class_q) == qname)
            || (class_def
                .destructor
                .as_ref()
                .is_some_and(|member| !member.name_span.is_empty())
                && tcl_model::class_members::class_destructor_key(class_q) == qname)
    })
}

/// Count invocations targeting the given class — `ClassName
/// new ...`, `ClassName create instance`, and inheritance
/// references in `oo::class create Sub { superclass ClassName
/// ... }`.  Excludes the class's own `oo::class create
/// ClassName` declaration site.
#[cfg(test)]
mod readonly_source_count_tests {
    use super::*;
    use crate::original_declaration::ReadonlyReferenceCoverage;

    #[test]
    fn partial_source_lens_titles_do_not_report_unknown_absence() {
        // naming.editor.original-method-candidates
        // docs/design/analysis/name-resolution-proofs/original-method-candidates.md
        assert_eq!(
            readonly_reference_count_title(2, ReadonlyReferenceCoverage::Partial),
            "at least 2 references"
        );
        assert_eq!(
            readonly_reference_count_title(1, ReadonlyReferenceCoverage::Partial),
            "at least 1 reference"
        );
        assert_eq!(
            readonly_reference_count_title(0, ReadonlyReferenceCoverage::Partial),
            "References unavailable"
        );
        assert_eq!(
            readonly_reference_count_title(3, ReadonlyReferenceCoverage::Unavailable),
            "References unavailable"
        );
        assert_eq!(
            readonly_reference_count_title(0, ReadonlyReferenceCoverage::ExistingInventory),
            "0 references"
        );
        assert_eq!(
            readonly_reference_count_title(2, ReadonlyReferenceCoverage::ExistingInventory),
            "2 references"
        );
        assert_eq!(
            readonly_reference_count_title(
                2,
                ReadonlyReferenceCoverage::CompleteSourceOccurrenceCensus
            ),
            "2 references"
        );
    }

    #[test]
    fn complete_source_census_titles_report_exact_counts() {
        assert_eq!(
            readonly_reference_count_title(
                1,
                ReadonlyReferenceCoverage::CompleteSourceOccurrenceCensus
            ),
            "1 reference"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_lenses_when_analysis_is_none() {
        assert_eq!(
            code_lenses(
                "proc foo {} {}\n",
                tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
                None,
                None,
                ""
            ),
            [] as [CodeLens; 0]
        );
    }
}
