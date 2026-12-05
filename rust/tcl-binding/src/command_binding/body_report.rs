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

//! The body-report read view: what binding reads from a finished body report.
//!
//! Binding never runs an analysis. Its caller hands it the report it holds
//! (the analyser its own result, an LSP feature the result it was given), and
//! binding reads it through this trait. The analyser's `AnalysisResult`
//! implements it.

use std::collections::HashMap;
use std::sync::Arc;

use tcl_lexer::{LexerConfig, SourceImage, Span};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_names::namespace::SignatureNamespaceScope;
use tcl_registry::facts::FactView;
use tcl_source::segment::SegmentedCommand;

use super::ir::Module;
use super::{
    OriginalCompletedCommandWorld, OriginalLogicalProcedureBody, OriginalSourceConditionalRegion,
};
use crate::declarations::OriginalLexicalMemberContext;
use crate::declarations::{
    ClassDef, LogicalSourceClassDeclaration, LogicalSourceProcedureDeclaration, NamespaceRef,
    OriginalSourceClassConfiguration, OriginalSourceObjectConfiguration, ProcDef,
};
use crate::realm::CommandBindingRealm;
use crate::registry_invocation::source_structure::OriginalRegistryWords;
use crate::registry_invocation::{OriginalConditionalRegistryMetadata, OriginalSourceScopedBody};
use crate::signature_scan::formal_parameters::SignatureSourceFormalParameters;
use crate::signature_scan::original_name::SourceDeclarationMetadata;
use crate::signature_scan::types::{
    SignatureCommandAlias, SignatureCommandInvocation, SignatureSource,
};
use crate::signature_scan::variable_symbol::SignatureSourceVariableOccurrence;
use crate::signature_scan::vendor_name::VendorSourceNameOccurrence;
use crate::signature_scan::vendor_variable::{
    VendorSourceVariableAdvice, VendorSourceVariableBody,
};

/// An iterator over records a report holds.
pub type ReportRows<'a, T> = Box<dyn Iterator<Item = &'a T> + 'a>;

/// A finished body report, as binding reads it.
///
/// Every accessor answers from the report as it was produced; none runs a
/// source walk. Two report rows are the same row only by address.
pub trait BodyReport: std::fmt::Debug + Send + Sync {
    /// The editing input the report was produced under.
    fn resolved_input(&self) -> Option<&ResolvedAnalysisInput>;
    /// The profile of [`Self::resolved_input`].
    fn resolved_profile(&self) -> Option<&'static tcl_dialect::DialectProfile>;
    /// The registry generation of [`Self::resolved_input`].
    fn resolved_registry(&self) -> Option<FactView<'_>>;
    /// Whether the requested command generation was unavailable, so no walk ran.
    fn analysis_context_unavailable(&self) -> bool;
    /// The command realm the report retained.
    fn retained_command_realm(&self) -> Option<&CommandBindingRealm>;
    /// The same realm, shared.
    fn retained_command_realm_arc(&self) -> Option<&Arc<CommandBindingRealm>>;
    /// The lexer configuration the report's body was read with.
    fn body_lexer_config(&self) -> Option<LexerConfig>;
    /// Whether the report covers exactly `image` read with `config`.
    fn matches_original_source_image(&self, image: &SourceImage, config: LexerConfig) -> bool;
    /// The partial-region owner the report retained, unchecked.
    fn retained_source_region(&self) -> Option<&OriginalSourceConditionalRegion>;
    /// The partial-region owner, when it still matches this report.
    fn original_source_region(&self) -> Option<&OriginalSourceConditionalRegion>;
    /// The completed source command world, when the report has one.
    fn original_completed_command_world(&self) -> Option<&OriginalCompletedCommandWorld>;
    /// Whether lexical-only declaration advice was selected for this report.
    fn allows_lexical_declaration_advice(&self) -> bool;
    /// The same selection, for reporting consumers.
    fn allows_retained_logical_declaration_advice(&self) -> bool;

