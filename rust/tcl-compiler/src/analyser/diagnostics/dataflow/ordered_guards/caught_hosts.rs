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

//! The commands that look at what a `catch` answered, and which reads do not
//! depend on what they do with it.

use std::ops::Range;

use super::{
    ArgRole, Certain, ClauseTiming, CompletionCode, ExactInvocationCompletion, FxHashSet, Guards,
    LoweringHookId, MAX_BRACKET_TEXT_DEPTH, SegmentedCommand, Span, Traits, command_args,
    is_braced, mentions, word_spans,
};

/// A command with a `catch` in a bracket (`if {[catch {…}]} {puts bad}`).
pub(super) struct Host {
    command: Span,
    /// The `catch`.
    inner: Span,
    /// How it may leave the script it is in.
    exit: Exit,
    /// The names its `catch` may write.
    pub writes: FxHashSet<String>,
    /// The names it unsets after an error.
    pub unset: Vec<String>,
    /// Where the outcome of the `catch` decides whether a read is reached.
    decided: Vec<Range<u32>>,
}

impl Host {
    /// Whether a read at `read` comes after it, whatever the `catch` answered.
    pub fn is_idle_at(&self, read: u32) -> bool {
        self.command.end() <= read && !self.decided.iter().any(|range| range.contains(&read))
    }

    /// Leave of it in `source` only the `catch`, and that it may leave a loop.
    pub fn reduce(&self, source: &mut [u8]) {
        let mut reduced = source[self.inner.as_range()].to_vec();
        match self.exit {
            Exit::Next => {}
            Exit::Break => reduced.extend(b";if $0 break"),
            Exit::Continue => reduced.extend(b";if $0 continue"),
        }
        let whole = &mut source[self.command.as_range()];
        if reduced.len() <= whole.len() {
            reduced.resize(whole.len(), b' ');
            whole.copy_from_slice(&reduced);
        }
    }
}

/// A `catch` in a bracket of a command that looks at its answer.
pub(super) struct Answer {
    /// The command with the bracket, up to its end.
    pub before: Span,
    /// Where the bracket starts.
    pub bracket: usize,
    /// The script the `catch` runs.
    pub script: Span,
    /// Whether the rest of the expression decides that it runs.
    pub chosen: bool,
    /// Whether only an `&&` passes it over, so that the answer is then as good
    /// as 0.
    conjunct: bool,
    /// The word with the bracket, and what the expression in it is where it
    /// passes the bracket over.
    pub passed: Option<(Span, u8)>,
}

impl Answer {
    /// Write in `source` what happens where the script succeeds: it runs, as
    /// `scripts` has it, and the command finds a 0.
    pub fn succeed(&self, source: &mut [u8], scripts: &str) {
        // Taken to run otherwise, which at most hides that the name is unset.
        let may_skip = self.chosen && self.conjunct;
        let whole = self.before.as_range();
        let mut text = Vec::with_capacity(whole.len());
        if may_skip {
            text.extend(b"if $0 {");
        }
        text.extend(&scripts.as_bytes()[self.script.as_range()]);
        text.extend(if may_skip { &b"}\n"[..] } else { b"\n" });
        let head = &source[whole.start..self.bracket];
        let Some(padding) = whole.len().checked_sub(text.len() + head.len() + 1) else {
            return;
        };
        text.resize(text.len() + padding, b' ');
        text.extend(head);
        text.push(b'0');
        source[whole].copy_from_slice(&text);
    }
}

/// Where a script may go on after a command of it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Exit {
    Next,
    Break,
    Continue,
}

