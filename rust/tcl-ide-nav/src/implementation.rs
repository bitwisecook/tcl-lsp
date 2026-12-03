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

//! `textDocument/implementation` — `TclOO` subclass / method-override
//! fan-out.
//!
//! Where plain go-to-definition jumps to the
//! *defining* site, go-to-implementation answers "who realises this":
//!
//! - **Cursor on a class name** → the classes that list it among their
//!   `superclasses` / `mixins` (its direct subclasses).
//! - **Cursor on a retained method declaration or selector** → its own
//!   implementation and descendant overrides selected by exact relation inputs.
//! - **Cursor on a method name, inside a class body** → the enclosing
//!   class's own definition plus the overrides in its descendants
//!   (ancestor definitions are intentionally omitted — they are
//!   reachable through go-to-definition).
//!
//! The Rust analyser models class / method bodies as `ClassDef`
//! `body_span`s rather than distinct scope kinds (there is no
//! `ScopeKind::Method`), so the enclosing class is the innermost class
//! whose `body_span` contains the cursor — the same test
//! `definition.rs::lookup_class_member` uses.

use std::collections::BTreeSet;

use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::{LineIndex, Span};

use tcl_ide_model::positions::{LspRange, byte_offset_at, span_to_range};

/// Compute "go-to-implementation" locations for the symbol at the
/// cursor.  Returns an empty vector when the cursor is not on a class
/// or method name, or when nothing realises it.
#[must_use]
pub fn implementation(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Vec<LspRange> {
    if tcl_ide_model::original_context::CurrentSourcePosition::capture(
        source, analysis, line, character,
    )
    .is_none()
    {
        return Vec::new();
    }
    if !analysis.allows_lexical_declaration_advice() {
        return original_implementation(source, line, character, analysis);
    }
    logical_implementation_advice("", source, line, character, analysis)
        .map_or_else(Vec::new, |advice| advice.possible_source_ranges().to_vec())
}

/// Current possible-positive implementation result with retained applicability.
/// It supplies no complete inheritance graph, dispatch or lookup absence.
#[derive(Debug, Clone)]
pub struct LogicalImplementationAdvice {
    uri: String,
    image: tcl_lexer::SourceImage,
    input: tcl_model::input::ResolvedAnalysisInput,
    root: LogicalImplementationRoot,
    targets: Vec<LogicalImplementationRoot>,
    ranges: Vec<LspRange>,
    incomplete: bool,
}
#[derive(Debug, Clone)]
enum LogicalImplementationRoot {
    Class(Box<crate::type_hierarchy::LogicalHierarchyClass>),
    Member(Box<tcl_compiler::analyser::types::LogicalSourceMemberDeclaration>),
}
impl LogicalImplementationAdvice {
    /// Revalidate the independent current document and selected source root.
    #[must_use]
    pub fn is_current(&self, uri: &str, source: &str, analysis: &AnalysisResult) -> bool {
        if uri != self.uri
            || tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)
                .is_none()
            || self.image != tcl_lexer::SourceImage::document(source)
            || analysis.resolved_input.as_ref() != Some(&self.input)
        {
            return false;
        }
        std::iter::once(&self.root)
            .chain(&self.targets)
            .all(|target| match target {
                LogicalImplementationRoot::Class(identity) => {
                    identity.is_current(uri, source, analysis)
                }
                LogicalImplementationRoot::Member(member) => {
                    analysis.logical_source_member_class(member).is_some()
                }
            })
    }
    /// Borrow possible positive ranges under the host's final current-source
    /// lease. An empty projection establishes no absence or graph completeness.
    #[must_use]
    pub fn possible_source_ranges(&self) -> &[LspRange] {
        &self.ranges
    }
    /// Earlier mutation or unavailable relation coverage remains an obligation.
    #[must_use]
    pub const fn has_unresolved_applicability(&self) -> bool {
        self.incomplete
    }
}

