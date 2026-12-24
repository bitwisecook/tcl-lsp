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

//! Reached file evaluation through an exact driver-attested loader.

use super::{
    Arc, ModuleCommandBindings, SourceCommandBindings, SourceExecutionContext,
    SourceNativeInvocation, SourceOutcomes, opaque_source_invocation,
};
use tcl_native_model::source_file::SourceFileSelection;
use tcl_registry::NativeCompiledBodySelection;
use tcl_registry::completion::CompletionCode;
use tcl_registry::completion_route::InvocationCompletionRoute as Route;

impl SourceCommandBindings {
    /// Evaluate a trusted module's whole script at the global level under its
    /// own source origin, restoring the caller's origin on every outcome.
    fn walk_module_script(
        &mut self,
        script: &tcl_names::origin::ExecutedScriptSource,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
        compilation: Option<tcl_registry::native_compilation::NativeCompilationContext>,
    ) -> SourceOutcomes {
        let previous_origin = state
            .current_source_origin
            .replace(Arc::clone(&script.origin));
        let control = context
            .control
            .with_realm(tcl_dialect::model::InvocationRealm::InterpreterRuntime);
        let mut evaluated = self.walk_source_image(
            &script.text,
            script.base(),
            state,
            &SourceExecutionContext {
                control: match compilation {
                    Some(compilation) => control.with_compilation(compilation),
                    None => control,
                },
                compilation_snapshot: None,
                selected_compilation: None,
                original_variable_compilation: None,
                depth: context.depth + 1,
                ..context
            },
        );
        evaluated.restore_source_origin(previous_origin.as_ref());
        evaluated
    }

    /// The stock `unknown` handler runs once argv is evaluated, so a loaded
    /// definition is in place before the call dispatches.
    pub(super) fn autoload_dispatch_head(
        &mut self,
        input: super::SourceCommandInput<'_>,
        state: &mut ModuleCommandBindings,
        context: &SourceExecutionContext<'_>,
    ) {
        if state
            .baseline
            .trusted_source_modules
            .iter()
            .all(|loader| loader.autoload.is_empty())
        {
            return;
        }
        let Some(crate::registry_invocation::EffectiveInvocationWord::Literal(head)) =
            input.effective.first()
        else {
            return;
        };
        // An indexed command of the caller's own namespace is found before a
        // global one, wherever the files that define them are sourced.
        let own = tcl_syntax::naming::qualify(context.namespace, head);
        let rooted = tcl_registry::rooted_command_descriptor_label(head);
        let nearer = own != rooted
            && state
                .baseline
                .trusted_source_modules
                .iter()
                .any(|loader| loader.autoload.contains(&own));
        let Some(binding) = Self::prepare_original_source_binding(
            input.words,
            input.segment.span.start(),
            state,
            context,
        ) else {
            return;
        };
        let absent = binding.may_be_absent && binding.targets.is_empty();
        let loaded = (nearer && binding.targets.iter().all(|target| target.command != own))
            .then(|| self.autoload_command(head, &own, state, context))
            .flatten()
            .or_else(|| {
                absent
                    .then(|| self.autoload_command(head, &rooted, state, context))
                    .flatten()
            });
        if let Some(loaded) = loaded {
            *state = *loaded;
        }
        // `oo::define CLS` needs the file that creates the class.
        if context.registry.member_definition_grammar(head).is_some()
            && let Some(crate::registry_invocation::EffectiveInvocationWord::Literal(target)) =
                input.effective.get(1)
        {
            let namespace = context.namespace_identity();
            let current = super::source_binding_projection(state, target, &namespace);
            if current.may_be_absent && current.targets.is_empty() {
                let rooted = tcl_registry::rooted_command_descriptor_label(target);
                let own = tcl_syntax::naming::qualify(context.namespace, target);
                let loaded = self
                    .autoload_command(target, &own, state, context)
                    .or_else(|| self.autoload_command(target, &rooted, state, context));
                if let Some(loaded) = loaded {
                    *state = *loaded;
                }
            }
        }
    }

