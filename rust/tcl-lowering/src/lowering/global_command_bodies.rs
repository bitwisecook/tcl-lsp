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

//! `TclOO` method bodies lowered as procedures of the global namespace.
//!
//! The object that runs a method selects its namespace, so the source walk
//! binds none of the commands in the body. Where a consumer proves that no
//! object replaces one of them, the method runs as a procedure with its
//! parameters does, except that a variable the class declares is linked to
//! state outside the frame. This lowers that procedure.

use super::{Lowerer, SourceSegmentationPurpose};
use crate::lowering::declarations::declared_member_vars;
use std::collections::HashSet;
use tcl_binding::command_binding::ir::{
    CommandTokens, ProcedureId, ReceiverScripts, Script, for_each_statement,
};
use tcl_binding::command_binding::ir_facts::GlobalCommandBody;
use tcl_binding::ir_helpers::evaluated_command_substitutions;
use tcl_binding::var_scoping::self_linked_variable_indices;
use tcl_syntax::naming::is_bare_var_name;

/// How many bytes of filler all bodies of a module may add to their sources.
/// A body stands at the offset it has in the file, so a long file of many
/// methods would otherwise be copied once for each of them.
const MAX_PADDING: usize = 32 << 20;

/// A method body as it is written, and the object state linked to its frame
/// when it starts.
pub(super) struct ReceiverBody {
    pub(super) method: ProcedureId,
    pub(super) text: String,
    pub(super) offset: u32,
    pub(super) instance_vars: HashSet<String>,
}

impl Lowerer<'_> {
    /// Keep the procedure form of every method whose object selects its
    /// namespace in `MethodFacts::global_command_body`. Nothing is lowered where
    /// the module's own evidence already bars the proof that admits it.
    pub(super) fn retain_global_command_bodies(&mut self) {
        let methods = std::mem::take(&mut self.receiver_bodies);
        let evidence = self.module.oo_evidence;
        if evidence.dynamic_target
            || evidence.unretained_executable_roots
            || evidence.receiver_scripts == ReceiverScripts::Named
        {
            return;
        }
        if methods.is_empty() {
            return;
        }
        let Some(unattributed) = self.unattributed_object_state() else {
            return;
        };
        let mut padding = MAX_PADDING;
        for mut body in methods {
            body.instance_vars.extend(unattributed.iter().cloned());
            let Some(method) = self.module.methods.get(&body.method) else {
                continue;
            };
            if let Some(class_vars) = self.class_instance_vars.get(&method.class_name) {
                body.instance_vars.extend(class_vars.iter().cloned());
            }
            if self.links_object_state(&method.body) {
                continue;
            }
            let Some(lowered) = self.lower_as_procedure(&method.params, &body, &mut padding) else {
                continue;
            };
            if let Some(method) = self.module.methods.get_mut(&body.method) {
                method.facts.global_command_body = Some(std::sync::Arc::new(lowered));
            }
        }
    }

    /// Whether a method body calls `my variable`. The procedure form has no
    /// object, so it cannot say where such a call links a variable.
    fn links_object_state(&self, body: &Script) -> bool {
        let links = |head: &str, args: &[String]| {
            !self_linked_variable_indices(self.registry, head, args).is_empty()
        };
        let mut found = false;
        for_each_statement(body, &mut |statement| {
            found |= statement
                .tokens()
                .and_then(|tokens| tokens.argv_texts.split_first())
                .is_some_and(|(head, args)| links(head, args));
            let substituted = evaluated_command_substitutions(statement, self.registry);
            found |= substituted.all_commands().any(|words| {
                let texts: Vec<String> = words.iter().map(|word| word.text.clone()).collect();
                texts
                    .split_first()
                    .is_some_and(|(head, args)| links(head, args))
            });
        });
        found
    }

    /// The variables that some definition outside a walked class body may link
    /// into a method's frame: `oo::define C variable x`, or a class body that a
    /// condition runs. The class is not told apart. `None` where a definition
    /// computes one of its words.
    fn unattributed_object_state(&self) -> Option<HashSet<String>> {
        let mut names = HashSet::new();
        let mut pending: Vec<&Script> = self
            .module
            .executable_script_roots()
            .into_iter()
            .map(|(script, _)| script)
            .collect();
        while let Some(script) = pending.pop() {
            for statement in &script.statements {
                pending.extend(tcl_binding::ir_helpers::nested_bodies(statement));
                if let Some(tokens) = statement.tokens() {
                    self.collect_unwalked_definition(tokens, &mut names)?;
                }
            }
        }
        Some(names)
    }

    fn collect_unwalked_definition(
        &self,
        tokens: &CommandTokens,
        names: &mut HashSet<String>,
    ) -> Option<()> {
        let (Some(head), Some(span)) = (tokens.argv_texts.first(), tokens.argv.first()) else {
            return Some(());
        };
        let Some(grammar) = self
            .registry
            .get(head)
            .and_then(|spec| spec.definition_body)
            .filter(|grammar| grammar.profile.manufactures_runtime_commands())
        else {
            return Some(());
        };
        if self.walked_definers.contains(&span.start()) {
            return Some(());
        }
        let surface = self
            .invocation_metadata_context()
            .map(|context| context.context().authoring_query());
        for (index, text) in tokens.argv_texts.iter().enumerate().skip(1) {
            if tokens.arg_is_braced_literal(index - 1) {
                let base = tokens.argv.get(index)?.start() + 1;
                let segments =
                    self.segment_source(text, base, SourceSegmentationPurpose::NestedScript)?;
                names.extend(declared_member_vars(
                    grammar,
                    &segments,
                    surface,
                    self.config,
                ));
            } else if text.contains(['$', '[', '\\']) {
                return None;
            } else {
                names.insert(text.clone());
            }
        }
        Some(())
    }

    fn lower_as_procedure(
        &self,
        params: &[String],
        method: &ReceiverBody,
        padding: &mut usize,
    ) -> Option<GlobalCommandBody> {
        let mut linked: Vec<&str> = method
            .instance_vars
            .iter()
            .filter(|name| !params.contains(name))
            .map(String::as_str)
            .collect();
        linked.sort_unstable();
        if !params
            .iter()
            .map(String::as_str)
            .chain(linked.iter().copied())
            .all(is_bare_var_name)
        {
            return None;
        }
        let link = if linked.is_empty() {
            String::new()
        } else {
            format!("global {};", linked.join(" "))
        };
        let head = format!("proc m {{{}}} {{{link}", params.join(" "));
        let start = method.offset as usize;
        *padding = padding.checked_sub(start)?;
        let lowerer = match &self.metadata_input {
            Some(input) => {
                Lowerer::for_standalone_source_with_input(super::StandaloneSourceInput {
                    registry: self.registry,
                    input,
                })
            }
            None => Lowerer::for_standalone_source(self.registry, self.config, self.dialect),
        };
        let module = super::lower_to_ir_with(
            lowerer,
            &format!(
                "{}{head}{}}}",
                " ".repeat(start.checked_sub(head.len())?),
                method.text
            ),
        );
        if module.procedures.len() != 1 {
            return None;
        }
        let mut script = module.procedures.values().next()?.body.clone();
        if !linked.is_empty() {
            script.statements.remove(0);
        }
        Some(GlobalCommandBody {
            script,
            module: Box::new(module),
            start: method.offset,
            instance_vars: method.instance_vars.clone(),
        })
    }
}
