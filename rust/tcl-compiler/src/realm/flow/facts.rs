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
//! What the registry says of a statement. A body is read again at every call,
//! so each answer is kept.

use std::cell::OnceCell;
use std::rc::Rc;

use tcl_registry::registry::ExactInvocationCompletion;
use tcl_registry::{ArgRole, StateTransitions, Traits};

use super::Scan;
use crate::alias::command_table_transitions;
use crate::segmenter::SegmentedCommand;

/// How many words of a statement may come before a script that the rest of
/// its words make together.
const MAX_BEFORE: usize = 8;

/// What a statement registers or runs besides its clauses and bodies.
#[derive(Default)]
pub(super) struct Registers {
    /// The arguments that are scripts.
    pub(super) scripts: Vec<usize>,
    /// The first argument of a script that several words make together.
    pub(super) joined: Option<usize>,
    /// Its last argument is text that it substitutes.
    pub(super) substitutes: bool,
    /// It only gives a command a name.
    pub(super) only_binds: bool,
}

impl Registers {
    pub(super) const fn is_empty(&self) -> bool {
        self.scripts.is_empty() && self.joined.is_none() && !self.substitutes
    }
}

#[derive(Default)]
pub(super) struct Facts {
    transitions: Option<Rc<StateTransitions>>,
    /// The command that the rest is about.
    resolved: String,
    completion: OnceCell<Option<ExactInvocationCompletion>>,
    registers: Option<Rc<Registers>>,
}

impl Scan<'_> {
    /// The facts of `seg`. The scan keeps every statement it reads, so its
    /// address names it.
    fn facts_of(&mut self, seg: &SegmentedCommand, resolved: &str) -> &mut Facts {
        let facts = self.facts.entry(std::ptr::from_ref(seg)).or_default();
        if facts.resolved != resolved {
            resolved.clone_into(&mut facts.resolved);
            facts.completion = OnceCell::new();
            facts.registers = None;
        }
        facts
    }

    /// What `seg` does to the command table as it is written.
    pub(super) fn transitions(&mut self, seg: &SegmentedCommand) -> Rc<StateTransitions> {
        let registry = self.registry;
        let facts = self.facts.entry(std::ptr::from_ref(seg)).or_default();
        let known = facts.transitions.get_or_insert_with(|| {
            Rc::new(command_table_transitions(
                registry,
                &seg.texts[0],
                seg.args(),
            ))
        });
        Rc::clone(known)
    }

    /// How `seg`, a call of `resolved`, always completes.
    pub(super) fn exact_completion(
        &mut self,
        seg: &SegmentedCommand,
        resolved: &str,
    ) -> Option<ExactInvocationCompletion> {
        let registry = self.registry;
        let facts = self.facts_of(seg, resolved);
        *facts.completion.get_or_init(|| {
            let args: Vec<&str> = seg.args().iter().map(String::as_str).collect();
            registry.exact_invocation_completion(resolved, &args, registry.own_surface_query())
        })
    }

    pub(super) fn registers(&mut self, seg: &SegmentedCommand, resolved: &str) -> Rc<Registers> {
        if let Some(known) = &self.facts_of(seg, resolved).registers {
            return Rc::clone(known);
        }
        let args: Vec<&str> = seg.args().iter().map(String::as_str).collect();
        let found = Rc::new(self.find_registers(seg, resolved, &args));
        self.facts_of(seg, resolved).registers = Some(Rc::clone(&found));
        found
    }

    fn find_registers(&self, seg: &SegmentedCommand, resolved: &str, args: &[&str]) -> Registers {
        let surface = self.registry.own_surface_query();
        let words = self
            .registry
            .callback_script_indices(resolved, args, surface);
        // Such as the command that `lsort` compares with.
        let prefixes = self.registry.command_prefixes(resolved, args);
        let now = self.run_now(resolved, args);
        let traits = self.registry.invocation_traits(resolved, args, surface);
        // One such as `interp alias` runs nothing, one such as `coroutine` does.
        let only_binds = !traits.contains(Traits::INVOKES_TRAILING_WORDS)
            && command_table_transitions(self.registry, resolved, seg.args())
                .command_bindings()
                .next()
                .is_some();
        let last = words.iter().chain(&now).max().copied();
        let prefixes = prefixes.into_iter().map(|(word, _)| word);
        Registers {
            joined: self.joined_from(resolved, args, last),
            scripts: prefixes.chain(words).chain(now).collect(),
            substitutes: traits.contains(Traits::PERFORMS_SUBSTITUTION),
            only_binds,
        }
    }

    /// The first word of the script that a command such as `after` joins from
    /// several, of which `last` is the last one that is a script by itself.
    fn joined_from(&self, resolved: &str, args: &[&str], last: Option<usize>) -> Option<usize> {
        if args.len() < 3 {
            return None;
        }
        let surface = self.registry.own_surface_query();
        // With fewer words the last of them would be the script.
        let first = last.or_else(|| {
            (1..args.len().min(MAX_BEFORE) - 1).find(|&word| {
                let words = &args[..=word];
                let scripts = self
                    .registry
                    .callback_script_indices(resolved, words, surface);
                scripts.contains(&word)
            })
        });
        first.filter(|word| word + 1 < args.len())
    }

    /// The words that a command such as `time` runs as scripts at once, where
    /// it gives no frame for them.
    fn run_now(&self, resolved: &str, args: &[&str]) -> Vec<usize> {
        let surface = self.registry.own_surface_query();
        let framed = self.registry.get(resolved).is_none_or(|spec| {
            spec.frame_effect.is_some()
                || spec.definition_body.is_some()
                || self
                    .registry
                    .invocation_traits(resolved, args, surface)
                    .contains(Traits::BODY_RUNS_IN_OWN_FRAME)
        });
        if framed {
            return Vec::new();
        }
        self.registry
            .arg_indices_for_role(resolved, args, ArgRole::Body)
    }
}
