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

//! Conditional deferred names from a retained original installer world.
//! Materialized callbacks receive no original child words, future lookup or frame.

use std::collections::{HashMap, HashSet};
use tcl_registry::facts::FactView;

use tcl_lexer::LexerConfig;
use tcl_registry::{ArgRole, ScriptLookupScope, ScriptTiming, Traits};
use tcl_source::words::WordExpr;

use crate::cfg_builder::global_write_info::{
    GlobalWriteInfo, detect_global_write_procs_with_registry,
    own_frame_global_writes_with_metadata_context,
};
use tcl_binding::command_binding::ModuleCommandBindings;
use tcl_binding::command_binding::ir::{
    CommandTokens, DeferredWrites, ExecutionNamespace, Module, Script, Statement,
};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::ir_helpers::{CommandWord, VariableWriteEffects, tokenise_command_words};
use tcl_binding::registry_invocation::{
    InvocationMetadataContext, original_callback_invocation_with_metadata_context,
};

type SelectedScriptOperands = (Vec<(u8, ArgRole)>, Vec<usize>);

pub(super) fn scan_module(module: &Module, registry: FactView<'_>) -> DeferredWrites {
    if InvocationMetadataContext::for_module(registry, module).is_none() {
        return DeferredWrites {
            any: true,
            reads_any: true,
            ..Default::default()
        };
    }
    let mut scan = SourceScan {
        module,
        registry,
        procedures: None,
        original_frame_declarations: None,
        out: DeferredWrites::default(),
        unsited: false,
    };
    let mut pending = vec![&module.top_level];
    pending.extend(module.procedures.values().map(|procedure| &procedure.body));
    pending.extend(module.methods.values().map(|method| &method.body));
    pending.extend(module.body_lowerings().map(|(_, unit)| &unit.body));
    while let Some(script) = pending.pop() {
        for statement in &script.statements {
            pending.extend(statement.child_scripts());
            scan.sited_statement(script, statement);
        }
    }
    if scan.unsited {
        scan.out.any_sites.clear();
    }
    scan.out
}

struct SourceScan<'a> {
    module: &'a Module,
    registry: FactView<'a>,
    procedures: Option<HashMap<tcl_binding::command_binding::ir::ProcedureId, GlobalWriteInfo>>,
    original_frame_declarations: Option<HashSet<&'a tcl_names::command::CommandAllocationSite>>,
    out: DeferredWrites,
    /// A statement raised [`DeferredWrites::any`] without an original site.
    unsited: bool,
}

struct ScriptValue {
    text: Option<String>,
    scope: Option<ScriptLookupScope>,
}

struct SelectedValues {
    deferred: Vec<ScriptValue>,
    immediate: Vec<String>,
    /// Whether it runs a script the scan cannot read, which may store any
    /// callback (`if 1 $script`).
    computed_script: bool,
    lambdas: Vec<Option<String>>,
}

struct ValueContext<'a> {
    metadata: InvocationMetadataContext<'a>,
    namespace: ExecutionNamespace,
    global_namespace: Option<ExecutionNamespace>,
    config: LexerConfig,
}

