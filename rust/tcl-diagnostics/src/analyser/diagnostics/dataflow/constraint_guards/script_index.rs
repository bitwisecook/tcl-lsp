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

//! The document's index: its scopes, procedures and definers in the order they run.

use super::{
    Call, Certain, Definer, Guards, Index, Role, Scope, Sure, base, containers, identities,
    word_spans,
};
use std::rc::Rc;
use tcl_binding::var_scoping::{global_scope_alias_local_indices, scope_alias_local_indices};
use tcl_lexer::Span;
use tcl_registry::spec::CommandSpec;
use tcl_registry::symbol_def::DefinedSymbolKind;
use tcl_registry::{ArgRole, Traits};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_source::segment::SegmentedCommand;
use tcl_syntax::naming::{
    bareword_resolution_candidates, is_dynamic_word, is_qualified, key_holder_and_tail, qualify,
};

impl Guards<'_> {
    pub(super) fn index(&self) -> &Index {
        self.cache.index.get_or_init(|| {
            let mut index = Index::default();
            let end = u32::try_from(self.analyser.source.len()).unwrap_or(0);
            self.index_script(Span::new(0, end), None, &Rc::from("::"), 0, &mut index);
            index
        })
    }

    pub(super) fn role(
        &self,
        spec: Option<&CommandSpec>,
        head: &str,
        args: &[Span],
        texts: &[&str],
    ) -> Role {
        let has = |bit| spec.is_some_and(|spec| spec.traits.contains(bit));
        let constraint = spec
            .and_then(|spec| spec.defines_symbol)
            .filter(|symbol| symbol.kind == DefinedSymbolKind::Constraint);
        if let Some(symbol) = constraint {
            let value = symbol.requires_arg.map(usize::from);
            Role::Constraint(value.and_then(|value| args.get(value)).copied())
        } else if has(Traits::DEFINES_PROCEDURE) {
            Role::Procedure
        } else if has(Traits::DESTROYS_VARIABLE) {
            Role::Destroyer
        } else if self
            .registry
            .call_traits(head, texts)
            .contains(Traits::CONDITIONAL_VARIABLE_WRITE.union(Traits::FIRE_AND_FORGET_TEARDOWN))
        {
            Role::Reducer
        } else {
            Role::Other
        }
    }

    /// Whether `head args` is certain to write what it names, and reads none of
    /// what that held.
    pub(super) fn overwrites(&self, spec: Option<&CommandSpec>, head: &str, args: &[&str]) -> bool {
        let Some(spec) = spec else {
            return false;
        };
        let traits = self.registry.call_traits(head, args);
        !traits.contains(Traits::READS_BEFORE_WRITE)
            && args.len() > 1
            && (traits.contains(Traits::UNCONDITIONAL_VARIABLE_WRITE)
                || (spec.assigns_variable_at.is_some() && spec.subcommands.is_empty()))
    }

    pub(super) fn loops(&self, head: &str, args: &[&str]) -> bool {
        let names = self
            .registry
            .arg_indices_for_role(head, args, ArgRole::LoopVarList);
        !names.is_empty()
    }

    /// Record the variables `head args`, at `at`, makes `namespace`'s own.
    fn declare(&self, head: &str, args: &[String], namespace: &str, at: u32, out: &mut Index) {
        let globals = global_scope_alias_local_indices(self.registry, head, args);
        let own = scope_alias_local_indices(self.registry, head, args)
            .into_iter()
            .filter(|index| !globals.contains(index))
            .map(|index| qualify(namespace, &args[index]));
        for name in own {
            out.declared.entry(name).or_insert(at);
        }
    }

    /// The definer `command` of `namespace` is, where its place is still to
    /// be given.
    pub(super) fn definer(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        namespace: &Rc<str>,
    ) -> Definer {
        let spelled = command.texts[0].as_str();
        let texts: Vec<&str> = command.args().iter().map(String::as_str).collect();
        Definer {
            command: command.span,
            scope: None,
            role: Role::Other,
            namespace: Rc::clone(namespace),
            outer: 0,
            sure: Sure::No,
            leads: false,
            overwrites: self.overwrites(spec, spelled, &texts)
                && global_scope_alias_local_indices(self.registry, spelled, command.args())
                    .is_empty(),
            loops: spec.is_some() && self.loops(spelled, &texts),
            caller: spec
                .is_none()
                .then(|| (Rc::clone(namespace), spelled.to_owned())),
            order: 0,
        }
    }

    /// The span of a braced or quoted last word stops at its closer.
    pub(super) fn command_end(&self, command: &SegmentedCommand) -> u32 {
        let closed = command.argv.last().and_then(|last| {
            tcl_lexer::word_closer_offset_at(self.analyser.source.as_bytes(), last.span)
        });
        closed
            .map_or(command.span.end(), |closer| closer + 1)
            .max(command.span.end())
    }

    fn index_script(
        &self,
        script: Span,
        scope: Option<usize>,
        namespace: &Rc<str>,
        depth: u32,
        out: &mut Index,
    ) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        let Some(text) = self.analyser.source.get(script.as_range()) else {
            return;
        };
        let commands = self.commands(text, script.start());
        let mut leads = true;
        for (place, command) in commands.into_iter().enumerate() {
            let end = self.command_end(&command).min(script.end());
            let words = word_spans(&command, end);
            let [head, args @ ..] = words.as_slice() else {
                continue;
            };
            let spelled = command.texts[0].as_str();
            let spec = self.builtin(spelled, head.start());
            let texts: Vec<&str> = command.args().iter().map(String::as_str).collect();
            let command_span = Span::new(head.start(), end);
            let role = self.role(spec, spelled, args, &texts);
            let inner_namespace = self.inner_namespace(namespace, spelled, &texts);
            let sure = out.sure(scope, place, &texts);
            let certain = sure == Sure::Always;
            if spec.is_some() && certain {
                self.declare(spelled, command.args(), namespace, head.start(), out);
            }
            let outer = out.outer(scope, certain, head.start());
            let runs_in = if role == Role::Procedure {
                &inner_namespace
            } else {
                namespace
            };
            let mut definer = self.definer(spec, &command, namespace);
            (definer.command, definer.scope, definer.role) = (command_span, scope, role);
            (definer.namespace, definer.outer) = (Rc::clone(runs_in), outer);
            (definer.sure, definer.leads) = (sure, leads);
            let id = out.definers.len();
            let (scripts, stopped) = self.parts(spec, &command, &words, depth);
            let whole = definer.clone();
            if !stopped {
                self.define(spec, &command, definer, out);
            }
            let own = id..out.definers.len();
            let count = scripts.len();
            leads &= spec.is_some() && count == 0;
            // How many of the scripts run before the command itself.
            let before = scripts
                .iter()
                .take_while(|&&(word, _, runs)| runs.is_some() && !self.name_word(&command, word).1)
                .count();
            let shifts_frame =
                spec.is_some_and(|spec| spec.traits.contains(Traits::EVALUATES_IN_SHIFTED_FRAME));
            for (nth, (word, script, substituted)) in scripts.into_iter().enumerate() {
                if nth == before {
                    out.order(own.clone());
                }
                let evaluated = substituted.is_none();
                let inner = out.scopes.len();
                let procedure = evaluated && role == Role::Procedure;
                let runs = if let Some(runs) = substituted {
                    runs
                } else {
                    self.script_certainty(spec, spelled, &texts, word - 1)
                };
                let given = |certain| runs.within(certain);
                out.scopes.push(Scope {
                    command: command_span,
                    word: (runs != Certain::Chosen).then_some(word),
                    procedure: procedure
                        .then_some(id)
                        .or_else(|| scope.and_then(|scope| out.scopes[scope].procedure)),
                    parent: scope,
                    local: procedure || (out.is_local(scope) && !(evaluated && shifts_frame)),
                    deferred: procedure || out.is_deferred(scope),
                    certain: given(certain),
                    certain_there: if procedure {
                        Certain::All
                    } else {
                        given(sure != Sure::No)
                    },
                    namespace: Rc::clone(namespace),
                    outer,
                });
                let within = if evaluated {
                    &inner_namespace
                } else {
                    namespace
                };
                self.index_script(script, Some(inner), within, depth + 1, out);
            }
            if before == count {
                out.order(own);
            }
            if !stopped {
                self.define_within(spec, &command, &words, &whole, out);
            }
            if stopped || self.leaves(&command, head.start(), depth).is_some() {
                break;
            }
        }
    }

    /// How much of the script `index` of `head args`, certain to run, is.
    fn script_certainty(
        &self,
        spec: Option<&CommandSpec>,
        head: &str,
        args: &[&str],
        index: usize,
    ) -> Certain {
        let traits = self.registry.call_traits(head, args);
        let declares = spec.is_some() && traits.contains(Traits::DECLARES_NAMESPACE);
        if declares || self.settled(spec, head, args).1.contains(&index) {
            Certain::All
        } else if self.protected(spec, head, args).contains(&index) {
            Certain::First
        } else {
            Certain::Nothing
        }
    }

    /// Index `definer`, `command`, under what it defines.
    pub(super) fn define(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        definer: Definer,
        out: &mut Index,
    ) {
        if matches!(definer.role, Role::Procedure | Role::Constraint(_)) {
            if command.texts.len() > 1 {
                let (word, literal) = self.name_word(command, 1);
                out.define((&word, literal), definer);
            }
            return;
        }
        for (word, literal) in self.defined_variables(definer.role, spec.is_some(), command) {
            out.define_variable((&word, literal), definer.clone());
        }
    }
}

