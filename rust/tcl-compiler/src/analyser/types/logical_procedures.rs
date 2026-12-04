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

//! Original Logical procedure headers for readonly source advice.

use super::{AnalysisResult, ProcDef};
use crate::command_binding::OriginalLogicalProcedureBody;
use std::sync::Arc;
use tcl_lexer::{LexerConfig, SourceImage};
use tcl_model::input::ResolvedAnalysisInput;

/// Genuine Logical header and source namespace, without a callable publication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalSourceProcedureDeclaration {
    image: SourceImage,
    input: ResolvedAnalysisInput,
    body: Arc<OriginalLogicalProcedureBody>,
    metadata: ProcDef,
}

impl LogicalSourceProcedureDeclaration {
    pub(crate) fn capture(
        analysis: &AnalysisResult,
        source: &str,
        input: ResolvedAnalysisInput,
        procedure: &ProcDef,
    ) -> Option<Self> {
        let realm = analysis.retained_command_realm()?;
        let image = realm.original_source_image()?;
        if image.bytes() != source.as_bytes()
            || !input.has_logical_source_name_context()
            || !realm.matches_resolved_analysis_input(&input)
            || procedure.params_computed
        {
            return None;
        }
        let cards = realm.original_logical_procedure_body_cards(&input)?;
        let mut cards = cards.into_iter().filter(|card| {
            card.matches_source(image, &input) && original_header_matches(card, procedure)
        });
        let body = cards.next()?;
        cards.next().is_none().then_some(Self {
            image: image.clone(),
            input,
            body,
            metadata: procedure.clone(),
        })
    }

    /// Actual complete-source definition site retained by this header owner.
    /// This authoring/navigation geometry grants no installation or editing.
    #[must_use]
    pub fn original_definition_site(&self) -> Option<&tcl_names::command::CommandAllocationSite> {
        self.matches_source(&self.image, &self.input)
            .then_some(self.body.site())
    }

