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

//! Positioned Logical schemas retain the genuine conditional declaration entry.

use super::{
    AdviceNamingPolicy, OriginalSourceCommandTransitionAdvice, SourceCommandTransitionObligation,
};
use std::sync::Arc;
use tcl_lexer::NativeWord;
use tcl_registry::model::ContextRegistry;

impl crate::command_binding::SourceCommandBindings {
    pub(crate) fn original_logical_declaration_advice(
        &self,
        context: &ContextRegistry,
        original: &[NativeWord],
    ) -> Option<OriginalSourceCommandTransitionAdvice> {
        // naming.minifier.complete-logical-metadata
        // docs/design/analysis/name-resolution-proofs/minifier-complete-logical-metadata.md
        let input = self.original_logical_source_name_advice_input()?;
        if !std::ptr::eq(Arc::as_ptr(&input.context_registry()), context) {
            return None;
        }
        let (command, declaration) = self.original_logical_source_header_rows(input, original)?;
        let dialect = declaration.first()?.snapshot.state.baseline.dialect?;
        if declaration
            .iter()
            .any(|row| row.snapshot.state.baseline.dialect != Some(dialect))
        {
            return None;
        }
        let policy = AdviceNamingPolicy::Logical(input.clone());
        let mut written = super::original_words(original, &policy)?;
        let head = written.first()?.input.as_ref()?.clone();
        written.remove(0);
        let words = super::registry_words(&written);
        let resolution =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                context.commands().facts(),
                Some(context.context()),
                tcl_registry::InvocationWords::structured(
                    tcl_registry::InvocationWord::Literal(&command),
                    &words,
                )
                .with_dialect(dialect),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            );
        let schema = resolution.resolved()?;
        let (roles, complete) = schema.authored_source_argument_roles();
        let roles = complete
            .then(|| {
                roles
                    .into_iter()
                    .map(|(ordinal, role)| {
                        schema
                            .semantics
                            .argument_offset
                            .checked_add(usize::from(ordinal))
                            .map(|ordinal| (ordinal, role))
                    })
                    .collect::<Option<Vec<_>>>()
            })
            .flatten();
        let command = schema.canonical_command.to_owned();
        Some(OriginalSourceCommandTransitionAdvice {
            site: tcl_names::command::CommandAllocationSite {
                source: Arc::clone(self.root_origin.as_ref()?),
                offset: original.first()?.span().start(),
            },
            original: Arc::from(original),
            head,
            arguments: written,
            command,
            context: context.context().clone(),
            registry: context.commands().facts().snapshot().semantic_key(),
            config: input.lexer_config(),
            dialect,
            roles,
            lineage: Vec::new(),
            obligations: vec![
                SourceCommandTransitionObligation::UnavailableActualLookup,
                SourceCommandTransitionObligation::ExplicitLogicalSourceApplicability,
                SourceCommandTransitionObligation::ConditionalDeclarationApplicability,
            ],
            uncertain_operations: super::UncertainOperations::default(),
            logical_input: Some(input.clone()),
            declaration: Some(declaration),
            logical_scope: None,
            logical_body: None,
            c_source_body: None,
            c_source_namespace: None,
            c_source_path: None,
            procedure_body: None,
            member_catalogue_body: None,
            catalogue_body: None,
        })
    }
}
