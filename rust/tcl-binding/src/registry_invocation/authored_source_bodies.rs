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

//! Original standalone declaration bodies retain their independent source owner.

use crate::command_binding::SourceAnalysisEntry;
use crate::command_binding::ir::{CommandTokens, Module, Procedure, ProcedureBodyKind, Script};
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::command_binding::ir_facts::ModuleBinding;
use std::sync::Arc;
use tcl_lexer::{LexerConfig, NativeWord, Span};
use tcl_names::command::CommandAllocationSite;
use tcl_names::namespace::SourceNamespaceKey;
use tcl_registry::RegistrySemanticKey;
use tcl_registry::facts::FactView;

/// Conditional source declaration syntax; no publication, frame or Native entry.
#[derive(Debug, Clone, PartialEq)]
pub struct OriginalAuthoredProcedureBody {
    header: CommandTokens,
    site: CommandAllocationSite,
    body_word: NativeWord,
    body_span: Span,
    config: LexerConfig,
    registry: RegistrySemanticKey,
    name: String,
    reporting_label: String,
    namespace: SourceNamespaceKey,
    parameters_text: String,
    parameters: Vec<tcl_syntax::formal_params::FormalParameter>,
    declaration_span: Option<Span>,
    module_entry: Option<SourceAnalysisEntry>,
    module_profile: Option<&'static tcl_dialect::DialectProfile>,
    lowered_body: Option<Arc<Script>>,
    source_scope: Option<Arc<super::OriginalAuthoredSourceBodyScope>>,
    conditional_source_geometry:
        Option<Arc<crate::command_binding::OriginalAuthoredProcedureSourceGeometry>>,
}

#[must_use]
pub fn original_authored_procedure_body(
    tokens: &CommandTokens,
    registry: FactView<'_>,
) -> Option<OriginalAuthoredProcedureBody> {
    if let Some(geometry) = tokens
        .source_binding()?
        .original_authored_procedure_source_geometry(tokens, registry)
    {
        let body_word = geometry.body_word().clone();
        let body_span = super::source_scoped_body::original_written_script_body_span(&body_word)?;
        return Some(OriginalAuthoredProcedureBody {
            header: tokens.clone(),
            site: tokens.source_binding()?.invocation_site()?.clone(),
            body_word,
            body_span,
            config: geometry.config(),
            registry: registry.snapshot().semantic_key(),
            name: geometry.name().to_owned(),
            reporting_label: geometry.reporting_label(),
            namespace: geometry.namespace().clone(),
            parameters_text: geometry.parameters_text().to_owned(),
            parameters: geometry.parameters().to_vec(),
            declaration_span: None,
            module_entry: None,
            module_profile: None,
            lowered_body: None,
            source_scope: None,
            conditional_source_geometry: Some(Arc::new(geometry)),
        });
    }
    let grammar = super::original_authored_source_structure(tokens, registry)?
        .into_closed_source_grammar()?;
    let positions = grammar.with_source_schema(registry, |schema| {
        schema.authored_source_procedure_arguments()
    })?;
    // The retained standalone source key proves this root scope. Other source
    // namespace purposes need their own component-preserving scope producer.
    let SourceNamespaceKey::Authored(current) = grammar.source_namespace() else {
        return None;
    };
    (current == "::" && grammar.config().list_parse == tcl_dialect::ListParse::Strict)
        .then_some(())?;
    let name_word = grammar.original_argument_word(positions.name)?;
    let name = tcl_syntax::word_rules::original_static_word_unicode_value(name_word)?;
    let name_text = std::str::from_utf8(&name).ok()?.to_owned();
    let coordinate = tcl_syntax::naming::authored_source_command_slot(
        &tcl_core_types::ByteNamespacePath::root(),
        &name,
    )?;
    let namespace = SourceNamespaceKey::authored_path(&coordinate.namespace)?;
    let parameters_text = grammar.argument_literal(positions.parameters)?;
    let parameters = tcl_syntax::formal_params::parse_formal_parameters(&parameters_text).ok()?;
    let body_word = grammar.original_body_word(positions.body)?.clone();
    let body_span = super::source_scoped_body::original_written_script_body_span(&body_word)?;
    let site = tokens.source_binding()?.invocation_site()?.clone();
    (site.source.source_image() == body_word.image()).then_some(())?;
    Some(OriginalAuthoredProcedureBody {
        header: tokens.clone(),
        site,
        body_word,
        body_span,
        config: grammar.config(),
        registry: registry.snapshot().semantic_key(),
        name: name_text,
        reporting_label: tcl_syntax::naming::authored_source_command_spelling(&coordinate)?,
        namespace,
        parameters_text,
        parameters,
        declaration_span: None,
        module_entry: None,
        module_profile: None,
        lowered_body: None,
        source_scope: None,
        conditional_source_geometry: None,
    })
}

