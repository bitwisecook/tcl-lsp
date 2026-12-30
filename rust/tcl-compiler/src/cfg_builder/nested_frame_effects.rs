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

//! What code a command runs in another frame does to the names of this one.
//!
//! A lambda (`apply {{} {upvar 1 n x; incr x}}`), a command prefix (`lsort
//! -command cmp`), and the body of an `uplevel #N` or a `namespace eval` each
//! run in a frame of their own or a selected one. Inside `[…]` no statement
//! stands for them, so their effects are stated here: the names they may read
//! or write where the text spells them, and otherwise that the code may touch
//! any name.

use tcl_registry::frame_effect::{FrameArgLayout, FrameLevel};
use tcl_registry::{ArgRole, InvocationArguments, ScriptTiming, Traits};

use super::CfgBuilder;
use super::called_bodies::{called_prefixes, spellings};
use super::upvar_info::ComputedCommand;
use crate::ir::Statement;
use crate::ir_helpers::{
    CommandWord, statement_command_words, text_command_substitutions, tokenise_command_words,
};

/// The names of this frame that code run in other frames may touch.
#[derive(Default)]
pub(super) struct NestedFrameEffects {
    pub(super) names: Vec<String>,
    /// Those among them that a callback writes in this frame itself.
    pub(super) written_here: Vec<String>,
    /// The code may touch a name it does not spell.
    pub(super) unseen: bool,
}

/// The frame a nested script runs in, seen from the frame it is written in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScriptFrame {
    /// A new one, whose caller is this frame (a lambda's body).
    Own,
    /// The global one, or one of a namespace.
    Global,
    /// One that may be this frame.
    Selected,
}

