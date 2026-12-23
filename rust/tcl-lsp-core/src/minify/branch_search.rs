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

//! Size search over `if` and exact-match `switch` commands for the
//! aggressive tier.
//!
//! Both commands reduce to one [`Decision`]: tests tried in order, each with
//! a body, and an optional body for when none holds. Nested commands that
//! only continue the decision are folded in, then every way of writing it is
//! costed from the last test backwards and the shortest wins.
//!
//! No test is dropped, repeated or reordered unless it is a comparison of one
//! plain variable with constants, which `switch` makes by reading it once.

use tcl_compiler::{BinOp, ExprNode, parse_expr_for_profile};
use tcl_dialect::model::Family;
use tcl_lexer::{Lexer, LexerConfig, SourceMap, TokenType};
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::{ArgRole, CaseMatchMode, CommandSpec};
use tcl_syntax::expr::ast::fixed_string_operand;
use tcl_syntax::list::{brace_quotable, list_element, split_list};
use tcl_syntax::word_rules::whole_braced_word;

use super::expr_search::{Context, is_never_a_number, shortest};
use super::{MinifyEnv, case_list_elements, join_words, parse_commands};

/// How far the search may nest `if`s the source wrote side by side.
const MAX_ADDED_NESTING: usize = 16;

/// Longest decision searched; each extra test costs a pass over the rest.
const MAX_TESTS: usize = 256;

/// The command and clause spellings the search may write.
pub(super) struct BranchWords {
    if_name: &'static str,
    elseif: &'static str,
    switch_name: &'static str,
    switch_default: &'static str,
    fallthrough: &'static str,
    /// Every word `if` matches by value.
    clause_words: Vec<&'static str>,
    /// Whether `switch $x {…}` never reads `$x` as an option.
    bare_subject: bool,
}

impl BranchWords {
    /// `None` when either command is missing, or may not be the built-in one.
    pub(super) fn resolve(env: MinifyEnv<'_>) -> Option<Self> {
        let named = |wanted: fn(&CommandSpec) -> bool| {
            env.registry
                .command_names()
                .filter_map(|name| env.registry.get(name))
                .filter(|spec| wanted(spec))
                .min_by_key(|spec| spec.name)
                .filter(|spec| env.resolve(spec.name) == spec.name)
        };
        let if_spec = named(|spec| spec.lowering_hook == Some(LoweringHookId::If))?;
        let switch_spec = named(|spec| {
            // `case` lowers the same way but matches globs.
            spec.lowering_hook == Some(LoweringHookId::Switch)
                && spec
                    .case_list
                    .is_some_and(|case| case.default_mode == CaseMatchMode::Exact)
        })?;
        let case = switch_spec.case_list?;
        // An option-shaped subject that still parses as the subject shows the
        // two-word form is exempt from option scanning here. Without a named
        // release, 8.4 is still possible and it is not.
        let query = super::authoring_query(env.dialect);
        let probe = ["-", "a b"];
        let bare_subject = matches!(query.core.nearest(), Some((Family::Tcl, Some(_))))
            && env
                .registry
                .case_invocation(switch_spec.name, &probe, Some(query))
                .is_some_and(|(_, call)| call.subject_index == Some(0));
        let grammar = if_spec.clause_grammar?;
        Some(Self {
            clause_words: grammar.keywords().chain(grammar.noise_words()).collect(),
            if_name: if_spec.name,
            elseif: grammar.rows.first()?.keyword?,
            switch_name: switch_spec.name,
            switch_default: case.keyword_patterns.first()?,
            fallthrough: case.fallthrough_body?,
            bare_subject,
        })
    }
}

/// Ordered tests with their bodies. Bodies carry no braces.
#[derive(Clone)]
struct Decision {
    tests: Vec<(String, String)>,
    /// `None` when absent or empty: both give the empty result.
    otherwise: Option<String>,
}

struct SwitchArm {
    patterns: Vec<String>,
    body: String,
}

/// An exact-match `switch` in clause-list form.
struct Switch {
    subject: String,
    arms: Vec<SwitchArm>,
    otherwise: Option<String>,
}

/// One command as its words, and how deep it nests `if`s.
#[derive(Clone)]
struct Written {
    words: Vec<String>,
    nesting: usize,
}

fn braced(text: &str) -> String {
    format!("{{{text}}}")
}

/// A condition word: bare when nothing in it could be substituted or split.
pub(super) fn condition_word(text: &str) -> String {
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.') {
        text.to_owned()
    } else {
        braced(text)
    }
}

fn is_bare_condition(word: &str) -> bool {
    !word.is_empty() && condition_word(word) == word
}