impl Guards<'_> {
    /// The command that has the `catch` of the script `catcher` in a bracket,
    /// if nothing else it does may give one of `names` a value or leave the
    /// document. `source` is the document's plain form.
    pub(super) fn idle_host(
        &self,
        catcher: usize,
        names: &FxHashSet<&str>,
        source: &str,
    ) -> Option<Host> {
        let scopes = &self.index().scopes;
        let protected = &scopes[catcher];
        let bracket = &scopes[protected.parent?];
        let word = bracket
            .word
            .filter(|_| bracket.certain != Certain::Chosen)?;
        let host = self.only_command(bracket.command)?;
        let args = command_args(&host);
        let bodies = self
            .registry
            .arg_indices_for_role(host.texts.first()?, &args, ArgRole::Body);
        let inner = self.slice(protected.command);
        if bodies.first().is_some_and(|&first| word > first)
            || args[word - 1].matches(inner).count() != 1
        {
            return None;
        }
        let exit = self.exit_of(&host, Some(inner), names, 0)?;
        let mut kept = self.names_written(&host);
        kept.extend(self.names_written(&self.only_command(protected.command)?));
        if kept.iter().any(|name| name.contains(['$', '['])) {
            return None;
        }
        let mut decided = Vec::new();
        if exit != Exit::Next {
            let end = self.jumps_to(exit, bracket.parent, bracket.command.start());
            decided.push(bracket.command.start()..end);
        }
        if !kept.is_empty() {
            self.decided_later(
                bracket.command,
                bracket.parent,
                (&kept, names),
                &mut decided,
            )?;
        }
        let around = self.slice(bracket.command).replacen(inner, "", 1);
        let fails = self.caught_may_fail(source, protected.command);
        let unset = names.iter().filter(|name| fails && mentions(&around, name));
        Some(Host {
            command: bracket.command,
            inner: protected.command,
            exit,
            writes: (names.iter().filter(|name| mentions(inner, name)))
                .map(|&name| name.to_owned())
                .collect(),
            unset: unset.map(|&name| name.to_owned()).collect(),
            decided,
        })
    }

    /// The `catch` of the script `catcher`, if it is in a bracket and what
    /// it may do besides fail is to run to its end.
    pub(super) fn answer(&self, catcher: usize) -> Option<Answer> {
        let scopes = &self.index().scopes;
        let protected = &scopes[catcher];
        let around = &scopes[protected.parent?];
        let catch = self.only_command(protected.command)?;
        let spec = self.builtin(catch.texts.first()?, protected.command.start())?;
        (spec.lowering_hook == Some(LoweringHookId::Catch) && is_braced(&catch, 1)).then_some(())?;
        let script = *word_spans(&catch, protected.command.end()).get(1)?;
        let text = self.slice(script).strip_prefix('{')?.strip_suffix('}')?;
        let from = script.start() + 1;
        let script = Span::new(from, from + u32::try_from(text.len()).ok()?);
        let source = self.analyser.source.as_str();
        let host = around.command;
        let head = source.get(host.start() as usize..protected.command.start() as usize)?;
        let head = head.trim_end().strip_suffix('[')?;
        let inner = u32::try_from(self.slice(protected.command).len()).ok()?;
        let tail = source.get((protected.command.start() + inner) as usize..host.end() as usize)?;
        let closed = u32::try_from(tail.find(|c: char| !c.is_whitespace())?).ok()? + 1;
        tail.trim_start().starts_with(']').then_some(())?;
        let bracket = host.start() as usize + head.len();
        let words = word_spans(&self.only_command(host)?, host.end());
        let word = (words.into_iter()).rfind(|word| (word.start() as usize) < bracket);
        let passed = |tail: bool| {
            let word = word?;
            let after = (protected.command.start() + inner + closed) as usize;
            let tail = source.get(after..word.end() as usize).filter(|_| tail);
            let head = source.get(word.start() as usize..bracket)?;
            Some((word, passed_over(head, tail.unwrap_or_default())?))
        };
        Some(Answer {
            before: Span::new(host.start(), protected.command.start() + inner + closed),
            bracket,
            script,
            chosen: around.certain == Certain::Chosen,
            conjunct: head.trim_end().ends_with("&&")
                && passed(false).is_some_and(|(_, value)| value == 0),
            passed: passed(true),
        })
    }

    pub(super) fn only_command(&self, span: Span) -> Option<SegmentedCommand> {
        let mut commands = self.commands(self.slice(span), span.start());
        commands.pop().filter(|_| commands.is_empty())
    }

    pub(super) fn names_written(&self, command: &SegmentedCommand) -> Vec<String> {
        let args = command_args(command);
        let written = command.texts.first().map(|head| {
            self.registry
                .arg_indices_for_role(head, &args, ArgRole::VarWrite)
        });
        let written = written.into_iter().flatten();
        written.map(|index| args[index].to_owned()).collect()
    }

    /// Whether the script of the `catch` at `span` of `source` may fail.
    fn caught_may_fail(&self, source: &str, span: Span) -> bool {
        let text = source.get(span.as_range()).unwrap_or_default();
        let commands = self.commands(text, 0);
        let [command] = commands.as_slice() else {
            return false;
        };
        self.scripts_in(command)
            .iter()
            .any(|script| self.may_fail(script, span.start(), 0))
    }

    /// Record in `decided` what the commands behind `host`, in the script of
    /// `scope` and around it, do with the names that keep its outcome.
    fn decided_later(
        &self,
        host: Span,
        mut scope: Option<usize>,
        (kept, names): (&[String], &FxHashSet<&str>),
        decided: &mut Vec<Range<u32>>,
    ) -> Option<()> {
        let mut after = host.end();
        loop {
            for command in self.commands_after(after, scope)? {
                let span = command.span;
                if !kept.iter().any(|name| mentions(self.slice(span), name)) {
                    continue;
                }
                match self.exit_of(&command, None, names, 0) {
                    Some(Exit::Next) => {}
                    Some(exit) => {
                        let end = self.jumps_to(exit, scope, host.start());
                        decided.push(span.start()..end);
                    }
                    None => {
                        decided.push(span.start()..u32::MAX);
                        return Some(());
                    }
                }
            }
            let Some(id) = scope else {
                return Some(());
            };
            let around = &self.index().scopes[id];
            (after, scope) = (around.command.end(), around.parent);
        }
    }

    /// The commands of the script of `scope` from `after` on.
    fn commands_after(&self, after: u32, scope: Option<usize>) -> Option<Vec<SegmentedCommand>> {
        let end = match scope {
            None => u32::try_from(self.analyser.source.len()).ok()?,
            Some(id) => {
                let scope = &self.index().scopes[id];
                let command = self.only_command(scope.command)?;
                let word = word_spans(&command, scope.command.end())[scope.word?];
                let text = self.slice(word);
                (text.starts_with('{') && text.ends_with('}')).then_some(())?;
                word.start() + u32::try_from(text.len()).ok()? - 1
            }
        };
        let text = self.analyser.source.get(after as usize..end as usize)?;
        Some(self.commands(text, after))
    }

    /// Where the document goes on after `exit` from the script of `scope`: at
    /// the end of the loop around it, if that may end though what stands at
    /// `host` fails each time.
    fn jumps_to(&self, exit: Exit, mut scope: Option<usize>, host: u32) -> u32 {
        let index = self.index();
        while let Some(id) = scope {
            let around = &index.scopes[id];
            let Some(command) = self.only_command(around.command) else {
                break;
            };
            if !self.iterates(&command) {
                scope = around.parent;
                continue;
            }
            let args = command_args(&command);
            let tests = self
                .registry
                .arg_indices_for_role(&command.texts[0], &args, ArgRole::Expr);
            let is_set_behind = |test: &str| {
                index.by_variable.iter().any(|(name, writers)| {
                    let inside = host..around.command.end();
                    mentions(test, name)
                        && (writers.iter()).any(|&id| inside.contains(&index.definers[id].start()))
                })
            };
            let ends = tests.iter().all(|&test| {
                let test = args[test];
                test.contains(['$', '[']) && !is_set_behind(test)
            });
            if exit == Exit::Break || ends {
                return around.command.end();
            }
            break;
        }
        u32::MAX
    }

    fn iterates(&self, command: &SegmentedCommand) -> bool {
        let plan = (command.texts.first())
            .and_then(|head| self.registry.clause_plan(head, &command_args(command)));
        plan.is_some_and(|plan| {
            let mut clauses = plan.clauses.iter();
            clauses.any(|clause| clause.timing == ClauseTiming::PerIteration)
        })
    }

    /// How `command`, but for `inner` in it, may end, if it gives none of
    /// `names` a value and keeps nothing of what it finds.
    fn exit_of(
        &self,
        command: &SegmentedCommand,
        inner: Option<&str>,
        names: &FxHashSet<&str>,
        depth: u32,
    ) -> Option<Exit> {
        let Some(head) = command.texts.first() else {
            return Some(Exit::Next);
        };
        let args = command_args(command);
        let surface = self.registry.own_surface_query();
        let completion = self
            .registry
            .exact_invocation_completion(head, &args, surface);
        let own = match completion {
            None | Some(ExactInvocationCompletion::Tcl(CompletionCode::Ok)) => Exit::Next,
            Some(ExactInvocationCompletion::Tcl(CompletionCode::Break)) => Exit::Break,
            Some(ExactInvocationCompletion::Tcl(CompletionCode::Continue)) => Exit::Continue,
            Some(_) => return None,
        };
        let traits = self.registry.call_traits(head, &args);
        let removes = traits.contains(Traits::DESTROYS_VARIABLE);
        let writes = !removes && inner.is_none() && !self.names_written(command).is_empty();
        let scripts = self.scripts_in(command);
        let mut others = args.iter().filter(|text| {
            !scripts.iter().any(|script| script == *text)
                && !inner.is_some_and(|inner| text.contains(inner))
        });
        let uses = !removes && others.any(|text| names.iter().any(|name| mentions(text, name)));
        let refused = MAX_BRACKET_TEXT_DEPTH.exceeded(depth)
            || self.builtin(head, command.span.start()).is_none()
            || self.runs_elsewhere(head, &args)
            || self.links(command).0
            || self.iterates(command)
            || writes
            || uses;
        if refused {
            return None;
        }
        let scripts = scripts
            .iter()
            .filter(|script| Some(script.as_str()) != inner);
        let mut commands = scripts.flat_map(|script| self.commands(script, command.span.start()));
        commands.try_fold(own, |exit, command| {
            Some(exit.max(self.exit_of(&command, None, names, depth + 1)?))
        })
    }
}

