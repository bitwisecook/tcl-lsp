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

//! How a call in source text runs the scripts it is given, and leaves them.

use tcl_registry::clause_grammar::{ClauseTiming, LoopPhase};
use tcl_registry::completion::{CompletionCode, completion_code_selector};
use tcl_registry::facts::FactView as Registry;
use tcl_registry::registry::{ControlArmSemantics, ExactInvocationCompletion};
use tcl_registry::value_transfer::HandlerMatch;
use tcl_registry::{ArgRole, ClausePlan, InvocationArguments, Traits};
use tcl_source::segment::SegmentedCommand;
use tcl_syntax::number::Numbers;

/// What a call's grammar says of the variable and of the words it runs.
pub(super) struct CallShape {
    /// The clause timing of each script word.
    pub(super) timings: Vec<(usize, ClauseTiming)>,
    /// The script a loop runs after its body.
    pub(super) next: Option<usize>,
    /// Whether a loop variable list may name the variable.
    pub(super) loops_over: bool,
    /// Whether a handler's names may. One whose script is the next handler's
    /// leaves its own names set.
    pub(super) handles: bool,
    /// Whether a list looped over is not a literal empty one, if any is.
    pub(super) iterates: Option<bool>,
    /// What a loop's variables hold on its first pass, if the text says.
    pub(super) first_pass: Vec<(String, String)>,
    pub(super) scripts: Vec<usize>,
    pub(super) expressions: Vec<usize>,
    /// What each handler takes, by its script.
    pub(super) handlers: Vec<(Option<usize>, Option<CompletionCode>)>,
}

/// The completion each handler of `plan` takes, with the word of its script:
/// `None` for one that takes only some errors, or that the text leaves open.
pub(super) fn handled_codes(
    plan: &ClausePlan,
    words: &[&str],
    registry: Registry<'_>,
) -> Vec<(Option<usize>, Option<CompletionCode>)> {
    let numbers = Numbers::Target(registry.numbers());
    let mut handlers = Vec::new();
    for clause in &plan.clauses {
        let Some((pattern, vocabulary)) = clause.handler() else {
            continue;
        };
        let pattern = words.get(pattern).copied();
        let code = match vocabulary {
            HandlerMatch::CompletionCode => {
                pattern.and_then(|word| completion_code_selector(word, numbers))
            }
            HandlerMatch::ErrorCodePrefix => pattern
                .is_some_and(str::is_empty)
                .then_some(CompletionCode::Error),
        };
        handlers.push((clause.operand(ArgRole::Body), code));
    }
    handlers
}

impl CallShape {
    /// Whether what gives a script of this `timing` its variables may name it.
    pub(super) const fn names_in(&self, timing: Option<ClauseTiming>) -> bool {
        match timing {
            Some(ClauseTiming::PerIteration) => self.loops_over,
            Some(ClauseTiming::Selected) => self.handles,
            _ => false,
        }
    }

    /// The words of a call of `count` words in the order they run: a `for`
    /// runs its next script after its body.
    pub(super) fn order(&self, count: usize) -> impl Iterator<Item = usize> + use<> {
        let next = self.next.map(|next| next + 1);
        (0..count)
            .filter(move |word| next != Some(*word))
            .chain(next)
    }

    pub(super) fn timing(&self, index: usize) -> Option<ClauseTiming> {
        let mut timings = self.timings.iter();
        timings
            .find(|(word, _)| *word == index)
            .map(|(_, timing)| *timing)
    }
}

/// What the constant conditions of a call settle.
#[derive(Default)]
pub(super) struct Constants {
    /// The outcome of the last condition.
    pub(super) last: Option<bool>,
    /// Whether one before chose its script, and so no later one.
    pub(super) chosen: bool,
}

impl Constants {
    /// Whether the next script may run: one of a loop that `iterates` over
    /// something, or one the last condition chooses if `conditional`.
    pub(super) fn run(
        &mut self,
        timing: Option<ClauseTiming>,
        conditional: bool,
        iterates: Option<bool>,
    ) -> bool {
        match timing {
            Some(ClauseTiming::Selected) => {
                let refused = conditional && self.last == Some(false);
                let runs = !self.chosen && !refused;
                self.chosen |= conditional && self.last == Some(true);
                runs
            }
            Some(ClauseTiming::PerIteration | ClauseTiming::LoopFixture(LoopPhase::Next)) => {
                iterates != Some(false) && self.last != Some(false)
            }
            _ => true,
        }
    }
}

/// How a command that ends a script leaves it.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Departure {
    /// The completion, if the text settles it.
    completion: Option<ExactInvocationCompletion>,
    /// Whether a command ran before it in the script.
    preceded: bool,
}

impl Departure {
    /// How `command` leaves its script, or `None` where it goes on.
    pub(super) fn of(
        command: &SegmentedCommand,
        first: bool,
        registry: Registry<'_>,
    ) -> Option<Self> {
        let (head, args) = command.texts.split_first()?;
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let leaves = Traits::TERMINATES_BLOCK | Traits::TRANSFERS_CONTROL;
        registry
            .call_traits(head, &words)
            .intersects(leaves)
            .then(|| Self {
                completion: registry.exact_invocation_completion_words(
                    head,
                    InvocationArguments::literals(&words),
                    None,
                ),
                preceded: !first,
            })
    }

    const fn code(self) -> Option<CompletionCode> {
        match self.completion {
            Some(ExactInvocationCompletion::Tcl(code)) => Some(code),
            _ => None,
        }
    }

    /// Whether the loop around the script goes on to its next pass.
    pub(super) fn starts_the_next_pass(self) -> bool {
        self.code() == Some(CompletionCode::Continue)
    }

