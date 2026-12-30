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

//! Calls to an object after its inherited `destroy` removed the command (#3224).

use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use rustc_hash::{FxHashMap, FxHashSet};
use tcl_binding::signature_scan::types::{SignatureCommandInvocation, SignatureCommandLookup};
use tcl_core_types::DiagCode;

impl Analyser {
    /// Report the calls that name an object or a class this document created
    /// once and destroyed before them, both in statements that always run.
    pub(super) fn emit_retired_object_calls(&mut self, cu: &tcl_unit::api::CompilationUnit) {
        if self.result.all_classes.is_empty() || self.disabled_diagnostics.contains("W123") {
            return;
        }
        let retired = self.retired_objects(cu);
        if retired.is_empty() {
            return;
        }
        let reported: FxHashSet<u32> = self
            .result
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == DiagCode::W123)
            .map(|diagnostic| diagnostic.span.start())
            .collect();
        let found: Vec<Diagnostic> = self
            .result
            .command_invocations
            .iter()
            .filter(|call| {
                call.lookup == SignatureCommandLookup::InvocationHead
                    && !call.existence_probe
                    && !reported.contains(&call.range.start())
                    && self.calls_retired_object(call, &retired)
            })
            .map(|call| {
                let class = call
                    .resolution_candidates
                    .iter()
                    .any(|name| self.result.all_classes.contains_key(name));
                if class {
                    return Diagnostic::new(
                        DiagCode::W128,
                        call.range,
                        format!(
                            "Command '{}' has no binding at this call: the class was \
                             destroyed before it.",
                            call.name
                        ),
                        Severity::Warning,
                    );
                }
                Diagnostic::new(
                    DiagCode::W123,
                    call.range,
                    format!(
                        "Unresolved command '{}': the object was destroyed before this call",
                        call.name
                    ),
                    Severity::Hint,
                )
            })
            .collect();
        self.result.diagnostics.extend(found);
    }

    fn calls_retired_object(
        &self,
        call: &SignatureCommandInvocation,
        retired: &FxHashMap<String, u32>,
    ) -> bool {
        let off = call.range.start();
        let candidates = &call.resolution_candidates;
        !self.result.offset_is_inside_any_definition_body(off)
            && candidates
                .iter()
                .any(|name| retired.get(name).is_some_and(|gone| *gone < off))
            && candidates.iter().all(|name| {
                retired.get(name).is_some_and(|gone| *gone < off) || !self.names_a_command(name)
            })
    }

    fn names_a_command(&self, name: &str) -> bool {
        self.result.all_classes.contains_key(name)
            || self.command_name_disturbed(name)
            || self
                .extra_commands
                .contains(tcl_syntax::naming::without_leading_colons(name))
            || self.registry.as_deref().is_some_and(|registry| {
                registry
                    .get(tcl_syntax::naming::without_leading_colons(name))
                    .is_some()
            })
    }

    /// Each retired object's command name and where its `destroy` is.
    fn retired_objects(&self, cu: &tcl_unit::api::CompilationUnit) -> FxHashMap<String, u32> {
        let mut retired = FxHashMap::default();
        let Some(registry) = self.registry.as_deref() else {
            return retired;
        };
        // An override may keep the object alive.
        let overridden = self.result.all_classes.values().any(|class| {
            class
                .methods
                .keys()
                .any(|method| registry.is_destructive_object_method(method))
        });
        if overridden {
            return retired;
        }
        let always_run: FxHashSet<u32> = cu
            .ir_module
            .top_level
            .statements
            .iter()
            .map(|statement| statement.span().start())
            .collect();
        let mut created: FxHashMap<String, Option<u32>> = FxHashMap::default();
        let mut destroyed: Vec<(String, u32)> = Vec::new();
        let mut mentioned: FxHashSet<String> = FxHashSet::default();
        for call in &self.result.command_invocations {
            let off = call.range.start();
            let source = self.head_identities.invocation_at_source("", off);
            let Some((command, _)) = source.original_recorded_command() else {
                continue;
            };
            let words = &command.texts;
            let Some(resolved) = call.resolved_qualified_name.as_ref() else {
                continue;
            };
            let method = words.get(1).map_or("", String::as_str);
            let names_at = registry
                .uniform_manufacturer_names_instance_at(method)
                .filter(|at| {
                    let makes_class = words.get(at + 1).is_some_and(|name| {
                        self.result
                            .all_classes
                            .contains_key(&tcl_registry::rooted_command_descriptor_label(name))
                    });
                    makes_class || self.result.all_classes.contains_key(resolved)
                });
            let mut passed = words.iter().skip(1).collect::<Vec<_>>();
            if let Some(at) = names_at.filter(|at| *at < passed.len()) {
                let name = passed.remove(at);
                let name = tcl_registry::rooted_command_descriptor_label(name);
                let site = always_run.contains(&off).then_some(off);
                created
                    .entry(name)
                    .and_modify(|first| *first = None)
                    .or_insert(site);
            } else if registry.is_destructive_object_method(method) && always_run.contains(&off) {
                destroyed.push((resolved.clone(), off));
            }
            // Any other command given the name may make the object again
            // (`oo::object create o`) or configure it.
            mentioned.extend(
                passed
                    .into_iter()
                    .map(|word| tcl_registry::rooted_command_descriptor_label(word)),
            );
        }
        for (name, off) in destroyed {
            let made_before = created
                .get(&name)
                .copied()
                .flatten()
                .is_some_and(|made| made < off);
            if made_before && !mentioned.contains(&name) && !self.command_name_disturbed(&name) {
                retired.entry(name).or_insert(off);
            }
        }
        retired
    }
}
