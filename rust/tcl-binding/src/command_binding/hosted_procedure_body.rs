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

//! Hosted declaration bodies retain source scope without publication or entry.

use super::{SourceCommandBindings, SourceRuleDeclarationCandidate};
use crate::command_binding::ir_facts::ModuleBinding;
use crate::signature_scan::vendor_name::VendorSourceNameInput;
use std::sync::Arc;
use tcl_lexer::{NativeWord, SourceImage, Span};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_names::command::CommandAllocationSite;
use tcl_names::namespace::SourceNamespaceKey;
use tcl_names::origin::ExecutedScriptSource;
use tcl_syntax::naming::{VendorSourceFormalExtent, VendorSourceNamePurpose};

/// An actual rule-loader declaration's conditional body and authored scope.
/// Unknown handlers remain retained; this cannot issue a Native namespace,
/// parameter binder, installed procedure, body entry or rewrite permission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalHostedProcedureBody {
    site: CommandAllocationSite,
    input: ResolvedAnalysisInput,
    words: Arc<[NativeWord]>,
    declaration: tcl_registry::events::IrulesTopLevelDeclaration,
    alternatives: Vec<SourceRuleDeclarationCandidate>,
    source: ExecutedScriptSource,
    namespace: SourceNamespaceKey,
    name: VendorSourceNameInput,
    parameters: Vec<VendorSourceFormalExtent>,
    parameter_word: NativeWord,
    span: Span,
    lowered_body: Option<Arc<crate::command_binding::ir::Script>>,
    retained_entry: Option<super::SourceAnalysisEntry>,
}
impl OriginalHostedProcedureBody {
    #[must_use]
    pub fn site(&self) -> &CommandAllocationSite {
        &self.site
    }
    #[must_use]
    pub fn source(&self) -> &ExecutedScriptSource {
        &self.source
    }
    #[must_use]
    pub fn namespace(&self) -> &SourceNamespaceKey {
        &self.namespace
    }
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        std::str::from_utf8(
            self.name
                .literal_units(VendorSourceNamePurpose::ProcedureName)?,
        )
        .ok()
    }
    #[must_use]
    pub fn parameters_text(&self) -> Option<&str> {
        std::str::from_utf8(tcl_syntax::naming::vendor_source_literal_units(
            self.name.policy(),
            &self.parameter_word,
            VendorSourceNamePurpose::FormalList,
        )?)
        .ok()
    }
    #[must_use]
    pub fn parameter_names(&self) -> Option<Vec<String>> {
        let units = self.parameters_text()?;
        self.parameters
            .iter()
            .map(|formal| Some(units.get(formal.name.clone())?.to_owned()))
            .collect()
    }
    #[must_use]
    pub fn span(&self) -> Span {
        self.span
    }
    #[must_use]
    pub fn retain_lowered_body(
        mut self,
        body: &crate::command_binding::ir::Script,
        entry: &super::SourceAnalysisEntry,
    ) -> Self {
        self.lowered_body = Some(Arc::new(body.clone()));
        self.retained_entry = Some(entry.clone());
        self
    }
    #[must_use]
    pub fn matches_declaration(
        &self,
        declaration: &crate::signature_scan::vendor_name::VendorSourceDeclarationMetadata<
            crate::declarations::ProcDef,
        >,
    ) -> bool {
        let occurrence = declaration.original_occurrence();
        declaration.purpose() == VendorSourceNamePurpose::ProcedureName
            && declaration.name_input() == &self.name
            && occurrence.site() == &self.site
            && occurrence.original_words() == self.words.as_ref()
            && self.is_body_at(declaration.metadata().body_span)
    }

    /// Whether `declared` spans this body, with or without its opening brace.
    fn is_body_at(&self, declared: tcl_lexer::Span) -> bool {
        let Ok(body) = self.source.try_text() else {
            return false;
        };
        let written = self.site.source.source_image().try_text().ok();
        let declared = written.and_then(|source| {
            let text = source.get(declared.as_range())?;
            Some((declared.start(), text))
        });
        declared.is_some_and(|(start, text)| {
            (start == self.source.base() && text == body)
                || (start + 1 == self.source.base() && text.strip_prefix('{') == Some(body))
        })
    }

    #[must_use]
    pub fn matches_procedure(
        &self,
        module: &crate::command_binding::ir::Module,
        procedure: &crate::command_binding::ir::Procedure,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        let Some(input) = module.source_metadata_input.as_ref() else {
            return false;
        };
        self.retained_entry.as_ref() == Some(&module.facts.source_entry)
            && module.source_entry().native_entry.is_none()
            && module.lexer_config == input.lexer_config()
            && module.registry_snapshot.as_ref().is_some_and(|snapshot| {
                snapshot.semantic_key() == registry.snapshot().semantic_key()
            })
            && self.owns_procedure(procedure, &module.source, input, registry)
    }
    pub(crate) fn owns_procedure(
        &self,
        procedure: &crate::command_binding::ir::Procedure,
        image: &SourceImage,
        input: &ResolvedAnalysisInput,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        self.matches_source(image, input, registry)
            && procedure.body_kind
                == crate::command_binding::ir::ProcedureBodyKind::OriginalDeclaration
            && procedure.publication.is_none()
            && procedure.declaration_site.as_ref() == Some(&self.site)
            && procedure.span == self.span
            && procedure.body_offset == self.source.base()
            && procedure.body.namespace_context.as_deref() == Some(&self.namespace)
            && self.parameter_names().as_ref() == Some(&procedure.params)
            && self.parameters_text() == Some(procedure.params_raw.as_str())
            && self.source.try_text().ok() == procedure.body_source.as_deref()
            && self.lowered_body.as_deref() == Some(&procedure.body)
    }
    #[must_use]
    pub fn matches_source(
        &self,
        image: &SourceImage,
        input: &ResolvedAnalysisInput,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        &self.input == input
            && input.has_hosted_source_name_context()
            && input
                .borrowed_context_registry()
                .commands()
                .facts()
                .snapshot()
                .semantic_key()
                == registry.snapshot().semantic_key()
            && self.site.source.source_image() == image
            && self
                .words
                .iter()
                .all(|word| word.image() == image && word.config() == input.lexer_config())
    }
}
fn hosted_declaration_row_matches(
    row: &super::declaration_layout::DeclarationLayoutObservation,
    input: &ResolvedAnalysisInput,
) -> bool {
    !(row.config != input.lexer_config()
        || row.snapshot.realm != tcl_dialect::model::InvocationRealm::RuleLoader
        || row.snapshot.state.baseline.vendor_source_input.as_ref() != Some(input)
        || row.snapshot.state.baseline.native_entry.is_some()
        || !matches!(
            row.entry.as_ref(),
            super::declaration_layout::OriginalDiagnosticFrameEntry::RootScript {
                frame: tcl_names::variable::VariableExecutionFrame::Global,
                ..
            }
        )
        || !row.namespace.is_root())
}