fn non_empty(body: &str) -> Option<String> {
    (!body.is_empty()).then(|| body.to_owned())
}

struct Search<'a> {
    env: MinifyEnv<'a>,
    names: &'a BranchWords,
}

/// Rewrite one minified command as the shortest equivalent found.
pub(super) fn shortest_command(words: Vec<String>, env: MinifyEnv<'_>) -> Vec<String> {
    let Some(names) = env.branches else {
        return words;
    };
    let search = Search { env, names };
    let candidate = search.rewrite(&words);
    match candidate {
        Some(best) if search.len(&best) < search.len(&words) => best,
        _ => words,
    }
}

impl Search<'_> {
    fn join(&self, words: &[String]) -> String {
        join_words(words, self.env.dialect.is_irules())
    }

    fn len(&self, words: &[String]) -> usize {
        self.join(words).len()
    }

    fn rewrite(&self, words: &[String]) -> Option<Vec<String>> {
        if let Some(decision) = self.read_if(words) {
            return self.write_decision(&decision);
        }
        let switch = self.read_switch(words)?;
        let as_ifs = self
            .switch_as_decision(&switch)
            .and_then(|decision| self.write_decision(&decision));
        [self.write_switch(&switch), as_ifs]
            .into_iter()
            .flatten()
            .min_by_key(|candidate| self.len(candidate))
    }

    /// The words of `body` when it is exactly one `if` or `switch` command.
    fn lone_branch(&self, body: &str) -> Option<Vec<String>> {
        let first = body.split([' ', '\t', '\n']).next()?;
        if ![self.names.if_name, self.names.switch_name].contains(&self.env.resolve(first)) {
            return None;
        }
        let map = SourceMap::new(body);
        let config = LexerConfig::for_profile(Some(self.env.dialect));
        let tokens = Lexer::with_config(body, config).tokenise_all().ok()?;
        // Text left unminified past the depth cap may still hold comments.
        if tokens.iter().any(|token| token.kind == TokenType::Comment) {
            return None;
        }
        let commands = parse_commands(map.source(), &tokens);
        let [command] = commands.as_slice() else {
            return None;
        };
        let starts: Vec<usize> = command
            .iter()
            .map(|word| word.tokens[0].span.start() as usize)
            .chain([body.len()])
            .collect();
        Some(
            starts
                .windows(2)
                .map(|at| {
                    let word = &body[at[0]..at[1]];
                    word.strip_suffix(' ').unwrap_or(word).to_owned()
                })
                .collect(),
        )
    }

    fn read_if(&self, words: &[String]) -> Option<Decision> {
        if self.env.resolve(words.first()?) != self.names.if_name {
            return None;
        }
        let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
        let head = self.env.resolve(&words[0]);
        let plan = self.env.registry.clause_plan(head, &args)?;
        if plan.defect.is_some() {
            return None;
        }
        let mut decision = Decision {
            tests: Vec::new(),
            otherwise: None,
        };
        for clause in &plan.clauses {
            let body = whole_braced_word(args[clause.operand(ArgRole::Body)?])?;
            // Tcl matches clause words by value, so a body spelled like one
            // depends on the words around it.
            if self.names.clause_words.contains(&body) {
                return None;
            }
            if clause.is_default {
                decision.otherwise = non_empty(body);
                continue;
            }
            let word = args[clause.operand(ArgRole::Expr)?];
            let test =
                whole_braced_word(word).or_else(|| is_bare_condition(word).then_some(word))?;
            decision.tests.push((test.to_owned(), body.to_owned()));
        }
        Some(self.folded(decision))
    }

    fn read_switch(&self, words: &[String]) -> Option<Switch> {
        let head = self.env.resolve(words.first()?);
        if head != self.names.switch_name {
            return None;
        }
        let args = &words[1..];
        // The registry reads a braced word as its contents.
        let values: Vec<&str> = args
            .iter()
            .map(|word| whole_braced_word(word).unwrap_or(word))
            .collect();
        let query = super::authoring_query(self.env.dialect);
        let (_, call) = self
            .env
            .registry
            .case_invocation(head, &values, Some(query))?;
        let (subject_at, list_at) = (call.subject_index?, call.clause_list_index?);
        if call.nocase || call.special_option.is_some() || list_at + 1 != args.len() {
            return None;
        }
        let list = whole_braced_word(&args[list_at])?;
        let elements = case_list_elements(list)?;
        let values = split_list(list).ok()?;
        if elements.is_empty() || elements.len() != values.len() || elements.len() % 2 != 0 {
            return None;
        }

        let mut switch = Switch {
            subject: args[subject_at].clone(),
            arms: Vec::new(),
            otherwise: None,
        };
        let mut waiting: Vec<String> = Vec::new();
        let last = elements.len() / 2 - 1;
        for index in 0..=last {
            let pattern = values[2 * index].as_ref();
            match call.mode {
                CaseMatchMode::Exact => {}
                CaseMatchMode::Glob if !pattern.contains(['*', '?', '[', ']', '\\']) => {}
                _ => return None,
            }
            let body = &elements[2 * index + 1];
            let text = &list[body.value.clone()];
            if text == self.names.fallthrough {
                waiting.push(pattern.to_owned());
                continue;
            }
            if !body.braced {
                return None;
            }
            if index == last && pattern == self.names.switch_default {
                // Patterns falling through to the default need no arm.
                switch.otherwise = non_empty(text);
                waiting.clear();
            } else {
                waiting.push(pattern.to_owned());
                switch.arms.push(SwitchArm {
                    patterns: std::mem::take(&mut waiting),
                    body: text.to_owned(),
                });
            }
        }
        if !waiting.is_empty() {
            return None;
        }
        Some(self.trimmed(switch))
    }

    /// Merge neighbouring arms with one body, and drop final arms that do
    /// what happens without them. Matching a constant has no effect to lose.
    fn trimmed(&self, mut switch: Switch) -> Switch {
        let mut arms: Vec<SwitchArm> = Vec::new();
        for arm in switch.arms {
            match arms.last_mut() {
                Some(previous) if previous.body == arm.body => {
                    previous.patterns.extend(arm.patterns);
                }
                _ => arms.push(arm),
            }
        }
        while arms.len() > 1
            && arms
                .last()
                .is_some_and(|arm| non_empty(&arm.body) == switch.otherwise)
        {
            arms.pop();
        }
        switch.arms = arms;
        switch
    }

    /// `None` when the clause list would be empty, which Tcl rejects, or its
    /// last pattern is a literal `default`, which there matches everything.
    fn write_switch(&self, switch: &Switch) -> Option<Vec<String>> {
        if switch.otherwise.is_none()
            && switch.arms.last()?.patterns.last()? == self.names.switch_default
        {
            return None;
        }
        let mut list: Vec<String> = Vec::new();
        for arm in &switch.arms {
            for (index, pattern) in arm.patterns.iter().enumerate() {
                list.push(list_element(pattern));
                list.push(if index + 1 == arm.patterns.len() {
                    braced(&arm.body)
                } else {
                    self.names.fallthrough.to_owned()
                });
            }
        }
        if let Some(body) = &switch.otherwise {
            list.push(self.names.switch_default.to_owned());
            list.push(braced(body));
        }
        let mut words = vec![self.names.switch_name.to_owned()];
        if !self.names.bare_subject {
            words.push("--".to_owned());
        }
        words.push(switch.subject.clone());
        words.push(braced(&list.join(" ")));
        Some(words)
    }

    /// The `switch` as tests on its subject. A subject that runs code may be
    /// evaluated only once, so it allows a single comparison.
    fn switch_as_decision(&self, switch: &Switch) -> Option<Decision> {
        let node = parse_expr_for_profile(&switch.subject, Some(self.env.dialect));
        let comparisons: usize = switch.arms.iter().map(|arm| arm.patterns.len()).sum();
        let allowed = match node {
            ExprNode::Var { .. } => constant_variable(&node).is_some() || comparisons == 1,
            ExprNode::Command { .. } => comparisons == 1,
            _ => false,
        };
        let reads_as_clause_word = |body: &str| self.names.clause_words.contains(&body);
        if !allowed
            || switch.arms.is_empty()
            || switch
                .arms
                .iter()
                .any(|arm| reads_as_clause_word(&arm.body))
            || switch
                .otherwise
                .as_deref()
                .is_some_and(reads_as_clause_word)
        {
            return None;
        }
        let tests: Option<Vec<(String, String)>> = switch
            .arms
            .iter()
            .map(|arm| {
                let tests: Option<Vec<String>> = arm
                    .patterns
                    .iter()
                    .map(|pattern| {
                        let plain = brace_quotable(pattern) && !pattern.contains(['\\', '\n']);
                        plain.then(|| format!("{} eq {{{pattern}}}", switch.subject))
                    })
                    .collect();
                Some((tests?.join("||"), arm.body.clone()))
            })
            .collect();
        Some(self.folded(Decision {
            tests: tests?,
            otherwise: switch.otherwise.clone(),
        }))
    }

    /// Fold in nested commands that continue the decision, and join
    /// neighbouring tests that lead to one body.
    fn folded(&self, mut decision: Decision) -> Decision {
        while decision.tests.len() < MAX_TESTS && self.fold_once(&mut decision) {}
        let mut tests: Vec<(String, String)> = Vec::new();
        for (test, body) in decision.tests {
            match tests.last_mut() {
                Some((previous, same)) if *same == body => {
                    *previous = format!("({previous})||({test})");
                }
                _ => tests.push((test, body)),
            }
        }
        decision.tests = tests;
        decision
    }

    fn fold_once(&self, decision: &mut Decision) -> bool {
        if let Some(inner) = decision
            .otherwise
            .as_deref()
            .and_then(|body| self.nested(body))
        {
            decision.tests.extend(inner.tests);
            decision.otherwise = inner.otherwise;
            return true;
        }
        // Only after the last test do both ways out of a nested command meet
        // the outer one's.
        let Some((test, body)) = decision.tests.last() else {
            return false;
        };
        let Some(inner) = self.nested(body) else {
            return false;
        };
        let merged = match inner.tests.as_slice() {
            [(inner_test, inner_body)] if inner.otherwise == decision.otherwise => {
                Some((format!("({test})&&({inner_test})"), inner_body.clone()))
            }
            [(inner_test, inner_body)] if non_empty(inner_body) == decision.otherwise => Some((
                format!("({test})&&!({inner_test})"),
                inner.otherwise.clone().unwrap_or_default(),
            )),
            _ => None,
        };
        if let Some(merged) = merged {
            decision.tests.pop();
            decision.tests.push(merged);
            return true;
        }
        let opposite = format!("!({test})");
        decision.tests.pop();
        decision
            .tests
            .push((opposite, decision.otherwise.take().unwrap_or_default()));
        decision.tests.extend(inner.tests);
        decision.otherwise = inner.otherwise;
        true
    }

    fn nested(&self, body: &str) -> Option<Decision> {
        let words = self.lone_branch(body)?;
        self.read_if(&words)
            .or_else(|| self.switch_as_decision(&self.read_switch(&words)?))
    }

    fn condition(&self, text: &str) -> Option<String> {
        shortest(text, Context::Truth, self.env.dialect)
    }

    fn write_decision(&self, decision: &Decision) -> Option<Vec<String>> {
        if decision.tests.is_empty() || decision.tests.len() > MAX_TESTS {
            return None;
        }
        // `$x ne "a"` last is `$x eq "a"` with the outcomes exchanged, which
        // a `switch` can hold. The search below tries both orders of an `if`.
        let mut decision = decision.clone();
        if let Some((test, body)) = decision.tests.last_mut()
            && self.constant_matches(&self.condition(test)?).is_none()
            && let Some(opposite) = self.condition(&format!("!({test})"))
            && self.constant_matches(&opposite).is_some()
        {
            *test = opposite;
            let otherwise = decision.otherwise.take().unwrap_or_default();
            decision.otherwise = non_empty(&std::mem::replace(body, otherwise));
        }
        let decision = &decision;
        let tests = &decision.tests;
        let plain: Vec<String> = tests
            .iter()
            .map(|(test, _)| self.condition(test))
            .collect::<Option<_>>()?;
        let negated: Vec<String> = tests
            .iter()
            .map(|(test, _)| self.condition(&format!("!({test})")))
            .collect::<Option<_>>()?;
        let matches: Vec<Option<Matches>> = plain
            .iter()
            .map(|test| self.constant_matches(test))
            .collect();

        // `best[i]` decides tests `i..`; `tail` is the same as trailing words
        // of an `if` whose earlier tests failed.
        let count = tests.len();
        let mut best: Vec<Option<Written>> = vec![None; count + 1];
        let mut tail = Written {
            words: decision.otherwise.iter().map(|body| braced(body)).collect(),
            nesting: 0,
        };
        for index in (0..count).rev() {
            let body = braced(&tests[index].1);
            let start = [condition_word(&plain[index]), body.clone()];
            let mut choices = vec![self.if_with(&start, &tail)];

            let rest = best[index + 1].as_ref().map_or_else(
                || {
                    Some(Written {
                        words: tail.words.clone(),
                        nesting: 0,
                    })
                },
                |rest| self.as_body(rest),
            );
            if let Some(rest) = rest {
                let mut swapped = vec![
                    condition_word(&negated[index]),
                    rest.words.first().cloned().unwrap_or_else(|| braced("")),
                ];
                if !tests[index].1.is_empty() {
                    swapped.push(body.clone());
                }
                choices.push(self.if_with(
                    &swapped,
                    &Written {
                        words: Vec::new(),
                        nesting: rest.nesting,
                    },
                ));
            }
            choices.extend(self.switch_from(index, decision, &matches, &best));

            let chosen = choices
                .into_iter()
                .min_by_key(|choice| self.len(&choice.words))?;

            let mut chained = vec![self.names.elseif.to_owned()];
            chained.extend(start);
            chained.extend(tail.words.iter().cloned());
            tail = Written {
                words: chained,
                nesting: tail.nesting,
            };
            if let Some(nested) = self.as_body(&chosen)
                && self.len(&nested.words) < self.len(&tail.words)
            {
                tail = nested;
            }
            best[index] = Some(chosen);
        }
        best.swap_remove(0).map(|written| written.words)
    }

    fn if_with(&self, start: &[String], rest: &Written) -> Written {
        let mut words = vec![self.names.if_name.to_owned()];
        words.extend(start.iter().cloned());
        words.extend(rest.words.iter().cloned());
        Written {
            words,
            nesting: rest.nesting,
        }
    }

    /// A command as the one braced body word of an enclosing one.
    fn as_body(&self, command: &Written) -> Option<Written> {
        (command.nesting < MAX_ADDED_NESTING).then(|| Written {
            words: vec![braced(&self.join(&command.words))],
            nesting: command.nesting + 1,
        })
    }

    /// Tests `index..` as one `switch`, as far as they compare one variable
    /// with constants; whatever follows becomes its default.
    fn switch_from(
        &self,
        index: usize,
        decision: &Decision,
        matches: &[Option<Matches>],
        best: &[Option<Written>],
    ) -> Option<Written> {
        let subject = &matches[index].as_ref()?.subject;
        let mut arms = Vec::new();
        let mut next = index;
        while let Some(Some(found)) = matches.get(next)
            && found.subject == *subject
            && decision.tests[next].1 != self.names.fallthrough
        {
            arms.push(SwitchArm {
                patterns: found.values.clone(),
                body: decision.tests[next].1.clone(),
            });
            next += 1;
        }
        if arms.is_empty() {
            return None;
        }
        let (otherwise, nesting) = match best.get(next).and_then(Option::as_ref) {
            Some(rest) if rest.nesting < MAX_ADDED_NESTING => {
                (Some(self.join(&rest.words)), rest.nesting + 1)
            }
            Some(_) => return None,
            None => (decision.otherwise.clone(), 0),
        };
        if otherwise.as_deref() == Some(self.names.fallthrough) {
            return None;
        }
        let switch = self.trimmed(Switch {
            subject: subject.clone(),
            arms,
            otherwise,
        });
        Some(Written {
            words: self.write_switch(&switch)?,
            nesting,
        })
    }

    /// The constants `test` compares one variable with, when it holds exactly
    /// for those.
    fn constant_matches(&self, test: &str) -> Option<Matches> {
        let node = parse_expr_for_profile(test, Some(self.env.dialect));
        let mut found = Matches {
            subject: String::new(),
            values: Vec::new(),
        };
        let mut pending = vec![&node];
        while let Some(next) = pending.pop() {
            let ExprNode::Binary { op, left, right } = next else {
                return None;
            };
            if matches!(op, BinOp::Or | BinOp::WordOr) {
                pending.push(right);
                pending.push(left);
                continue;
            }
            let (subject, constant) = match (constant_variable(left), constant_variable(right)) {
                (Some(subject), None) => (subject, right),
                (None, Some(subject)) if *op != BinOp::In => (subject, left),
                _ => return None,
            };
            let ExprNode::String { text, .. } = &**constant else {
                return None;
            };
            let value = fixed_string_operand(text)?;
            match op {
                BinOp::StrEq => found.values.push(value.to_owned()),
                BinOp::Eq if is_never_a_number(value) => found.values.push(value.to_owned()),
                BinOp::In => {
                    let members = split_list(value).ok()?;
                    found.values.extend(members.iter().map(|m| m.to_string()));
                }
                _ => return None,
            }
            if found.subject.is_empty() {
                subject.clone_into(&mut found.subject);
            } else if found.subject != subject {
                return None;
            }
        }
        (!found.values.is_empty()).then_some(found)
    }
}

struct Matches {
    subject: String,
    values: Vec<String>,
}

/// The spelling of a variable read that means the same as a command word and
/// as an `expr` operand, and substitutes nothing else.
fn constant_variable(node: &ExprNode) -> Option<&str> {
    let ExprNode::Var { text, .. } = node else {
        return None;
    };
    let name = text.strip_prefix('$')?;
    let plain = !name.contains(['$', '[', '\\', '"', ' ', ';', '\n', '\t']);
    plain.then_some(text)
}
