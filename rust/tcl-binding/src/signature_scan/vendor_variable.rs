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

//! Hosted variable source advice without runtime cell or native frame authority.

use super::vendor_name::VendorSourceNameOccurrence;
use tcl_lexer::{LexerConfig, SourceImage, Span, TokenType};
use tcl_registry::resolved_invocation::VariableReceiverOperandForm;
use tcl_syntax::naming::{VendorSourceFormalExtent, VendorSourceNamePurpose};

/// Independently selected Registry body role, for source visibility only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VendorSourceVariableBodyKind {
    /// The selected procedure declaration's original braced body.
    Procedure,
    /// The selected namespace script's original braced body.
    Namespace,
    /// The selected event declaration's original braced body.
    Event,
}

/// Actual hosted declaration and body words. This lexical identity supplies
/// neither an entered frame nor a namespace, event or TMM storage lifetime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorSourceVariableBody {
    declaration: VendorSourceNameOccurrence,
    body: VendorSourceNameOccurrence,
    parameters: Option<VendorSourceNameOccurrence>,
    kind: VendorSourceVariableBodyKind,
    span: Span,
    metadata: std::sync::Arc<crate::registry_invocation::VendorRegistryInvocationShape>,
}

impl VendorSourceVariableBody {
    #[must_use]
    pub fn new(
        declaration: &VendorSourceNameOccurrence,
        body: &VendorSourceNameOccurrence,
        parameters: Option<&VendorSourceNameOccurrence>,
        kind: VendorSourceVariableBodyKind,
        metadata: crate::registry_invocation::VendorRegistryInvocationShape,
    ) -> Option<Self> {
        let input = body.name_input();
        let words = metadata.original_words();
        let selected_role = |original: &VendorSourceNameOccurrence, role| {
            let Some(written) = words
                .iter()
                .position(|word| word == original.name_input().original_word())
            else {
                return false;
            };
            metadata.roles().iter().any(|(argument, candidate)| {
                *candidate == role
                    && metadata
                        .argument_offset()
                        .checked_add(usize::from(*argument))
                        .and_then(|argument| argument.checked_add(1))
                        == Some(written)
            })
        };
        let selected_header = match kind {
            VendorSourceVariableBodyKind::Procedure => {
                metadata
                    .possible_traits()
                    .contains(tcl_registry::Traits::DEFINES_PROCEDURE)
                    && selected_role(declaration, tcl_registry::ArgRole::Name)
            }
            VendorSourceVariableBodyKind::Namespace => {
                selected_role(declaration, tcl_registry::ArgRole::NamespaceName)
            }
            VendorSourceVariableBodyKind::Event => {
                metadata
                    .possible_traits()
                    .contains(tcl_registry::Traits::IS_EVENT_HANDLER)
                    && words.first() == Some(declaration.name_input().original_word())
            }
        };
        if input.original_word().tokens().first()?.kind != TokenType::Str
            || !metadata.roles_complete()
            || words != body.original_words()
            || metadata.original_head().policy() != input.policy()
            || words.iter().any(|word| word.group().expand)
            || !selected_header
            || !selected_role(body, tcl_registry::ArgRole::Body)
            || (kind == VendorSourceVariableBodyKind::Procedure) != parameters.is_some()
            || parameters.is_some_and(|parameters| {
                !selected_role(parameters, tcl_registry::ArgRole::ParamList)
            })
            || declaration.site() != body.site()
            || declaration.name_input().policy() != input.policy()
            || !declaration
                .name_input()
                .matches_source(input.source_image(), input.lexer_config())
            || parameters.is_some_and(|parameters| {
                parameters.site() != body.site()
                    || parameters.name_input().policy() != input.policy()
                    || !parameters
                        .name_input()
                        .matches_source(input.source_image(), input.lexer_config())
            })
        {
            return None;
        }
        Some(Self {
            declaration: declaration.clone(),
            body: body.clone(),
            parameters: parameters.cloned(),
            kind,
            span: input.original_word().content_span().ok()?,
            metadata: std::sync::Arc::new(metadata),
        })
    }