    /// The readonly lexical member context enclosing `offset`: the member
    /// context of the innermost method scope whose body holds it, carried
    /// through namespace scopes, and none inside a procedure or where two
    /// sibling scopes both hold the offset.
    fn original_lexical_member_context_at(
        &self,
        offset: u32,
    ) -> Option<&OriginalLexicalMemberContext>;
    /// The innermost namespace scope at `offset`.
    fn original_namespace_scope_at(&self, offset: u32) -> Option<&SignatureNamespaceScope>;
    /// Classes keyed by qualified name.
    fn all_classes(&self) -> &HashMap<String, ClassDef>;
    /// Command aliases keyed by qualified alias name.
    fn command_aliases(&self) -> &HashMap<String, SignatureCommandAlias>;
    /// Command invocation records in source order.
    fn command_invocations(&self) -> &[SignatureCommandInvocation];
    /// `source` target records in source order.
    fn source_targets(&self) -> &[SignatureSource];
    /// Namespace references in source order.
    fn namespace_refs(&self) -> &[NamespaceRef];

    /// Original procedure declarations in source order.
    fn original_procedure_declarations(
        &self,
    ) -> std::slice::Iter<'_, SourceDeclarationMetadata<ProcDef>>;
    /// The formal parameters of a retained procedure declaration.
    fn original_procedure_formals(
        &self,
        declaration: &SourceDeclarationMetadata<ProcDef>,
        registry: FactView<'_>,
    ) -> Option<SignatureSourceFormalParameters>;
    /// Original class declarations in source order.
    fn original_class_declarations(
        &self,
    ) -> std::slice::Iter<'_, SourceDeclarationMetadata<ClassDef>>;
    /// Original class configuration deltas in walk order.
    fn original_class_configurations(
        &self,
    ) -> std::slice::Iter<'_, OriginalSourceClassConfiguration>;
    /// Own-object configuration deltas in walk order.
    fn original_object_configurations(
        &self,
    ) -> std::slice::Iter<'_, OriginalSourceObjectConfiguration>;
    /// The Logical class card for `class`, when one is retained.
    fn logical_source_class_declaration(
        &self,
        class: &ClassDef,
    ) -> Option<&LogicalSourceClassDeclaration>;
    /// The Logical procedure card for `procedure`, when one is retained.
    fn logical_source_procedure_declaration(
        &self,
        procedure: &ProcDef,
    ) -> Option<&LogicalSourceProcedureDeclaration>;
    /// The Logical procedure card for exactly this body.
    fn logical_source_procedure_declaration_for_body(
        &self,
        body: &Arc<OriginalLogicalProcedureBody>,
    ) -> Option<&LogicalSourceProcedureDeclaration>;
    /// The current Logical procedure cards.
    fn logical_source_procedure_declarations(
        &self,
    ) -> ReportRows<'_, LogicalSourceProcedureDeclaration>;
    /// Every current Logical procedure card, or none when one is missing.
    fn checked_logical_source_procedure_declarations(
        &self,
        image: &SourceImage,
        config: LexerConfig,
    ) -> Option<Vec<&LogicalSourceProcedureDeclaration>>;

    /// Whether the report holds hosted source names.
    fn has_original_vendor_source_names(&self) -> bool;
    /// The hosted source names the report holds.
    fn original_vendor_source_names(&self) -> ReportRows<'_, VendorSourceNameOccurrence>;
    /// The hosted source name at `span` in exactly `image`.
    fn original_vendor_source_name_in_source(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        span: Span,
    ) -> Option<&VendorSourceNameOccurrence>;
    /// The hosted procedure declarations the report holds, in source order.
    fn original_vendor_procedure_declarations(
        &self,
    ) -> std::slice::Iter<
        '_,
        crate::signature_scan::vendor_name::VendorSourceDeclarationMetadata<ProcDef>,
    >;
    /// The hosted variable advice the report holds.
    fn original_vendor_variable_advice(&self) -> std::slice::Iter<'_, VendorSourceVariableAdvice>;
    /// The hosted variable body at `offset` in exactly `image`.
    fn original_vendor_variable_body_in_source(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        offset: u32,
    ) -> Option<&VendorSourceVariableBody>;