fn matching_hosted_body_source(
    alternatives: &[SourceRuleDeclarationCandidate],
    declaration: &tcl_registry::events::IrulesTopLevelDeclaration,
    command: &str,
    site: &CommandAllocationSite,
    image: &SourceImage,
    content: Span,
    registry: tcl_registry::facts::FactView<'_>,
) -> Option<ExecutedScriptSource> {
    let mut source = None;
    for alternative in alternatives {
        if &alternative.declaration != declaration
            || !alternative.target.registry_backed
            || !alternative.target.prepended.is_empty()
            || registry
                .get(&alternative.target.command)
                .map(|spec| spec.descriptor_key().label())
                != Some(command)
        {
            continue;
        }
        let body = alternative.body.as_ref()?;
        if body.origin != site.source
            || body.base() != content.start()
            || body.text.bytes() != image.bytes().get(content.as_range())?
        {
            return None;
        }
        if source.as_ref().is_some_and(|previous| previous != body) {
            return None;
        }
        source = Some(body.clone());
    }
    source
}

impl SourceCommandBindings {
    /// Exact hosted declaration alternatives retain their original scope and
    /// words. A source declaration does not establish a successful installation.
    pub fn original_hosted_procedure_body_cards(
        &self,
        input: &ResolvedAnalysisInput,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Vec<Arc<OriginalHostedProcedureBody>> {
        if !input.has_hosted_source_name_context()
            || !input.unit_profile().is_irules()
            || input
                .borrowed_context_registry()
                .commands()
                .facts()
                .snapshot()
                .semantic_key()
                != registry.snapshot().semantic_key()
            || self.final_state.baseline.vendor_source_input.as_ref() != Some(input)
            || self.final_state.baseline.native_entry.is_some()
        {
            return Vec::new();
        }
        self.rule_declarations
            .iter()
            .filter_map(|(site, alternatives)| {
                self.original_hosted_procedure_body_card(site, alternatives, input, registry)
                    .map(Arc::new)
            })
            .collect()
    }

    fn original_hosted_procedure_body_card(
        &self,
        site: &CommandAllocationSite,
        alternatives: &[SourceRuleDeclarationCandidate],
        input: &ResolvedAnalysisInput,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<OriginalHostedProcedureBody> {
        if self.root_origin.as_ref()? != &site.source {
            return None;
        }
        let image = site.source.source_image();
        let text = image.try_text().ok()?;
        let rows = super::declaration_layout::original_declaration_layouts(
            self.declaration_layouts.get(site)?,
        )?;
        let mut agreed = None;
        for row in rows {
            if !hosted_declaration_row_matches(row, input) {
                return None;
            }
            let mut tokens = super::declaration_preview::declaration_tokens(site, row)?;
            self.stamp_original_tokens(&mut tokens);
            let original = crate::registry_invocation::original_native_compiler_words(
                image,
                tokens.words(),
                site.offset,
                row.config,
            )?;
            let hosted = tcl_dialect::model::bigip_execution_context::BigIpExecutionContext::for_environment(&input.borrowed_context_registry().context().environment.id)?;
            let policy = input
                .vendor_source_policy()
                .or_else(|| tcl_syntax::naming::VendorSourceNamePolicy::authored(hosted))?;
            let head = VendorSourceNameInput::from_original_word(original.first()?, policy);
            let metadata =
                crate::registry_invocation::original_conditional_vendor_registry_metadata(
                    input.borrowed_context_registry(),
                    &tokens,
                    &head,
                    &original,
                )?;
            let (end, declaration) = hosted_declaration_shape(
                registry,
                text,
                site,
                row.config,
                &original,
                metadata.shape().command(),
            )?;
            let tcl_registry::events::IrulesTopLevelDeclaration::Procedure {
                name_index,
                body_index,
            } = &declaration
            else {
                return None;
            };
            let name = VendorSourceNameInput::from_original_word(
                original.get(name_index.checked_add(1)?)?,
                policy,
            );
            name.root_procedure_coordinate()?;
            let parameter_index = hosted_parameter_index(&metadata)?;
            let parameter_word = original.get(parameter_index.checked_add(1)?)?.clone();
            let parameters =
                tcl_syntax::naming::vendor_source_formal_extents(policy, &parameter_word)?;
            let body_word = original.get(body_index.checked_add(1)?)?;
            let content = body_word.content_span().ok()?;
            let source = matching_hosted_body_source(
                alternatives,
                &declaration,
                metadata.shape().command(),
                site,
                image,
                content,
                registry,
            )?;
            let card = OriginalHostedProcedureBody {
                site: site.clone(),
                input: input.clone(),
                words: Arc::from(original),
                declaration,
                alternatives: alternatives.to_vec(),
                source,
                namespace: row.namespace.clone(),
                name,
                parameters,
                parameter_word,
                span: Span::new(site.offset, end),
                lowered_body: None,
                retained_entry: None,
            };
            if agreed.as_ref().is_some_and(|previous| previous != &card) {
                return None;
            }
            agreed = Some(card);
        }
        agreed
    }
}

fn hosted_parameter_index(
    metadata: &crate::registry_invocation::OriginalConditionalVendorRegistryMetadata,
) -> Option<usize> {
    if !metadata.shape().roles_complete() || metadata.shape().argument_offset() != 0 {
        return None;
    }
    let mut parameter_roles = metadata
        .shape()
        .roles()
        .iter()
        .filter(|(_, role)| *role == tcl_registry::ArgRole::ParamList)
        .map(|(index, _)| usize::from(*index));
    let parameter_index = parameter_roles.next()?;
    if parameter_roles.next().is_some() {
        return None;
    }
    Some(parameter_index)
}

fn hosted_declaration_shape(
    registry: tcl_registry::facts::FactView<'_>,
    text: &str,
    site: &CommandAllocationSite,
    config: tcl_lexer::LexerConfig,
    original: &[tcl_lexer::NativeWord],
    command: &str,
) -> Option<(u32, tcl_registry::events::IrulesTopLevelDeclaration)> {
    let end = original.last()?.span().end();
    let segments = tcl_source::segment::segment_commands_with_offset_and_config(
        text.get(site.offset as usize..end as usize)?,
        site.offset,
        config.nested(),
    );
    let [segment] = segments.as_slice() else {
        return None;
    };
    let values = segment
        .args()
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let closed = tcl_registry::events::closed_braced_argument_words(
        text,
        segment.arg_tokens(),
        segment.arg_single_token(),
    )?;
    let arguments = tcl_registry::events::IrulesDeclarationArguments::new(
        &values,
        segment.arg_tokens(),
        segment.arg_single_token(),
        &closed,
    )?;
    let declaration = registry.irules_top_level_declaration_shape(command, arguments)?;
    Some((end, declaration))
}
