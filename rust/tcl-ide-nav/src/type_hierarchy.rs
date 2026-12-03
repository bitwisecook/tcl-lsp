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

//! Type-hierarchy provider.
//!
//! Resolves a `TclOO` class at the cursor ([`prepare`]) and walks its
//! [`supertypes`] (direct superclasses + mixins) and [`subtypes`] (direct
//! subclasses) via the class-hierarchy index.  Resolution is within the
//! current document or an independently retained workspace inventory. Original
//! declarations use exact source and namespace geometry; logical-only profiles
//! retain conditional original source declaration and relation candidates.

use std::collections::HashSet;

use std::ops::ControlFlow;
use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::analyser::types::ClassDef;
use tcl_ide_model::source_declaration::OriginalDeclarationIdentity;
use tcl_lexer::LineIndex;

use tcl_ide_model::positions::LspRange;

/// One hierarchy item — class identification plus its name
/// and definition span for editor display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeHierarchyItem {
    /// Class qualified name.
    pub name: String,
    /// Detail (e.g. metaclass).
    pub detail: Option<String>,
    /// Range of the entire definition.
    pub range: LspRange,
    /// Range of just the name token.
    pub selection_range: LspRange,
    /// Retained readonly source identity; display names cannot replace it.
    pub original_declaration: Option<OriginalDeclarationIdentity>,
    /// Current Logical class owner; reporting labels cannot replace it.
    pub logical_declaration: Option<LogicalHierarchyClass>,
}

