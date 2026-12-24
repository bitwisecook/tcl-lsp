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

//! Original preparation visits for compiler name effects only.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use tcl_registry::NativeCompilerNameEffectSelection;

use super::{ModuleCommandBindings, SourceExecutionContext};
use crate::signature_scan::scope::SignatureSourceNameInput;
use tcl_lexer::{ExecutablePart, NativeWord, SourceImage, Span};
use tcl_names::word::SignatureSourceNameKey;
use tcl_registry::native_compilation::{
    NativeCompilationContext, NativeOriginalCompilerNameEffects,
};
use tcl_registry::native_compiler_word_projection::NativeCompilerWordOperand;
use tcl_registry::native_compiler_words::NativeCompilerWords;
use tcl_registry::native_control_compilation::NativeControlPreparationStep;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ScriptVisit {
    image: SourceImage,
    span: Span,
    config: tcl_lexer::LexerConfig,
    compilation: NativeCompilationContext,
}

/// Derived proofs belong to one immutable lookup point. Detached point clones
/// start empty, and neither this memo nor its population is semantic state.
#[derive(Debug, Default)]
pub(super) struct SourceCompilerNameEffectsCache {
    outcomes: Mutex<HashMap<ScriptProofKey, bool>>,
    #[cfg(test)]
    parsed_scripts: std::sync::atomic::AtomicUsize,
}

impl Clone for SourceCompilerNameEffectsCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ScriptProofKey {
    script: ScriptVisit,
    origin: Arc<tcl_names::origin::SourceOriginId>,
    namespace: tcl_names::namespace::SourceNamespaceKey,
    registry: tcl_registry::RegistrySemanticKey,
    realm: tcl_dialect::model::InvocationRealm,
}

struct ProofScope<'a> {
    memo: Option<&'a SourceCompilerNameEffectsCache>,
    origin: &'a Arc<tcl_names::origin::SourceOriginId>,
    namespace: tcl_names::namespace::SourceNamespaceKey,
    registry: tcl_registry::RegistrySemanticKey,
    realm: tcl_dialect::model::InvocationRealm,
}

impl ProofScope<'_> {
    fn key(&self, script: &ScriptVisit) -> ScriptProofKey {
        ScriptProofKey {
            script: script.clone(),
            origin: Arc::clone(self.origin),
            namespace: self.namespace.clone(),
            registry: self.registry.clone(),
            realm: self.realm,
        }
    }

    fn known(&self, script: &ScriptVisit) -> Option<bool> {
        self.memo?
            .outcomes
            .lock()
            .unwrap()
            .get(&self.key(script))
            .copied()
    }

    fn retain(&self, script: &ScriptVisit, proved: bool) {
        if let Some(memo) = self.memo {
            memo.outcomes
                .lock()
                .unwrap()
                .insert(self.key(script), proved);
        }
    }
}

enum ProofTask {
    Enter(ScriptVisit),
    Finish(ScriptVisit, Vec<ScriptVisit>),
}