    /// Genuine selected source-body role, without an execution-domain grant.
    #[must_use]
    pub const fn kind(&self) -> VendorSourceVariableBodyKind {
        self.kind
    }
    /// Original declaration header word, without display decoding.
    #[must_use]
    pub const fn declaration_name(&self) -> &VendorSourceNameOccurrence {
        &self.declaration
    }
    /// Complete original body word, including source channel and full config.
    #[must_use]
    pub const fn body_input(&self) -> &VendorSourceNameOccurrence {
        &self.body
    }
    /// Original `ParamList` word stays owned even when child units are unavailable.
    #[must_use]
    pub fn parameters(&self) -> Option<&VendorSourceNameOccurrence> {
        self.parameters.as_ref()
    }
    /// Actual script interior; grouping is retained by the body word.
    #[must_use]
    pub const fn span(&self) -> Span {
        self.span
    }
    /// A source cursor may sit immediately before the body's retained closer.
    /// This is lexical visibility only, without an entered activation grant.
    #[must_use]
    pub fn contains_cursor(&self, offset: u32) -> bool {
        self.span.start() <= offset && offset <= self.span.end()
    }
    /// Actual authored context, Registry generation and selected original roles.
    /// This metadata supplies no reached body or variable storage domain.
    #[must_use]
    pub fn metadata(&self) -> &crate::registry_invocation::VendorRegistryInvocationShape {
        &self.metadata
    }
    /// Complete consumer source/configuration correspondence only.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, config: LexerConfig) -> bool {
        self.body.name_input().matches_source(image, config)
    }
    #[must_use]
    pub fn formal_advice(&self) -> Vec<VendorSourceVariableAdvice> {
        let Some(parameters) = self.parameters() else {
            return Vec::new();
        };
        tcl_syntax::naming::vendor_source_formal_extents(
            parameters.name_input().policy(),
            parameters.name_input().original_word(),
        )
        .unwrap_or_default()
        .into_iter()
        .filter_map(|extent| {
            let content = parameters
                .name_input()
                .original_word()
                .content_span()
                .ok()?;
            let start = content
                .start()
                .checked_add(u32::try_from(extent.name.start).ok()?)?;
            let end = content
                .start()
                .checked_add(u32::try_from(extent.name.end).ok()?)?;
            Some(VendorSourceVariableAdvice {
                input: VendorSourceVariableNameInput::Formal {
                    parent: parameters.clone(),
                    extent,
                },
                span: Span::new(start, end),
                form: None,
                home: Some(self.clone()),
                source_root: false,
                metadata: std::sync::Arc::clone(&self.metadata),
            })
        })
        .collect()
    }
}

/// Whole written receiver and original list child are different input kinds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VendorSourceVariableNameInput {
    /// Complete original Registry-selected variable operand.
    Written(VendorSourceNameOccurrence),
    /// Original `ParamList` child; no complete word is forged from its name.
    Formal {
        /// Complete original parent parameter-list producer.
        parent: VendorSourceNameOccurrence,
        /// Authenticated child ordinal and source-name geometry.
        extent: VendorSourceFormalExtent,
    },
}

impl VendorSourceVariableNameInput {
    /// Supported source literal units. This supplies no runtime string recipe.
    #[must_use]
    pub fn literal_units(&self) -> Option<&[u8]> {
        match self {
            Self::Written(original) => original
                .name_input()
                .literal_units(VendorSourceNamePurpose::VariableOperand),
            Self::Formal { parent, extent } => parent
                .name_input()
                .literal_units(VendorSourceNamePurpose::FormalList)?
                .get(extent.name.clone()),
        }
    }
    /// The complete original parent word and command layout in either case.
    #[must_use]
    pub const fn original_occurrence(&self) -> &VendorSourceNameOccurrence {
        match self {
            Self::Written(original)
            | Self::Formal {
                parent: original, ..
            } => original,
        }
    }
}