impl Index {
    /// The last of `ids`, all of one procedure, that is certain to run in it
    /// before `at` and leaves nothing of what those before it wrote.
    pub(super) fn last_there(&self, ids: impl Iterator<Item = usize>, at: u32) -> Option<usize> {
        ids.filter(|&id| {
            let definer = &self.definers[id];
            definer.is_sure_there() && definer.overwrites && definer.command.end() <= at
        })
        .max_by_key(|&id| self.definers[id].order)
    }

    /// Whether what `id` wrote may be there at `at` of its procedure, given the
    /// `last` to replace it: it runs since, or a command around both repeats.
    pub(super) fn reaches_there(&self, id: usize, last: Option<usize>, at: u32) -> bool {
        let definer = &self.definers[id];
        let since = last.is_none_or(|last| self.definers[last].order <= definer.order);
        (definer.start() < at && since)
            || std::iter::successors(definer.scope, |&scope| self.scopes[scope].parent)
                .map(|scope| &self.scopes[scope])
                .take_while(|scope| self.is_local(scope.parent))
                .any(|scope| scope.command.as_range().contains(&(at as usize)))
    }

    /// Record that the definers `ids` run now.
    pub(super) fn order(&mut self, ids: std::ops::Range<usize>) {
        self.ran += 1;
        for id in ids {
            self.definers[id].order = self.ran;
        }
    }

