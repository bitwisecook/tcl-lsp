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

//! `AnalysisResult` queries over the original declarations it retains: symbols, namespace exports and patterns, vendor source names, procedures and their formals, classes.

use super::AnalysisResult;
use tcl_binding::declarations::ClassDef;
use tcl_binding::declarations::DefinedSymbol;
use tcl_binding::declarations::ProcDef;
use tcl_binding::declarations::{
    OriginalSourceClassConfiguration, OriginalSourceObjectConfiguration,
};
use tcl_binding::signature_scan::types::SignatureCommandLookup;
use tcl_lexer::Span;
use tcl_syntax::naming::unroot_rooted_key;

impl AnalysisResult {
    /// Source declaration cards from genuine original operands and selected
    /// Registry `SymbolDef` roles. No publication, entered handler, cell or edit
    /// capability is supplied by this immutable inventory.
    pub fn original_symbol_declarations(
        &self,
    ) -> impl Iterator<Item = &tcl_binding::signature_scan::symbol_name::OriginalSourceSymbolDeclaration>
    {
        self.original_symbol_metadata.iter()
    }

    /// Original export/clear events in source traversal order. These are readonly
    /// source naming advice, not export completion or live-import receipts.
    pub fn original_namespace_exports(
        &self,
    ) -> impl Iterator<Item = &tcl_binding::signature_scan::original_name::SourceNamespaceExport>
    {
        self.original_namespace_exports.iter()
    }

    /// May obligations for export operands without an original evaluated input.
    /// These spans provide no role, namespace, runtime or editable value proof.
    #[must_use]
    pub fn original_namespace_export_unknowns(&self) -> &[Span] {
        &self.original_namespace_export_unknowns
    }

    /// Every retained original import/forget pattern, in source traversal order.
    /// This is source assistance without import completion or namespace lifetime.
    pub fn original_namespace_patterns(
        &self,
    ) -> impl Iterator<Item = &tcl_binding::signature_scan::original_name::SourceNamespacePattern>
    {
        self.original_namespace_patterns.iter()
    }

    /// This report read by name rather than by proof.
    ///
    /// A native report proves which command a word reaches, and one call it
    /// cannot follow ends the proof for the rest of the file. A listing still
    /// wants the words that name the symbol, so it reads this view beside the
    /// proved answer. The view grants no edit: rename checks for unlisted words
    /// before it uses such a listing.
    ///
    /// A call whose command is proved missing names nothing, so it is left out,
    /// as is a call after the script renamed its command away.
    #[must_use]
    pub fn for_name_advice(&self) -> Self {
        let missing: std::collections::HashSet<_> = self
            .unresolved_command_sites
            .iter()
            .map(|(span, _)| *span)
            .chain(self.calls_of_retired_commands(None))
            .map(|span| (span.start(), span.end()))
            .collect();
        let mut view = Self {
            reading: super::ReportReading::Name,
            ..self.clone()
        };
        view.command_invocations
            .retain(|call| !missing.contains(&(call.range.start(), call.range.end())));
        view
    }

    /// The top-level calls that a `rename` earlier in the script leaves without
    /// a command: `rename h ::n::h`, `h`. A rename that Tcl refuses, or one
    /// that may not run, takes nothing away.
    fn calls_of_retired_commands(&self, source: Option<&str>) -> Vec<Span> {
        let retired = self.retired_commands(source);
        if retired.is_empty() {
            return Vec::new();
        }
        let gone = |name: &str, at: u32| {
            retired.iter().any(|(command, offset)| {
                let mut made = self
                    .proc_declaration_sites
                    .iter()
                    .filter(|(declared, _)| declared == name)
                    .map(|(_, span)| span.start())
                    .chain(self.rename_offsets.get(name).copied())
                    .chain(self.alias_offsets.get(name).copied());
                *command == name && *offset < at && !made.any(|made| *offset < made && made < at)
            })
        };
        self.command_invocations
            .iter()
            .filter(|call| {
                let at = call.range.start();
                call.lookup == SignatureCommandLookup::InvocationHead
                    && self.innermost_definition_body_span(at).is_none()
                    && call
                        .resolution_candidates
                        .iter()
                        .find(|name| self.makes_command(name))
                        .or(call.resolution_candidates.last())
                        .is_some_and(|name| gone(name, at))
            })
            .map(|call| call.range)
            .collect()
    }

    fn makes_command(&self, name: &str) -> bool {
        self.all_procs.contains_key(name)
            || self.all_classes.contains_key(name)
            || self.command_aliases.contains_key(name)
            || self.renamed_commands.contains_key(name)
    }

