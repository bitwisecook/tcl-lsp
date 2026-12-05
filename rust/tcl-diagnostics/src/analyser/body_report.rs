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

//! The analyser's result as binding's body-report read view.

use std::collections::HashMap;
use std::sync::Arc;

use tcl_lexer::{LexerConfig, SourceImage, Span};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_names::namespace::SignatureNamespaceScope;
use tcl_registry::facts::FactView;
use tcl_source::segment::SegmentedCommand;

use super::types::{AnalysisResult, Scope};
use tcl_binding::command_binding::body_report::ReportRows;
use tcl_binding::command_binding::ir::Module;
use tcl_binding::command_binding::{
    BodyReport, OriginalCompletedCommandWorld, OriginalLogicalProcedureBody,
    OriginalSourceConditionalRegion,
};
use tcl_binding::declarations::OriginalLexicalMemberContext;
use tcl_binding::declarations::{
    ClassDef, LogicalSourceClassDeclaration, LogicalSourceProcedureDeclaration, NamespaceRef,
    OriginalSourceClassConfiguration, OriginalSourceObjectConfiguration, ProcDef,
};
use tcl_binding::realm::CommandBindingRealm;
use tcl_binding::registry_invocation::source_structure::OriginalRegistryWords;
use tcl_binding::registry_invocation::{
    OriginalConditionalRegistryMetadata, OriginalSourceScopedBody,
};
use tcl_binding::signature_scan::formal_parameters::SignatureSourceFormalParameters;
use tcl_binding::signature_scan::original_name::SourceDeclarationMetadata;
use tcl_binding::signature_scan::types::{
    SignatureCommandAlias, SignatureCommandInvocation, SignatureSource,
};
use tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableOccurrence;
use tcl_binding::signature_scan::vendor_name::VendorSourceNameOccurrence;
use tcl_binding::signature_scan::vendor_variable::{
    VendorSourceVariableAdvice, VendorSourceVariableBody,
};
use tcl_model::scope::ScopeKind;

impl AnalysisResult {
    /// Scoped receiver class candidates for an original scalar head, from this
    /// report's object facts ([`tcl_compiler::object_types::ObjectHandleFacts::logical_source_receiver_class_candidates`]).
    #[must_use]
    pub fn logical_source_receiver_class_candidates<'a>(
        &'a self,
        head: &tcl_lexer::NativeWord,
        registry: FactView<'_>,
    ) -> Option<tcl_compiler::object_types::LogicalSourceReceiverClassCandidates<'a>> {
        self.object_handle_facts
            .logical_source_receiver_class_candidates(self, head, registry)
    }
}

