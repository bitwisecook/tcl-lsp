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

//! Readonly Logical member declarations from the actual completed class walk.

use super::{ClassDef, MethodDef};
use crate::command_binding::BodyReport;
use std::sync::Arc;
use tcl_lexer::SourceImage;
use tcl_model::class_members::MemberSide;
use tcl_model::input::ResolvedAnalysisInput;

/// A completed Logical class declaration, independent of Native name recipes.
/// The snapshot supplies source membership only, never dispatch or editing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalSourceClassDeclaration {
    pub image: SourceImage,
    pub input: ResolvedAnalysisInput,
    class: Arc<ClassDef>,
    pub body_word: Option<tcl_lexer::NativeWord>,
    pub candidate_coordinate: Option<tcl_core_types::ByteCommandSlot>,
    pub name_word: Option<tcl_lexer::NativeWord>,
    pub relations: Option<Vec<crate::command_binding::LogicalSourceClassRelationProvider>>,
}

/// One exact side and declaration in the retained Logical class snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalSourceMemberDeclaration {
    pub class: LogicalSourceClassDeclaration,
    side: MemberSide,
    method: MethodDef,
}

/// A written self-selector joined to its actual callable source member body.
/// This carries conditional source advice, not an entered receiver or MRO entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalSourceSelfSelector {
    pub caller: LogicalSourceMemberDeclaration,
    pub command_start: u32,
    pub selector: tcl_lexer::NativeWord,
    pub relations: Vec<
        LogicalSourceRelationStatement<
            crate::command_binding::LogicalSourceClassRelationCandidates,
        >,
    >,
}
impl LogicalSourceSelfSelector {
    /// Actual retained declaring class and side of the surrounding member body.
    #[must_use]
    pub fn caller(&self) -> &LogicalSourceMemberDeclaration {
        &self.caller
    }
    /// Original whole selector operand; no evaluated selector is manufactured.
    #[must_use]
    pub fn original_selector(&self) -> &tcl_lexer::NativeWord {
        &self.selector
    }
    /// Actual original relation statements and their unresolved-source debt.
    /// These supply conditional alternatives, never a loaded relation census.
    #[must_use]
    pub fn relations(
        &self,
    ) -> &[LogicalSourceRelationStatement<
        crate::command_binding::LogicalSourceClassRelationCandidates,
    >] {
        &self.relations
    }
    /// Actual selected original invocation head offset for index membership.
    #[must_use]
    pub const fn command_start(&self) -> u32 {
        self.command_start
    }
}

/// One actual Registry relation slot operation with independently selected operands.
/// The carrier preserves source order and grants no executed member-table effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalSourceRelationStatement<T> {
    pub relation: tcl_registry::definer::RelationSlot,
    pub slot: tcl_registry::definer::SlotSpec,
    pub operation: tcl_registry::definer::SlotOp,
    pub operands: Vec<T>,
}
impl<T> LogicalSourceRelationStatement<T> {
    /// Actual selected Registry relation family, independently of spelling.
    #[must_use]
    pub const fn relation(&self) -> tcl_registry::definer::RelationSlot {
        self.relation
    }
    /// Retained whole-operand selections under this original member statement.
    #[must_use]
    pub fn operands(&self) -> &[T] {
        &self.operands
    }
    /// Delegate typed values to the same authored Registry slot operation.
    pub fn apply_values<V: Clone + PartialEq>(&self, current: &mut Vec<V>, values: &[V]) {
        self.slot.apply_values(current, self.operation, values);
    }
}

/// Original static member-name data and its independently quoted source word.
/// This readonly suggestion supplies no method dispatch or editing permission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalSourceMemberInsertion {
    pub name: String,
    pub word: String,
}
impl LogicalSourceMemberInsertion {
    /// Exact original static name, independent of a display-map key.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// One quoted word under the retained original source grammar.
    #[must_use]
    pub fn source_word(&self) -> &str {
        &self.word
    }
}

impl LogicalSourceClassDeclaration {
    /// Retained original class metadata snapshot; reporting labels do not select it.
    #[must_use]
    pub fn metadata(&self) -> &ClassDef {
        &self.class
    }

