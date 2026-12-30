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

//! The object types constructors and factory procedures return.

use super::FactoryObjectAdvice;
use crate::analyser::state::Analyser;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::HashSet;
use tcl_binding::command_binding::ir_facts::MethodInventoryBinding;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_core_types::BodyFrameId;

impl Analyser {
    /// Nominal object results are assistance. Actual lookup identity and
    /// catalogue applicability come from the shared point owner.
    fn nominal_object_result(
        &self,
        word: &tcl_source::words::WordExpr,
        parent: Option<&tcl_binding::command_binding::ir::CommandTokens>,
        registry: tcl_registry::facts::FactView<'_>,
        module: &tcl_binding::command_binding::ir::Module,
    ) -> (bool, Option<BodyFrameId>) {
        let Some(commands) = tcl_analysis::value_shapes::command_substitution_tokens(
            word,
            parent,
            self.lexer_config(),
        ) else {
            return (false, None);
        };
        let Some(tokens) = commands.last() else {
            return (false, None);
        };
        self.nominal_tokens_object_result(tokens, registry, module)
    }

    pub(super) fn nominal_tokens_object_result(
        &self,
        tokens: &tcl_binding::command_binding::ir::CommandTokens,
        registry: tcl_registry::facts::FactView<'_>,
        module: &tcl_binding::command_binding::ir::Module,
    ) -> (bool, Option<BodyFrameId>) {
        use tcl_binding::registry_invocation::registry_invocation_assistance_in_context;
        let context = self.analysis_context();
        let object_metadata = registry_invocation_assistance_in_context(&context, tokens).is_some_and(|assistance| {
                assistance
                    .candidates
                    .iter()
                    .any(|shape| shape.nominal_return_type == Some(tcl_registry::TclType::Object))
            }) || original_source_facts(module, registry, tokens, |facts| {
                facts.return_type == Some(tcl_registry::TclType::Object)
                    && registry
                        .get(&facts.canonical_command)
                        .and_then(|spec| spec.required_package)
                        .is_none_or(|package| {
                            self.result
                                .package_requires
                                .iter()
                                .any(|required| required.name == package)
                        })
            }) == Some(true)
                // Where all names are known, an unknown class is no evidence.
                || (!self.names_are_settled()
                    && self.makes_an_object_by_name(&tokens.argv_texts, registry));
        let Some(binding) = &tokens.facts.source_binding else {
            return (object_metadata, None);
        };
        let dispatcher_name = binding.nominal_definition_name_result(registry).is_some();
        let object_class = !binding.class_factory_candidates(registry).is_empty();
        let callee = {
            let candidates = binding.declared_procedure_result_candidates(tokens);
            candidates
                .first()
                .filter(|first| {
                    candidates.iter().all(|candidate| {
                        candidate.implementation_allocation == first.implementation_allocation
                            && candidate.command == first.command
                    })
                })
                .and_then(|target| module.source_procedure_for_target(target))
                .map(|(id, _)| BodyFrameId::Body(id))
        }
        .or_else(|| {
            let candidates = binding.declared_self_method_candidates(registry);
            let first = candidates.first()?;
            candidates
                .iter()
                .all(|entry| entry == first)
                .then_some(())?;
            module
                .methods
                .for_original_entry(first)
                .map(|(id, _)| BodyFrameId::Body(id))
        });
        (object_metadata || object_class || dispatcher_name, callee)
    }

    /// Whether `words` read as a class making an object, `CLASS new …` or
    /// `CLASS create NAME …`, where this document does not say what CLASS is.
    fn makes_an_object_by_name(
        &self,
        words: &[String],
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        let [class, method, ..] = words else {
            return false;
        };
        registry.is_manufacturer_method(method)
            && registry
                .get(tcl_syntax::naming::without_leading_colons(class))
                .is_none()
            && !self
                .result
                .all_procs
                .contains_key(&tcl_registry::rooted_command_descriptor_label(class))
    }