impl OriginalAuthoredProcedureBody {
    #[must_use]
    pub fn has_unclosed_declaration_source_coverage(&self) -> bool {
        self.conditional_source_geometry
            .as_ref()
            .is_some_and(|geometry| geometry.has_unclosed_source_coverage())
    }

    #[must_use]
    pub fn reporting_label(&self, module: &Module, procedure: &Procedure) -> Option<&str> {
        self.matches_procedure(module, procedure)
            .then_some(self.reporting_label.as_str())
    }

    #[must_use]
    pub fn site(&self) -> &CommandAllocationSite {
        &self.site
    }
    #[must_use]
    pub fn body_span(&self) -> Span {
        self.body_span
    }
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
    #[must_use]
    pub fn namespace(&self) -> &SourceNamespaceKey {
        &self.namespace
    }
    #[must_use]
    pub fn parameters_text(&self) -> &str {
        &self.parameters_text
    }
    /// Descriptive source arity from this unchanged original header/formals.
    /// This supplies no Native formal slots, activation or accepted call.
    pub(crate) fn original_argument_count_shape(
        &self,
        module: &Module,
        procedure: &Procedure,
    ) -> Option<tcl_syntax::formal_params::FormalArgumentCountShape> {
        self.matches_procedure(module, procedure).then_some(())?;
        Some(tcl_syntax::formal_params::formal_argument_count_shape(
            self.parameters.iter().map(|formal| {
                (
                    tcl_syntax::formal_params::is_variadic_formal_name(&formal.name),
                    formal.default.is_some(),
                )
            }),
            module.parameter_grammar()?,
        ))
    }

    pub fn parameter_names(&self) -> impl Iterator<Item = &str> {
        self.parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
    }
    #[must_use]
    pub fn create_source_scope(
        &self,
        module: &Module,
    ) -> Option<Arc<super::OriginalAuthoredSourceBodyScope>> {
        super::OriginalAuthoredSourceBodyScope::capture(
            &self.header,
            &self.body_word,
            &self.namespace,
            module,
        )
    }
    #[must_use]
    pub fn retain_lowered_body(
        mut self,
        body: &Script,
        module: &Module,
        declaration_span: Span,
        scope: Option<Arc<super::OriginalAuthoredSourceBodyScope>>,
    ) -> Self {
        self.source_scope = scope;
        self.declaration_span = Some(declaration_span);
        self.lowered_body = Some(Arc::new(body.clone()));
        self.module_entry = Some(module.source_entry().clone());
        self.module_profile = module.dialect_profile;
        self
    }
    #[must_use]
    pub fn owns_original_source_scope(
        &self,
        scope: &super::OriginalAuthoredSourceBodyScope,
    ) -> bool {
        self.source_scope
            .as_ref()
            .is_some_and(|original| scope.belongs_to_original_scope(original))
    }

    #[must_use]
    pub fn covers_installed_analysis_source(
        &self,
        module: &Module,
        procedure: &Procedure,
        installed: &crate::command_binding::SourceInstalledProcedureBody,
    ) -> bool {
        self.matches_procedure(module, procedure)
            && installed.allocation.incarnation == tcl_names::command::AllocationIncarnation::First
            && installed.allocation.site == self.site
            && installed.namespace_key == self.namespace
            && installed.parameters == self.parameters
            && installed.source.origin == self.site.source
            && installed.source.mapping
                == tcl_names::origin::ExecutedScriptMapping::Contiguous {
                    base: self.body_span.start(),
                }
            && self
                .body_word
                .image()
                .bytes()
                .get(self.body_span.as_range())
                == Some(installed.source.text.bytes())
    }