/// Resolve a "prepare type hierarchy" request to a single
/// item — the class whose name is at the cursor.
#[must_use]
pub fn prepare(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Vec<TypeHierarchyItem> {
    prepare_for_document("", source, line, character, analysis)
}

/// Prepare a hierarchy identity for an independently selected document owner.
#[must_use]
pub fn prepare_for_document(
    uri: &str,
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Vec<TypeHierarchyItem> {
    if analysis.allows_lexical_declaration_advice() {
        return prepare_logical_advice_for_document(uri, source, line, character, analysis)
            .map_or_else(Vec::new, LogicalHierarchyAdvice::into_items);
    }
    let Some(position) = tcl_ide_model::original_context::CurrentSourcePosition::capture(
        source, analysis, line, character,
    ) else {
        return Vec::new();
    };
    if let Some(record) =
        tcl_ide_names::original_oo::positioned_class_at(source, analysis, position.offset())
    {
        return original_item_for(uri, source, analysis, record)
            .into_iter()
            .collect();
    }
    match tcl_ide_names::original_oo::class_at_cursor(analysis, source, position.offset()) {
        ControlFlow::Break(selected) => selected
            .and_then(|record| original_item_for(uri, source, analysis, record))
            .into_iter()
            .collect(),
        ControlFlow::Continue(()) => Vec::new(),
    }
}

/// Typed possible-positive preparation for actual readonly publication.
#[must_use]
pub fn prepare_logical_advice_for_document(
    uri: &str,
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Option<LogicalHierarchyAdvice> {
    let position = tcl_ide_model::original_context::CurrentSourcePosition::capture(
        source, analysis, line, character,
    )?;
    analysis
        .allows_retained_logical_declaration_advice()
        .then_some(())?;
    let selection = logical_class_at(uri, source, analysis, position.offset())?;
    let class = selection.class(source, analysis)?;
    let mut item = logical_item_for_document(uri, class, source, analysis)?;
    let incomplete = selection.has_unresolved_applicability();
    item.logical_declaration = Some(selection);
    Some(LogicalHierarchyAdvice {
        items: vec![item],
        incomplete,
    })
}

/// Direct supertypes of `class_name`: its declared superclasses and
/// class-level mixins, in declaration order (supers then mixins),
/// de-duplicated.  Empty when the class is unknown or has none in this
/// document. This presentation projection certifies no source-graph absence.
#[must_use]
pub fn supertypes(
    class_name: &str,
    source: &str,
    analysis: &AnalysisResult,
) -> Vec<TypeHierarchyItem> {
    if !analysis.allows_lexical_declaration_advice() {
        return original_for_literal_name(class_name, source, analysis).map_or_else(
            Vec::new,
            |identity| {
                related_from_inventory(
                    &identity,
                    &[OriginalHierarchyDocument {
                        uri: "",
                        source,
                        analysis,
                    }],
                    false,
                )
            },
        );
    }
    logical_literal_hierarchy_advice(class_name, source, analysis, false)
        .map_or_else(Vec::new, LogicalHierarchyAdvice::into_items)
}

/// Direct subtypes of `class_name`: the classes that declare it as a
/// superclass, via the (namespace-aware) class-hierarchy subclass map.
/// Sorted by qualified name for determinism.
#[must_use]
pub fn subtypes(
    class_name: &str,
    source: &str,
    analysis: &AnalysisResult,
) -> Vec<TypeHierarchyItem> {
    if !analysis.allows_lexical_declaration_advice() {
        return original_for_literal_name(class_name, source, analysis).map_or_else(
            Vec::new,
            |identity| {
                related_from_inventory(
                    &identity,
                    &[OriginalHierarchyDocument {
                        uri: "",
                        source,
                        analysis,
                    }],
                    true,
                )
            },
        );
    }
    logical_literal_hierarchy_advice(class_name, source, analysis, true)
        .map_or_else(Vec::new, LogicalHierarchyAdvice::into_items)
}

/// Typed literal-name source advice for compatibility presentation callers.
/// Actual Server publication retains this result through its current-source lease.
#[must_use]
pub fn logical_literal_hierarchy_advice(
    class_name: &str,
    source: &str,
    analysis: &AnalysisResult,
    subtypes: bool,
) -> Option<LogicalHierarchyAdvice> {
    let class = logical_class_for_literal_name(class_name, source, analysis)?;
    let identity = LogicalHierarchyClass::capture("", source, analysis, class)?;
    let documents = [OriginalHierarchyDocument {
        uri: "",
        source,
        analysis,
    }];
    if subtypes {
        let mut advice = related_logical_from_inventory(&identity, &documents, true)?;
        advice
            .items
            .sort_by(|left, right| left.name.cmp(&right.name));
        return Some(advice);
    }
    let inventory = LogicalHierarchyInventory::capture(&documents)?;
    let root = inventory
        .classes
        .iter()
        .position(|(candidate, _)| std::ptr::eq(*candidate, class))?;
    let (parents, incomplete) = inventory.direct(root)?;
    let items = parents
        .into_iter()
        .map(|parent| {
            let mut item =
                logical_item_for_document("", inventory.classes[parent].0, source, analysis)?;
            item.logical_declaration.as_mut()?.inherited_applicability |= incomplete;
            Some(item)
        })
        .collect::<Option<Vec<_>>>()?;
    Some(LogicalHierarchyAdvice { items, incomplete })
}

/// Select only a genuine declaration, constructor head or original relation
/// operand. Conditional candidates preserve earlier mutation debt; they do not
/// supply the stronger selected-provider relation table.
pub(crate) fn logical_class_at(
    uri: &str,
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> Option<LogicalHierarchyClass> {
    let current = tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)?;
    let image = tcl_lexer::SourceImage::document(source);
    let mut selected = Vec::new();
    let mut relation_operand = false;
    for class in analysis.all_classes.values() {
        let Some(statements) = analysis.logical_source_class_relation_candidates(class) else {
            continue;
        };
        for statement in statements {
            for operand in statement.operands() {
                if !operand
                    .operand()
                    .span()
                    .as_range()
                    .contains(&(cursor as usize))
                {
                    continue;
                }
                relation_operand = true;
                if let Some(
                    tcl_compiler::command_binding::LogicalSourceClassRelationTarget::Source(target),
                ) = operand.target(analysis, class)
                {
                    let mut identity =
                        LogicalHierarchyClass::capture(uri, source, analysis, target)?;
                    identity.selection = Some(LogicalHierarchyOperandSelection {
                        receiver: analysis.logical_source_class_declaration(class)?.clone(),
                        operand: operand.clone(),
                    });
                    if !selected.contains(&identity) {
                        selected.push(identity);
                    }
                }
            }
        }
    }
    if relation_operand {
        return match selected.as_slice() {
            [selection] => Some(selection.clone()),
            _ => None,
        };
    }
    // The older selector also includes relations. Only a genuine Name word or
    // constructor head may enter its separate declaration/constructor route.
    let contains =
        |word: &tcl_lexer::NativeWord| word.span().as_range().contains(&(cursor as usize));
    let declaration_name = analysis.all_classes.values().any(|class| {
        analysis
            .logical_source_class_declaration(class)
            .and_then(
                tcl_compiler::analyser::types::LogicalSourceClassDeclaration::original_name_word,
            )
            .is_some_and(contains)
    });
    let constructor_head = analysis.command_invocations.iter().any(|invocation| {
        tcl_compiler::registry_invocation::source_structure::source_constructor_call_at(
            source,
            analysis,
            invocation.range.start(),
        )
        .is_some_and(|call| call.original_words().first().is_some_and(contains))
    });
    if !declaration_name && !constructor_head {
        return None;
    }
    let class = analysis.logical_source_class_at(&image, current.config(), cursor)?;
    LogicalHierarchyClass::capture(uri, source, analysis, class)
}

fn logical_class_for_literal_name<'a>(
    name: &str,
    source: &str,
    analysis: &'a AnalysisResult,
) -> Option<&'a ClassDef> {
    tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)?;
    let query = tcl_syntax::naming::authored_source_command_slot(
        &tcl_core_types::ByteNamespacePath::root(),
        name.as_bytes(),
    )?;
    let mut selected = analysis.all_classes.values().filter(|class| {
        analysis
            .logical_source_class_declaration(class)
            .and_then(|owner| owner.source_candidate_coordinate())
            == Some(&query)
    });
    let class = selected.next()?;
    selected.next().is_none().then_some(class)
}