    /// The object names that such commands before `at` were given.
    pub(super) fn is_created_by_name(&self, name: &str, at: u32) -> bool {
        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        // After a call that fails, no run records the words of the later ones.
        let config = self.file_lexer_config();
        self.result.command_invocations.iter().any(|call| {
            let off = call.range.start();
            let line = self
                .source
                .get(off as usize..at as usize)
                .and_then(|rest| rest.lines().next())
                .filter(|line| line.contains(name));
            line.is_some_and(|line| {
                tcl_source::segment::segment_commands_with_offset_and_config(line, off, config)
                    .first()
                    .is_some_and(|command| {
                        let words = &command.texts;
                        self.makes_an_object_by_name(words, registry.facts())
                            && registry
                                .uniform_manufacturer_names_instance_at(&words[1])
                                .and_then(|index| words.get(index + 1))
                                .is_some_and(|given| given == name)
                    })
            })
        })
    }

    /// Whether `variable` walks a written list of names at `at`, each of which
    /// an earlier `CLASS create NAME` made.
    pub(super) fn walks_objects_created_by_name(&self, variable: &str, at: u32) -> bool {
        let Some(registry) = self.registry.clone() else {
            return false;
        };
        let config = self.file_lexer_config();
        let mut commands =
            tcl_source::segment::segment_commands_with_offset_and_config(&self.source, 0, config);
        let mut walked = None;
        while let Some(command) = commands
            .into_iter()
            .find(|command| command.span.start() <= at && at < command.span.end())
        {
            walked = self
                .written_loop_values(registry.facts(), &command, variable)
                .or(walked);
            commands = self.nested_commands(registry.facts(), &command);
        }
        walked.is_some_and(|names| {
            !names.is_empty() && names.iter().all(|name| self.is_created_by_name(name, at))
        })
    }

    /// The elements `command` gives `variable` one at a time, when it is a
    /// loop over a list written in full.
    fn written_loop_values(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        command: &tcl_source::segment::SegmentedCommand,
        variable: &str,
    ) -> Option<Vec<String>> {
        let arguments: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let list = registry
            .arg_indices_for_role(
                command.name(),
                &arguments,
                tcl_registry::ArgRole::LoopVarList,
            )
            .into_iter()
            .find(|&index| arguments.get(index) == Some(&variable))?
            + 1;
        let token = command.argv.get(list + 1)?;
        if token.kind != tcl_lexer::TokenType::Cmd {
            return tcl_analysis::sccp::extract_foreach_elements(
                arguments.get(list)?,
                self.word_rules(),
            )
            .filter(|names| names.iter().all(|name| !name.contains(['$', '['])));
        }
        let (start, script) = self.token_interior(token)?;
        let calls = tcl_source::segment::segment_commands_with_offset_and_config(
            script,
            start,
            tcl_lexer::SourceSegmentationPurpose::NestedScript.config(self.file_lexer_config()),
        );
        let [call] = calls.as_slice() else {
            return None;
        };
        let builds_list = registry.get(call.name()).is_some_and(|spec| {
            spec.native_result.is_some_and(|result| {
                result
                    == tcl_registry::native_result::NativeResultContract::ListArguments { from: 0 }
            })
        });
        (builds_list && call.args().iter().all(|word| !word.contains(['$', '['])))
            .then(|| call.args().to_vec())
    }

