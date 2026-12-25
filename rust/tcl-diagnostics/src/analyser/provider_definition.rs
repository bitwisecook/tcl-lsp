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

//! Conditional provider class inventory without installation or receiver entry.

use super::{
    Analyser,
    original_definer::ClassDefinerCall,
    scope::{scope_at, scope_at_mut},
};
use tcl_binding::declarations::ClassDef;
use tcl_binding::signature_scan::original_name::SourceOriginalNameOccurrence;
use tcl_lexer::Token;
use tcl_model::class_def::MetaclassProvenance;
use tcl_registry::{ArgRole, definer::DefinitionBodyGrammar};

struct InventoryDefinition {
    class: ClassDef,
    name: SourceOriginalNameOccurrence,
    grammar: &'static DefinitionBodyGrammar,
    body: usize,
    disabled: bool,
}

impl Analyser {
    fn source_inventory_definition(
        &self,
        call: &ClassDefinerCall<'_>,
    ) -> Option<InventoryDefinition> {
        let command = call.cmd_tok?;
        if self.load_creation_proved_unreached(call.cmd_name, command.span.start()) {
            return None;
        }
        let tokens = self.retained_invocation_tokens(command.span.start(), call.arg_tokens)?;
        let head = self.original_static_source_name_at_span(command.span)?;
        let generation = self.analysis_context();
        let namespace = scope_at(&self.result.global_scope, call.scope_path)
            .and_then(|scope| scope.naming_scope.as_ref());
        let metadata = tcl_binding::registry_invocation::original_conditional_registry_metadata(
            &generation,
            &tokens,
            head,
            namespace,
        )?;
        if !metadata.roles_complete()
            || metadata
                .original_words()
                .iter()
                .any(|word| word.group().expand)
        {
            return None;
        }
        let descriptor = generation
            .context()
            .resolve_spec(generation.commands().facts(), metadata.command())?;
        // Where the walk reached this site, the head must not be a document
        // definition (an alias, or an earlier `proc` or `rename` of the
        // definer): each replaces the registry definer. Unreached bodies
        // keep the inventory.
        if let Some(realm) = self.result.retained_command_realm() {
            let at = command.span.start();
            let written = self.source.get(command.span.as_range())?;
            let binding = realm
                .invocation_at_source("", at)
                .lookup_command_word(written);
            let canonical = tcl_syntax::naming::normalise_qualified_name(metadata.command());
            let redeclared = || {
                let ours =
                    |name: &str| tcl_syntax::naming::normalise_qualified_name(name) == canonical;
                self.result
                    .proc_declaration_sites
                    .iter()
                    .any(|(name, span)| span.start() < at && ours(name))
                    || self
                        .deleted_commands
                        .iter()
                        .any(|(name, offset)| *offset < at && ours(name))
            };
            if binding.targets.iter().any(|target| !target.registry_backed)
                || (binding.unknown && realm.source_bindings_ref().reached_site(at) && redeclared())
            {
                return None;
            }
        }
        let grammar = descriptor.definition_body?;
        if !grammar.profile.conditional_source_inventory() {
            return None;
        }
        let ordinal = |wanted| {
            let mut selected = metadata.roles().iter().filter_map(|(index, role)| {
                (*role == wanted).then_some(metadata.argument_offset() + usize::from(*index))
            });
            let index = selected.next()?;
            selected.next().is_none().then_some(index)
        };
        let name_at = ordinal(ArgRole::Name)?;
        let body = ordinal(ArgRole::Body)?;
        let name_token = call.arg_tokens.get(name_at)?;
        let body_token = call.arg_tokens.get(body)?;
        let name = self.original_provider_class_name(name_token.span)?;
        (name.name_input().original_word() == metadata.original_words().get(name_at + 1)?)
            .then_some(())?;
        let source_name =
            tcl_binding::signature_scan::scope::SignatureSourceCommand::provider_advice_from_key(
                &self.declaration_namespace_scope(call.scope_path)?,
                name.name_input(),
            )?;
        let class = ClassDef {
            name: source_name.simple_name()?,
            qualified_name: source_name.reported_full_name()?,
            source_name: Some(source_name),
            name_span: name_token.span,
            body_span: body_token.span,
            metaclass: descriptor.name.to_owned(),
            metaclass_provenance: MetaclassProvenance::Observed,
            inheritance_unknown: true,
            member_set_incomplete: true,
            ..ClassDef::default()
        };
        Some(InventoryDefinition {
            class,
            name,
            grammar,
            body,
            disabled: !generation.context().spec_available(descriptor),
        })
    }

    pub(super) fn handle_source_inventory_definition(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
        cmd_tok: Token,
    ) -> bool {
        self.handle_source_inventory_definer(ClassDefinerCall {
            cmd_name,
            args,
            arg_tokens,
            scope_path,
            cmd_tok: Some(cmd_tok),
            original: None,
        })
    }

    pub(super) fn handle_source_inventory_definer(&mut self, call: ClassDefinerCall<'_>) -> bool {
        let Some(InventoryDefinition {
            mut class,
            name,
            grammar,
            body,
            disabled,
        }) = self.source_inventory_definition(&call)
        else {
            return false;
        };
        class.doc = std::mem::take(&mut self.last_comment);
        let original_body = call.cmd_tok.and_then(|head| {
            self.original_class_definition_body_at(
                head.span.start(),
                call.arg_tokens[body],
                grammar,
            )
        });
        let enclosing = std::mem::replace(&mut self.original_class_definition_body, original_body);
        self.parse_oo_definition_body(
            &call.args[body],
            call.arg_tokens[body],
            &mut class,
            call.scope_path,
            Some((grammar, tcl_registry::definer::TclOoDefinitionSide::Class)),
            disabled,
        );
        self.original_class_definition_body = enclosing;
        let qualified = class.qualified_name.clone();
        self.result
            .class_body_spans
            .push((qualified.clone(), class.body_span));
        self.retain_original_provider_class(Some(&name), &class);
        self.result
            .retain_class_declaration(qualified, class.clone());
        if let Some(scope) = scope_at_mut(&mut self.result.global_scope, call.scope_path) {
            scope.classes.insert(class.name.clone(), class);
        }
        true
    }
}
