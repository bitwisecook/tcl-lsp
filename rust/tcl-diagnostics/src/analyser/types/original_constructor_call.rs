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

//! Constructor signature advice from a genuine original class factory call.

use super::AnalysisResult;
use tcl_binding::command_binding::{OriginalSourceConstructorCall, OriginalSourceConstructorShape};
use tcl_lexer::{SourceImage, Span};
use tcl_model::class_members::MemberSide;

/// Complete source factory/call join with an independently retained source-order
/// obligation. This supplies no class allocation, entered constructor or result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalConstructorArityCall {
    original: OriginalSourceConstructorCall,
    enforce_order: bool,
}
/// Issued readonly constructor signature assessment. Transport consumers read
/// the emitter's retained count; they do not reselect a shape or parse messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalConstructorArityAdvice {
    call: std::sync::Arc<OriginalConstructorArityCall>,
    count: tcl_registry::InvocationArgumentCount,
    arity: tcl_registry::Arity,
}
impl OriginalConstructorArityAdvice {
    pub(crate) fn assess(
        call: std::sync::Arc<OriginalConstructorArityCall>,
        analysis: &AnalysisResult,
        source: &str,
    ) -> Option<Self> {
        let arity = call.source_arity(analysis, source)?;
        let count = call.source_argument_count(analysis)?;
        Some(Self { call, count, arity })
    }
    /// Genuine original source call, including declaration and applicability.
    #[must_use]
    pub fn call(&self) -> &OriginalConstructorArityCall {
        &self.call
    }
    /// Emitting owner's complete effective count and expansion obligations.
    #[must_use]
    pub const fn argument_count(&self) -> &tcl_registry::InvocationArgumentCount {
        &self.count
    }
    /// Readonly source signature, without a successful constructor receipt.
    #[must_use]
    pub const fn arity(&self) -> tcl_registry::Arity {
        self.arity
    }
}

impl OriginalConstructorArityCall {
    pub(crate) fn from_source(
        source: &str,
        analysis: &AnalysisResult,
        offset: u32,
        enforce_order: bool,
    ) -> Option<Self> {
        let original =
            tcl_binding::registry_invocation::source_structure::source_constructor_call_at(
                source, analysis, offset,
            )?;
        Some(Self {
            original,
            enforce_order,
        })
    }
    /// Retained original factory, class publication, lineage and complete argv.
    #[must_use]
    pub const fn original_call(&self) -> &OriginalSourceConstructorCall {
        &self.original
    }
    /// Exact argument axis excludes the selected manufacturer keyword only.
    /// Structural creation operands remain counted independently of formals.
    #[must_use]
    pub fn source_argument_count(
        &self,
        analysis: &AnalysisResult,
    ) -> Option<tcl_registry::InvocationArgumentCount> {
        let shape = self.original.constructor_shape(analysis)?;
        let offset = usize::from(matches!(shape, OriginalSourceConstructorShape::Method(_)));
        let arguments = self.original.arguments();
        let words = arguments
            .iter()
            .map(tcl_binding::registry_invocation::EffectiveInvocationWord::as_registry_word)
            .collect::<Vec<_>>();
        tcl_registry::resolved_invocation::count_invocation_argv(
            tcl_registry::InvocationArguments::structured(&words),
            offset,
        )
    }
    /// Whole original extent; captured words cannot supply a written endpoint.
    #[must_use]
    pub fn span(&self) -> Option<Span> {
        Some(Span::new(
            self.original.original_words().first()?.span().start(),
            self.original.original_words().last()?.span().end(),
        ))
    }
    pub(crate) fn source_arity(
        &self,
        analysis: &AnalysisResult,
        source: &str,
    ) -> Option<tcl_registry::Arity> {
        // naming.source.original-class-constructor-call
        // docs/design/analysis/name-resolution-proofs/source-original-class-constructor-call.md
        let input = analysis.resolved_input.as_ref()?;
        let context = input.context_registry();
        self.original
            .matches_source_context(
                &SourceImage::document(source),
                input.lexer_config(),
                &context,
            )
            .then_some(())?;
        let declaration = self.original.class_declaration();
        let grammar = declaration.grammar(&context)?;
        // This consumer asks TclOO lifecycle signature questions. Provider
        // bare-name syntax remains a distinct selected source construction role.
        if !grammar.profile.has_native_definition_workers() {
            return None;
        }
        let class = declaration.source_class(analysis)?;
        let shape = self.original.constructor_shape(analysis)?;
        let prefix = usize::from(matches!(shape, OriginalSourceConstructorShape::Method(_)));
        let extra = u16::try_from(shape.constructor_args_from().checked_sub(prefix)?).ok()?;
        let order = tcl_binding::command_binding::class_metadata::original_instance_metadata_order(
            analysis, class,
        )?;
        for provider in order {
            let selected = provider
                .metadata()
                .original_special_members
                .declarations()
                .filter(|member| {
                    member.side() == MemberSide::Instance
                        && member.kind()
                            == tcl_registry::definer::DefinitionSpecialMemberKind::Constructor
                        && (!self.enforce_order
                            || member.site().offset < self.original.site().offset)
                })
                .last();
            let Some(selected) = selected else {
                continue;
            };
            // Inherited signatures retain their own genuine factory grammar,
            // naming policy and formal dialect; the child cannot issue them.
            let provider_declaration =
                tcl_binding::command_binding::OriginalSourceClassDeclaration::from_class(
                    source, analysis, provider,
                )?;
            let provider_grammar = provider_declaration.grammar(&context)?;
            if !provider_grammar.profile.has_native_definition_workers() {
                return None;
            }
            let policy = provider.name().policy();
            let dialect = provider_declaration.factory().dialect();
            // naming.tcloo.empty-lifecycle-definition
            // docs/design/analysis/name-resolution-proofs/tcloo-empty-lifecycle-definition.md
            // Static source body value, not a trimmed script or native argv.
            let values = tcl_registry::native_compiler_words::NativeCompilerWords::capture(
                std::slice::from_ref(selected.body_word()),
                policy.string_protocol(),
            )
            .ok()?;
            match provider_grammar.source_special_member_formal_validation_applicability(
                selected.kind(), values.literal(0),
            )? {
                tcl_registry::definer::SourceFormalValidationApplicability::SkippedRemovedLifecycle => continue,
                tcl_registry::definer::SourceFormalValidationApplicability::Required => {}
            }
            let arity = tcl_binding::declarations::parameter_arity(
                selected.parameters_word()?,
                policy,
                dialect,
            )?;
            return bumped(arity, extra);
        }
        bumped(tcl_registry::Arity::at_least(0), extra)
    }
}
fn bumped(arity: tcl_registry::Arity, extra: u16) -> Option<tcl_registry::Arity> {
    tcl_binding::signature_scan::arity::arity_from_count_shape(
        tcl_syntax::formal_params::FormalArgumentCountShape {
            minimum: usize::from(arity.min).checked_add(usize::from(extra))?,
            maximum: if arity.is_unlimited() {
                None
            } else {
                Some(usize::from(arity.max).checked_add(usize::from(extra))?)
            },
        },
    )
}