    /// Index `definer` under the name `word`, which may be `literal`.
    pub(super) fn define(&mut self, (word, literal): (&str, bool), definer: Definer) {
        let id = self.definers.len();
        if definer.role == Role::Procedure {
            let holder = &definer.namespace;
            let name = qualify("::", word);
            let tail = key_holder_and_tail(&name).1;
            let tails = self.procedure_tails.entry(tail.to_owned()).or_default();
            tails.push(id);
            let name = qualify(holder, tail);
            self.procedures.entry(name).or_default().push(id);
        } else if !literal {
            self.dynamic.push((word.to_owned(), id));
        } else {
            let constraints = self.constraints.entry(word.to_owned()).or_default();
            constraints.push(id);
        }
        self.definers.push(definer);
    }

    fn define_variable(&mut self, (word, literal): (&str, bool), mut definer: Definer) {
        let id = self.definers.len();
        let (own, fallback) = identities(word, literal, &definer.namespace);
        if !literal && is_dynamic_word(base(word)) {
            return;
        }
        let qualified = is_qualified(word.as_bytes());
        if qualified {
            self.qualified.insert(id);
        }
        if definer.is_sure() && definer.overwrites && qualified {
            let declared = self.declared.entry(base(&own).to_owned());
            declared.or_insert(definer.start());
        }
        let fallback = fallback.filter(|_| !self.declares(base(&own), definer.start() + 1));
        // It writes one of the two, not both, unless that is a procedure's own.
        definer.overwrites &= fallback.is_none() || self.is_local(definer.scope);
        for name in std::iter::once(own).chain(fallback) {
            let array = base(&name);
            if array != name {
                let elements = self.by_element.entry(array.to_owned()).or_default();
                elements.push(id);
            }
            self.by_variable.entry(name).or_default().push(id);
        }
        self.definers.push(definer);
    }

    /// Whether a namespace has the variable `name` as its own at `at`.
    pub(super) fn declares(&self, name: &str, at: u32) -> bool {
        self.declared.get(name).is_some_and(|&declared| {
            declared < at
                && !self.by_variable.get(name).into_iter().flatten().any(|&id| {
                    let definer = &self.definers[id];
                    definer.role == Role::Destroyer && (declared..at).contains(&definer.start())
                })
        })
    }

    /// `scope` and those around it, nearest first.
    pub(super) fn scopes_of(&self, scope: Option<usize>) -> impl Iterator<Item = usize> {
        std::iter::successors(scope, |&scope| self.scopes[scope].parent)
    }

    /// The definer of the procedure `scope` is in.
    pub(super) fn procedure_of(&self, scope: Option<usize>) -> Option<usize> {
        scope.and_then(|scope| self.scopes[scope].procedure)
    }

    /// Whether `scope` is in the frame of a procedure's body.
    pub(super) fn is_local(&self, scope: Option<usize>) -> bool {
        scope.is_some_and(|scope| self.scopes[scope].local)
    }