impl CfgBuilder<'_> {
    /// What the code the substituted command `words` runs in other frames
    /// does to this one.
    pub(super) fn nested_frame_effects(&self, words: &[CommandWord]) -> NestedFrameEffects {
        let mut effects = NestedFrameEffects::default();
        self.add_nested_frame_effects(words, &mut effects, 0);
        effects
    }

    fn add_nested_frame_effects(
        &self,
        words: &[CommandWord],
        effects: &mut NestedFrameEffects,
        depth: u32,
    ) {
        if effects.unseen {
            return;
        }
        if crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            effects.unseen = true;
            return;
        }
        // A computed head is unseen code already.
        let Some(namespace) = words
            .first()
            .and_then(CommandWord::literal)
            .and_then(|head| self.invocation_namespace.for_head(head))
        else {
            return;
        };
        self.command_bindings.for_each_resolved_command_words(
            words,
            namespace,
            |target, invocation| {
                if !target.registry_backed {
                    return;
                }
                let head = target.command.as_str();
                let arguments = invocation.arguments();
                self.add_lambda_effects(head, arguments, effects, depth);
                self.add_prefix_effects(head, arguments, effects, depth);
                self.add_body_effects(head, arguments, effects, depth);
            },
        );
    }

    fn add_lambda_effects(
        &self,
        head: &str,
        arguments: InvocationArguments<'_>,
        effects: &mut NestedFrameEffects,
        depth: u32,
    ) {
        for index in
            self.registry
                .arg_indices_for_role(head, &spellings(arguments), ArgRole::LambdaLiteral)
        {
            let Some(lambda) = arguments.literal_at(index) else {
                effects.unseen = true;
                return;
            };
            // Any other list raises before a body runs.
            if let Ok(elements) = tcl_syntax::list::split_list_in(lambda, self.config.escapes)
                && let Some(body) = elements.get(1)
            {
                self.add_script_effects(body, ScriptFrame::Own, effects, depth);
            }
        }
    }

    /// A prefix's command runs one frame below this one, as a called
    /// procedure does, or, in a coroutine, above the global frame.
    fn add_prefix_effects(
        &self,
        head: &str,
        arguments: InvocationArguments<'_>,
        effects: &mut NestedFrameEffects,
        depth: u32,
    ) {
        let (prefixes, computed) = called_prefixes(self.registry, head, arguments);
        effects.unseen |= computed;
        for prefix in prefixes {
            if prefix.at_global_frame() {
                let script = prefix.script();
                self.add_script_effects(&script, ScriptFrame::Global, effects, depth);
                // A script among its words (`coroutine c eval {puts $n}`) runs
                // in the global frame too.
                let names = crate::var_refs::names_after_dollars(&script).map(str::to_owned);
                self.touch(names, ScriptFrame::Global, effects);
                continue;
            }
            for words in tokenise_command_words(&prefix.script(), self.config) {
                self.add_call_effects(&words, ScriptFrame::Selected, effects);
                self.add_nested_frame_effects(&words, effects, depth + 1);
            }
        }
    }

    fn add_body_effects(
        &self,
        head: &str,
        arguments: InvocationArguments<'_>,
        effects: &mut NestedFrameEffects,
        depth: u32,
    ) {
        let words = spellings(arguments);
        let selected = self
            .registry
            .frame_effect(head)
            .filter(|spec| spec.layout == FrameArgLayout::ScriptInSelectedFrame);
        if let Some(spec) = selected {
            let (level, script) = spec.resolve_in(&words, self.registry);
            let frame = match level {
                FrameLevel::Absolute(0) => ScriptFrame::Global,
                FrameLevel::Absolute(_) => ScriptFrame::Selected,
                // The frame is above this one, or its body is read as this
                // one's.
                FrameLevel::Relative(_) => return,
                FrameLevel::Dynamic => {
                    effects.unseen = true;
                    return;
                }
            };
            let start = words.len() - script.len();
            if (start..words.len()).all(|index| arguments.literal_at(index).is_some()) {
                self.add_script_effects(&script.join(" "), frame, effects, depth);
            } else {
                effects.unseen = true;
            }
            return;
        }
        let surface = self.registry.own_surface_query();
        if self
            .registry
            .invocation_traits(head, &words, surface)
            .intersects(Traits::DEFINES_PROCEDURE | Traits::BODY_RUNS_IN_OWN_FRAME)
        {
            return;
        }
        let plain = self.registry.plain_body_arg_indices(head, &words);
        let joins = self
            .registry
            .invocation_traits(head, &words, surface)
            .contains(Traits::SCRIPT_CONCATENATES_ARGS);
        for index in self
            .registry
            .arg_indices_for_role(head, &words, ArgRole::Body)
        {
            if plain.contains(&index)
                || self.registry.script_timing(head, &words, index, surface)
                    != Some(ScriptTiming::SameInvocation)
            {
                continue;
            }
            // `namespace eval :: set n 5`
            let end = if joins { words.len() } else { index + 1 };
            if (index..end).all(|at| arguments.literal_at(at).is_some()) {
                let script = words[index..end].join(" ");
                self.add_script_effects(&script, ScriptFrame::Global, effects, depth);
            } else {
                effects.unseen = true;
            }
            if joins {
                break;
            }
        }
    }

    fn add_script_effects(
        &self,
        script: &str,
        frame: ScriptFrame,
        effects: &mut NestedFrameEffects,
        depth: u32,
    ) {
        let found = text_command_substitutions(&format!("[{script}]"), self.registry);
        effects.unseen |= found.opaque;
        let refs = crate::var_refs::scan_var_ref_forms_with_config(script, self.config);
        self.touch(refs, frame, effects);
        for words in found.all_commands() {
            self.add_call_effects(words, frame, effects);
            self.add_nested_frame_effects(words, effects, depth + 1);
        }
    }

    /// What the call `words` made in `frame` does to this frame.
    fn add_call_effects(
        &self,
        words: &[CommandWord],
        frame: ScriptFrame,
        effects: &mut NestedFrameEffects,
    ) {
        let Some(head) = words.first().and_then(CommandWord::literal) else {
            effects.unseen = true;
            return;
        };
        let commands = [words.to_vec()];
        let global = self.global_effects_from_commands(&commands);
        effects.unseen |= global.opaque_global_frame;
        self.touch(
            global.names.into_iter().chain(global.observed),
            ScriptFrame::Global,
            effects,
        );
        if self.called.proc_params.contains_key(head) {
            effects.unseen |= self.reaches_past_its_caller(head);
            if frame != ScriptFrame::Own {
                let called = self.upvar_effects_from_commands(&commands);
                effects.unseen |= called.opaque_arguments
                    || called.frame_barrier != crate::dynamic_names::DynamicNameBarrier::default();
                if frame == ScriptFrame::Selected {
                    effects.written_here.extend(called.defs.iter().cloned());
                }
                self.touch(called.defs, frame, effects);
            }
            return;
        }
        let selects = self
            .registry
            .frame_effect(head)
            .is_some_and(|spec| spec.layout != FrameArgLayout::ScriptInCurrentFrame);
        let links = self
            .registry
            .get(head)
            .is_some_and(|spec| spec.traits.contains(Traits::CREATES_SCOPE_ALIAS));
        if selects || links {
            effects.unseen = true;
            return;
        }
        let writes =
            crate::ir_helpers::variable_write_effects_from_commands(&commands, self.registry);
        let reads =
            crate::ir_helpers::variable_read_effects_from_commands(&commands, self.registry);
        effects.unseen |= frame != ScriptFrame::Own && (writes.opaque || reads.opaque);
        self.touch(
            writes
                .names
                .into_iter()
                .chain(writes.read_names)
                .chain(reads.names),
            frame,
            effects,
        );
    }

    /// Add those of `names`, used in `frame`, that may be names of this frame.
    fn touch(
        &self,
        names: impl IntoIterator<Item = String>,
        frame: ScriptFrame,
        effects: &mut NestedFrameEffects,
    ) {
        for name in names {
            let reaches = match frame {
                ScriptFrame::Own => name.contains("::"),
                ScriptFrame::Global => self.outer_write_reaches(&name),
                ScriptFrame::Selected => true,
            };
            let local = name
                .strip_prefix("::")
                .filter(|local| !self.is_proc_body && !local.contains("::"));
            for name in local.into_iter().chain([name.as_str()]) {
                if reaches && !effects.names.iter().any(|known| known == name) {
                    effects.names.push(name.to_owned());
                }
            }
        }
    }

    /// Whether the procedure `name` selects a frame beyond its caller's.
    fn reaches_past_its_caller(&self, name: &str) -> bool {
        self.called
            .upvar_procs
            .get(name)
            .is_some_and(|info| !info.beyond_caller.is_empty())
    }

    /// Whether the call `stmt` applies a lambda that may touch a name of this
    /// frame no summary states: a computed one, or one that links a computed
    /// name or calls a procedure that reaches past its caller.
    pub(super) fn applies_an_unread_lambda(&self, stmt: &Statement) -> bool {
        self.applies_a_lambda_where(stmt, &|words| self.links_past_the_text(words))
    }

    /// Whether `stmt` applies a lambda that evaluates text a value gives
    /// (`apply {{c} {expr $c}} $code`), which may name any variable of the
    /// frames above it.
    pub(super) fn applies_a_lambda_evaluating_text(&self, stmt: &Statement) -> bool {
        self.applies_a_lambda_where(stmt, &|words| {
            self.evaluates_text_in_another_frame(words)
                || self.command_reaches_unseen(
                    &self.command_bindings,
                    words,
                    ComputedCommand::InText,
                    1,
                )
        })
    }

    /// Whether `stmt` applies a lambda that is computed, or that runs a command
    /// whose words are `found`.
    fn applies_a_lambda_where(
        &self,
        stmt: &Statement,
        found: &dyn Fn(&[CommandWord]) -> bool,
    ) -> bool {
        let Some(words) = statement_command_words(stmt) else {
            return false;
        };
        let Some(head) = words.first().and_then(CommandWord::literal) else {
            return false;
        };
        let arguments: Vec<&str> = words[1..]
            .iter()
            .map(|word| word.literal().unwrap_or_default())
            .collect();
        self.registry
            .arg_indices_for_role(head, &arguments, ArgRole::LambdaLiteral)
            .into_iter()
            .filter_map(|index| words.get(index + 1))
            .any(|word| {
                let Some(lambda) = word.literal() else {
                    return true;
                };
                let Ok(elements) = tcl_syntax::list::split_list_in(lambda, self.config.escapes)
                else {
                    return false;
                };
                elements.get(1).is_some_and(|body| {
                    text_command_substitutions(&format!("[{body}]"), self.registry)
                        .all_commands()
                        .any(|words| found(words))
                })
            })
    }

    fn links_past_the_text(&self, words: &[CommandWord]) -> bool {
        let Some(head) = words.first().and_then(CommandWord::literal) else {
            return false;
        };
        self.reaches_past_its_caller(head)
            || (self
                .registry
                .frame_effect(head)
                .is_some_and(|spec| spec.layout == FrameArgLayout::AliasPairs)
                && words[1..].iter().any(|word| word.literal().is_none()))
    }
}