    pub(super) fn compute_factory_object_ranges(
        &self,
        cu: &tcl_unit::api::CompilationUnit,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> FactoryObjectAdvice {
        // naming.compiler.original-analysis-metadata-context
        // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
        // Possible result advice uses the same source and actual availability
        // generation as the supplied unit, without a completed result grant.
        let Some(input) = self.result.resolved_input.as_ref() else {
            return FactoryObjectAdvice::default();
        };
        if tcl_binding::registry_invocation::retained_module_metadata_context(
            registry,
            &cu.ir_module,
        )
        .is_none()
        {
            return FactoryObjectAdvice::default();
        }
        if cu.ir_module.source_metadata_input.as_ref() != Some(input)
            || *cu.source != *self.source
            || !self.result.matches_original_source_image(
                &tcl_lexer::SourceImage::document(&self.source),
                input.lexer_config(),
            )
        {
            return FactoryObjectAdvice::default();
        }
        let top_scope = BodyFrameId::Top(cu.ir_module.procedure_ids.module_id());
        let units: Vec<(BodyFrameId, &tcl_unit::api::FunctionUnit)> =
            std::iter::once((top_scope, &cu.top_level))
                .chain(
                    cu.procedures
                        .iter()
                        .map(|(id, function)| (BodyFrameId::Body(*id), function)),
                )
                .chain(
                    cu.methods
                        .iter()
                        .map(|(id, function)| (BodyFrameId::Body(*id), function)),
                )
                .chain(
                    cu.body_lowering_functions()
                        .map(|(id, function)| (BodyFrameId::Body(*id), function)),
                )
                .collect();

        // Per-proc: factory-local vars (non-user-proc factory heads), the last
        // returned var, and the `{var -> rhs command head}` assignment map.
        let mut maps = FactoryMaps::default();
        for (qname, fu) in &units {
            seed_factory_maps(
                *qname,
                fu,
                &cu.ir_module,
                &|word, parent| self.nominal_object_result(word, parent, registry, &cu.ir_module),
                &mut maps,
                self.lexer_config(),
            );
        }
        let FactoryMaps {
            mut factory_locals,
            assigns,
            return_var,
            mut object_returning,
            returned_callees,
        } = maps;
        // A proc returning one of its own factory locals is object-returning.
        for (qname, rv) in &return_var {
            if let Some(rv) = rv
                && factory_locals.get(qname).is_some_and(|s| s.contains(rv))
            {
                object_returning.insert(*qname);
            }
        }

        propagate_object_returning(
            &return_var,
            &returned_callees,
            &assigns,
            &mut object_returning,
            &mut factory_locals,
        );

        let mut ranges = Vec::new();
        for (owner, names) in factory_locals {
            if names.is_empty() {
                continue;
            }
            match owner {
                BodyFrameId::Top(module) if module == cu.ir_module.procedure_ids.module_id() => {
                    ranges.push((owner, 0, u32::MAX, names));
                }
                BodyFrameId::Body(id) => {
                    let span = cu
                        .ir_module
                        .procedures
                        .get(&id)
                        .map(|body| body.span)
                        .or_else(|| cu.ir_module.methods.get(&id).and_then(|body| body.span))
                        .or_else(|| cu.ir_module.body_lowering(&id).map(|body| body.span));
                    if let Some(span) = span {
                        ranges.push((owner, span.start(), span.end(), names));
                    }
                }
                BodyFrameId::Top(_) => {}
            }
        }

        FactoryObjectAdvice {
            ranges,
            object_returning,
        }
    }
}

/// Retained scalar source syntax used by conditional return advice.
pub(super) fn returned_scalar_reference_name(
    word: &tcl_source::words::WordExpr,
    config: tcl_lexer::LexerConfig,
) -> Option<String> {
    let (reference, source) = word.sole_variable_substitution()?;
    (source.provenance == tcl_source::words::Provenance::Source).then_some(())?;
    tcl_syntax::naming::whole_scalar_variable_reference_name(reference, config).map(str::to_owned)
}

#[derive(Default)]
struct FactoryMaps {
    factory_locals: FxHashMap<BodyFrameId, HashSet<String>>,
    assigns: FxHashMap<BodyFrameId, FxHashMap<String, BodyFrameId>>,
    return_var: FxHashMap<BodyFrameId, Option<String>>,
    object_returning: FxHashSet<BodyFrameId>,
    returned_callees: FxHashMap<BodyFrameId, FxHashSet<BodyFrameId>>,
}

/// Conditional original return syntax supplies no completion or returned value.
pub(super) fn original_source_return_operand<'a>(
    module: &tcl_binding::command_binding::ir::Module,
    registry: tcl_registry::facts::FactView<'_>,
    tokens: &'a tcl_binding::command_binding::ir::CommandTokens,
) -> Option<&'a tcl_source::words::WordExpr> {
    let source =
        tcl_binding::registry_invocation::source_structure::original_registry_words_for_module(
            module, registry, tokens,
        )?;
    let input =
        tcl_binding::registry_invocation::InvocationMetadataContext::for_module(registry, module)?
            .source_analysis_input()?;
    if source.arguments().len() != 1
        || source.with_source_schema(input.borrowed_context_registry(), |schema| {
            schema.facts().operation
                == tcl_registry::SemanticOperationId::StructuredLowering(
                    tcl_registry::hooks::LoweringHookId::Return,
                )
        }) != Some(true)
    {
        return None;
    }
    let tcl_binding::registry_invocation::InvocationWordOrigin::Written(written) =
        source.origins().get(1)?
    else {
        return None;
    };
    tokens.words().get(*written)
}

