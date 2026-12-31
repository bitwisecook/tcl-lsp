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

//! Whether a caught script that succeeds may leave a name unset, answered from
//! the script and the command that looks at the answer of its `catch`.

use super::plain_form::tail_of;
use super::root_script::with_bare;
use super::{
    Definer, Existence, FunctionUnit, Guards, LoweringHookId, MAX_BRACKET_TEXT_DEPTH, Role,
    SegmentedCommand, Span, Traits, is_braced, mentions,
};

/// The global a caught script is asked about.
#[derive(Clone, Copy)]
struct Name<'n> {
    fu: &'n FunctionUnit,
    tail: &'n str,
    /// Whether the document unsets it anywhere.
    unset: bool,
}

impl Guards<'_> {
    /// Whether a command of the document's own level sets the global `name`
    /// before `read` whatever a `catch` in it stops, and nothing unsets it
    /// after that.
    /// `source` is the plain form of the document.
    pub(in super::super) fn is_surely_set(
        &self,
        fu: &FunctionUnit,
        source: &str,
        (name, read): (&str, Span),
    ) -> bool {
        if name.contains('(') {
            return false;
        }
        let name = tail_of(name);
        let index = self.index();
        let destroyers: Vec<_> = (index.writers_of_tail(name))
            .map(|id| &index.definers[id])
            .filter(|definer| definer.role == Role::Destroyer)
            .collect();
        if destroyers.iter().any(|definer| self.runs_later(definer)) {
            return false;
        }
        let commands = self.commands(source, 0);
        (commands.iter())
            .take_while(|command| command.span.end() <= read.start())
            .any(|command| {
                let (text, at) = (&source[command.span.as_range()], command.span.start());
                let later = (destroyers.iter())
                    .any(|destroyer| destroyer.command.start() >= command.span.end());
                let name = Name {
                    fu,
                    tail: name,
                    unset: !destroyers.is_empty(),
                };
                !later && self.surely_sets((command, text, at), name, 0)
            })
    }

    /// Whether a procedure or a script such as `after`'s holds `definer`.
    fn runs_later(&self, definer: &Definer) -> bool {
        let scopes = &self.index().scopes;
        let mut around = definer.scope.map(|scope| &scopes[scope]);
        while let Some(scope) = around {
            let command = self.only_command(scope.command);
            let head = command.as_ref().and_then(|command| command.texts.first());
            let spec = head.and_then(|head| self.builtin(head, scope.command.start()));
            if scope.deferred || spec.is_none_or(|spec| spec.traits.contains(Traits::DEFERS_BODY)) {
                return true;
            }
            around = scope.parent.map(|parent| &scopes[parent]);
        }
        false
    }

    /// Whether a command of `script` does so, and none before it may fail.
    fn script_surely_sets(&self, (script, at): (&str, u32), name: Name<'_>, depth: u32) -> bool {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return false;
        }
        for command in self.commands(script, 0) {
            let text = script.get(command.span.as_range()).unwrap_or_default();
            if self.surely_sets((&command, text, at), name, depth) {
                let rest = script.get(command.span.end() as usize..);
                return !name.unset || rest.is_some_and(|rest| !mentions(rest, name.tail));
            }
            if self.words_may_fail(&command, at, depth)
                || self.command_may_fail(&command, at).is_break()
            {
                return false;
            }
        }
        false
    }

    /// Whether `command`, spelled `text`, sets the variable for certain: with a
    /// write that can't fail, or in the script of a `catch`.
    fn surely_sets(
        &self,
        (command, text, at): (&SegmentedCommand, &str, u32),
        written: Name<'_>,
        depth: u32,
    ) -> bool {
        let Name {
            fu,
            tail: name,
            unset,
        } = written;
        if !mentions(text, name) {
            return false;
        }
        let sets = |script: &str| self.script_surely_sets((script, at), written, depth + 1);
        let fails = self.words_may_fail(command, at, depth);
        let mut substituted = self.brackets(command, at).into_iter();
        let alone = |script: &str| !unset || !mentions(&text.replacen(script, "", 1), name);
        if (depth == 0 || !fails)
            && substituted.any(|(script, runs)| runs && alone(&script) && sets(&script))
        {
            return true;
        }
        let hook = command
            .texts
            .first()
            .and_then(|head| self.builtin(head, at)?.lowering_hook);
        if fails {
            return false;
        }
        if hook == Some(LoweringHookId::Catch) {
            return command.texts.len() > 1 && is_braced(command, 1) && sets(&command.texts[1]);
        }
        if hook == Some(LoweringHookId::Foreach) && !unset {
            // The first pass runs, and what stops a later one leaves the value.
            let [_, _, list, body] = command.texts.as_slice() else {
                return false;
            };
            let some = !list.contains(['$', '[', '\\', '"', '{']) && !list.trim().is_empty();
            return some && is_braced(command, 3) && sets(body);
        }
        let writes = match hook {
            Some(LoweringHookId::Set | LoweringHookId::AppendOrLappend) => true,
            Some(LoweringHookId::Incr) => (command.texts.get(2)).is_none_or(|amount| {
                amount == "0" || !amount.starts_with('0') && amount.parse::<i64>().is_ok()
            }),
            _ => false,
        };
        writes
            && !fu.cfg.rebound_builtins.may_be_named_in(text)
            && matches!(
                crate::certain_writes::existence_after(text, name, (&fu.cfg, self.registry)),
                Existence::Bound(_)
            )
    }

    /// Whether the global `name`, read at `read`, may be unset there because
    /// the only caught script that writes it did not. `source` is the plain
    /// form of the document. `false` where it takes more to tell.
    pub(in super::super) fn success_leaves_unset(
        &self,
        fu: &FunctionUnit,
        source: &str,
        (name, read): (&str, Span),
    ) -> bool {
        self.success_texts(source, (name, read))
            .is_some_and(|texts| {
                texts.iter().any(|(command, text)| {
                    let text = with_bare(text, name);
                    let Some(text) = self.with_constants(&text, *command) else {
                        return false;
                    };
                    let after = || {
                        crate::certain_writes::existence_after(
                            &text,
                            name.trim_start_matches(':'),
                            (&fu.cfg, self.registry),
                        )
                    };
                    !fu.cfg.rebound_builtins.may_be_named_in(&text)
                        && match after() {
                            Existence::Unbound => true,
                            Existence::MayBound => !self.is_doubtful(&text, name, 0),
                            Existence::Bound(_) | Existence::Pending => false,
                        }
                })
            })
    }

    /// What runs up to the read, where the script succeeds and where the
    /// expression it is in passes it over, with the command that has it.
    fn success_texts(
        &self,
        source: &str,
        (name, read): (&str, Span),
    ) -> Option<Vec<(Span, String)>> {
        let index = self.index();
        let mut catcher = None;
        for id in index.writers_of_tail(name.trim_start_matches(':')) {
            let definer = &index.definers[id];
            let holds =
                |&&(span, _): &&(Span, usize)| super::plain_form::holds(span, definer.command);
            let Some(&(_, found)) = index.caught.iter().find(holds) else {
                continue;
            };
            if definer.role == Role::Procedure || catcher.is_some_and(|known| known != found) {
                return None;
            }
            catcher = Some(found);
        }
        let catcher = catcher?;
        let answer = self.answer(catcher)?;
        let around = &index.scopes[index.scopes[catcher].parent?];
        let host = around.command;
        if around.parent.is_some() || read.start() < host.end() {
            return None;
        }
        let between = Span::new(host.end(), read.start());
        let later = source.get(between.as_range())?;
        if mentions(later, name) {
            return None;
        }
        let command = self.only_command(host)?;
        let mut kept = self.names_written(&command);
        kept.extend(self.names_written(&self.only_command(index.scopes[catcher].command)?));
        let mut later = self.commands(later, host.end());
        // The one that reads.
        later.pop();
        let uses = |span: Span| kept.iter().any(|kept| mentions(self.slice(span), kept));
        let later: Vec<&str> = (later.iter().map(|command| command.span))
            .filter(|&span| uses(span))
            .map(|span| self.slice(span))
            .collect();
        let later = later.join("\n");
        if kept.iter().any(|name| name.contains(['$', '['])) {
            return None;
        }
        let script = source.get(answer.script.as_range())?;
        let head = source.get(host.start() as usize..answer.bracket)?;
        let tail = source.get(answer.before.end() as usize..host.end() as usize)?;
        let mut texts = vec![(host, format!("{script}\n{head}0{tail}\n{later}"))];
        if answer.chosen {
            let (word, value) = answer.passed?;
            let head = source.get(host.start() as usize..word.start() as usize)?;
            let tail = source.get(word.end() as usize..host.end() as usize)?;
            texts.push((host, format!("{head}{{{value}}}{tail}\n{later}")));
        }
        Some(texts)
    }
}