/// The value of an expression that passes over the operand between `head` and
/// `tail`, where one kind of operator decides it.
fn passed_over(head: &str, tail: &str) -> Option<u8> {
    // The groups around the operand, each with whether `&&` or `||` is in it.
    let mut open = vec![[false; 2]];
    let mut before = ' ';
    let mut around = usize::MAX;
    for (text, is_tail) in [(head, false), (tail, true)] {
        if is_tail {
            around = open.len();
        }
        for (at, found) in text.char_indices() {
            match found {
                // The value of a function or a negated group is another one.
                '(' if !is_tail && (before == '!' || before.is_alphanumeric()) => {
                    open.push([true; 2]);
                }
                '(' | '[' => open.push([false; 2]),
                ')' | ']' => {
                    let closed = open.pop()?;
                    if open.len() < around && is_tail {
                        around = open.len();
                        let outer = open.last_mut()?;
                        *outer = [outer[0] || closed[0], outer[1] || closed[1]];
                    }
                }
                '?' => *open.last_mut()? = [true; 2],
                '&' | '|' if text[at + 1..].starts_with(found) => {
                    open.last_mut()?[usize::from(found == '|')] = true;
                }
                _ => {}
            }
            if !found.is_whitespace() {
                before = found;
            }
        }
    }
    let either = |kind: usize| open.iter().any(|group| group[kind]);
    match (either(0), either(1)) {
        (true, false) => Some(0),
        (false, true) => Some(1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::passed_over;

    #[test]
    fn one_kind_of_operator_decides_an_expression_that_passes_an_operand_over() {
        for (head, tail, value) in [
            ("$a && ", "", Some(0)),
            ("($a == 0) && ", " > 0", Some(0)),
            ("($a || $b) && !", " && $c", Some(0)),
            ("[f ::x(1)] || ", "", Some(1)),
            ("$a && ($b && ", ") && $c", Some(0)),
            ("$a && ($b || ", ")", None),
            ("$a && ", " || $b", None),
            ("$a && (", ") || $b", None),
            ("!($a && ", ")", None),
            ("abs($a && ", ")", None),
            ("$a ? 1 : ", "", None),
            ("", "", None),
        ] {
            assert_eq!(passed_over(head, tail), value, "{head}…{tail}");
        }
    }
}