fn logical_item_for_document(
    uri: &str,
    class: &ClassDef,
    source: &str,
    analysis: &AnalysisResult,
) -> Option<TypeHierarchyItem> {
    let identity = LogicalHierarchyClass::capture(uri, source, analysis, class)?;
    let owner = analysis.logical_source_class_declaration(class)?;
    let name =
        tcl_syntax::naming::authored_source_command_spelling(owner.source_candidate_coordinate()?)?;
    let mut item = item_for(class, source, &LineIndex::new_lsp(source));
    item.name = name;
    item.logical_declaration = Some(identity);
    Some(item)
}

/// Build a hierarchy item for `class_def` from its spans in `source`.
fn item_for(class_def: &ClassDef, source: &str, line_index: &LineIndex) -> TypeHierarchyItem {
    let name_range = span_to_range(source, line_index, class_def.name_span);
    let body_range = span_to_range(source, line_index, class_def.body_span);
    let full_range = LspRange {
        start_line: name_range.start_line,
        start_character: name_range.start_character,
        end_line: body_range.end_line,
        end_character: body_range.end_character,
    };
    TypeHierarchyItem {
        name: class_def.qualified_name.clone(),
        detail: Some(class_def.metaclass.clone()),
        range: full_range,
        selection_range: name_range,
        original_declaration: None,
        logical_declaration: None,
    }
}

/// One current source owner in a readonly hierarchy inventory. Workspace
/// membership supplies source advice, independently of script loading order.
pub type OriginalHierarchyDocument<'a> =
    tcl_ide_names::declarations::OriginalDeclarationDocument<'a>;

fn original_item_for(
    uri: &str,
    source: &str,
    analysis: &AnalysisResult,
    record: &tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata<ClassDef>,
) -> Option<TypeHierarchyItem> {
    let identity = OriginalDeclarationIdentity::for_class(uri, source, analysis, record)?;
    let index = LineIndex::new_lsp(source);
    let mut item = item_for(record.metadata(), source, &index);
    // Reporting remains optional and follows selection. Opaque native names
    // use the shared source renderer rather than colliding replacement text.
    if std::str::from_utf8(record.name_input().bytes()).is_err() {
        item.name = identity.label();
    }
    item.selection_range = span_to_range(source, &index, identity.span());
    item.original_declaration = Some(identity);
    Some(item)
}

