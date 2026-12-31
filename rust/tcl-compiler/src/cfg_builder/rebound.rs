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

//! The variable effects of a builtin reached under another name.
//!
//! The registry answers for a command by its spelling. After `rename incr
//! add`, `interp alias {} put {} set x` or `rename incr lassign`, the
//! spelling at the call is not the command that runs, so the names it reads
//! and writes are asked of the builtin the module's bindings reach, with the
//! words an alias supplies ahead of the written ones.

use tcl_lexer::LexerConfig;
use tcl_registry::{ArgRole, CommandRegistry, InvocationWords, Traits};

use crate::command_binding::ModuleCommandBindings;
use crate::dynamic_names::Commands;
use crate::dynamic_names::DynamicNameBarrier;
use crate::ir::ExecutionNamespace;
use crate::ir_helpers::CommandWord;

/// The builtins one written command may run in its place.
pub(super) struct ReboundCommand {
    /// Each builtin's own invocation: its name, the words an alias prepends,
    /// then the written words.
    invocations: Vec<Vec<CommandWord>>,
    /// Another command may run instead, so no write here is sure to happen.
    uncertain: bool,
}

/// What the commands a statement reaches under another name do to its
/// variables.
#[derive(Default)]
pub(super) struct ReboundEffects {
    /// Places one of them writes or unbinds.
    pub(super) defs: Vec<String>,
    /// Places whose earlier value one of them may observe. Kept apart from
    /// the statement's own reads: `info exists`, `append` and a write that
    /// may not happen all accept an unset place, so none is a read before
    /// set.
    pub(super) reads: Vec<String>,
    /// Places a certain one of them reads and raises on when unset, as `set
    /// n` does.
    pub(super) required_reads: Vec<String>,
    /// Names one of them computes.
    pub(super) barrier: DynamicNameBarrier,
    /// One of them writes a place that cannot be named.
    pub(super) opaque: bool,
    /// One of them runs a script in this frame that nothing has read.
    pub(super) runs_script: bool,
}

/// The builtins `words` runs where the bindings reach another command than
/// the one `known` names, which the caller already answers for. `None` when
/// it runs that command, or no builtin.
pub(super) fn rebound_command(
    bindings: &ModuleCommandBindings,
    namespace: &ExecutionNamespace,
    words: &[CommandWord],
    known: &str,
) -> Option<ReboundCommand> {
    let (head, arguments) = words.split_first()?;
    let written = head.literal()?;
    let namespace = namespace.for_head(written)?;
    let targets = bindings.targets(written, namespace);
    let known = tcl_syntax::naming::normalise_qualified_name(known);
    let is_known = |target: &crate::command_binding::ResolvedCommandTarget| {
        target.registry_backed
            && target.prepended.is_empty()
            && tcl_syntax::naming::normalise_qualified_name(&target.command) == known
    };
    if targets
        .iter()
        .all(|target| is_known(target) || bindings.is_unbound_fallback(written, namespace, target))
    {
        return None;
    }
    let uncertain =
        targets.len() > 1 || bindings.target_resolution_may_be_unknown(written, namespace);
    let invocations = targets
        .into_iter()
        .filter(|target| target.registry_backed)
        .map(|target| {
            std::iter::once(target.command)
                .chain(target.prepended)
                .map(CommandWord::braced)
                .chain(arguments.iter().cloned())
                .collect()
        })
        .collect();
    Some(ReboundCommand {
        invocations,
        uncertain,
    })
}

impl ReboundCommand {
    /// Whether it may be a builtin, not only a procedure, whose effects its
    /// summary states.
    pub(super) fn may_be_a_builtin(&self) -> bool {
        self.uncertain || !self.invocations.is_empty()
    }
}

impl ReboundEffects {
    /// Add the effects of `command`, which control flow inside the statement
    /// may skip when `may_skip`.
    pub(super) fn add(
        &mut self,
        command: &ReboundCommand,
        may_skip: bool,
        commands: Commands<'_>,
        config: LexerConfig,
    ) {
        let registry = commands.registry;
        let writes =
            crate::ir_helpers::variable_write_effects_from_commands(&command.invocations, registry);
        let (tolerant, required): (Vec<_>, Vec<_>) = command
            .invocations
            .iter()
            .partition(|words| command.uncertain || tolerates_absent_read(words, registry));
        let reads = crate::ir_helpers::variable_read_effects_from_commands(tolerant, registry);
        extend_unique(
            &mut self.required_reads,
            crate::ir_helpers::variable_read_effects_from_commands(required, registry).names,
        );
        self.opaque |= writes.opaque;
        if may_skip || command.uncertain {
            extend_unique(&mut self.reads, writes.names.iter().cloned());
        }
        extend_unique(&mut self.defs, writes.names);
        extend_unique(
            &mut self.reads,
            writes
                .read_names
                .into_iter()
                .chain(writes.computed_key_reads)
                .chain(reads.names),
        );
        for words in &command.invocations {
            self.barrier = self.barrier.union(crate::dynamic_names::invocation_barrier(
                words, commands, config,
            ));
            // The builtin may substitute a braced word itself, as an
            // expression, a template or a script.
            let text = text_arguments(words, registry);
            for (_, word) in words
                .iter()
                .skip(1)
                .enumerate()
                .filter(|(index, word)| word.braced_literal && !text.contains(index))
            {
                extend_unique(
                    &mut self.reads,
                    crate::var_refs::vars_in_word(&word.text, registry),
                );
            }
            self.runs_script |= runs_script_in_frame(words, command.uncertain, registry);
        }
    }