    /// The commands that a top-level `rename` takes away, with the offset of
    /// that `rename`. `source` is read where the analysis keeps no text. Another file may have made them.
    fn retired_commands(&self, source: Option<&str>) -> Vec<(&str, u32)> {
        let consumed: Vec<_> = self
            .command_invocations
            .iter()
            .filter_map(|word| match word.lookup {
                SignatureCommandLookup::ConsumedName { invocation_offset } => {
                    Some((word.resolved_qualified_name.as_deref()?, invocation_offset))
                }
                _ => None,
            })
            .collect();
        if consumed.is_empty() {
            return consumed;
        }
        let retained = self
            .retained_command_realm()
            .and_then(|realm| realm.original_source_image())
            .and_then(|image| std::str::from_utf8(image.bytes()).ok());
        let Some(source) = retained.or(source) else {
            return Vec::new();
        };
        let config = self.body_lexer_config.unwrap_or_default();
        let top_level: std::collections::HashSet<u32> =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
                .iter()
                .filter_map(|command| Some(command.argv.first()?.span.start()))
                .collect();
        let registry = self.resolved_registry();
        consumed
            .into_iter()
            .filter(|(name, offset)| {
                let taken = self.renamed_commands.iter().any(|(new, old)| {
                    old == name
                        && self.rename_offsets.get(new) == Some(offset)
                        && (self.all_procs.contains_key(new)
                            || registry.is_some_and(|registry| {
                                registry
                                    .get(unroot_rooted_key(new).unwrap_or(new))
                                    .is_some()
                            }))
                });
                top_level.contains(offset) && !taken
            })
            .collect()
    }

    /// [`Self::for_name_advice`] with the calls proved missing kept: this file
    /// alone declares no such command, but another file may.
    #[must_use]
    pub fn for_workspace_name_advice(&self) -> Self {
        Self {
            reading: super::ReportReading::Name,
            ..self.clone()
        }
    }

    /// Whether the call at `offset` names a command proved missing there.
    #[must_use]
    pub fn command_is_proved_missing_at(&self, offset: u32) -> bool {
        self.unresolved_command_sites
            .iter()
            .any(|(span, _)| span.start() <= offset && offset < span.end())
    }

    /// Whether the call at `offset` comes after the script renamed its command
    /// away. `source` is the text of this analysis.
    #[must_use]
    pub fn command_is_retired_at(&self, source: &str, offset: u32) -> bool {
        self.calls_of_retired_commands(Some(source))
            .iter()
            .any(|span| span.start() <= offset && offset < span.end())
    }

    /// Whether this is a [`Self::for_name_advice`] view.
    #[must_use]
    pub const fn is_name_advice(&self) -> bool {
        matches!(self.reading, super::ReportReading::Name)
    }

    /// The analyser independently selected lexical-only declaration advice
    /// because no native name recipe was supplied. Byte-policy failures do not
    /// enable this compatibility surface; default-constructed results abstain.
    /// An independently retained hosted input remains outside this domain even
    /// when no complete source name occurrence can be retained.
    #[must_use]
    pub fn allows_lexical_declaration_advice(&self) -> bool {
        if self.is_name_advice() {
            return true;
        }
        self.analysis_context_unavailable.is_none()
            && self.lexical_declaration_advice
            && !self.has_original_vendor_source_names()
            && self.resolved_input.as_ref().is_some_and(
                tcl_model::input::ResolvedAnalysisInput::has_logical_source_name_context,
            )
    }

    /// Positively retained Logical declaration advice for reporting consumers.
    /// Missing input, Native recipes and hosted source cannot borrow this domain
    /// from a copied flag or display profile. This grants no executed operation,
    /// current method-table closure, successful effect or writable identity.
    /// A native report holds no Logical records, so its name view has none.
    #[must_use]
    pub fn allows_retained_logical_declaration_advice(&self) -> bool {
        !self.is_name_advice() && self.allows_lexical_declaration_advice()
    }

    /// Original hosted source producers remain present even when interpreted
    /// name units are unsupported. Consumers must not use reporting maps in
    /// place of these inputs or derive a C/Jim recipe from compatibility.
    pub fn original_vendor_source_names(
        &self,
    ) -> impl Iterator<Item = &tcl_binding::signature_scan::vendor_name::VendorSourceNameOccurrence>
    {
        self.original_vendor_source_names
            .values()
            .filter_map(Option::as_ref)
    }