fn original_for_literal_name(
    name: &str,
    source: &str,
    analysis: &AnalysisResult,
) -> Option<OriginalDeclarationIdentity> {
    let mut classes = analysis.original_class_declarations().filter(|record| {
        tcl_ide_names::declarations::literal_name_matches_publication(name, record.name())
            == Some(true)
    });
    let record = classes.next()?;
    if classes.next().is_some()
        || analysis.original_procedure_declarations().any(|record| {
            tcl_ide_names::declarations::literal_name_matches_publication(name, record.name())
                == Some(true)
        })
    {
        return None;
    }
    OriginalDeclarationIdentity::for_class("", source, analysis, record)
}

/// Walk direct superclass/mixin declarations through the shared original
/// relation kernel. Exact source owners survive equal-byte documents and
/// display collisions. Missing, duplicate or earlier non-class publications
/// cannot select a class. This view supplies no runtime MRO or installation.
#[must_use]
pub fn related_from_inventory(
    identity: &OriginalDeclarationIdentity,
    documents: &[OriginalHierarchyDocument<'_>],
    subtypes: bool,
) -> Vec<TypeHierarchyItem> {
    use tcl_compiler::analyser::class_hierarchy::original_metadata::original_direct_metadata_relations_for_records;
    use tcl_compiler::analyser::types::OriginalSourceClassRelationKind;
    if identity.role() != tcl_ide_model::source_declaration::OriginalDeclarationRole::Class {
        return Vec::new();
    }
    let Some(inventory) =
        tcl_ide_names::declarations::OriginalClassInventory::from_documents(documents)
    else {
        return Vec::new();
    };
    let records = inventory.records();
    let occupied = inventory.occupied_non_classes();
    let roots = records
        .iter()
        .enumerate()
        .filter(|(index, record)| {
            inventory.owner(*index).is_some_and(|owner| {
                identity.is_current(owner.uri, owner.source, owner.analysis)
                    && identity.class_metadata(owner.analysis) == Some(**record)
            })
        })
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let [root] = roots.as_slice() else {
        return Vec::new();
    };
    let direct = |index| -> Option<Vec<usize>> {
        let mut selected = original_direct_metadata_relations_for_records(
            records,
            index,
            OriginalSourceClassRelationKind::Superclass,
            occupied,
        )?;
        selected.extend(original_direct_metadata_relations_for_records(
            records,
            index,
            OriginalSourceClassRelationKind::Mixin,
            occupied,
        )?);
        selected.retain(|target| *target != index);
        let mut seen = HashSet::new();
        selected.retain(|target| seen.insert(*target));
        Some(selected)
    };
    let selected = if subtypes {
        (0..records.len())
            .filter(|index| *index != *root)
            .filter(|index| direct(*index).is_some_and(|targets| targets.contains(root)))
            .collect::<Vec<_>>()
    } else {
        direct(*root).unwrap_or_default()
    };
    selected
        .into_iter()
        .filter_map(|index| {
            let owner = inventory.owner(index)?;
            original_item_for(owner.uri, owner.source, owner.analysis, records[index])
        })
        .collect()
}

/// Sealed current Logical class selection with an independent document owner.
/// Display names and client ranges cannot issue or redirect this source receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalHierarchyClass {
    uri: String,
    image: tcl_lexer::SourceImage,
    input: tcl_model::input::ResolvedAnalysisInput,
    declaration: tcl_compiler::analyser::types::LogicalSourceClassDeclaration,
    selection: Option<LogicalHierarchyOperandSelection>,
    inherited_applicability: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct LogicalHierarchyOperandSelection {
    receiver: tcl_compiler::analyser::types::LogicalSourceClassDeclaration,
    operand: tcl_compiler::command_binding::LogicalSourceClassRelationCandidates,
}
impl LogicalHierarchyClass {
    /// Capture the class declaration for a current document owner.
    #[must_use]
    pub fn capture(
        uri: &str,
        source: &str,
        analysis: &AnalysisResult,
        class: &ClassDef,
    ) -> Option<Self> {
        tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)?;
        let declaration = analysis.logical_source_class_declaration(class)?;
        declaration.original_name_word()?;
        declaration.source_candidate_coordinate()?;
        Some(Self {
            uri: uri.to_owned(),
            image: tcl_lexer::SourceImage::document(source),
            input: analysis.resolved_input.as_ref()?.clone(),
            declaration: declaration.clone(),
            selection: None,
            inherited_applicability: false,
        })
    }
    /// Owning document, independently of equal source bytes or display labels.
    #[must_use]
    pub fn uri(&self) -> &str {
        &self.uri
    }
    /// Revalidate whole source/input and the actual retained class declaration.
    #[must_use]
    pub fn is_current(&self, uri: &str, source: &str, analysis: &AnalysisResult) -> bool {
        uri == self.uri && self.class(source, analysis).is_some()
    }
    /// This source selection retains lookup or earlier publication applicability.
    #[must_use]
    pub fn has_unresolved_applicability(&self) -> bool {
        self.inherited_applicability
            || self
                .selection
                .as_ref()
                .is_some_and(|selection| selection.operand.has_earlier_unknown_mutations())
    }
    /// Recover the same unique class from its current source and analysis.
    #[must_use]
    pub fn class<'a>(&self, source: &str, analysis: &'a AnalysisResult) -> Option<&'a ClassDef> {
        tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)?;
        if self.image != tcl_lexer::SourceImage::document(source)
            || analysis.resolved_input.as_ref() != Some(&self.input)
        {
            return None;
        }
        let mut classes = analysis.all_classes.values().filter(|class| {
            analysis.logical_source_class_declaration(class) == Some(&self.declaration)
        });
        let class = classes.next()?;
        classes.next().is_none().then_some(())?;
        if let Some(selection) = &self.selection {
            let mut receivers = analysis.all_classes.values().filter(|receiver| {
                analysis.logical_source_class_declaration(receiver) == Some(&selection.receiver)
            });
            let receiver = receivers.next()?;
            receivers.next().is_none().then_some(())?;
            let tcl_compiler::command_binding::LogicalSourceClassRelationTarget::Source(target) =
                selection.operand.target(analysis, receiver)?
            else {
                return None;
            };
            if !std::ptr::eq(target, class) {
                return None;
            }
        }
        Some(class)
    }
}