/// Original compile-time visits share completed descendant proofs under the
/// same immutable table, exact source origin and complete compiler context.
/// No command executes, source scope advances, or inline receipt is created.
/// The literal pool receipt is the only input that can change outside the
/// immutable source point. A stale receipt never becomes current again, so
/// proofs made under a current one are reused only while it stays current.
pub(super) fn preserves_visits(
    words: &NativeCompilerWords<'_>,
    visits: Vec<NativeControlPreparationStep>,
    state: &ModuleCommandBindings,
    context: SourceExecutionContext<'_>,
    origin: &Arc<tcl_names::origin::SourceOriginId>,
) -> bool {
    let mut roots = Vec::new();
    if !append_visits(words, visits, &mut roots, state, context.compilation()) {
        return false;
    }
    if !roots.is_empty() && !lookup_has_no_callbacks(state) {
        return false;
    }
    let scope = ProofScope {
        memo: context.compilation_snapshot.and_then(|snapshot| {
            (std::ptr::eq(state, &raw const snapshot.table.state)
                && (state.baseline.native_entry.is_none()
                    || state.ordinary_literal_pool.as_ref().is_none_or(
                        super::literal_object_pool::SourceOrdinaryLiteralPool::effects_current,
                    )))
            .then_some(&snapshot.table.compiler_name_effects)
        }),
        origin,
        namespace: context.namespace_identity(),
        registry: context.registry.snapshot().semantic_key(),
        realm: context.realm(),
    };
    let mut outcomes = HashMap::new();
    let mut active = HashSet::new();
    let mut pending = roots
        .iter()
        .cloned()
        .map(ProofTask::Enter)
        .collect::<Vec<_>>();
    while let Some(task) = pending.pop() {
        match task {
            ProofTask::Enter(script) => {
                if outcomes.contains_key(&script) {
                    continue;
                }
                if let Some(proved) = scope.known(&script) {
                    outcomes.insert(script, proved);
                    continue;
                }
                // A recursive source dependency cannot manufacture a proof.
                if !active.insert(script.clone()) {
                    return false;
                }
                #[cfg(test)]
                if let Some(memo) = scope.memo {
                    memo.parsed_scripts
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                let Some(children) = script_visits(&script, state, context) else {
                    active.remove(&script);
                    scope.retain(&script, false);
                    outcomes.insert(script, false);
                    continue;
                };
                pending.push(ProofTask::Finish(script, children.clone()));
                pending.extend(children.into_iter().rev().map(ProofTask::Enter));
            }
            ProofTask::Finish(script, children) => {
                let proved = children
                    .iter()
                    .all(|child| outcomes.get(child) == Some(&true));
                active.remove(&script);
                scope.retain(&script, proved);
                outcomes.insert(script, proved);
            }
        }
    }
    roots
        .iter()
        .all(|script| outcomes.get(script) == Some(&true))
}

fn script_visits(
    script: &ScriptVisit,
    state: &ModuleCommandBindings,
    context: SourceExecutionContext<'_>,
) -> Option<Vec<ScriptVisit>> {
    if !lookup_has_no_callbacks(state) {
        return None;
    }
    let parsed =
        tcl_lexer::native_script_words_in(script.image.clone(), script.span, script.config).ok()?;
    if parsed.fatal_tail.is_some() {
        return None;
    }
    let context = SourceExecutionContext {
        control: (context).control.with_compilation(script.compilation),
        ..context
    };
    let mut children = Vec::new();
    for command in parsed.commands {
        if !append_command(&command.words, state, context, &mut children) {
            return None;
        }
    }
    Some(children)
}

pub(super) fn lookup_has_no_callbacks(state: &ModuleCommandBindings) -> bool {
    !state.baseline.unknown_entry
        && state.baseline.native_entry.as_ref().is_none_or(|entry| {
            entry
                .command_resolvers
                .is_some_and(|inventory| inventory.permits_no_callbacks(entry))
        })
}

fn append_command(
    original: &[NativeWord],
    state: &ModuleCommandBindings,
    context: SourceExecutionContext<'_>,
    pending: &mut Vec<ScriptVisit>,
) -> bool {
    let Some(dialect) = state.baseline.compilation_dialect() else {
        return false;
    };
    let Some(protocol) =
        super::compiler_inventory::SourceNativeCompilerPolicy::source_protocol_of(state)
    else {
        return false;
    };
    let Ok(words) = NativeCompilerWords::capture(original, protocol) else {
        return false;
    };
    let Some(policy) = state
        .baseline
        .execution_name_policy
        .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
    else {
        return false;
    };
    let Some(head) = original.first().and_then(|word| {
        SignatureSourceNameKey::from_original_native_word(
            word,
            tcl_syntax::word_rules::WordValueRules::from_config(&word.config()),
            policy,
        )
    }) else {
        return false;
    };
    let input = SignatureSourceNameInput::OriginalWord(head);
    let targets =
        state.native_compiler_targets_for_original_input(&input, &context.namespace_identity());
    if targets.unknown {
        return false;
    }
    if targets.may_be_generic {
        let visits = (0..original.len())
            .map(|index| {
                NativeControlPreparationStep::Word(NativeCompilerWordOperand::Original(index))
            })
            .collect();
        if !append_visits(&words, visits, pending, state, context.compilation()) {
            return false;
        }
    }
    for target in targets.targets {
        if !target.registry_backed || !target.prepended.is_empty() {
            return false;
        }
        let Some(spec) = context
            .registry
            .native_compilation_for_original_registration(&target.command, &words, 1, dialect)
        else {
            return false;
        };
        let dependencies =
            super::compiled_invocation::compiler_dependencies(spec, &target, state, context);
        if dependencies.is_none() && spec.compiler_hook_presence(dialect) != Some(false) {
            return false;
        }
        let effects = spec.original_argument_name_effects_in_context(
            &words,
            1,
            Some(dialect),
            context.compilation(),
        );
        if !append_effects(effects, &words, pending, state, context.compilation()) {
            return false;
        }
    }
    true
}

fn append_effects(
    effects: NativeOriginalCompilerNameEffects,
    words: &NativeCompilerWords<'_>,
    pending: &mut Vec<ScriptVisit>,
    state: &ModuleCommandBindings,
    compilation: NativeCompilationContext,
) -> bool {
    match effects {
        NativeOriginalCompilerNameEffects::Preserved => true,
        NativeOriginalCompilerNameEffects::FixedLookup(lookup) => {
            super::compiled_invocation::original_fixed_compiler_lookup_preserves_names(
                state,
                lookup,
                state
                    .baseline
                    .execution_name_policy
                    .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe),
            )
        }
        NativeOriginalCompilerNameEffects::FixedLookupThenVisits { lookup, visits } => {
            super::compiled_invocation::original_fixed_compiler_lookup_preserves_names(
                state,
                lookup,
                state
                    .baseline
                    .execution_name_policy
                    .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe),
            ) && append_visits(words, visits, pending, state, compilation)
        }
        NativeOriginalCompilerNameEffects::Visits(visits) => {
            append_visits(words, visits, pending, state, compilation)
        }
        NativeOriginalCompilerNameEffects::Unknown => false,
    }
}