    pub fn matches_procedure(&self, module: &Module, procedure: &Procedure) -> bool {
        if module.source_metadata_input.is_some()
            || module.source_entry().native_entry.is_some()
            || module.source_entry().hosted_execution_context.is_some()
            || module.source_entry().unknown_entry
            || self.module_entry.as_ref() != Some(&module.facts.source_entry)
            || self.module_profile != module.dialect_profile
            || !module
                .registry_snapshot
                .as_ref()
                .is_some_and(|owner| owner.semantic_key() == self.registry)
            || self.config != module.native_lexer_config()
            || self.registry != module.resolved_registry().snapshot().semantic_key()
            || self.body_word.image() != &module.source
            || procedure.body_kind != ProcedureBodyKind::OriginalDeclaration
            || procedure.publication.is_some()
            || procedure.declaration_site.as_ref() != Some(&self.site)
            || self.declaration_span != Some(procedure.span)
            || procedure.span.start() != self.site.offset
            || procedure.name != self.name
            || procedure.body_offset != self.body_span.start()
            || procedure.params_raw != self.parameters_text
            || !procedure
                .params
                .iter()
                .map(String::as_str)
                .eq(self.parameter_names())
            || procedure.body.namespace_context.as_deref() != Some(&self.namespace)
            || procedure.body.executed_source.is_some()
            || self.lowered_body.as_deref() != Some(&procedure.body)
            || self
                .source_scope
                .as_ref()
                .is_some_and(|scope| !scope.matches_module(module))
        {
            return false;
        }
        let Some(original) =
            original_authored_procedure_body(&self.header, module.resolved_registry())
        else {
            return false;
        };
        original.site == self.site
            && original.body_word == self.body_word
            && original.body_span == self.body_span
            && original.config == self.config
            && original.registry == self.registry
            && original.name == self.name
            && original.reporting_label == self.reporting_label
            && original.namespace == self.namespace
            && original.parameters_text == self.parameters_text
            && original.parameters == self.parameters
            && original.conditional_source_geometry == self.conditional_source_geometry
            && procedure.body_source.as_deref()
                == module
                    .source
                    .try_text()
                    .ok()
                    .and_then(|text| text.get(self.body_span.as_range()))
    }
}

/// Original authored source formals; no Native formal objects or activation.
#[derive(Clone)]
pub struct AuthoredProcedureFormalTopology {
    card: Arc<OriginalAuthoredProcedureBody>,
}

impl std::fmt::Debug for AuthoredProcedureFormalTopology {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AuthoredProcedureFormalTopology")
            .field("site", &self.card.site.offset)
            .field("parameter_count", &self.card.parameters.len())
            .finish_non_exhaustive()
    }
}
impl PartialEq for AuthoredProcedureFormalTopology {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.card, &other.card)
    }
}
impl Eq for AuthoredProcedureFormalTopology {}
impl std::hash::Hash for AuthoredProcedureFormalTopology {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&Arc::as_ptr(&self.card), state);
    }
}

impl AuthoredProcedureFormalTopology {
    /// Complete original roster, independently of any current formal slots.
    #[must_use]
    pub fn parameters(&self) -> &[tcl_syntax::formal_params::FormalParameter] {
        &self.card.parameters
    }

    /// Descriptive source count after both formal grammars agreed at capture.
    #[must_use]
    pub fn argument_count_shape(&self) -> tcl_syntax::formal_params::FormalArgumentCountShape {
        tcl_syntax::formal_params::formal_argument_count_shape(
            self.card.parameters.iter().map(|parameter| {
                (
                    tcl_syntax::formal_params::is_variadic_formal_name(&parameter.name),
                    parameter.default.is_some(),
                )
            }),
            tcl_dialect::ParameterGrammar::Tcl,
        )
    }

    /// Conditional ordinals shared by both grammars, never an activation.
    #[must_use]
    pub fn bindings(
        &self,
        arguments: usize,
    ) -> Option<Vec<tcl_syntax::formal_params::FormalByteArgumentBinding>> {
        crate::signature_scan::formal_count::logical_formal_argument_bindings(
            &self.card.parameters_text,
            &self.card.parameters,
            arguments,
        )
    }
}

impl OriginalAuthoredProcedureBody {
    /// Retain all original header/body applicability and the exact source roster.
    /// Grammar disagreement stays unavailable; no engine grammar is selected.
    #[must_use]
    pub fn original_taint_formals(
        self: &Arc<Self>,
        module: &Module,
        procedure: &Procedure,
    ) -> Option<AuthoredProcedureFormalTopology> {
        self.matches_procedure(module, procedure).then_some(())?;
        let common = crate::signature_scan::formal_count::logical_formals_projection(
            &self.parameters_text,
            &self.parameters,
        );
        if common.origin() == tcl_model::procedure::SourceFormalCountOrigin::Unknown {
            return None;
        }
        Some(AuthoredProcedureFormalTopology {
            card: Arc::clone(self),
        })
    }
}