/// What the registry says about the command `tokens` spells, whether or not
/// the command table still proves that spelling reaches it.
pub(super) fn original_source_facts<T>(
    module: &tcl_binding::command_binding::ir::Module,
    registry: tcl_registry::facts::FactView<'_>,
    tokens: &tcl_binding::command_binding::ir::CommandTokens,
    project: impl FnOnce(&tcl_registry::InvocationFacts) -> T,
) -> Option<T> {
    let source =
        tcl_binding::registry_invocation::source_structure::original_registry_words_for_module(
            module, registry, tokens,
        )?;
    let input =
        tcl_binding::registry_invocation::InvocationMetadataContext::for_module(registry, module)?
            .source_analysis_input()?;
    source.with_source_schema(input.borrowed_context_registry(), |schema| {
        project(&schema.facts())
    })
}

/// `set NAME VALUE` as written, for a call the command table leaves open.
fn written_assignment(
    module: &tcl_binding::command_binding::ir::Module,
    context: &tcl_registry::model::ContextRegistry,
    tokens: &tcl_binding::command_binding::ir::CommandTokens,
) -> Option<tcl_binding::registry_invocation::AdvisoryValueAssignment> {
    let sets = original_source_facts(module, context.commands().facts(), tokens, |facts| {
        facts.operation
            == tcl_registry::SemanticOperationId::StructuredLowering(
                tcl_registry::hooks::LoweringHookId::Set,
            )
    })?;
    let [_, name, value] = tokens.words() else {
        return None;
    };
    sets.then(
        || tcl_binding::registry_invocation::AdvisoryValueAssignment {
            name: name.legacy_text(),
            value: value.clone(),
        },
    )
}

/// The variables one statement may set to a written value.
pub(super) fn statement_assignments(
    (module, context): (
        &tcl_binding::command_binding::ir::Module,
        &tcl_registry::model::ContextRegistry,
    ),
    stmt: &tcl_binding::command_binding::ir::Statement,
    config: tcl_lexer::LexerConfig,
) -> Vec<tcl_binding::registry_invocation::AdvisoryValueAssignment> {
    match stmt {
        tcl_binding::command_binding::ir::Statement::AssignValue {
            name,
            value,
            tokens,
            ..
        } => tokens
            .as_ref()
            .and_then(|tokens| tokens.words().get(2))
            .cloned()
            .or_else(|| tcl_analysis::value_shapes::value_word_with_config(value, config))
            .map_or_default(|value| {
                vec![tcl_binding::registry_invocation::AdvisoryValueAssignment {
                    name: name.clone(),
                    value,
                }]
            }),
        _ => stmt.tokens().map_or_default(|tokens| {
            let assignments =
                tcl_binding::registry_invocation::advisory_value_assignments_in_context(
                    context, tokens,
                );
            if assignments.is_empty() {
                written_assignment(module, context, tokens)
                    .into_iter()
                    .collect()
            } else {
                assignments
            }
        }),
    }
}

/// Retain possible assignments and unanimous returned scalar names for one
/// actual body. Source return advice remains independent of completion and
/// dispatch closure.
struct FactoryBodyFacts {
    names: HashSet<String>,
    assigns: FxHashMap<String, BodyFrameId>,
    returns: Vec<bool>,
    returned_variables: Vec<Option<String>>,
}