fn append_visits(
    words: &NativeCompilerWords<'_>,
    visits: Vec<NativeControlPreparationStep>,
    pending: &mut Vec<ScriptVisit>,
    state: &ModuleCommandBindings,
    compilation: NativeCompilationContext,
) -> bool {
    use NativeControlPreparationStep as Visit;
    let Some(first) = words.original_words().first() else {
        return false;
    };
    for visit in visits {
        match visit {
            Visit::Script {
                operand,
                span,
                context,
            }
            | Visit::SpeculativeScript {
                operand,
                span,
                context,
            } => {
                // Changed braced continuations or expansion child geometry need
                // a separate produced-script mapping; source equality is exact.
                let NativeCompilerWordOperand::Original(index) = operand else {
                    return false;
                };
                let Some(value) = words.literal(index) else {
                    return false;
                };
                if words.original_literal_extent(index, 0..value.len()) != Some(span) {
                    return false;
                }
                let Some(compilation) = context.entered_context(compilation) else {
                    return false;
                };
                pending.push(ScriptVisit {
                    image: first.image().clone(),
                    span,
                    config: first.config(),
                    compilation,
                });
            }
            Visit::Word(NativeCompilerWordOperand::Original(index)) => {
                let Some(word) = words.original_words().get(index) else {
                    return false;
                };
                for component in word.executable_parts().all_parts() {
                    match component.part {
                        ExecutablePart::Command { body } => pending.push(ScriptVisit {
                            image: word.image().clone(),
                            span: body,
                            config: word.config(),
                            compilation,
                        }),
                        ExecutablePart::ParseError(_) | ExecutablePart::Expression { .. } => {
                            return false;
                        }
                        ExecutablePart::Text(_) | ExecutablePart::Variable { .. } => {}
                    }
                }
            }
            Visit::Expression(operand) => {
                if !append_expression_visits(words, &operand, first, pending, state, compilation) {
                    return false;
                }
            }
            Visit::Word(NativeCompilerWordOperand::LiteralExpansion { .. })
            | Visit::BooleanProbe(_)
            | Visit::DeclareLocal(_)
            | Visit::DeclareAnonymousLocal
            | Visit::Literal(_)
            | Visit::Integer(_)
            | Visit::List(_) => {}
        }
    }
    true
}

fn append_expression_visits(
    words: &NativeCompilerWords<'_>,
    operand: &NativeCompilerWordOperand,
    first: &NativeWord,
    pending: &mut Vec<ScriptVisit>,
    state: &ModuleCommandBindings,
    compilation: NativeCompilationContext,
) -> bool {
    let Some(dialect) = state.baseline.compilation_dialect() else {
        return false;
    };
    let Ok(program) = tcl_registry::native_expression_program::prepare_native_expression_program(
        words, operand, dialect,
    ) else {
        return false;
    };
    if !expression_compiler_names_preserved(&program, dialect, state) {
        return false;
    }
    let Some(scripts) = program.original_command_substitutions() else {
        return false;
    };
    for script in scripts {
        // The checked program owns this entire original operand.
        // A bracket child inherits only its unchanged source body,
        // not a produced value, runtime frame or inline licence.
        let Some(bytes) = program.source.get(script.as_range()) else {
            return false;
        };
        if bytes.first() != Some(&b'[') || bytes.last() != Some(&b']') {
            return false;
        }
        let Some(start) = program
            .span
            .start()
            .checked_add(script.start())
            .and_then(|start| start.checked_add(1))
        else {
            return false;
        };
        let Some(end) = script
            .end()
            .checked_sub(1)
            .and_then(|end| program.span.start().checked_add(end))
        else {
            return false;
        };
        if start > end {
            return false;
        }
        pending.push(ScriptVisit {
            image: first.image().clone(),
            span: Span::new(start, end),
            config: first.config(),
            compilation,
        });
    }
    true
}

fn expression_compiler_names_preserved(
    program: &tcl_registry::native_expression_program::NativeExpressionProgram,
    dialect: tcl_native_model::InvocationDialect,
    state: &ModuleCommandBindings,
) -> bool {
    // naming.expression.compiler-function-name-literals
    // docs/design/analysis/name-resolution-proofs/expression-compiler-function-name-literals.md
    use tcl_registry::native_expression_program::NativeExpressionCompilerNameEffects as Effects;
    match program.compiler_name_effects(dialect) {
        Effects::CallFree => true,
        Effects::RegistersCommandLiterals => {
            !state.has_opaque_domain()
                && state.command_observers.is_quiet()
                && lookup_has_no_callbacks(state)
                && state.ordinary_literal_pool.as_ref().is_some_and(
                    super::literal_object_pool::SourceOrdinaryLiteralPool::effects_current,
                )
        }
        Effects::Unknown => false,
    }
}
