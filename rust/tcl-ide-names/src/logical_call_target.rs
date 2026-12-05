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

//! Current source declarations selected for Logical call hierarchy.

use tcl_binding::declarations::{ClassDef, MethodDef, ProcDef};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::call_hierarchy::CallHierarchyItem;
use tcl_ide_model::original_context::{CurrentSourceContext, WorkspaceDiagnosticSourceContext};
use tcl_ide_model::positions::span_to_range;
use tcl_lexer::LineIndex;
use tcl_model::class_members::MemberSide;

use crate::workspace_classes::WorkspaceClass;

/// A current Logical source declaration selected by its exact name-token range.
/// Reporting labels and detail never reconstruct the target. Native and hosted
/// naming inputs use their independent original declaration identities.
pub struct LogicalCallTarget<'a> {
    current: CurrentSourceContext<'a>,
    source_context: WorkspaceDiagnosticSourceContext,
    input: &'a tcl_model::input::ResolvedAnalysisInput,
    declaration: LogicalCallDeclaration<'a>,
    class_occurrence:
        Option<tcl_binding::signature_scan::original_name::SourceOriginalNameOccurrence>,
    member: Option<&'a tcl_binding::declarations::OriginalSourceMethodMetadata>,
    logical_member: Option<tcl_binding::declarations::LogicalSourceMemberDeclaration>,
}

/// Readonly metadata issued by [`LogicalCallTarget`]. This is source advice,
/// without Native dispatch, runtime method-table currency or editing permission.
#[derive(Clone, Copy)]
pub enum LogicalCallDeclaration<'a> {
    /// The actual procedure and its retained qualified source key.
    Procedure {
        /// Qualified source key retained by the selected current declaration.
        qualified: &'a str,
        /// Actual procedure declaration borrowed from the current analysis.
        definition: &'a ProcDef,
    },
    /// The actual class/member declaration and the table containing it.
    Member {
        /// Actual class containing the selected current source member.
        class: &'a ClassDef,
        /// Actual member declaration borrowed from the current analysis.
        definition: &'a MethodDef,
        /// Declared member table, without runtime dispatch or export authority.
        side: MemberSide,
    },
}

impl<'a> LogicalCallTarget<'a> {
    /// Select one unique declaration from the actual current source analysis.
    /// A missing, stale, ambiguous or nondeclaration range is terminal.
    #[must_use]
    pub fn capture(
        source: &str,
        analysis: &'a AnalysisResult,
        item: &CallHierarchyItem,
    ) -> Option<Self> {
        if item.identity.is_some() {
            return None;
        }
        let lines = LineIndex::new(source);
        Self::capture_matching(source, analysis, |span| {
            span_to_range(source, &lines, span) == item.selection_range
        })
    }

    /// Select the unique current declaration whose name contains this source offset.
    #[must_use]
    pub fn at_declaration_offset(
        source: &str,
        analysis: &'a AnalysisResult,
        offset: u32,
    ) -> Option<Self> {
        Self::capture_matching(source, analysis, |span| {
            span.start() <= offset && offset < span.end()
        })
    }

    fn capture_matching(
        source: &str,
        analysis: &'a AnalysisResult,
        matches: impl Fn(tcl_lexer::Span) -> bool,
    ) -> Option<Self> {
        let current = CurrentSourceContext::capture(source, analysis)?;
        if !analysis.allows_retained_logical_declaration_advice() {
            return None;
        }
        let mut selected = None;
        for (qualified, definition) in &analysis.all_procs {
            if matches(definition.name_span) {
                if selected.is_some() {
                    return None;
                }
                selected = Some(LogicalCallDeclaration::Procedure {
                    qualified,
                    definition,
                });
            }
        }
        for class in analysis.all_classes.values() {
            for (side, members) in [
                (MemberSide::Instance, &class.methods),
                (MemberSide::ClassObject, &class.class_methods),
            ] {
                for definition in members.values() {
                    if matches(definition.name_span) {
                        if selected.is_some() {
                            return None;
                        }
                        selected = Some(LogicalCallDeclaration::Member {
                            class,
                            definition,
                            side,
                        });
                    }
                }
            }
        }
        let declaration = selected?;
        let (class_occurrence, member) = if let LogicalCallDeclaration::Member {
            class,
            definition,
            side,
        } = declaration
        {
            let mut classes = analysis.original_class_declarations().filter(|original| {
                original.metadata().name_span == class.name_span
                    && original.metadata().body_span == class.body_span
                    && class.source_name.as_ref() == Some(original.name())
            });
            let class_occurrence = classes
                .next()
                .filter(|_| classes.next().is_none())
                .map(|original| original.original_occurrence().clone());
            let mut members = class.original_members.declarations().filter(|original| {
                original.side() == side
                    && original.metadata().name_span == definition.name_span
                    && original.metadata().body_span == definition.body_span
            });
            let member = members.next().filter(|_| members.next().is_none());
            (class_occurrence, member)
        } else {
            (None, None)
        };
        let logical_member = if let LogicalCallDeclaration::Member {
            class,
            definition,
            side,
        } = declaration
        {
            analysis
                .logical_source_class_declaration(class)
                .and_then(|class| class.member(side, definition))
        } else {
            None
        };
        Some(Self {
            current,
            logical_member,
            source_context: WorkspaceDiagnosticSourceContext::for_analysis(analysis)?,
            input: analysis.resolved_input.as_ref()?,
            declaration,
            class_occurrence,
            member,
        })
    }

    /// Match a provider's complete current declaration, input and owning document.
    #[must_use]
    pub fn matches_indexed_member_provider(
        &self,
        declaring_uri: &str,
        provider: &WorkspaceClass,
        context: &WorkspaceDiagnosticSourceContext,
        input: &tcl_model::input::ResolvedAnalysisInput,
    ) -> bool {
        let LogicalCallDeclaration::Member { class, side, .. } = self.declaration else {
            return false;
        };
        if provider.uri != declaring_uri
            || context != &self.source_context
            || input != self.input
            || provider.name_span != class.name_span
            || provider.source_name_ambiguous
            || provider.source_name != class.source_name
            || provider.original_declaration != self.class_occurrence
        {
            return false;
        }
        if let Some(logical_member) = &self.logical_member {
            let LogicalCallDeclaration::Member { definition, .. } = self.declaration else {
                return false;
            };
            return provider
                .logical_declaration
                .as_ref()
                .and_then(|class| class.member(side, definition))
                .as_ref()
                == Some(logical_member);
        }
        let Some(member) = self.member else {
            return false;
        };
        let Some(members) = provider.original_members.as_ref() else {
            return false;
        };
        let mut selected = members.declarations().filter(|original| {
            original.side() == side && original.declaration() == member.declaration()
        });
        selected.next().is_some_and(|original| original == member) && selected.next().is_none()
    }

    /// Selected original metadata, with procedure/member and member-side axes.
    #[must_use]
    pub const fn declaration(&self) -> LogicalCallDeclaration<'a> {
        self.declaration
    }

    /// The actual supplied profile, independently of item and dialect labels.
    #[must_use]
    pub const fn profile(&self) -> &'static tcl_dialect::DialectProfile {
        self.current.profile()
    }
}