impl SourceScan<'_> {
    fn retains_original_frame_definition(&mut self, tokens: &CommandTokens) -> bool {
        let Some(site) = tokens
            .source_binding()
            .and_then(|binding| binding.invocation_site())
        else {
            return false;
        };
        let native = self
            .original_frame_declarations
            .get_or_insert_with(|| {
                self.module
                    .facts
                    .original_native_declaration_body_units
                    .iter()
                    .filter_map(|(id, card)| {
                        let procedure = self.module.body_lowering(id)?;
                        (self.module.procedure_ids.owns(*id)
                            && card.matches_procedure(self.module, procedure))
                        .then_some(procedure.declaration_site.as_ref())
                        .flatten()
                    })
                    .collect::<HashSet<_>>()
            })
            .contains(site);
        native || self.scans_retained_procedure_at(site)
    }

    /// Whether `site` declares a procedure this module retains, whose body
    /// this scan reads among the module's procedures.
    fn scans_retained_procedure_at(
        &self,
        site: &tcl_names::command::CommandAllocationSite,
    ) -> bool {
        self.module.procedures.iter().any(|(id, procedure)| {
            self.module.procedure_ids.owns(*id)
                && procedure.declaration_site.as_ref() == Some(site)
                && self
                    .module
                    .facts
                    .retained_source_bindings
                    .as_ref()
                    .is_some_and(|owner| owner.matches_original_procedure_summary(*id, procedure))
        })
    }

    /// A call whose every target is a procedure this scan reads registers
    /// nothing by being called: a callback the procedure registers is read
    /// from its own body. An alias prefix, a registry-backed target, an
    /// unknown or possibly absent binding keeps the call opaque.
    fn calls_scanned_procedures_only(&self, tokens: &CommandTokens) -> bool {
        tokens.source_binding().is_some_and(|binding| {
            binding.targets_only_source_procedures()
                && binding.targets.iter().all(|target| {
                    target
                        .implementation_allocation
                        .as_ref()
                        .is_some_and(|allocation| {
                            self.scans_retained_procedure_at(&allocation.site)
                        })
                })
        })
    }

    /// [`Self::statement`], recording the statement's original invocation
    /// site when it alone raises [`DeferredWrites::any`].
    fn sited_statement(&mut self, script: &Script, statement: &Statement) {
        let before = std::mem::replace(&mut self.out.any, false);
        self.statement(script, statement);
        if self.out.any {
            let site = script
                .retained_source_tokens_for_statement(statement)
                .and_then(|tokens| tokens.source_binding()?.invocation_site())
                .cloned();
            match site {
                Some(site) => {
                    self.out.any_sites.insert(site);
                }
                None => self.unsited = true,
            }
        }
        self.out.any |= before;
    }

    fn statement(&mut self, script: &Script, statement: &Statement) {
        if !statement.is_executable_invocation() {
            return;
        }
        let Some(tokens) = script.retained_source_tokens_for_statement(statement) else {
            self.out.any = true;
            return;
        };
        // A lowered `switch` runs its arms and stores none of them. The caller
        // scans them as child scripts.
        if !matches!(statement, Statement::Switch { .. }) {
            self.original_registration(tokens);
        }
        // A nested command that is also a statement of one of this statement's
        // own lowered body scripts is scanned there, with its own retained
        // tokens; its nested receipt here adds nothing to recover.
        let lowered_children = statement
            .child_scripts()
            .into_iter()
            .flat_map(|child| child.statements.iter())
            .map(|child| child.span().start())
            .collect::<std::collections::BTreeSet<_>>();
        // Likewise the commands inside the body of a procedure this scan
        // reads as its own script: they are scanned, and placed, there.
        let retained_body = self
            .retains_original_frame_definition(tokens)
            .then(|| tokens.words().last().map(|word| word.source().span))
            .flatten();
        for (offset, binding) in tokens.nested_bindings() {
            if lowered_children.contains(offset)
                || retained_body.is_some_and(|body| body.start() <= *offset && *offset < body.end())
            {
                continue;
            }
            let Some((_, mut nested)) = binding.original_recorded_command() else {
                self.out.any = true;
                continue;
            };
            // The original vector comes from this exact nested source receipt.
            // Setting its retained binding restores that receipt, not a new lookup.
            nested.facts.source_binding = Some(binding.clone());
            self.original_registration(&nested);
        }
    }

    /// For the plain call `tokens` whose head reaches nothing the module or
    /// the catalogue binds, whether the frame effect its document declaration
    /// states ([`Module::declared_frame_effects`]) may write any caller
    /// global; `None` when it is not such a call.
    fn declared_plain_call_writes_caller_vars(
        &self,
        tokens: &CommandTokens,
        binding: &tcl_binding::command_binding::SourceInvocationBinding,
    ) -> Option<bool> {
        let head = tokens.argv_texts.first()?;
        let effect = *self
            .module
            .declared_frame_effects
            .get(&tcl_registry::rooted_command_descriptor_label(head))?;
        self.module
            .facts
            .retained_source_bindings
            .as_ref()?
            .names_only_a_declared_command(head, &binding.lookup_namespace_key)
            .then(|| {
                effect.is_some_and(|effect| {
                    effect.layout == tcl_registry::frame_effect::FrameArgLayout::OpaqueCallerVars
                })
            })
    }

    fn original_registration(&mut self, tokens: &CommandTokens) {
        let Some(binding) = tokens.source_binding() else {
            self.out.any = true;
            return;
        };
        if let Some(writes) = self.declared_plain_call_writes_caller_vars(tokens, binding) {
            // A document-declared plain call names no callback word; run in
            // the caller's frame it may still write any global there.
            self.out.any |= writes;
            return;
        }
        let Some(footprint) =
            binding.original_materialized_footprint_for_module(tokens, self.module, self.registry)
        else {
            self.out.any = true;
            return;
        };
        let metadata = footprint.metadata_context();
        let Some(source_purpose) = footprint
            .bindings()
            .retained_original_source_purpose(metadata, self.registry)
        else {
            self.out.any = true;
            return;
        };
        let Some(invocation) =
            original_callback_invocation_with_metadata_context(self.registry, metadata, tokens)
        else {
            self.out.any |= !self.calls_scanned_procedures_only(tokens);
            return;
        };
        let selected = invocation.with_metadata_schema(
            self.registry,
            metadata,
            footprint.bindings().invocation_realm(),
            |schema| {
                selected_values(
                    schema,
                    source_purpose == tcl_binding::native::OriginalInvocationSourcePurpose::Logical,
                    schema.semantics.procedure_definition.is_some()
                        && self.retains_original_frame_definition(tokens),
                )
            },
        );
        let Some(selected) = selected else {
            self.out.any = true;
            return;
        };
        self.out.any |= selected.computed_script;
        let global = footprint.deferred_namespace(Some(ScriptLookupScope::GlobalFrame));
        // The commands of a script written in a word are scanned as this
        // module's own; a script a word computes is read only here.
        let context = ValueContext {
            metadata,
            namespace: ExecutionNamespace::SourceContext(footprint.namespace().clone()),
            global_namespace: global.clone(),
            config: footprint.lexer_config().nested(),
        };
        for text in &selected.immediate {
            if !writes_out(tokens, text) {
                self.value_script(text, footprint.bindings(), &context, false, 0);
            }
        }
        for lambda in &selected.lambdas {
            match lambda {
                Some(lambda) if writes_out(tokens, lambda) => {}
                Some(lambda) => self.lambda(lambda, footprint.bindings(), &context, 0),
                None => self.out.any = true,
            }
        }
        for value in selected.deferred {
            let Some(namespace) = footprint.deferred_namespace(value.scope) else {
                self.out.any = true;
                continue;
            };
            let Some(text) = value.text else {
                self.out.any = true;
                continue;
            };
            let context = ValueContext {
                metadata,
                namespace,
                global_namespace: global.clone(),
                config: footprint.lexer_config(),
            };
            self.value_script(&text, footprint.bindings(), &context, true, 0);
        }
    }

    fn include(&mut self, effects: &VariableWriteEffects) {
        self.out.any |= effects.opaque;
        for name in &effects.names {
            super::Scan::note_name(&mut self.out, name);
        }
    }

    fn value_script(
        &mut self,
        text: &str,
        initial: &ModuleCommandBindings,
        context: &ValueContext<'_>,
        include_names: bool,
        depth: u32,
    ) {
        if tcl_source::limits::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            self.out.any = true;
            return;
        }
        if include_names {
            let effects =
                tcl_binding::ir_helpers::script_value_name_ownership_with_metadata_context(
                    text,
                    self.registry,
                    initial,
                    &context.namespace,
                    context.metadata,
                    context.config,
                    tcl_binding::script_binds::Ownership::Bindings,
                );
            self.include(&effects);
            // What the callback reads, through the same footprint walk: a
            // store it observes is no dead store where it is registered.
            let reads = tcl_binding::ir_helpers::script_value_possible_writes_with_metadata_context(
                text,
                self.registry,
                initial,
                &context.namespace,
                Some(context.metadata),
                context.config,
            );
            self.out.reads_any |= reads.opaque;
            for name in &reads.read_names {
                tcl_binding::command_binding::trace_registrations::record_possible_write_name(
                    &mut self.out.reads,
                    name,
                    tcl_binding::command_binding::trace_registrations::WriteNamePolicy::DeferredGlobal,
                );
            }
        }
        let mut state = initial.clone();
        for words in tokenise_command_words(text, context.config) {
            self.value_command(&words, &state, context, depth);
            state.source_order_registry_barrier_for_command_with_metadata_context(
                &words,
                false,
                self.registry,
                &context.namespace,
                Traits::EVALUATES_CODE,
                Some(context.metadata),
            );
        }
    }

    fn value_command(
        &mut self,
        words: &[CommandWord],
        state: &ModuleCommandBindings,
        context: &ValueContext<'_>,
        depth: u32,
    ) {
        for word in words.iter().filter(|word| word.substituted) {
            for text in
                tcl_binding::var_refs::command_subst_texts_with_config(&word.raw, context.config)
            {
                self.value_script(&text, state, context, false, depth + 1);
            }
        }
        let Some((head, holder)) = words
            .first()
            .and_then(CommandWord::literal)
            .and_then(|head| {
                context
                    .namespace
                    .for_head_context(head)
                    .map(|holder| (head, holder))
            })
        else {
            self.out.any = true;
            return;
        };
        let Some(source_purpose) =
            state.retained_original_source_purpose(context.metadata, self.registry)
        else {
            self.out.any = true;
            return;
        };
        let mut selected = Vec::new();
        // A fallback handler's schema cannot bound an absent callback command.
        let mut unknown = state.may_dispatch_unresolved(head, holder.as_ref())
            || state.target_resolution_may_be_unknown(head, holder.as_ref());
        state.for_each_resolved_command_words(words, holder.as_ref(), |target, arguments| {
            if !target.registry_backed {
                unknown = true;
                return;
            }
            let answer =
                tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                    self.registry,
                    Some(context.metadata.context()),
                    arguments,
                    state.invocation_realm(),
                );
            match answer.resolved().and_then(|schema| {
                selected_values(
                    &schema,
                    source_purpose == tcl_binding::native::OriginalInvocationSourcePurpose::Logical,
                    false,
                )
            }) {
                Some(values) => selected.push(values),
                None => unknown = true,
            }
        });
        self.out.any |= unknown || selected.is_empty();
        for values in selected {
            self.out.any |= values.computed_script;
            for text in values.immediate {
                self.value_script(&text, state, context, false, depth + 1);
            }
            for value in values.deferred {
                let Some(namespace) = (value.scope == Some(ScriptLookupScope::GlobalFrame))
                    .then(|| context.global_namespace.clone())
                    .flatten()
                else {
                    self.out.any = true;
                    continue;
                };
                let Some(text) = value.text else {
                    self.out.any = true;
                    continue;
                };
                let future = ValueContext {
                    metadata: context.metadata,
                    namespace,
                    global_namespace: context.global_namespace.clone(),
                    config: context.config.nested(),
                };
                self.value_script(&text, state, &future, true, depth + 1);
            }
            for lambda in values.lambdas {
                match lambda {
                    Some(lambda) => self.lambda(&lambda, state, context, depth + 1),
                    None => self.out.any = true,
                }
            }
        }
    }

    fn lambda(
        &mut self,
        text: &str,
        state: &ModuleCommandBindings,
        context: &ValueContext<'_>,
        depth: u32,
    ) {
        if tcl_source::limits::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            self.out.any = true;
            return;
        }
        let Ok(elements) =
            tcl_syntax::word_rules::WordValueRules::from_config(&context.config).split_list(text)
        else {
            return;
        };
        let (Some(body), 2..=3) = (elements.get(1), elements.len()) else {
            return;
        };
        let Some(input) = context.metadata.source_analysis_input() else {
            self.out.any = true;
            return;
        };
        let config = context.config.nested().normalized();
        let lowered = crate::lowering::lower_to_ir_with(
            crate::lowering::Lowerer::with_config(self.registry, config)
                .with_resolved_analysis_input(input.for_nested_source()),
            body,
        );
        let namespace = elements.get(2).map_or_else(
            || "::".to_owned(),
            |namespace| tcl_syntax::naming::qualify("::", namespace),
        );
        let procedures = self.procedures.get_or_insert_with(|| {
            detect_global_write_procs_with_registry(self.module, self.registry)
        });
        let writes = own_frame_global_writes_with_metadata_context(
            &lowered.top_level,
            self.registry,
            state,
            &namespace,
            procedures,
            &crate::cfg_builder::OriginalProcedureSummaryOwners::for_module(
                self.module,
                self.registry,
            ),
            (Some(context.metadata), config),
        );
        self.out.any |= writes.opaque_global_frame;
        for name in writes.names {
            super::Scan::note_name(&mut self.out, &name);
        }
        // Locals of the applied lambda do not become deferred global names.
        // Its own selected installers and lambdas retain separate queries.
        let body_context = ValueContext {
            metadata: context.metadata,
            namespace: ExecutionNamespace::exact(namespace),
            global_namespace: context.global_namespace.clone(),
            config,
        };
        self.value_script(body, state, &body_context, false, depth + 1);
    }
}