    /// Immutable original image and complete retained input correspondence.
    /// This supplies no current class, installed member or execution grant.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, input: &ResolvedAnalysisInput) -> bool {
        input.has_logical_source_name_context() && self.image == *image && self.input == *input
    }

    #[must_use]
    pub fn capture(
        image: SourceImage,
        input: ResolvedAnalysisInput,
        class: &ClassDef,
    ) -> Option<Self> {
        let len = u32::try_from(image.bytes().len()).ok()?;
        let bounded = |span: tcl_lexer::Span| span.start() < span.end() && span.end() <= len;
        (input.has_logical_source_name_context()
            && bounded(class.name_span)
            && bounded(class.body_span))
        .then_some(())?;
        Some(Self {
            image,
            input,
            class: Arc::new(class.clone()),
            body_word: None,
            candidate_coordinate: None,
            name_word: None,
            relations: None,
        })
    }

    pub fn matches(&self, analysis: &dyn BodyReport, class: &ClassDef) -> bool {
        if !analysis.allows_retained_logical_declaration_advice()
            || analysis.resolved_input() != Some(&self.input)
            || !analysis.matches_original_source_image(&self.image, self.input.lexer_config())
            || !analysis
                .retained_command_realm()
                .is_some_and(|realm| realm.matches_resolved_analysis_input(&self.input))
        {
            return false;
        }
        let mut current = class.clone();
        current
            .qualified_name
            .clone_from(&self.class.qualified_name);
        current == *self.class
    }

    /// Original body selected by the actual definition-script source factory.
    /// It supplies syntax without class allocation, member execution or editing.
    #[must_use]
    pub fn original_body_word(
        &self,
        image: &SourceImage,
        input: &ResolvedAnalysisInput,
    ) -> Option<&tcl_lexer::NativeWord> {
        if image != &self.image || input != &self.input {
            return None;
        }
        let word = self.body_word.as_ref()?;
        (word.image() == image && word.config().nested() == input.lexer_config().nested())
            .then_some(word)
    }

    /// Exact selected original factory Name coordinate for readonly candidates.
    /// The factory's own original name/body correspondence is independent of
    /// the Module-issued body syntax facet and supplies no class identity.
    #[must_use]
    pub fn source_candidate_coordinate(&self) -> Option<&tcl_core_types::ByteCommandSlot> {
        self.candidate_coordinate.as_ref()
    }

    /// Actual naming operand of this retained source factory.
    #[must_use]
    pub fn original_name_word(&self) -> Option<&tcl_lexer::NativeWord> {
        self.name_word.as_ref()
    }

    /// Exact retained member metadata on the selected source side.
    #[must_use]
    pub fn member(
        &self,
        side: MemberSide,
        method: &MethodDef,
    ) -> Option<LogicalSourceMemberDeclaration> {
        let members = match side {
            MemberSide::Instance => &self.class.methods,
            MemberSide::ClassObject => &self.class.class_methods,
        };
        let mut matches = members.values().filter(|candidate| *candidate == method);
        let selected = matches.next()?;
        matches
            .next()
            .is_none()
            .then(|| LogicalSourceMemberDeclaration {
                class: self.clone(),
                side,
                method: selected.clone(),
            })
    }
}

impl LogicalSourceMemberDeclaration {
    /// Registry-selected class-object method declaration visibility in this
    /// source body. It supplies no runtime receiver, dispatch or completion.
    #[must_use]
    pub fn class_object_source_visibility(
        &self,
    ) -> Option<tcl_registry::definer::DeclaredMemberVisibility> {
        use tcl_registry::definer::{
            CallableRole, DeclaredMemberVisibility, MemberEffect, MemberReceiver, MemberVisibility,
        };
        (self.side == MemberSide::ClassObject).then_some(())?;
        let ledger = &self.class.class.original_members;
        let row = ledger.logical_declaration_row(
            self.side,
            &self.method,
            &self.class.input,
            &self.class.image,
        )?;
        (row.receiver == MemberReceiver::TypeObject
            && matches!(
                row.effect,
                MemberEffect::Callable {
                    role: CallableRole::Method,
                    ..
                }
            ))
        .then_some(())?;
        let name =
            tcl_syntax::word_rules::original_static_word_unicode_value(self.original_name_word()?)?;
        Some(
            match ledger.logical_visibility_for_side(
                &name,
                self.side,
                &self.class.input,
                &self.class.image,
            ) {
                Some(MemberVisibility::Exported) => DeclaredMemberVisibility::Public,
                Some(MemberVisibility::Unexported) => DeclaredMemberVisibility::Unexported,
                None => row.visibility,
            },
        )
    }

    /// Exact retained class snapshot; the completed owner authenticates it.
    #[must_use]
    pub const fn class(&self) -> &LogicalSourceClassDeclaration {
        &self.class
    }
    /// Original member side, separate from execution or dispatch.
    #[must_use]
    pub const fn side(&self) -> MemberSide {
        self.side
    }
    /// Current snapshot metadata for report geometry only.
    #[must_use]
    pub const fn metadata(&self) -> &MethodDef {
        &self.method
    }
    /// Actual whole naming operand from the retained Registry member vector.
    #[must_use]
    pub fn original_name_word(&self) -> Option<&tcl_lexer::NativeWord> {
        self.class.class.original_members.logical_name_operand(
            self.side,
            &self.method,
            &self.class.input,
            &self.class.image,
        )
    }
    /// Exact selected `ParamList` word from this member's own original vector.
    #[must_use]
    pub fn original_parameter_word(&self) -> Option<&tcl_lexer::NativeWord> {
        self.class.class.original_members.logical_parameter_operand(
            self.side,
            &self.method,
            &self.class.input,
            &self.class.image,
        )
    }

    /// Descriptive formals checked against that exact original `ParamList` by
    /// the shared unanimous Logical formal owner, never native binding data.
    #[must_use]
    pub fn original_source_formals(
        &self,
    ) -> Option<Vec<tcl_syntax::formal_params::FormalParameter>> {
        use crate::signature_scan::formal_count::logical_formals_projection;
        use tcl_model::procedure::SourceFormalCountOrigin;
        if self.method.params_computed {
            return None;
        }
        let word = self.original_parameter_word()?;
        let value = tcl_syntax::word_rules::original_static_word_unicode_value(word)?;
        let text = std::str::from_utf8(&value).ok()?;
        let parameters = self
            .method
            .params
            .iter()
            .map(|parameter| tcl_syntax::formal_params::FormalParameter {
                name: parameter.name.clone(),
                default: parameter.default_value.clone(),
            })
            .collect::<Vec<_>>();
        (logical_formals_projection(text, &parameters).origin()
            == SourceFormalCountOrigin::LogicalSource)
            .then_some(parameters)
    }

    /// Exact original body operand from the retained Registry member vector.
    /// This supplies source syntax, never an entered receiver or method frame.
    #[must_use]
    pub fn original_body_word(&self) -> Option<&tcl_lexer::NativeWord> {
        self.class.class.original_members.logical_body_operand(
            self.side,
            &self.method,
            &self.class.input,
            &self.class.image,
        )
    }
}