    /// Observe each of `names`, which the written command would write, where
    /// no builtin reached in its place does: the store before it is live.
    pub(super) fn observe_unless_written(&mut self, names: &[String]) {
        let kept = names.iter().filter(|name| !self.defs.contains(name));
        extend_unique(&mut self.reads, kept.cloned().collect::<Vec<_>>());
    }

    /// Observe each place written here that `words` also substitute, which
    /// they do before the command runs.
    pub(super) fn observe_own_operands(
        &mut self,
        words: &[CommandWord],
        registry: &CommandRegistry,
    ) {
        for word in words.iter().filter(|word| word.substituted) {
            let operands = crate::var_refs::vars_in_word(&word.text, registry);
            extend_unique(
                &mut self.reads,
                operands.into_iter().filter(|name| self.defs.contains(name)),
            );
        }
    }
}

/// Whether what the invocation `words` reads by name may be unset.
fn tolerates_absent_read(words: &[CommandWord], registry: &CommandRegistry) -> bool {
    let Some((head, arguments)) = words.split_first() else {
        return false;
    };
    let arguments: Vec<_> = arguments.iter().map(CommandWord::invocation_word).collect();
    registry
        .resolve_structured_invocation(
            InvocationWords::structured(head.invocation_word(), &arguments),
            registry.own_surface_query(),
        )
        .resolved()
        .is_none_or(|call| {
            call.semantics
                .traits
                .intersects(Traits::TOLERATES_ABSENT_VAR_READ | Traits::DESTROYS_VARIABLE)
                || crate::existence_query::kind_of(call.semantics.operation).is_some()
        })
}

/// The arguments that the invocation `words` takes as text: every one of a
/// command's that Tcl does not have, which its handler looks up by name, and
/// of a package's command those that no role marks as code, as `makeFile
/// {puts $x} f` has.
fn text_arguments(words: &[CommandWord], registry: &CommandRegistry) -> Vec<usize> {
    let Some(head) = words.first().and_then(CommandWord::literal) else {
        return Vec::new();
    };
    let Some(spec) = registry.get(head) else {
        return Vec::new();
    };
    if spec.traits.contains(Traits::UNRESOLVED_COMMAND_HANDLER) {
        return (0..words.len() - 1).collect();
    }
    if !spec.is_namespace_exported {
        return Vec::new();
    }
    let spellings: Vec<&str> = words[1..]
        .iter()
        .map(|word| word.literal().unwrap_or_default())
        .collect();
    let code: Vec<usize> = [
        ArgRole::Body,
        ArgRole::Expr,
        ArgRole::OpaqueScript,
        ArgRole::LambdaLiteral,
        ArgRole::CommandPrefix,
    ]
    .into_iter()
    .flat_map(|role| registry.arg_indices_for_role(head, &spellings, role))
    .collect();
    (0..spellings.len())
        .filter(|index| !code.contains(index))
        .collect()
}

/// Whether the invocation `words` runs one of its words as code in the frame
/// it is called from that nothing has read: a script, and an expression too
/// when the command is `uncertain`, since the substitution walk reads one
/// only for a command it can name.
fn runs_script_in_frame(
    words: &[CommandWord],
    uncertain: bool,
    registry: &CommandRegistry,
) -> bool {
    let Some(head) = words.first().and_then(CommandWord::literal) else {
        return false;
    };
    let spellings: Vec<&str> = words[1..]
        .iter()
        .map(|word| word.literal().unwrap_or_default())
        .collect();
    let bodies = registry.arg_indices_for_role(head, &spellings, ArgRole::Body);
    registry
        .arg_indices_evaluated_in_frame(head, &spellings)
        .iter()
        .any(|index| uncertain || bodies.contains(index))
}

fn extend_unique(names: &mut Vec<String>, more: impl IntoIterator<Item = String>) {
    for name in more {
        if !names.contains(&name) {
            names.push(name);
        }
    }
}
