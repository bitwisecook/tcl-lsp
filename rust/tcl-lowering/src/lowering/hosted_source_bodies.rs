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

//! Conditional hosted bodies keep their genuine declaration scope and issuer.

use super::{IrulesExecutionContext, Lowerer, Procedure};

impl Lowerer<'_> {
    pub(super) fn retain_hosted_procedure_body_units(&mut self) {
        let Some(input) = self.module.source_metadata_input.as_ref() else {
            return;
        };
        let cards = self
            .module_source_bindings
            .as_ref()
            .map_or_else(Vec::new, |bindings| {
                bindings.original_hosted_procedure_body_cards(input, self.registry)
            });
        if cards.is_empty() {
            return;
        }
        let retained = self.module_source_bindings.take();
        let enclosing = self.exchange_boxed_source_bindings(retained);
        let previous = std::mem::replace(&mut self.suppress_proc_register, true);
        for card in cards {
            let retained = self
                .module
                .facts
                .original_hosted_declaration_body_units
                .values()
                .any(|previous| previous.as_ref() == card.as_ref());
            if !retained {
                self.retain_hosted_procedure_body(&card);
            }
        }
        self.suppress_proc_register = previous;
        self.module_source_bindings = self.exchange_boxed_source_bindings(enclosing);
    }

    fn retain_hosted_procedure_body(
        &mut self,
        card: &std::sync::Arc<tcl_binding::command_binding::OriginalHostedProcedureBody>,
    ) {
        let Some(input) = self.module.source_metadata_input.as_ref() else {
            return;
        };
        let image = card.site().source.source_image();
        if !card.matches_source(image, input, self.registry)
            || image.bytes() != self.source.as_bytes()
        {
            return;
        }
        let (Some(namespace), Some(name), Some(parameters), Some(parameters_text), Ok(text)) = (
            card.namespace().advisory_key(),
            card.name().map(str::to_owned),
            card.parameter_names(),
            card.parameters_text().map(str::to_owned),
            card.source().try_text(),
        ) else {
            return;
        };
        let text = text.to_owned();
        let previous = std::mem::replace(
            &mut self.readonly_hosted_body,
            crate::lowering::SourceBodyMode::ReadOnly,
        );
        let mut body = self
            .in_procedure_frame(Some(IrulesExecutionContext::ProcedureBody), |lowerer| {
                lowerer.lower_body(&text, card.source().base(), &namespace)
            });
        self.readonly_hosted_body = previous;
        body.namespace_context = Some(Box::new(card.namespace().clone()));
        let card = std::sync::Arc::new(
            card.as_ref()
                .clone()
                .retain_lowered_body(&body, &self.module.facts.source_entry),
        );
        let label = format!("::original-hosted-body#{}", self.body_unit_count);
        self.body_unit_count += 1;
        let id = self.module.retain_body_unit(Procedure {
            name,
            qualified_name: label,
            publication: None,
            declaration_site: Some(card.site().clone()),
            body_kind: tcl_binding::command_binding::ir::ProcedureBodyKind::OriginalDeclaration,
            params: parameters,
            span: card.span(),
            body,
            params_raw: parameters_text,
            body_source: Some(text),
            body_offset: card.source().base(),
            namespace_scoped: false,
            base_priority: 500,
        });
        self.module
            .facts
            .original_hosted_declaration_body_units
            .insert(id, card);
    }
}
