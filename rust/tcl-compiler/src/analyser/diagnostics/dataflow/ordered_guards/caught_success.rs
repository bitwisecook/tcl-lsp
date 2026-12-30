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

use super::root_script::with_bare;
use super::{Existence, FunctionUnit, Guards, Role, Span, mentions, word_spans};

impl Guards<'_> {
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
            let words = word_spans(&command, host.end());
            let word = *words
                .iter()
                .rfind(|word| (word.start() as usize) < answer.bracket)?;
            let head = source.get(host.start() as usize..word.start() as usize)?;
            let word = self.slice(word);
            let tail = &self.slice(host)[head.len() + word.len()..];
            let value = passed_over(word)?;
            texts.push((host, format!("{head}{{{value}}}{tail}\n{later}")));
        }
        Some(texts)
    }
}

/// The value of `condition` where it does not get to a later operand: that of
/// the one operator between all of them.
fn passed_over(condition: &str) -> Option<u8> {
    let grouped = condition
        .match_indices('(')
        .any(|(at, _)| !condition[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_'));
    match (condition.contains("&&"), condition.contains("||")) {
        _ if grouped || condition.contains('?') => None,
        (true, false) => Some(0),
        (false, true) => Some(1),
        _ => None,
    }
}
