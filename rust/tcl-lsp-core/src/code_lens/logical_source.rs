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

//! Current declaration selections and partial readonly lens occurrences.

use crate::original_declaration::OriginalDeclarationDocument;
use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::LineIndex;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Declaration {
    Callable(Box<crate::call_hierarchy::LogicalCallIdentity>),
    Class(Box<tcl_ide_nav::type_hierarchy::LogicalHierarchyClass>),
}

/// Authentic Logical declaration selection for a readonly source lens.
/// Neither the label nor the client range can construct or redirect it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalLensIdentity {
    declaration: Declaration,
}
impl LogicalLensIdentity {
    /// Independent original document owner.
    #[must_use]
    pub fn uri(&self) -> &str {
        match &self.declaration {
            Declaration::Callable(row) => row.uri(),
            Declaration::Class(row) => row.uri(),
        }
    }
    /// Reborrow the genuine declaration under current whole source and input.
    #[must_use]
    pub fn is_current(&self, uri: &str, source: &str, analysis: &AnalysisResult) -> bool {
        match &self.declaration {
            Declaration::Callable(row) => row.is_current(uri, source, analysis),
            Declaration::Class(row) => row.is_current(uri, source, analysis),
        }
    }
    /// Validate this selection against an independently retained source inventory.
    #[must_use]
    pub fn is_current_in(&self, documents: &[OriginalDeclarationDocument<'_>]) -> bool {
        let mut uris = std::collections::HashSet::new();
        if documents.iter().any(|document| {
            !uris.insert(document.uri)
                || crate::original_context::CurrentSourceContext::capture(
                    document.source,
                    document.analysis,
                )
                .is_none()
        }) {
            return false;
        }
        match &self.declaration {
            Declaration::Callable(row) => row.is_current_in(documents),
            Declaration::Class(row) => documents
                .iter()
                .any(|document| row.is_current(document.uri, document.source, document.analysis)),
        }
    }
}

/// A declaration-owned lens plus its presentation, before host publication.
#[derive(Debug, Clone)]
pub struct LogicalSourceLens {
    identity: LogicalLensIdentity,
    range: crate::definition::LspRange,
    label: String,
}
impl LogicalSourceLens {
    /// Original selection retained independently of presentation.
    #[must_use]
    pub const fn identity(&self) -> &LogicalLensIdentity {
        &self.identity
    }
    /// Source-owner-issued name geometry; no client range is consumed.
    #[must_use]
    pub const fn range(&self) -> crate::definition::LspRange {
        self.range
    }
    /// A display label only, never an input to selection.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }
}

/// Enumerate genuine source declarations without final report-map selection.
/// Property/lifecycle and other unrepresented declaration roles remain outside
/// this positive catalogue, which proves no complete declaration census.
#[must_use]
pub fn logical_source_lenses(
    uri: &str,
    documents: &[OriginalDeclarationDocument<'_>],
) -> Option<Vec<LogicalSourceLens>> {
    let document = documents.iter().find(|document| document.uri == uri)?;
    crate::original_context::CurrentSourceContext::capture(document.source, document.analysis)?;
    document
        .analysis
        .allows_retained_logical_declaration_advice()
        .then_some(())?;
    let items = crate::call_hierarchy::declared_logical_source_items(uri, documents)?;
    let mut lenses = items
        .iter()
        .map(|item| LogicalSourceLens {
            identity: LogicalLensIdentity {
                declaration: Declaration::Callable(Box::new(item.identity().clone())),
            },
            range: item.presentation().selection_range,
            label: item.presentation().name.clone(),
        })
        .collect::<Vec<_>>();
    let lines = LineIndex::new_lsp(document.source);
    for class in document.analysis.all_classes.values() {
        let Some(identity) = tcl_ide_nav::type_hierarchy::LogicalHierarchyClass::capture(
            uri,
            document.source,
            document.analysis,
            class,
        ) else {
            continue;
        };
        lenses.push(LogicalSourceLens {
            identity: LogicalLensIdentity {
                declaration: Declaration::Class(Box::new(identity)),
            },
            range: crate::definition::span_to_range(document.source, &lines, class.name_span),
            label: class.qualified_name.clone(),
        });
    }
    Some(lenses)
}

#[derive(Debug, Clone)]
struct ClassOccurrence {
    uri: String,
    call: tcl_compiler::command_binding::OriginalSourceConstructorCall,
}

/// Partial positive readonly occurrences and their original source evidence.
/// Possible calls are only a subset of references; unsupported captures,
/// property/lifecycle and foreign class providers remain explicit debt.
#[derive(Debug, Clone)]
pub struct LogicalLensReferenceAdvice {
    identity: LogicalLensIdentity,
    calls: Option<crate::call_hierarchy::LogicalCallAdvice>,
    classes: Vec<ClassOccurrence>,
    targets: Vec<(String, crate::definition::LspRange)>,
}
impl LogicalLensReferenceAdvice {
    /// All results remain partial; zero never proves no references.
    #[must_use]
    pub const fn coverage(&self) -> crate::original_declaration::ReadonlyReferenceCoverage {
        crate::original_declaration::ReadonlyReferenceCoverage::Partial
    }
    /// Possible-positive source locations, projected only inside the host lease.
    #[must_use]
    pub fn possible_source_targets(&self) -> &[(String, crate::definition::LspRange)] {
        &self.targets
    }
    /// Reissue each source occurrence and independently retained declaration.
    #[must_use]
    pub fn is_current(&self, documents: &[OriginalDeclarationDocument<'_>]) -> bool {
        if !self.identity.is_current_in(documents)
            || self
                .calls
                .as_ref()
                .is_some_and(|calls| !calls.is_current(documents))
        {
            return false;
        }
        self.classes.iter().all(|occurrence| {
            let Some(document) = documents
                .iter()
                .find(|document| document.uri == occurrence.uri)
            else {
                return false;
            };
            let Some(head) = occurrence.call.original_words().first() else {
                return false;
            };
            tcl_compiler::registry_invocation::source_structure::source_constructor_call_at(
                document.source,
                document.analysis,
                head.span().start(),
            )
            .as_ref()
                == Some(&occurrence.call)
        })
    }
}

/// Join retained declarations to genuine possible-call and class-command source
/// occurrences. This does not replace the independent complete edit/reference
/// inventories and does not label the call subset as an exhaustive reference set.
#[must_use]
pub fn logical_lens_reference_advice(
    identity: &LogicalLensIdentity,
    documents: &[OriginalDeclarationDocument<'_>],
) -> Option<LogicalLensReferenceAdvice> {
    identity.is_current_in(documents).then_some(())?;
    let mut report = LogicalLensReferenceAdvice {
        identity: identity.clone(),
        calls: None,
        classes: Vec::new(),
        targets: Vec::new(),
    };
    match &identity.declaration {
        Declaration::Callable(call) => {
            let advice = crate::call_hierarchy::logical_incoming_from_inventory(call, documents)?;
            for (owner, span) in
                crate::call_hierarchy::LogicalCallAdvice::possible_reference_name_targets(&advice)?
            {
                let document = documents.iter().find(|document| document.uri == owner)?;
                report.targets.push((
                    owner,
                    crate::definition::span_to_range(
                        document.source,
                        &LineIndex::new_lsp(document.source),
                        span,
                    ),
                ));
            }
            report.calls = Some(advice);
        }
        Declaration::Class(class) => {
            // The existing constructor/class-command owner reborrows local
            // factories. Equal class bytes in another URI do not donate a target.
            let document = documents
                .iter()
                .find(|document| document.uri == class.uri())?;
            let target = tcl_ide_nav::type_hierarchy::LogicalHierarchyClass::class(
                class,
                document.source,
                document.analysis,
            )?;
            let coverage = crate::source_structure::SourceSyntaxCoverage::capture(
                document.source,
                document.analysis,
            )?;
            let walk = crate::source_walk::FrameWalk::new(document.source, document.analysis)?;
            let lines = LineIndex::new_lsp(document.source);
            for command in coverage.commands(document.source, document.analysis)? {
                let Some(words) =
                    crate::source_walk::FrameWalk::native_words(&walk, document.source, command)
                else {
                    continue;
                };
                let Some(head) = words.first() else {
                    continue;
                };
                let Some(call) =
                    tcl_compiler::registry_invocation::source_structure::source_constructor_call_at(
                        document.source,
                        document.analysis,
                        head.span().start(),
                    )
                else {
                    continue;
                };
                if call.original_words() != words.as_slice()
                    || !call
                        .class_declaration()
                        .logical_source_class(document.analysis)
                        .is_some_and(|selected| std::ptr::eq(selected, target))
                {
                    continue;
                }
                report.targets.push((
                    document.uri.to_owned(),
                    crate::definition::span_to_range(document.source, &lines, head.span()),
                ));
                report.classes.push(ClassOccurrence {
                    uri: document.uri.to_owned(),
                    call,
                });
            }
        }
    }
    report.targets.sort_by(|a, b| {
        (
            a.0.as_str(),
            a.1.start_line,
            a.1.start_character,
            a.1.end_line,
            a.1.end_character,
        )
            .cmp(&(
                b.0.as_str(),
                b.1.start_line,
                b.1.start_character,
                b.1.end_line,
                b.1.end_character,
            ))
    });
    report.targets.dedup();
    report.is_current(documents).then_some(report)
}