    /// Original variable name occurrences in source order.
    fn original_variable_symbols(&self) -> &[SignatureSourceVariableOccurrence];
    /// The original variable name occurrence at `offset` in exactly `image`.
    fn original_variable_symbol_in_source(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        offset: u32,
    ) -> Option<&SignatureSourceVariableOccurrence>;

    /// Retained scoped-body schemas.
    fn original_scoped_bodies(&self) -> &[OriginalSourceScopedBody];
    /// Retained conditional registry metadata keyed by command-head offset.
    fn original_conditional_registry_metadata(
        &self,
    ) -> &HashMap<u32, Option<OriginalConditionalRegistryMetadata>>;

    /// The memoised source words of `segment`: `None` when nothing is
    /// memoised, otherwise the memoised answer.
    fn memoised_source_words(
        &self,
        segment: &SegmentedCommand,
    ) -> Option<Option<OriginalRegistryWords>>;
    /// Memoise the source words of `segment`.
    fn memoise_source_words(
        &self,
        segment: &SegmentedCommand,
        words: Option<&OriginalRegistryWords>,
    );

    /// The identity of the optimiser request the report's unit was built for.
    fn original_optimiser_request_identity(
        &self,
        source: &str,
        registry: FactView<'_>,
    ) -> Option<OriginalSourceRequestIdentity>;
    /// The IR module of the report's own unit, rebuilt from that request.
    fn original_optimiser_source_module(
        &self,
        source: &str,
        registry: FactView<'_>,
    ) -> Option<Module>;
}

/// The identity of one retained source-build request, compared by the
/// allocation its issuer retains and never by value. Binding holds it only to
/// ask whether a later report was built for the same request; the request's
/// contents stay with the unit build that issued it.
#[derive(Clone)]
pub struct OriginalSourceRequestIdentity(Arc<dyn std::any::Any + Send + Sync>);

impl OriginalSourceRequestIdentity {
    /// The identity of the request `issuer` retains.
    pub fn of_allocation(issuer: Arc<dyn std::any::Any + Send + Sync>) -> Self {
        Self(issuer)
    }

    /// Whether `other` names the same retained request allocation.
    pub(crate) fn same_request_allocation(&self, other: &Self) -> bool {
        std::ptr::addr_eq(Arc::as_ptr(&self.0), Arc::as_ptr(&other.0))
    }
}

impl std::fmt::Debug for OriginalSourceRequestIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OriginalSourceRequestIdentity")
            .finish_non_exhaustive()
    }
}

/// A sealed pair of current reports whose complete diagnostic outputs
/// correspond. Only the report's producer constructs one; binding reads it to
/// compare its own records between the two reports.
pub trait ReportOutputPair {
    /// The two reports, left then right.
    fn analyses(&self) -> (&dyn BodyReport, &dyn BodyReport);
    /// Whether `left` and `right` are the pair's own analysis owners.
    fn analysis_owners(
        &self,
        left: &Arc<super::OriginalSourceAnalysisOwner>,
        right: &Arc<super::OriginalSourceAnalysisOwner>,
    ) -> bool;
}

/// Complete current analysis image and lexer configuration, without execution.
#[must_use]
pub fn current_analysis(
    source: &str,
    analysis: &dyn BodyReport,
) -> Option<(SourceImage, LexerConfig)> {
    if analysis.retained_source_region().is_some()
        || analysis
            .retained_command_realm()
            .is_some_and(|realm| realm.source_bindings_ref().has_conditional_source_region())
    {
        return None;
    }
    let image = analysis.retained_command_realm()?.original_source_image()?;
    if image.channel() != tcl_lexer::SourceChannel::Document || image.bytes() != source.as_bytes() {
        return None;
    }
    let image = image.clone();
    let config = analysis.body_lexer_config()?;
    analysis
        .matches_original_source_image(&image, config)
        .then_some((image, config))
}