fn collect_factory_body_facts(
    qname: BodyFrameId,
    fu: &tcl_unit::api::FunctionUnit,
    module: &tcl_binding::command_binding::ir::Module,
    context: &tcl_registry::model::ContextRegistry,
    nominal_result: &impl Fn(
        &tcl_source::words::WordExpr,
        Option<&tcl_binding::command_binding::ir::CommandTokens>,
    ) -> (bool, Option<BodyFrameId>),
    returned_callees: &mut FxHashMap<BodyFrameId, FxHashSet<BodyFrameId>>,
    config: tcl_lexer::LexerConfig,
) -> FactoryBodyFacts {
    let mut names = HashSet::new();
    let mut amap = FxHashMap::default();
    let mut returns = Vec::new();
    let mut returned_variables = Vec::new();
    for block in fu.cfg.blocks.values() {
        for stmt in &block.statements {
            let assignments = statement_assignments((module, context), stmt, config);
            for word in stmt.tokens().into_iter().flat_map(|tokens| {
                original_source_return_operand(module, context.commands().facts(), tokens)
                    .cloned()
                    .into_iter()
                    .chain(
                        tcl_binding::registry_invocation::advisory_return_values_in_context(
                            context, tokens,
                        ),
                    )
            }) {
                returned_variables.push(returned_scalar_reference_name(
                    &word,
                    fu.source_lexer_config(),
                ));
                let (object, callee) = nominal_result(&word, stmt.tokens());
                returns.push(object);
                if let Some(callee) = callee {
                    returned_callees.entry(qname).or_default().insert(callee);
                }
            }
            for assignment in assignments {
                let (object, callee) = nominal_result(&assignment.value, stmt.tokens());
                if object {
                    names.insert(assignment.name.clone());
                }
                if let Some(callee) = callee {
                    amap.insert(assignment.name, callee);
                }
            }
        }
        if let Some(tcl_binding::command_binding::cfg::Terminator::Return {
            value_word,
            tokens,
            ..
        }) = &block.terminator
        {
            if let Some(word) = value_word {
                returned_variables.push(returned_scalar_reference_name(
                    word,
                    fu.source_lexer_config(),
                ));
            }
            let (object, callee) = value_word.as_ref().map_or((false, None), |word| {
                nominal_result(word, tokens.as_deref())
            });
            returns.push(object);
            if let Some(callee) = callee {
                returned_callees.entry(qname).or_default().insert(callee);
            }
        } else if block.terminator.is_none() {
            returns.push(false);
        }
    }
    FactoryBodyFacts {
        names,
        assigns: amap,
        returns,
        returned_variables,
    }
}

fn seed_factory_maps(
    qname: BodyFrameId,
    fu: &tcl_unit::api::FunctionUnit,
    module: &tcl_binding::command_binding::ir::Module,
    nominal_result: &impl Fn(
        &tcl_source::words::WordExpr,
        Option<&tcl_binding::command_binding::ir::CommandTokens>,
    ) -> (bool, Option<BodyFrameId>),
    maps: &mut FactoryMaps,
    config: tcl_lexer::LexerConfig,
) {
    let Some(input) = module.source_metadata_input.as_ref() else {
        return;
    };
    let context = input.borrowed_context_registry();
    let FactoryBodyFacts {
        names,
        assigns: amap,
        returns,
        returned_variables,
    } = collect_factory_body_facts(
        qname,
        fu,
        module,
        context,
        nominal_result,
        &mut maps.returned_callees,
        config,
    );
    maps.factory_locals.insert(qname, names);
    maps.assigns.insert(qname, amap);
    let advisory_variable = returned_variables
        .first()
        .cloned()
        .flatten()
        .filter(|first| {
            returned_variables
                .iter()
                .all(|candidate| candidate.as_ref() == Some(first))
        });
    maps.return_var.insert(qname, advisory_variable);
    if returns.iter().any(|value| *value) {
        maps.object_returning.insert(qname);
    }
}

/// Propagate possible object returns through actual body-ID edges and each
/// body's own returned-variable assignment map.
fn propagate_object_returning(
    return_var: &FxHashMap<BodyFrameId, Option<String>>,
    returned_callees: &FxHashMap<BodyFrameId, FxHashSet<BodyFrameId>>,
    assigns: &FxHashMap<BodyFrameId, FxHashMap<String, BodyFrameId>>,
    object_returning: &mut FxHashSet<BodyFrameId>,
    factory_locals: &mut FxHashMap<BodyFrameId, HashSet<String>>,
) {
    loop {
        let mut changed = false;
        for (owner, callees) in returned_callees {
            if callees
                .iter()
                .any(|callee| object_returning.contains(callee))
            {
                changed |= object_returning.insert(*owner);
            }
        }
        for (owner, returned) in return_var {
            if let Some(callee) = returned
                .as_ref()
                .and_then(|name| assigns.get(owner)?.get(name))
                && object_returning.contains(callee)
            {
                changed |= object_returning.insert(*owner);
            }
        }
        if !changed {
            break;
        }
    }
    for (owner, assignments) in assigns {
        let names = assignments
            .iter()
            .filter(|(_, callee)| object_returning.contains(callee))
            .map(|(name, _)| name.clone());
        factory_locals.entry(*owner).or_default().extend(names);
    }
}