/// Partial positive hierarchy advice with source applicability kept separate.
/// No empty response certifies missing classes, complete lookup or execution.
#[derive(Debug, Clone)]
pub struct LogicalHierarchyAdvice {
    items: Vec<TypeHierarchyItem>,
    incomplete: bool,
}
impl LogicalHierarchyAdvice {
    /// Compatibility presentation projection of possible positives only.
    /// An empty vector establishes no absence. Server callers instead retain
    /// this typed reply until their final readonly source publication lease.
    #[must_use]
    pub fn into_items(self) -> Vec<TypeHierarchyItem> {
        self.items
    }
    /// Borrow possible positive items for publication under the caller's final
    /// current-source lease. This projection certifies no completeness or absence.
    #[must_use]
    pub fn possible_source_items(&self) -> &[TypeHierarchyItem] {
        &self.items
    }
    /// Retained unavailable relation/header coverage adds an obligation.
    /// False covers only those retained debts, never a complete class census.
    #[must_use]
    pub const fn has_unresolved_applicability(&self) -> bool {
        self.incomplete
    }
}

struct LogicalHierarchyInventory<'a> {
    classes: Vec<(&'a ClassDef, OriginalHierarchyDocument<'a>)>,
    occupied: Vec<(&'a str, tcl_core_types::ByteCommandSlot)>,
    unrepresented: bool,
}
impl<'a> LogicalHierarchyInventory<'a> {
    fn capture(documents: &[OriginalHierarchyDocument<'a>]) -> Option<Self> {
        let mut inventory = Self {
            classes: Vec::new(),
            occupied: Vec::new(),
            unrepresented: false,
        };
        let mut uris = HashSet::new();
        for &document in documents {
            tcl_ide_model::original_context::CurrentSourceContext::capture(
                document.source,
                document.analysis,
            )?;
            if !uris.insert(document.uri) {
                return None;
            }
            if !document
                .analysis
                .allows_retained_logical_declaration_advice()
            {
                inventory.unrepresented = true;
                continue;
            }
            for class in document
                .analysis
                .checked_logical_source_class_declarations()?
            {
                LogicalHierarchyClass::capture(
                    document.uri,
                    document.source,
                    document.analysis,
                    class,
                )?;
                inventory.classes.push((class, document));
            }
            let image = tcl_lexer::SourceImage::document(document.source);
            let config = document.analysis.body_lexer_config?;
            for declaration in document
                .analysis
                .checked_logical_source_procedure_declarations(&image, config)?
            {
                inventory
                    .occupied
                    .push((document.uri, declaration.source_candidate_coordinate()?));
            }
        }
        Some(inventory)
    }

    fn direct(&self, index: usize) -> Option<(Vec<usize>, bool)> {
        use tcl_compiler::command_binding::LogicalSourceClassRelationTarget;
        let &(class, document) = self.classes.get(index)?;
        let statements = document
            .analysis
            .logical_source_class_relation_candidates(class)?;
        let mut supers = Vec::new();
        let mut mixins = Vec::new();
        let mut incomplete = false;
        for statement in statements {
            let current = match statement.relation() {
                tcl_registry::definer::RelationSlot::Superclass => &mut supers,
                tcl_registry::definer::RelationSlot::Mixin => &mut mixins,
                tcl_registry::definer::RelationSlot::Filter => continue,
            };
            let mut selected = Vec::new();
            for operand in statement.operands() {
                incomplete |= operand.has_earlier_unknown_mutations();
                match operand.target(document.analysis, class)? {
                    LogicalSourceClassRelationTarget::Registry => {}
                    LogicalSourceClassRelationTarget::Source(target) => {
                        let target = self.classes.iter().position(|(candidate, owner)| {
                            owner.uri == document.uri && std::ptr::eq(*candidate, target)
                        })?;
                        selected.push(target);
                    }
                    LogicalSourceClassRelationTarget::External(coordinates) => {
                        let mut found = false;
                        for coordinate in coordinates {
                            let candidates = self
                                .classes
                                .iter()
                                .enumerate()
                                .filter(|(_, (candidate, owner))| {
                                    owner.uri != document.uri
                                        && owner
                                            .analysis
                                            .logical_source_class_declaration(candidate)
                                            .and_then(|declaration| {
                                                declaration.source_candidate_coordinate()
                                            })
                                            == Some(coordinate)
                                })
                                .map(|(candidate, _)| candidate)
                                .collect::<Vec<_>>();
                            let occupied = self
                                .occupied
                                .iter()
                                .any(|(uri, slot)| *uri != document.uri && slot == coordinate);
                            if !candidates.is_empty() || occupied {
                                incomplete |= occupied || candidates.len() != 1;
                                selected.extend(candidates);
                                found = true;
                                break;
                            }
                        }
                        incomplete |= !found;
                    }
                }
            }
            statement.apply_values(current, &selected);
        }
        supers.extend(mixins);
        supers.retain(|target| *target != index);
        let mut seen = HashSet::new();
        supers.retain(|target| seen.insert(*target));
        Some((supers, incomplete))
    }
}

pub(crate) struct LogicalImplementationClasses<'a> {
    pub(crate) classes: Vec<&'a ClassDef>,
    pub(crate) incomplete: bool,
}