    /// `auto_load` for a command: the stock `unknown` handler sources the one
    /// file an index maps the name to, then the call is retried. Only a load
    /// that completes normally and defines the name is taken; anything else
    /// leaves the call as it was.
    fn autoload_command(
        &mut self,
        head: &str,
        indexed: &str,
        state: &ModuleCommandBindings,
        context: &SourceExecutionContext<'_>,
    ) -> Option<Box<ModuleCommandBindings>> {
        if state.has_opaque_domain()
            || state.baseline.native_entry.is_some()
            || state.loader_handler_unknown
            || !state.unknown_handler_is_original()
        {
            return None;
        }
        let namespace = context.namespace_key.cloned().unwrap_or_else(|| {
            tcl_names::namespace::SourceNamespaceKey::authored(context.namespace)
        });
        let mut loaders = state
            .baseline
            .trusted_source_modules
            .iter()
            .filter(|loader| loader.autoload.iter().any(|name| name == indexed));
        let loader = loaders.next()?.clone();
        if loaders.next().is_some()
            || state
                .current_source_origin
                .as_ref()
                .is_some_and(|origin| origin == &loader.source.origin)
        {
            return None;
        }
        let mut branch = super::boxed_source_branch(state);
        let evaluated = self.walk_module_script(&loader.source, &mut branch, *context, None);
        let defined = evaluated.normal?;
        let after = super::source_binding_projection(&defined, head, &namespace);
        (!after.unknown && !after.may_be_absent && !after.targets.is_empty()).then_some(defined)
    }

    pub(super) fn walk_selected_source_file(
        &mut self,
        native: SourceNativeInvocation<'_>,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> SourceOutcomes {
        let arguments = native.invocation.arguments();
        let operands = match tcl_registry::source_file::select(arguments) {
            SourceFileSelection::Selected(operands) => operands,
            SourceFileSelection::Invalid => {
                return SourceOutcomes::invocation(state, Route::Tcl(CompletionCode::Error));
            }
            SourceFileSelection::Unknown => return opaque_source_invocation(state),
        };
        let Some(dialect) = arguments.dialect() else {
            return opaque_source_invocation(state);
        };
        let Some(path) = arguments.literal_at(operands.path_at) else {
            return opaque_source_invocation(state);
        };
        let encoding = match operands.encoding_at {
            Some(index) => match arguments.literal_at(index) {
                Some(encoding) => Some(encoding),
                None => return opaque_source_invocation(state),
            },
            None => None,
        };
        if state.loader_handler_unknown {
            return opaque_source_invocation(state);
        }
        let mut loaders = state
            .baseline
            .trusted_source_modules
            .iter()
            .filter(|loader| loader.matches_selected_file(path, encoding, dialect));
        let Some(loader) = loaders.next() else {
            return opaque_source_invocation(state);
        };
        if loaders.any(|alternative| alternative != loader) {
            return opaque_source_invocation(state);
        }
        let script = loader.source.clone();
        let Some(spec) = native.compilation_spec else {
            return opaque_source_invocation(state);
        };
        let compilation =
            spec.body_context(state.baseline.compilation_dialect(), context.compilation());
        let evaluated = self.walk_module_script(&script, state, context, Some(compilation));
        let mut outcomes = SourceOutcomes::default();
        if let Some(normal) = &evaluated.normal {
            outcomes.add_with_result(
                Route::Tcl(CompletionCode::Ok),
                normal,
                evaluated.normal_value.as_ref(),
            );
        }
        for (route, branch) in &evaluated.abrupt {
            outcomes.add_with_result(
                tcl_registry::source_file::completion_route(dialect, *route),
                branch,
                evaluated.result_for(*route),
            );
        }
        outcomes.publish(state);
        outcomes
    }
}