/// Prepare typed conditional implementation advice for final readonly publication.
#[must_use]
pub fn logical_implementation_advice(
    uri: &str,
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Option<LogicalImplementationAdvice> {
    let position = tcl_ide_model::original_context::CurrentSourcePosition::capture(
        source, analysis, line, character,
    )?;
    analysis
        .allows_retained_logical_declaration_advice()
        .then_some(())?;
    let image = tcl_lexer::SourceImage::document(source);
    let index = LineIndex::new_lsp(source);
    let mut spans = BTreeSet::new();
    if let Some(selection) =
        crate::type_hierarchy::logical_class_at(uri, source, analysis, position.offset())
    {
        let target =
            crate::type_hierarchy::LogicalHierarchyClass::class(&selection, source, analysis)?;
        let classes: crate::type_hierarchy::LogicalImplementationClasses<'_> =
            crate::type_hierarchy::logical_implementation_classes(source, analysis, target, false)?;
        let mut targets = Vec::new();
        for class in classes.classes {
            targets.push(LogicalImplementationRoot::Class(Box::new(
                crate::type_hierarchy::LogicalHierarchyClass::capture(
                    uri, source, analysis, class,
                )?,
            )));
            spans.insert((class.name_span.start(), class.name_span.end()));
        }
        let incomplete = classes.incomplete || selection.has_unresolved_applicability();
        return Some(LogicalImplementationAdvice {
            uri: uri.to_owned(),
            image,
            input: analysis.resolved_input.as_ref()?.clone(),
            root: LogicalImplementationRoot::Class(Box::new(selection)),
            targets,
            ranges: finish(source, &index, spans),
            incomplete,
        });
    }
    let member = analysis.logical_source_member_at(
        &image,
        position.context().config(),
        position.offset(),
    )?;
    let root = analysis.logical_source_member_class(&member)?;
    let name = member
        .original_name_word()
        .and_then(tcl_syntax::word_rules::original_static_word_unicode_value)?;
    let (mut descendants, incomplete) = if member.side()
        == tcl_model::class_members::MemberSide::Instance
    {
        let classes: crate::type_hierarchy::LogicalImplementationClasses<'_> =
            crate::type_hierarchy::logical_implementation_classes(source, analysis, root, true)?;
        (classes.classes, classes.incomplete)
    } else {
        (Vec::new(), false)
    };
    let mut targets = Vec::new();
    descendants.push(root);
    for class in descendants {
        let owner = analysis.logical_source_class_declaration(class)?;
        let methods = match member.side() {
            tcl_model::class_members::MemberSide::Instance => &class.methods,
            tcl_model::class_members::MemberSide::ClassObject => &class.class_methods,
        };
        for method in methods.values() {
            let candidate = owner.member(member.side(), method)?;
            if candidate
                .original_name_word()
                .and_then(tcl_syntax::word_rules::original_static_word_unicode_value)
                .as_ref()
                == Some(&name)
            {
                targets.push(LogicalImplementationRoot::Member(Box::new(candidate)));
                spans.insert((method.name_span.start(), method.name_span.end()));
            }
        }
    }
    Some(LogicalImplementationAdvice {
        uri: uri.to_owned(),
        image,
        input: analysis.resolved_input.as_ref()?.clone(),
        root: LogicalImplementationRoot::Member(Box::new(member)),
        targets,
        ranges: finish(source, &index, spans),
        incomplete,
    })
}

// Native queries use the same declaration/selector owners as navigation.
// A bare matching argument or reporting MRO cannot identify an implementation.
fn original_implementation(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Vec<LspRange> {
    use std::ops::ControlFlow;
    let index = LineIndex::new(source);
    let cursor = byte_offset_at(&index, source, line, character);
    let Some(config) = analysis.body_lexer_config else {
        return Vec::new();
    };
    let image = tcl_lexer::SourceImage::document(source);
    if !analysis.matches_original_source_image(&image, config)
        || analysis
            .original_variable_root_in_source(&image, config, cursor)
            .is_some()
    {
        return Vec::new();
    }
    match tcl_ide_names::original_oo::class_at_cursor(analysis, source, cursor) {
        ControlFlow::Break(Some(class)) => {
            let Some(identity) =
                tcl_ide_model::source_declaration::OriginalDeclarationIdentity::for_class(
                    "", source, analysis, class,
                )
            else {
                return Vec::new();
            };
            return crate::type_hierarchy::related_from_inventory(
                &identity,
                &[crate::type_hierarchy::OriginalHierarchyDocument {
                    uri: "",
                    source,
                    analysis,
                }],
                true,
            )
            .into_iter()
            .map(|item| item.selection_range)
            .collect();
        }
        ControlFlow::Break(None) => return Vec::new(),
        ControlFlow::Continue(()) => {}
    }
    let ControlFlow::Break(Some(method)) =
        tcl_ide_names::method_symbol::local_candidate(source, analysis, line, character)
    else {
        return Vec::new();
    };
    method_implementations_in_inventory(
        &method,
        &[tcl_ide_names::declarations::OriginalDeclarationDocument {
            uri: "",
            source,
            analysis,
        }],
    )
    .into_iter()
    .map(|target| target.range)
    .collect()
}

/// One readonly implementation target with independent document ownership.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalImplementationTarget {
    /// Full current declaration identity; its label is not a lookup operand.
    pub identity: tcl_ide_model::source_declaration::OriginalDeclarationIdentity,
    /// Canonical method's source range in that identity's document.
    pub range: LspRange,
}

/// Select own declarations and instance descendant overrides from complete
/// current source inventories. The shared original relation kernel determines
/// ancestry; class-object methods use only their declaring class's own table.
/// Source relationships do not establish a live native MRO or dispatch entry.
#[must_use]
pub fn method_implementations_in_inventory(
    method: &tcl_ide_names::method_symbol::OriginalMethodCandidate,
    documents: &[tcl_ide_names::declarations::OriginalDeclarationDocument<'_>],
) -> Vec<OriginalImplementationTarget> {
    use tcl_ide_model::source_declaration::OriginalDeclarationIdentity;
    let Some(inventory) =
        tcl_ide_names::declarations::OriginalClassInventory::from_documents(documents)
    else {
        return Vec::new();
    };
    let records = inventory.records();
    let occupied = inventory.occupied_non_classes();
    let selected = records
        .iter()
        .enumerate()
        .filter(|(index, class)| {
            inventory.owner(*index).is_some_and(|owner| {
                owner.uri == method.uri()
                    && method.declaring_class_in(owner.source, owner.analysis) == Some(**class)
            })
        })
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let [declaring_class] = selected.as_slice() else {
        return Vec::new();
    };
    let mut targets = Vec::new();
    for (root, class) in records.iter().enumerate() {
        let order = if method.method().side() == tcl_model::class_members::MemberSide::ClassObject {
            if root != *declaring_class {
                continue;
            }
            vec![root]
        } else {
            let Some(order) = tcl_compiler::analyser::class_hierarchy::original_metadata::
                original_instance_metadata_order_for_inventory(records, root, occupied)
            else { continue; };
            order
        };
        if !order.contains(declaring_class) {
            continue;
        }
        let Some(own_methods) = class
            .metadata()
            .original_members
            .methods(method.method().side())
        else {
            continue;
        };
        let Some(owner) = inventory.owner(root) else {
            return Vec::new();
        };
        let index = LineIndex::new(owner.source);
        for own in own_methods {
            if own.original_name_input().policy() != method.method().original_name_input().policy()
                || own.original_name_input().bytes()
                    != method.method().original_name_input().bytes()
            {
                continue;
            }
            let Some(identity) = OriginalDeclarationIdentity::for_method(
                owner.uri,
                owner.source,
                owner.analysis,
                class,
                &own,
            ) else {
                continue;
            };
            if targets
                .iter()
                .any(|target: &OriginalImplementationTarget| target.identity == identity)
            {
                continue;
            }
            targets.push(OriginalImplementationTarget {
                range: span_to_range(
                    owner.source,
                    &index,
                    own.declaration().original_word().span(),
                ),
                identity,
            });
        }
    }
    targets
}

/// Materialise the collected `(start, end)` byte spans into
/// `LspRange`s, in start-offset order.
fn finish(source: &str, line_index: &LineIndex, spans: BTreeSet<(u32, u32)>) -> Vec<LspRange> {
    spans
        .into_iter()
        .map(|(s, e)| span_to_range(source, line_index, Span::new(s, e)))
        .collect()
}