    /// Where the command that decides whether one at `start` of `scope` runs,
    /// and what runs with it, starts: `start` itself, if it is `certain` and
    /// so is all around it.
    pub(super) fn outer(&self, scope: Option<usize>, certain: bool, start: u32) -> u32 {
        scope
            .map(|scope| &self.scopes[scope])
            .filter(|scope| {
                !certain || scope.certain != Certain::All || scope.outer != scope.command.start()
            })
            .map_or(start, |scope| scope.outer)
    }

    /// Whether the command `texts`, at `place` in `scope`, is certain to run.
    pub(super) fn sure(&self, scope: Option<usize>, place: usize, texts: &[&str]) -> Sure {
        let Some(scope) = scope.map(|scope| &self.scopes[scope]) else {
            return Sure::Always;
        };
        let runs = |certain| match certain {
            Certain::All | Certain::Eager => true,
            Certain::First => place == 0 && !texts.iter().any(|text| is_dynamic_word(text)),
            Certain::Chosen | Certain::Nothing => false,
        };
        if runs(scope.certain) {
            Sure::Always
        } else if runs(scope.certain_there) {
            Sure::There
        } else {
            Sure::No
        }
    }

    /// Whether a procedure runs `scope`.
    pub(super) fn is_deferred(&self, scope: Option<usize>) -> bool {
        scope.is_some_and(|scope| self.scopes[scope].deferred)
    }

    /// Where the document runs `definer`: at any time, for a procedure's.
    pub(super) fn runs_at(&self, id: usize) -> u32 {
        let definer = &self.definers[id];
        if self.is_deferred(definer.scope) {
            u32::MAX
        } else {
            definer.outer
        }
    }

    /// The procedures `call` may run: the one it names, or where the document
    /// has none so named, any it may import.
    pub(super) fn called(&self, (namespace, head): &Call) -> Vec<usize> {
        bareword_resolution_candidates(namespace, head)
            .iter()
            .find_map(|name| self.procedures.get(name))
            .or_else(|| {
                (!is_qualified(head.as_bytes()))
                    .then(|| self.procedure_tails.get(head))
                    .flatten()
            })
            .cloned()
            .unwrap_or_default()
    }

    /// Those of [`Self::called`] that may be in force at `at`: defined by
    /// then, and not replaced by a certain definition since.
    pub(super) fn called_at(&self, call: &Call, at: u32) -> Vec<usize> {
        let called = self.called(call);
        if at == u32::MAX {
            return called;
        }
        let replaced = called
            .iter()
            .map(|&id| &self.definers[id])
            .filter(|definer| definer.is_sure() && definer.outer < at)
            .map(Definer::start)
            .max();
        let in_force = |id: &usize| {
            let definer = &self.definers[*id];
            self.is_deferred(definer.scope)
                || (definer.outer <= at
                    && replaced.is_none_or(|replaced| replaced <= definer.start()))
        };
        called.into_iter().filter(in_force).collect()
    }

    /// Whether `call` runs a procedure that registers a computed name.
    pub(super) fn registers(&self, call: &Call) -> bool {
        self.called(call).into_iter().any(|id| {
            let body = self.definers[id].command.as_range();
            let mut computed = self.dynamic.iter();
            computed.any(|&(_, id)| body.contains(&(self.definers[id].start() as usize)))
        })
    }

    /// The definers whose value `name` may hold.
    pub(super) fn writers(&self, name: &str) -> impl Iterator<Item = usize> {
        containers(name)
            .filter_map(|name| self.by_variable.get(name))
            .chain(self.by_element.get(name))
            .flatten()
            .copied()
            .filter(|&id| self.definers[id].role == Role::Other)
    }
}

impl Certain {
    /// This, of a script in a command that is itself `certain` to run or not.
    fn within(self, certain: bool) -> Self {
        if certain || self == Self::Chosen {
            self
        } else {
            Self::Nothing
        }
    }
}

impl Scope {
    /// Whether nothing its command uses decides if all of it runs.
    pub(super) fn always_runs(&self) -> bool {
        matches!(self.certain, Certain::All | Certain::Eager)
    }
}

impl Definer {
    pub(super) fn is_sure(&self) -> bool {
        self.sure == Sure::Always
    }

    pub(super) fn is_sure_there(&self) -> bool {
        self.sure != Sure::No
    }

    pub(super) fn start(&self) -> u32 {
        self.command.start()
    }
}

/// The constraint whose value `args` of `spec` asks for.
pub(super) fn constraint_read<'t>(spec: &CommandSpec, args: &'t [String]) -> Option<&'t str> {
    let symbol = spec
        .defines_symbol
        .filter(|symbol| symbol.kind == DefinedSymbolKind::Constraint)?;
    let value = symbol.requires_arg.map(usize::from)?;
    let name = args.get(usize::from(symbol.name_arg))?;
    (args.len() <= value).then_some(name.as_str())
}