    /// Original simple name from the header's source coordinate.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        std::str::from_utf8(self.body.summary_coordinate().simple.as_bytes()).ok()
    }

    /// Exact original declaration Name word from its retained Logical scope.
    /// This readonly operand grants no installation, lookup or body entry.
    #[must_use]
    pub fn original_name_word(&self) -> Option<&tcl_lexer::NativeWord> {
        self.matches_source(&self.image, &self.input)
            .then_some(())?;
        Some(self.body.scope().scope_name_input()?.original_word())
    }

    /// Original Logical header coordinate for readonly declaration candidates.
    /// This rechecks the selected Name word and retained namespace; it supplies
    /// no publication, call binding or availability of the procedure.
    #[must_use]
    pub fn source_candidate_coordinate(&self) -> Option<tcl_core_types::ByteCommandSlot> {
        self.matches_source(&self.image, &self.input)
            .then_some(())?;
        let scope = self.body.scope();
        let name = scope.scope_name_input()?;
        if tcl_syntax::word_rules::original_static_word_unicode_value(name.original_word())
            .as_deref()
            != Some(name.bytes())
        {
            return None;
        }
        let simple = tcl_syntax::naming::written_command_tail(name.bytes());
        std::str::from_utf8(simple).ok()?;
        (!simple.contains(&0)).then_some(())?;
        Some(tcl_core_types::ByteCommandSlot::new(
            scope.namespace_recipe().clone(),
            tcl_core_types::NameBytes::from(simple),
        ))
    }

    /// A readonly global-scope Unicode API name, not Tcl script or a live call.
    /// Both coordinates use the shared source name parser; reporting labels do
    /// not supply the original declaration allocation or namespace.
    #[must_use]
    pub fn matches_literal_global_source_name(&self, name: &str) -> Option<bool> {
        (!name.as_bytes().contains(&0)).then_some(())?;
        let coordinate = self.source_candidate_coordinate()?;
        let parts = tcl_syntax::naming::written_command_parts(name.as_bytes());
        let requested = tcl_core_types::ByteCommandSlot::new(
            tcl_core_types::ByteNamespacePath::from_segments(parts.qualifiers),
            tcl_core_types::NameBytes::from(parts.simple),
        );
        Some(coordinate == requested)
    }

    /// Descriptive argument bounds agreed by both current formal grammars over
    /// this original Logical header. Both parsers must retain its exact formals;
    /// NUL or disagreement remains unknown. This selects no engine grammar,
    /// formal binding, installed command or activation.
    #[must_use]
    pub fn formal_count_projection(
        &self,
    ) -> Option<tcl_model::procedure::SourceFormalCountProjection> {
        self.matches_source(&self.image, &self.input).then(|| {
            crate::signature_scan::formal_count::logical_formals_projection(
                self.body.parameters_text(),
                self.body.parameters(),
            )
        })
    }

    /// Conditional source argument topology from this exact original header.
    /// Both current formal grammars must agree; no activation or value follows.
    #[must_use]
    pub fn source_argument_bindings(
        &self,
        arguments: usize,
    ) -> Option<Vec<tcl_syntax::formal_params::FormalByteArgumentBinding>> {
        if !self.matches_source(&self.image, &self.input)
            || self.body.has_earlier_unknown_mutations()
        {
            return None;
        }
        crate::signature_scan::formal_count::logical_formal_argument_bindings(
            self.body.parameters_text(),
            self.body.parameters(),
            arguments,
        )
    }

    /// Quoted insertion data from the retained source namespace and header.
    #[must_use]
    pub fn source_word(&self, config: LexerConfig) -> Option<String> {
        let value =
            tcl_syntax::naming::authored_source_command_spelling(self.body.summary_coordinate())?;
        tcl_syntax::word_rules::lexical_unicode_source_word(&value, config)
    }

    /// Current original body geometry for source readers. This does not
    /// authorise evaluation or editing of the body.
    #[must_use]
    pub fn original_body_word(
        &self,
        image: &SourceImage,
        input: &ResolvedAnalysisInput,
    ) -> Option<&tcl_lexer::NativeWord> {
        self.matches_source(image, input).then_some(())?;
        Some(self.body.scope().scope_body().original_container())
    }

    /// Exact original `ParamList` operand selected by this retained header's
    /// own Registry vector. No formal activation or native grammar is issued.
    #[must_use]
    pub fn original_parameter_word(&self) -> Option<&tcl_lexer::NativeWord> {
        self.matches_source(&self.image, &self.input)
            .then_some(())?;
        let words = self.body.scope().scope_body().source_words();
        let mut roles = words
            .roles()?
            .iter()
            .filter(|(_, role)| *role == tcl_registry::ArgRole::ParamList);
        let &(argument, _) = roles.next()?;
        if roles.next().is_some() {
            return None;
        }
        words.original_argument_word(argument)
    }

    /// Descriptive formals of this exact original Logical source header. No
    /// Native `ParamList` grammar, effective binding or frame is issued.
    #[must_use]
    pub fn original_source_formals(&self) -> Option<&[tcl_syntax::formal_params::FormalParameter]> {
        self.matches_source(&self.image, &self.input)
            .then_some(())?;
        Some(self.body.parameters())
    }
    pub(crate) fn matches_original_source_transition(
        &self,
        analysis: &dyn crate::command_binding::BodyReport,
        transition: &crate::command_binding::OriginalSourceCommandTransition,
    ) -> bool {
        if !self.matches_context(analysis) || self.body.site() != transition.site() {
            return false;
        }
        let crate::registry_invocation::source_structure::OriginalRegistrySource::SourceTransitions(
            parent,
        ) = self.body.scope().scope_body().source_words().source()
        else {
            return false;
        };
        parent.site() == transition.site()
            && parent.original_words() == transition.original_words()
            && parent.command() == transition.descriptor()
            && parent.logical_source_input() == Some(&self.input)
            && parent.matches_source(&self.image, self.input.lexer_config())
            && parent.matches_context(self.input.borrowed_context_registry())
    }

    /// Original declared metadata for presentation, never invocation admission.
    #[must_use]
    pub fn metadata(&self) -> &ProcDef {
        &self.metadata
    }

    /// Indexed source and input must still be the exact original declaring owner.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, input: &ResolvedAnalysisInput) -> bool {
        image == &self.image && input == &self.input && self.body.matches_source(image, input)
    }

    fn matches_context(&self, analysis: &dyn crate::command_binding::BodyReport) -> bool {
        analysis.allows_retained_logical_declaration_advice()
            && analysis.resolved_input() == Some(&self.input)
            && analysis.matches_original_source_image(&self.image, self.input.lexer_config())
            && analysis
                .retained_command_realm()
                .is_some_and(|realm| realm.matches_resolved_analysis_input(&self.input))
            && self.body.matches_source(&self.image, &self.input)
    }

    fn matches(&self, analysis: &AnalysisResult, procedure: &ProcDef) -> bool {
        if !self.matches_context(analysis) {
            return false;
        }
        let mut current = procedure.clone();
        current.name.clone_from(&self.metadata.name);
        current
            .qualified_name
            .clone_from(&self.metadata.qualified_name);
        current == self.metadata
    }
}