/// Conditional local implementation candidates and their retained applicability
/// debt. Unavailable edges cannot erase a genuine root's own member, and cannot
/// nominate a descendant without an actual original relation operand.
pub(crate) fn logical_implementation_classes<'a>(
    source: &'a str,
    analysis: &'a AnalysisResult,
    root: &'a ClassDef,
    descendants: bool,
) -> Option<LogicalImplementationClasses<'a>> {
    LogicalHierarchyClass::capture("", source, analysis, root)?;
    let inventory = LogicalHierarchyInventory::capture(&[OriginalHierarchyDocument {
        uri: "",
        source,
        analysis,
    }])?;
    let root_index = inventory
        .classes
        .iter()
        .position(|(class, _)| std::ptr::eq(*class, root))?;
    let mut incomplete = inventory.unrepresented;
    let edges = inventory
        .classes
        .iter()
        .enumerate()
        .map(|(index, _)| {
            if let Some((parents, debt)) = inventory.direct(index) {
                incomplete |= debt;
                Some(parents)
            } else {
                incomplete = true;
                None
            }
        })
        .collect::<Vec<_>>();
    let mut selected = Vec::new();
    let mut pending = vec![root_index];
    while let Some(parent) = pending.pop() {
        for (index, parents) in edges.iter().enumerate() {
            if index == root_index || selected.contains(&index) {
                continue;
            }
            if parents
                .as_ref()
                .is_some_and(|parents| parents.contains(&parent))
            {
                selected.push(index);
                if descendants {
                    pending.push(index);
                }
            }
        }
    }
    Some(LogicalImplementationClasses {
        classes: selected
            .into_iter()
            .map(|index| inventory.classes[index].0)
            .collect(),
        incomplete,
    })
}