/// Conditional hosted source declaration advice. Naming form and lexical body
/// are retained independently of handler success, alias binding or current cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorSourceVariableAdvice {
    input: VendorSourceVariableNameInput,
    span: Span,
    form: Option<VariableReceiverOperandForm>,
    home: Option<VendorSourceVariableBody>,
    source_root: bool,
    metadata: std::sync::Arc<crate::registry_invocation::VendorRegistryInvocationShape>,
}

impl VendorSourceVariableAdvice {
    #[must_use]
    pub fn written(
        original: &VendorSourceNameOccurrence,
        span: Span,
        form: VariableReceiverOperandForm,
        home: Option<&VendorSourceVariableBody>,
        source_root: bool,
        metadata: crate::registry_invocation::VendorRegistryInvocationShape,
    ) -> Option<Self> {
        let words = metadata.original_words();
        let argument = words
            .iter()
            .position(|word| word == original.name_input().original_word())?
            .checked_sub(1)?;
        if !metadata.roles_complete()
            || words != original.original_words()
            || words.iter().any(|word| word.group().expand)
            || metadata.original_head().policy() != original.name_input().policy()
            || (source_root && home.is_some())
            || home.is_some_and(|home| {
                home.metadata().context() != metadata.context()
                    || home.metadata().registry() != metadata.registry()
            })
            || metadata.possible_variable_receiver_operand_form(argument) != Some(form)
            || !metadata.roles().iter().any(|(index, role)| {
                *role == tcl_registry::ArgRole::VarWrite
                    && metadata.argument_offset().checked_add(usize::from(*index)) == Some(argument)
            })
            || metadata.possible_traits().intersects(
                tcl_registry::Traits::CREATES_SCOPE_ALIAS | tcl_registry::Traits::DESTROYS_VARIABLE,
            )
        {
            return None;
        }
        Some(Self {
            input: VendorSourceVariableNameInput::Written(original.clone()),
            span,
            form: Some(form),
            home: home.cloned(),
            source_root,
            metadata: std::sync::Arc::new(metadata),
        })
    }
    /// Actual receiver word or formal-name child extent in the source.
    #[must_use]
    pub const fn span(&self) -> Span {
        self.span
    }
    /// Readonly complete producer or authentic list child, without a native key.
    #[must_use]
    pub const fn input(&self) -> &VendorSourceVariableNameInput {
        &self.input
    }
    /// Supported literal source units; unavailable input stays owned.
    #[must_use]
    pub fn literal_units(&self) -> Option<&[u8]> {
        self.input.literal_units()
    }
    /// Independently selected Registry receiver form; formals are list children.
    #[must_use]
    pub const fn receiver_form(&self) -> Option<VariableReceiverOperandForm> {
        self.form
    }
    /// Original lexical body, without an entered runtime activation.
    #[must_use]
    pub fn home(&self) -> Option<&VendorSourceVariableBody> {
        self.home.as_ref()
    }
    /// The selected advice is at the authentic source root, not an inferred
    /// global variable, `RULE_INIT` broadcast or per-TMM storage declaration.
    #[must_use]
    pub const fn is_source_root(&self) -> bool {
        self.source_root
    }
    /// Actual authored metadata selection, independently of handler success.
    #[must_use]
    pub fn metadata(&self) -> &crate::registry_invocation::VendorRegistryInvocationShape {
        &self.metadata
    }
}

/// Source completion spelling from this genuine supported advice producer.
/// Qualified, array-shaped and unavailable units abstain; no runtime lookup or
/// native object recipe is inferred from a source-card name.
#[must_use]
pub fn vendor_variable_source_reference(advice: &VendorSourceVariableAdvice) -> Option<String> {
    let original = advice.input().original_occurrence().name_input();
    match advice.input() {
        VendorSourceVariableNameInput::Written(_) => {
            (advice.receiver_form() == Some(VariableReceiverOperandForm::Combined)).then_some(())?;
        }
        VendorSourceVariableNameInput::Formal { .. } => {}
    }
    tcl_syntax::naming::vendor_scalar_source_reference(
        original.policy(),
        advice.literal_units()?,
        original.lexer_config(),
    )
}