/// Whether the source writes `text` out: as one word of the invocation, or
/// joined from words that substitute nothing.
fn writes_out(tokens: &CommandTokens, text: &str) -> bool {
    let mut literals = tokens.words().iter().map(|word| match word {
        WordExpr::Literal { text, .. } | WordExpr::BracedLiteral { text, .. } => {
            Some(text.as_str())
        }
        _ => None,
    });
    literals.clone().any(|word| word == Some(text)) || literals.all(|word| word.is_some())
}

fn selected_script_operands(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
    logical: bool,
) -> Option<SelectedScriptOperands> {
    let (roles, complete) = if logical {
        schema.authored_logical_source_argument_roles()
    } else {
        schema.authored_source_argument_roles()
    };
    if !complete {
        return None;
    }
    let scripts = if logical {
        schema.authored_logical_source_plain_script_arguments()
    } else {
        schema.authored_source_plain_script_arguments()
    };
    let scripts = scripts?;
    Some((roles, scripts))
}

fn selected_values(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
    logical: bool,
    original_frame_definition: bool,
) -> Option<SelectedValues> {
    // A complete registry capability can exclude executable values even when
    // unrelated channel/option/data roles cannot be selected. This stays inside
    // the original owner/footprint/alternative gates above; positive script
    // positions and Native handler/frame authority remain independent.
    if schema.authored_source_executable_value_capability()
        == tcl_registry::resolved_invocation::SourceExecutableValueCapability::Absent
    {
        return Some(SelectedValues {
            deferred: Vec::new(),
            immediate: Vec::new(),
            computed_script: false,
            lambdas: Vec::new(),
        });
    }
    let (roles, scripts) = selected_script_operands(schema, logical)?;
    let arguments = schema.words.arguments();
    let facts = schema.facts();
    let mut values = SelectedValues {
        deferred: Vec::new(),
        immediate: Vec::new(),
        computed_script: false,
        lambdas: Vec::new(),
    };
    for ordinal in scripts {
        let value = if schema
            .semantics
            .traits
            .contains(Traits::SCRIPT_CONCATENATES_ARGS)
        {
            let literals = (ordinal..arguments.len())
                .map(|index| arguments.literal_at(index))
                .collect::<Option<Vec<_>>>();
            literals.and_then(|literals| {
                match arguments
                    .dialect()
                    .and_then(tcl_native_model::InvocationDialect::family)
                {
                    Some(tcl_dialect::model::Family::Jim) => {
                        Some(tcl_syntax::list::concat_values_jim(literals))
                    }
                    Some(
                        tcl_dialect::model::Family::Tcl
                        | tcl_dialect::model::Family::F5Tcl
                        | tcl_dialect::model::Family::F5Irules,
                    ) => Some(tcl_syntax::list::concat_values(literals)),
                    None if logical => Some(tcl_syntax::list::concat_values(literals)),
                    _ => None,
                }
            })
        } else {
            arguments.literal_at(ordinal).map(str::to_owned)
        };
        match schema.authored_source_script_timing_at(ordinal) {
            Some(ScriptTiming::Deferred)
                if !(original_frame_definition
                    && schema
                        .semantics
                        .traits
                        .contains(Traits::BODY_RUNS_IN_OWN_FRAME)) =>
            {
                values.deferred.push(ScriptValue {
                    text: value,
                    scope: facts.script_lookup_scope(ordinal),
                });
            }
            Some(ScriptTiming::SameInvocation)
                if schema.semantics.body_interpreter.resolve(arguments)
                    == tcl_registry::InterpreterScope::Current =>
            {
                match value {
                    Some(value) => values.immediate.push(value),
                    None => values.computed_script = true,
                }
            }
            Some(
                ScriptTiming::Deferred | ScriptTiming::SameInvocation | ScriptTiming::ReferenceOnly,
            ) => {}
            None => {
                return None;
            }
        }
    }
    for (index, role) in roles {
        if role == ArgRole::LambdaLiteral {
            values.lambdas.push(
                arguments
                    .literal_at(usize::from(index) + schema.semantics.argument_offset)
                    .map(str::to_owned),
            );
        }
    }
    Some(values)
}