/// Join authentic conditional relation operands with independently current source
/// headers. All duplicate source candidates survive; no load/MRO order is inferred.
#[must_use]
pub fn related_logical_from_inventory(
    identity: &LogicalHierarchyClass,
    documents: &[OriginalHierarchyDocument<'_>],
    subtypes: bool,
) -> Option<LogicalHierarchyAdvice> {
    let inventory = LogicalHierarchyInventory::capture(documents)?;
    let mut roots = inventory
        .classes
        .iter()
        .enumerate()
        .filter(|(_, (class, document))| {
            identity.is_current(document.uri, document.source, document.analysis)
                && identity
                    .class(document.source, document.analysis)
                    .is_some_and(|root| std::ptr::eq(root, *class))
        })
        .map(|(index, _)| index);
    let root = roots.next()?;
    roots.next().is_none().then_some(())?;
    let mut incomplete = inventory.unrepresented || identity.has_unresolved_applicability();
    let selected = if subtypes {
        let mut selected = Vec::new();
        for index in 0..inventory.classes.len() {
            if index == root {
                continue;
            }
            match inventory.direct(index) {
                Some((parents, debt)) => {
                    incomplete |= debt;
                    if parents.contains(&root) {
                        selected.push(index);
                    }
                }
                None => incomplete = true,
            }
        }
        selected
    } else {
        let (selected, debt) = inventory.direct(root)?;
        incomplete |= debt;
        selected
    };
    let mut items = selected
        .into_iter()
        .map(|index| {
            let (class, document) = inventory.classes[index];
            logical_item_for_document(document.uri, class, document.source, document.analysis)
        })
        .collect::<Option<Vec<_>>>()?;
    for item in &mut items {
        if let Some(identity) = &mut item.logical_declaration {
            identity.inherited_applicability |= incomplete;
        }
    }
    items.sort_by(|left, right| {
        left.logical_declaration
            .as_ref()
            .map(LogicalHierarchyClass::uri)
            .cmp(
                &right
                    .logical_declaration
                    .as_ref()
                    .map(LogicalHierarchyClass::uri),
            )
            .then_with(|| {
                (
                    left.selection_range.start_line,
                    left.selection_range.start_character,
                )
                    .cmp(&(
                        right.selection_range.start_line,
                        right.selection_range.start_character,
                    ))
            })
    });
    Some(LogicalHierarchyAdvice { items, incomplete })
}

fn span_to_range(source: &str, line_index: &LineIndex, span: tcl_lexer::Span) -> LspRange {
    let start = line_index.position_at_utf16(span.start(), source);
    let end = line_index.position_at_utf16(span.end(), source);
    LspRange {
        start_line: start.line,
        start_character: start.character.get(),
        end_line: end.line,
        end_character: end.character.get(),
    }
}
