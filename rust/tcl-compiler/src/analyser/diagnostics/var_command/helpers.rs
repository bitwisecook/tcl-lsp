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

//! W308 on a method that a helper command names for later, or for the class:
//! `callback m`, `mymethod m`, `link m` and `myclass m`.
//!
//! The first three prepare a call of `my m` on the current object, so the
//! method word is judged as `my m`'s is. `myclass m` calls the class of the
//! object, which can be any class that inherits the method body: it is
//! reported only when every such class in the document lacks the method
//! (tclsh 9.0.4: `unknown method "m"`).

use tcl_lexer::{Span, Token};
use tcl_registry::Traits;
use tcl_registry::definer::MethodReach;

use crate::analyser::class_hierarchy::{ClassHierarchy, MethodBucket};
use crate::analyser::scope::inner_of;
use crate::analyser::state::{Analyser, ReceiverKind};
use crate::analyser::types::Diagnostic;
use crate::signature_scan::types::SignatureCommandInvocation;

impl Analyser {
    /// W308 for the helper calls of every method body.
    pub(in crate::analyser::diagnostics) fn emit_helper_dispatch_diagnostics(
        &mut self,
        hierarchy: Option<&ClassHierarchy>,
    ) {
        let Some(hierarchy) = hierarchy.filter(|_| {
            !self.disabled_diagnostics.contains("W308") && !self.result.all_classes.is_empty()
        }) else {
            return;
        };
        let mut found: Vec<Diagnostic> = self
            .result
            .command_invocations
            .iter()
            .filter(|call| !call.resolved_user_definition)
            .flat_map(|call| self.helper_dispatch_diagnostics(call, hierarchy))
            .collect();
        if !found.is_empty() && self.definitions_may_change_unseen() {
            found.clear();
        }
        self.result.diagnostics.extend(found);
    }

    fn helper_dispatch_diagnostics(
        &self,
        call: &SignatureCommandInvocation,
        hierarchy: &ClassHierarchy,
    ) -> Vec<Diagnostic> {
        let Some(registry) = self.registry.as_deref() else {
            return Vec::new();
        };
        let traits = registry.get(&call.name).map(|spec| spec.traits);
        let has = |wanted| traits.is_some_and(|traits| traits.intersects(wanted));
        let links = has(Traits::TCLOO_BINDS_METHOD_ALIAS);
        let prepares = links || has(Traits::BUILDS_SELF_METHOD_PREFIX);
        if !(prepares || registry.dispatches_on_class_of_object(&call.name))
            || self.command_name_disturbed(&call.name)
        {
            return Vec::new();
        }
        let words = if links {
            self.linked_method_words(call)
        } else {
            call.subcommand_word.into_iter().collect()
        };
        let is_used = self
            .enclosing_class_at_offset(call.range.start())
            .is_some_and(|class| self.has_an_object_here(&class.qualified_name, hierarchy));
        if !is_used {
            return Vec::new();
        }
        let judge = |word: Span| {
            let method = self
                .source
                .get(word.start() as usize..word.end() as usize)
                .filter(|method| !method.contains(char::is_whitespace))?;
            if prepares {
                let reach = MethodReach::SelfDispatch;
                self.w308_for_enclosing_receiver(
                    method,
                    Some(word),
                    call.range,
                    reach,
                    Some(hierarchy),
                )
            } else {
                self.w308_for_own_class(method, word, call, hierarchy)
            }
        };
        words.into_iter().filter_map(judge).collect()
    }

    /// The method names in `link m {alias m2} …`.
    fn linked_method_words(&self, call: &SignatureCommandInvocation) -> Vec<Span> {
        let Some(command) = self
            .command_written_at(call.range.start())
            .filter(|command| {
                let expands = command.expand_word.as_ref();
                !command.is_partial && !expands.is_some_and(|flags| flags.contains(&true))
            })
        else {
            return Vec::new();
        };
        let method_of = |token: &Token| {
            let (text, start) = inner_of(&self.source, *token)?;
            if crate::naming::is_dynamic_word(text) {
                return None;
            }
            let name_at = match text.split_whitespace().count() {
                1 => text.find(|c: char| !c.is_whitespace())?,
                2 => text.trim_end().rfind(char::is_whitespace)? + 1,
                _ => return None,
            };
            let name = text[name_at..].trim_end();
            let plain = name.chars().all(|c| !matches!(c, '{' | '}' | '"' | '\\'));
            let start = start + u32::try_from(name_at).ok()?;
            plain.then(|| Span::new(start, start + u32::try_from(name.len()).unwrap_or(0)))
        };
        command.argv.iter().skip(1).filter_map(method_of).collect()
    }

    fn w308_for_own_class(
        &self,
        method: &str,
        word: Span,
        call: &SignatureCommandInvocation,
        hierarchy: &ClassHierarchy,
    ) -> Option<Diagnostic> {
        let offset = call.range.start();
        if self.site_in_child_interp(offset) {
            return None;
        }
        let class = self.enclosing_class_at_offset(offset)?;
        let class_q = class.qualified_name.as_str();
        let in_instance_body = class
            .methods
            .values()
            .chain(&class.constructors)
            .any(|body| body.body_span.start() <= offset && offset < body.body_span.end());
        let is_extended_elsewhere = self
            .workspace_subclass_methods
            .as_ref()
            .is_some_and(|methods| methods.contains_key(class_q));
        if !in_instance_body || is_extended_elsewhere {
            return None;
        }
        let may_answer = |heir: &str| {
            let Some(heir) = self.result.all_classes.get(heir) else {
                return true;
            };
            let heir_q = heir.qualified_name.as_str();
            self.class_object_method_set_open(heir_q, heir, method, hierarchy)
                || hierarchy
                    .dispatch_provider(heir_q, method, false, MethodBucket::Class)
                    .is_some()
                || self.class_object_has_method(heir, method, hierarchy)
                || heir.class_forwards.iter().any(|name| name == method)
                || self.class_definer_grammar(heir_q).is_none_or(|grammar| {
                    grammar.dynamic_method_dispatch
                        || grammar
                            .builtin_object_method(method, MethodReach::SelfDispatch)
                            .is_some()
                })
        };
        let heirs = hierarchy
            .mro_map
            .iter()
            .filter(|(_, line)| line.iter().any(|name| name == class_q))
            .map(|(heir, _)| heir.as_str());
        if may_answer(class_q) || heirs.into_iter().any(may_answer) {
            return None;
        }
        let site = super::W308DiagnosticSite {
            reach: MethodReach::SelfDispatch,
            receiver: ReceiverKind::ClassObject,
            method_span: Some(word),
            cmd_span: call.range,
        };
        let candidates = self.class_object_candidates(class, hierarchy);
        Some(Self::w308_with_candidates(
            method,
            class_q,
            &candidates,
            site,
        ))
    }
}