impl BodyReport for AnalysisResult {
    fn resolved_input(&self) -> Option<&ResolvedAnalysisInput> {
        self.resolved_input.as_ref()
    }
    fn resolved_profile(&self) -> Option<&'static tcl_dialect::DialectProfile> {
        Self::resolved_profile(self)
    }
    fn resolved_registry(&self) -> Option<FactView<'_>> {
        Self::resolved_registry(self)
    }
    fn analysis_context_unavailable(&self) -> bool {
        self.analysis_context_unavailable.is_some()
    }
    fn retained_command_realm(&self) -> Option<&CommandBindingRealm> {
        Self::retained_command_realm(self)
    }
    fn retained_command_realm_arc(&self) -> Option<&Arc<CommandBindingRealm>> {
        Self::retained_command_realm_arc(self)
    }
    fn body_lexer_config(&self) -> Option<LexerConfig> {
        self.body_lexer_config
    }
    fn matches_original_source_image(&self, image: &SourceImage, config: LexerConfig) -> bool {
        Self::matches_original_source_image(self, image, config)
    }
    fn retained_source_region(&self) -> Option<&OriginalSourceConditionalRegion> {
        self.original_source_region.as_ref()
    }
    fn original_source_region(&self) -> Option<&OriginalSourceConditionalRegion> {
        Self::original_source_region(self)
    }
    fn original_completed_command_world(&self) -> Option<&OriginalCompletedCommandWorld> {
        Self::original_completed_command_world(self)
    }
    fn allows_lexical_declaration_advice(&self) -> bool {
        Self::allows_lexical_declaration_advice(self)
    }
    fn allows_retained_logical_declaration_advice(&self) -> bool {
        Self::allows_retained_logical_declaration_advice(self)
    }

    fn original_lexical_member_context_at(
        &self,
        offset: u32,
    ) -> Option<&OriginalLexicalMemberContext> {
        lexical_context_at(&self.global_scope, offset, None)
    }
    fn original_namespace_scope_at(&self, offset: u32) -> Option<&SignatureNamespaceScope> {
        Self::original_namespace_scope_at(self, offset)
    }
    fn all_classes(&self) -> &HashMap<String, ClassDef> {
        &self.all_classes
    }
    fn command_aliases(&self) -> &HashMap<String, SignatureCommandAlias> {
        &self.command_aliases
    }
    fn command_invocations(&self) -> &[SignatureCommandInvocation] {
        &self.command_invocations
    }
    fn source_targets(&self) -> &[SignatureSource] {
        &self.source_targets
    }
    fn namespace_refs(&self) -> &[NamespaceRef] {
        &self.namespace_refs
    }

    fn original_procedure_declarations(
        &self,
    ) -> std::slice::Iter<'_, SourceDeclarationMetadata<ProcDef>> {
        self.original_procedure_metadata.iter()
    }
    fn original_procedure_formals(
        &self,
        declaration: &SourceDeclarationMetadata<ProcDef>,
        registry: FactView<'_>,
    ) -> Option<SignatureSourceFormalParameters> {
        Self::original_procedure_formals(self, declaration, registry)
    }
    fn original_class_declarations(
        &self,
    ) -> std::slice::Iter<'_, SourceDeclarationMetadata<ClassDef>> {
        self.original_class_metadata.iter()
    }
    fn original_class_configurations(
        &self,
    ) -> std::slice::Iter<'_, OriginalSourceClassConfiguration> {
        self.original_class_configuration_metadata.iter()
    }
    fn original_object_configurations(
        &self,
    ) -> std::slice::Iter<'_, OriginalSourceObjectConfiguration> {
        self.original_object_configuration_metadata.iter()
    }
    fn logical_source_class_declaration(
        &self,
        class: &ClassDef,
    ) -> Option<&LogicalSourceClassDeclaration> {
        Self::logical_source_class_declaration(self, class)
    }
    fn logical_source_procedure_declaration(
        &self,
        procedure: &ProcDef,
    ) -> Option<&LogicalSourceProcedureDeclaration> {
        Self::logical_source_procedure_declaration(self, procedure)
    }
    fn logical_source_procedure_declaration_for_body(
        &self,
        body: &Arc<OriginalLogicalProcedureBody>,
    ) -> Option<&LogicalSourceProcedureDeclaration> {
        Self::logical_source_procedure_declaration_for_body(self, body)
    }
    fn logical_source_procedure_declarations(
        &self,
    ) -> ReportRows<'_, LogicalSourceProcedureDeclaration> {
        Box::new(Self::logical_source_procedure_declarations(self))
    }
    fn checked_logical_source_procedure_declarations(
        &self,
        image: &SourceImage,
        config: LexerConfig,
    ) -> Option<Vec<&LogicalSourceProcedureDeclaration>> {
        Self::checked_logical_source_procedure_declarations(self, image, config)
    }

    fn has_original_vendor_source_names(&self) -> bool {
        Self::has_original_vendor_source_names(self)
    }
    fn original_vendor_source_names(&self) -> ReportRows<'_, VendorSourceNameOccurrence> {
        Box::new(Self::original_vendor_source_names(self))
    }
    fn original_vendor_source_name_in_source(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        span: Span,
    ) -> Option<&VendorSourceNameOccurrence> {
        Self::original_vendor_source_name_in_source(self, image, config, span)
    }
    fn original_vendor_procedure_declarations(
        &self,
    ) -> std::slice::Iter<
        '_,
        tcl_binding::signature_scan::vendor_name::VendorSourceDeclarationMetadata<ProcDef>,
    > {
        self.original_vendor_procedure_metadata.iter()
    }
    fn original_vendor_variable_advice(&self) -> std::slice::Iter<'_, VendorSourceVariableAdvice> {
        self.original_vendor_variable_advice.iter()
    }
    fn original_vendor_variable_body_in_source(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        offset: u32,
    ) -> Option<&VendorSourceVariableBody> {
        Self::original_vendor_variable_body_in_source(self, image, config, offset)
    }

    fn original_variable_symbols(&self) -> &[SignatureSourceVariableOccurrence] {
        &self.original_variable_symbols
    }
    fn original_variable_symbol_in_source(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        offset: u32,
    ) -> Option<&SignatureSourceVariableOccurrence> {
        Self::original_variable_symbol_in_source(self, image, config, offset)
    }

    fn original_scoped_bodies(&self) -> &[OriginalSourceScopedBody] {
        &self.original_scoped_bodies
    }
    fn original_conditional_registry_metadata(
        &self,
    ) -> &HashMap<u32, Option<OriginalConditionalRegistryMetadata>> {
        &self.original_conditional_registry_metadata
    }

    fn memoised_source_words(
        &self,
        segment: &SegmentedCommand,
    ) -> Option<Option<OriginalRegistryWords>> {
        Self::memoised_source_words(self, segment).map(|memoised| memoised.0)
    }
    fn memoise_source_words(
        &self,
        segment: &SegmentedCommand,
        words: Option<&OriginalRegistryWords>,
    ) {
        Self::memoise_source_words(self, segment, words);
    }

    fn original_optimiser_request_identity(
        &self,
        source: &str,
        registry: FactView<'_>,
    ) -> Option<tcl_binding::command_binding::OriginalSourceRequestIdentity> {
        Self::original_optimiser_request_owner(self, source, registry)
            .map(tcl_compiler::compilation_unit::OriginalOptimiserSourceOrigin::request_identity)
    }
    fn original_optimiser_source_module(
        &self,
        source: &str,
        registry: FactView<'_>,
    ) -> Option<Module> {
        Self::original_optimiser_source_unit(self, source, registry, None)
            .map(|unit| unit.ir_module)
    }
}

fn lexical_context_at<'a>(
    scope: &'a Scope,
    offset: u32,
    incoming: Option<&'a OriginalLexicalMemberContext>,
) -> Option<&'a OriginalLexicalMemberContext> {
    let current = match scope.kind {
        ScopeKind::Method => scope.original_member_context.as_deref(),
        ScopeKind::Proc => None,
        ScopeKind::Global | ScopeKind::Namespace | ScopeKind::Uplevel => incoming,
    };
    let mut children = scope.children.iter().filter(|child| {
        child
            .body_span
            .is_some_and(|span| span.start() <= offset && offset < span.end())
    });
    if let Some(child) = children.next() {
        if children.next().is_some() {
            return None;
        }
        return lexical_context_at(child, offset, current);
    }
    current
}