fn original_header_matches(body: &OriginalLogicalProcedureBody, procedure: &ProcDef) -> bool {
    !procedure.params_computed
        && body
            .scope()
            .scope_name_input()
            .is_some_and(|name| name.original_word().group().span == procedure.name_span)
        && body.scope().scope_body().original_container().group().span == procedure.body_span
        && body
            .parameters()
            .iter()
            .map(|parameter| (parameter.name.as_str(), parameter.default.as_deref()))
            .eq(procedure
                .params
                .iter()
                .map(|parameter| (parameter.name.as_str(), parameter.default_value.as_deref())))
}

impl AnalysisResult {
    /// Same original card and captured signature, independent of reporting maps.
    pub(crate) fn logical_source_procedure_declaration_for_body(
        &self,
        body: &Arc<OriginalLogicalProcedureBody>,
    ) -> Option<&LogicalSourceProcedureDeclaration> {
        let mut declarations = self
            .logical_procedure_declarations
            .iter()
            .filter(|declaration| {
                Arc::ptr_eq(&declaration.body, body)
                    && declaration.matches_context(self)
                    && original_header_matches(body, &declaration.metadata)
            });
        let declaration = declarations.next()?;
        declarations.next().is_none().then_some(declaration)
    }

    /// Current retained Logical headers, including superseded source declarations.
    /// Equal command coordinates retain their independent original allocations.
    /// Unavailable or conflicting headers are omitted; this positive source
    /// catalogue proves no complete occupancy, installation or Native authority.
    pub fn logical_source_procedure_declarations(
        &self,
    ) -> impl Iterator<Item = &LogicalSourceProcedureDeclaration> {
        self.logical_procedure_declarations
            .iter()
            .filter(|declaration| {
                self.logical_source_procedure_declaration_for_body(&declaration.body)
                    .is_some_and(|selected| std::ptr::eq(selected, *declaration))
            })
    }

    /// Every retained selected Logical source declaration, including superseded
    /// allocations. Missing/conflicting original headers withdraw the complete
    /// result; this provides no occupancy, execution, absence or edit authority.
    #[must_use]
    pub fn checked_logical_source_procedure_declarations(
        &self,
        image: &SourceImage,
        config: LexerConfig,
    ) -> Option<Vec<&LogicalSourceProcedureDeclaration>> {
        let input = self.resolved_input.as_ref()?;
        if config != input.lexer_config()
            || !self.allows_retained_logical_declaration_advice()
            || !self.matches_original_source_image(image, config)
        {
            return None;
        }
        let cards = self
            .retained_command_realm()?
            .checked_original_logical_procedure_body_cards(input)?;
        cards
            .iter()
            .map(|body| {
                let declaration = self.logical_source_procedure_declaration_for_body(body)?;
                declaration
                    .matches_source(image, input)
                    .then_some(declaration)
            })
            .collect()
    }

    /// Current actual procedure metadata must agree with the genuine header card.
    /// Reporting names are excluded from selection and insertion.
    #[must_use]
    pub fn logical_source_procedure_declaration(
        &self,
        procedure: &ProcDef,
    ) -> Option<&LogicalSourceProcedureDeclaration> {
        self.all_procs
            .values()
            .chain(
                self.original_procedure_declarations()
                    .map(crate::signature_scan::original_name::SourceDeclarationMetadata::metadata),
            )
            .chain(
                self.logical_source_procedure_declarations()
                    .map(LogicalSourceProcedureDeclaration::metadata),
            )
            .any(|current| std::ptr::eq(current, procedure))
            .then_some(())?;
        let mut declarations = self
            .logical_procedure_declarations
            .iter()
            .filter(|declaration| declaration.matches(self, procedure));
        let selected = declarations.next()?;
        declarations.next().is_none().then_some(selected)
    }
}