    /// Whether this analysis owns hosted source names, including conflicting
    /// producers whose selected input has been withdrawn.
    #[must_use]
    pub fn has_original_vendor_source_names(&self) -> bool {
        !self.original_vendor_source_names.is_empty()
    }

    /// Exact original word at this consumer's source point. Registry name
    /// roles and purpose-specific materialisation are independent queries.
    #[must_use]
    pub fn original_vendor_source_name_in_source(
        &self,
        image: &tcl_lexer::SourceImage,
        config: tcl_lexer::LexerConfig,
        span: tcl_lexer::Span,
    ) -> Option<&tcl_binding::signature_scan::vendor_name::VendorSourceNameOccurrence> {
        self.matches_original_source_image(image, config)
            .then_some(())?;
        let occurrence = self.original_vendor_source_names.get(&span)?.as_ref()?;
        occurrence
            .name_input()
            .matches_source(image, config)
            .then_some(occurrence)
    }

    /// Registry-selected hosted variable and formal source advice. These rows
    /// supply neither selected cells nor entered frames or runtime name units.
    pub fn original_vendor_variable_advice(
        &self,
    ) -> impl Iterator<Item = &tcl_binding::signature_scan::vendor_variable::VendorSourceVariableAdvice>
    {
        self.original_vendor_variable_advice.iter()
    }

    /// Authentic hosted source body at a cursor, independently of runtime
    /// activation and execution-domain state. Conflicting body owners abstain.
    #[must_use]
    pub fn original_vendor_variable_body_in_source(
        &self,
        image: &tcl_lexer::SourceImage,
        config: tcl_lexer::LexerConfig,
        offset: u32,
    ) -> Option<&tcl_binding::signature_scan::vendor_variable::VendorSourceVariableBody> {
        self.matches_original_source_image(image, config)
            .then_some(())?;
        let contains =
            |body: &&tcl_binding::signature_scan::vendor_variable::VendorSourceVariableBody| {
                body.matches_source(image, config) && body.contains_cursor(offset)
            };
        let length = self
            .original_vendor_variable_bodies
            .iter()
            .filter(contains)
            .map(|body| body.span().end() - body.span().start())
            .min()?;
        let mut bodies = self
            .original_vendor_variable_bodies
            .iter()
            .filter(contains)
            .filter(|body| body.span().end() - body.span().start() == length);
        let first = bodies.next()?;
        bodies.all(|body| body == first).then_some(first)
    }

    /// Hosted procedure declaration advice from authentic source words and roles.
    pub fn original_vendor_procedure_declarations(
        &self,
    ) -> impl Iterator<
        Item = &tcl_binding::signature_scan::vendor_name::VendorSourceDeclarationMetadata<ProcDef>,
    > {
        self.original_vendor_procedure_metadata.iter()
    }

    /// Hosted class declaration advice, separate from runtime class allocations.
    pub fn original_vendor_class_declarations(
        &self,
    ) -> impl Iterator<
        Item = &tcl_binding::signature_scan::vendor_name::VendorSourceDeclarationMetadata<ClassDef>,
    > {
        self.original_vendor_class_metadata.iter()
    }

    /// Hosted Registry symbol declarations, including owned unsupported names.
    pub fn original_vendor_symbol_declarations(
        &self,
    ) -> impl Iterator<
        Item = &tcl_binding::signature_scan::vendor_name::VendorSourceDeclarationMetadata<
            DefinedSymbol,
        >,
    > {
        self.original_vendor_symbol_metadata.iter()
    }

    /// Every independently retained original procedure declaration.
    pub fn original_procedure_declarations(
        &self,
    ) -> impl Iterator<
        Item = &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<ProcDef>,
    > {
        self.original_procedure_metadata.iter()
    }

    /// Whether `declaration` equals a retained procedure row. A caller
    /// usually passes a retained row itself, which is found by address before
    /// any row is compared.
    pub(super) fn retains_original_procedure(
        &self,
        declaration: &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
            ProcDef,
        >,
    ) -> bool {
        self.original_procedure_metadata
            .iter()
            .any(|row| std::ptr::eq(row, declaration))
            || self.original_procedure_metadata.contains(declaration)
    }