    /// Whether the loop around the script ends there and what follows it runs.
    pub(super) fn leaves_the_loop(self) -> bool {
        self.code() == Some(CompletionCode::Break)
    }

    /// Whether it leaves a loop around the script, too.
    const fn leaves_a_loop(self) -> bool {
        !matches!(
            self.completion,
            None | Some(ExactInvocationCompletion::Tcl(
                CompletionCode::Break | CompletionCode::Continue
            ))
        )
    }
}

/// What came of a script whose completion the call observes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Protected {
    MayGoOn,
    /// It leaves, and the script at this argument handles that.
    HandledBy(usize),
    /// It leaves, and so does the call once its last script has run.
    LeftBy(Departure),
}

/// What the last condition says of the variable.
#[derive(Clone, Copy, Default)]
pub(super) struct Answer {
    /// Whether it is set where the condition is true, and where it is false.
    pub(super) met: bool,
    pub(super) refused: bool,
    /// Whether the condition asks about it at all.
    pub(super) asked: bool,
}

/// The walk of one call through its words.
pub(super) struct CallWalk<'c> {
    head: &'c str,
    words: &'c [&'c str],
    pub(super) shape: CallShape,
    pub(super) constants: Constants,
    pub(super) answer: Answer,
    /// Whether every branch so far that goes on sets it.
    pub(super) arms: Option<bool>,
    /// Whether the next script is chosen by a condition.
    pub(super) conditional: bool,
    /// Whether a loop's body sets it.
    pub(super) passed: bool,
    pub(super) protected: Protected,
}

impl<'c> CallWalk<'c> {
    pub(super) fn new(head: &'c str, words: &'c [&'c str], shape: CallShape) -> Self {
        Self {
            head,
            words,
            shape,
            constants: Constants::default(),
            answer: Answer::default(),
            arms: None,
            conditional: true,
            passed: false,
            protected: Protected::MayGoOn,
        }
    }

    /// Whether the script at `index` spells a command that ends or restarts a
    /// loop, perhaps one a condition chooses.
    fn may_jump(&self, index: usize, registry: Registry<'_>) -> bool {
        let jumps = Traits::BREAKS_LOOP | Traits::CONTINUES_LOOP;
        self.words[index]
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter_map(|word| registry.get(word))
            .any(|spec| spec.traits.intersects(jumps))
    }

    /// Whether another script than the one at `index` handles what the
    /// protected one left with, or none does.
    pub(super) fn passes_by(&self, index: usize) -> bool {
        self.protected != Protected::MayGoOn && self.protected != Protected::HandledBy(index)
    }

    /// Whether the call is left at once where its script at `index` is left
    /// `how`.
    pub(super) fn leaves_with(
        &mut self,
        index: usize,
        timing: Option<ClauseTiming>,
        how: Departure,
        registry: Registry<'_>,
    ) -> bool {
        let certain = self.constants.last == Some(true);
        match timing {
            Some(ClauseTiming::Always | ClauseTiming::LoopFixture(LoopPhase::Init)) => true,
            Some(ClauseTiming::PerIteration) => {
                (certain || self.shape.iterates == Some(true))
                    && how.leaves_a_loop()
                    && !self.may_jump(index, registry)
            }
            Some(ClauseTiming::Selected) if self.protected == Protected::HandledBy(index) => {
                self.protected = Protected::LeftBy(how);
                false
            }
            Some(ClauseTiming::Selected) => certain && self.constants.chosen,
            Some(ClauseTiming::Protected) => {
                self.protected = self.handling(index, how, registry);
                false
            }
            _ => false,
        }
    }

    /// Which handler takes what the protected script at `index` leaves with.
    fn handling(&self, index: usize, how: Departure, registry: Registry<'_>) -> Protected {
        let boundary = registry.control_arm_semantics(self.head, self.words, index);
        if boundary == Some(ControlArmSemantics::CompletionBoundary) {
            return Protected::MayGoOn;
        }
        self.handler(how).unwrap_or(Protected::MayGoOn)
    }

    /// As [`Self::handling`], or `None` where the text does not settle it: a
    /// command before the one that leaves may fail and reach another handler.
    fn handler(&self, how: Departure) -> Option<Protected> {
        how.completion?;
        let fails = how.code() == Some(CompletionCode::Error);
        let handlers = &self.shape.handlers;
        let errors =
            |code: Option<CompletionCode>| code.is_none_or(|it| it == CompletionCode::Error);
        if how.preceded && !fails && handlers.iter().any(|&(_, code)| errors(code)) {
            return None;
        }
        let mut open = handlers
            .iter()
            .filter(|(_, code)| code.is_none() && fails || code.is_some() && *code == how.code());
        match open.next() {
            Some((script, Some(_))) => Some(Protected::HandledBy((*script)?)),
            Some((_, None)) => None,
            None => Some(Protected::LeftBy(how)),
        }
    }

    /// Whether the call leaves the variable set, where its last script ended
    /// with it `bound`.
    pub(super) fn leaves_bound(&self, bound: bool) -> bool {
        if !self.shape.handlers.is_empty() {
            let succeeds = |&(_, code): &(_, Option<_>)| code == Some(CompletionCode::Ok);
            let handled = self.shape.handlers.iter().any(succeeds);
            return bound || handled && self.arms == Some(true);
        }
        let settled = match self.arms {
            Some(arms) => arms && (bound || self.answer.refused || self.constants.chosen),
            None => bound || (self.answer.refused && !self.shape.scripts.is_empty()),
        };
        settled || self.shape.loops_over && self.shape.iterates == Some(true)
    }
}