    /// Original byte formal topology from this exact retained procedure
    /// declaration and unanimous Registry-selected declaration recipe.
    /// Reporting parameter names supply no fallback or activation authority.
    #[must_use]
    pub fn original_procedure_formals(
        &self,
        declaration: &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
            ProcDef,
        >,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<tcl_binding::signature_scan::formal_parameters::SignatureSourceFormalParameters>
    {
        if !self.retains_original_procedure(declaration)
            || !self.matches_original_source_image(
                declaration.name_input().source_image(),
                declaration.name_input().lexer_config(),
            )
        {
            return None;
        }
        self.command_realm
            .as_ref()?
            .source_bindings_ref()
            .original_procedure_formals_at(declaration.declaration_site(), registry)
    }

    /// Conditional Native source formal names at one retained declaration.
    /// These names and spans provide no installed procedure, frame or cell.
    #[must_use]
    pub fn conditional_native_procedure_formal_name_sources(
        &self,
        declaration: &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
            ProcDef,
        >,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<Vec<tcl_binding::signature_scan::formal_parameters::OriginalSourceFormalName>> {
        if !self
            .original_procedure_metadata
            .iter()
            .any(|row| std::ptr::eq(row, declaration))
            || !self.matches_original_source_image(
                declaration.name_input().source_image(),
                declaration.name_input().lexer_config(),
            )
        {
            return None;
        }
        let input = self.resolved_input.as_ref()?;
        let realm = self.command_realm.as_ref()?;
        if !realm.matches_resolved_analysis_input(input) {
            return None;
        }
        let name = tcl_binding::signature_scan::scope::SignatureSourceNameInput::OriginalWord(
            declaration.name_input().clone(),
        );
        realm
            .source_bindings_ref()
            .conditional_native_procedure_formal_names_at(
                declaration.declaration_site(),
                &name,
                registry,
                input,
            )
    }

    /// Readonly formal names at this exact original declaration. Native topology
    /// and the independently selected Logical source recipe remain separate.
    #[must_use]
    pub fn original_procedure_formal_name_sources(
        &self,
        declaration: &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
            ProcDef,
        >,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<Vec<tcl_binding::signature_scan::formal_parameters::OriginalSourceFormalName>> {
        if !self.retains_original_procedure(declaration)
            || !self.matches_original_source_image(
                declaration.name_input().source_image(),
                declaration.name_input().lexer_config(),
            )
        {
            return None;
        }
        let input = self.resolved_input.as_ref()?;
        if input.has_logical_source_name_context() {
            self.command_realm
                .as_ref()?
                .source_bindings_ref()
                .original_logical_formal_name_sources_at(
                    declaration.declaration_site(),
                    registry,
                    input,
                )
        } else {
            self.original_procedure_formals(declaration, registry)
                .map(|formals| formals.name_sources())
        }
    }

    /// Every independently retained original class declaration.
    pub fn original_class_declarations(
        &self,
    ) -> impl Iterator<
        Item = &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<ClassDef>,
    > {
        self.original_class_metadata.iter()
    }

    /// Original class configurations retain their own target lookup obligations.
    /// These deltas do not inherit a class identity from reporting maps.
    pub fn original_class_configurations(
        &self,
    ) -> impl Iterator<Item = &OriginalSourceClassConfiguration> {
        self.original_class_configuration_metadata.iter()
    }

    /// Own-object source deltas retain their independently selected instance.
    /// Consumers must prove a current allocation join; walk order is not a clock.
    pub fn original_object_configurations(
        &self,
    ) -> impl Iterator<Item = &OriginalSourceObjectConfiguration> {
        self.original_object_configuration_metadata.iter()
    }

    /// Byte-slot declaration candidates in local-before-root lookup order.
    /// Every declaration at the first matching slot is retained; this metadata
    /// query does not select a temporal installation or reached implementation.
    #[must_use]
    pub fn procedures_for_original_name<'a>(
        &'a self,
        input: &tcl_binding::signature_scan::scope::SignatureSourceNameInput,
        namespace: &tcl_names::namespace::SignatureNamespaceScope,
    ) -> Vec<&'a ProcDef> {
        let Some(lookup) = tcl_binding::signature_scan::scope::SignatureSourceLookup::from_input(
            namespace.clone(),
            input,
        ) else {
            return Vec::new();
        };
        lookup.first_matching_publications(
            self.original_procedure_metadata
                .iter()
                .map(|record| (record.name(), record.metadata())),
        )
    }

    /// Actual retained naming geometry of the innermost source scope. Missing
    /// geometry cannot be reconstructed from its UI namespace label.
    #[must_use]
    pub fn original_namespace_scope_at(
        &self,
        offset: u32,
    ) -> Option<&tcl_names::namespace::SignatureNamespaceScope> {
        super::super::scope::original_namespace_scope_at(&self.global_scope, offset)
    }
}
