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
//! The global and namespace variables that a procedure writes, where the solve
//! follows each write: what the procedure returns then says nothing of them
//! (#3852).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};

use rustc_hash::FxHashSet;
use tcl_registry::frame_effect::FrameArgLayout;
use tcl_registry::{ArgRole, CommandRegistry, Traits};

use super::shared::{Frame, places_of};
use super::{KnownProcs, code_words};
use crate::cell_reads::global_key;
use crate::cfg::BlockId;
use crate::compilation_unit::FunctionUnit;
use crate::ir::{Script, Statement};
use crate::ir_helpers::{
    CommandWord, EvaluatedCommandSubstitutions, evaluated_command_substitutions, nested_bodies,
    statement_command_words, text_command_substitutions, variable_write_effects_from_commands,
};
use crate::taint_interproc::{ProcTaintSummary, global_script};

/// Among the stores of a procedure: one variable, whose name it computes, gets
/// a constant.
pub(super) const COMPUTED_NAME: &str = "";

/// How deep scripts in scripts are read.
const MAX_SCRIPT_DEPTH: u32 = 8;

/// The shared variables that a procedure and those it calls write, or `None`
/// where they may write one in a way that the solve does not follow.
pub(crate) fn written_shared(
    fu: &FunctionUnit,
    registry: &CommandRegistry,
    summaries: &HashMap<String, ProcTaintSummary>,
) -> Option<BTreeSet<String>> {
    let (cfg, ssa) = (&fu.cfg, &fu.ssa);
    if fu.complexity_guarded {
        return None;
    }
    let places = |name: &str| -> Vec<String> {
        let places = places_of(name, cfg, &ssa.frame_links, Frame::Local);
        places.into_iter().map(|place| place.variable).collect()
    };
    let is_link = |at: (BlockId, usize), name: &str| {
        let mut links = ssa.frame_links.iter();
        links.any(|link| link.at == at && link.local == name && !link.writes_value)
    };
    let mut stores = BTreeSet::new();
    let mut written = FxHashSet::default();
    for (&id, block) in &ssa.blocks {
        for (index, stmt) in block.statements.iter().enumerate() {
            let is_constant = constant_target(&stmt.statement).is_some();
            for name in stmt.defs.keys().map(|&var| ssa.var_name(var)) {
                if !is_alias(&stmt.statement, registry) {
                    written.insert(name.split('(').next().unwrap_or_default());
                }
                for variable in places(name) {
                    if !variable.starts_with('\0') {
                        stores.insert(variable);
                    } else if is_constant || is_link((id, index), name) {
                        stores.insert(COMPUTED_NAME.to_owned());
                    } else {
                        return None;
                    }
                }
            }
        }
    }
    let hidden = Hidden {
        registry,
        summaries,
        caller: &ssa.name,
        written: &written,
        places: &places,
        stores: RefCell::new(stores),
        named: RefCell::default(),
        depth: Cell::new(0),
    };
    let is_hidden = code_words::statements(fu).any(|stmt| hidden.in_statement(stmt))
        || code_words::any_substituted(fu, registry, &|found| hidden.in_substituted(found));
    (!is_hidden).then(|| hidden.into_stores()).flatten()
}

fn is_alias(stmt: &Statement, registry: &CommandRegistry) -> bool {
    matches!(stmt, Statement::Call { command, .. } | Statement::Barrier { command, .. }
        if registry.frame_effect(command)
            .is_some_and(|effect| effect.layout == FrameArgLayout::AliasPairs))
}

/// The writes of a procedure that the solve of shared variables does not
/// follow: to a computed name, or by a script it does not read.
struct Hidden<'a> {
    registry: &'a CommandRegistry,
    summaries: &'a HashMap<String, ProcTaintSummary>,
    caller: &'a str,
    /// The names that statements of the procedure write.
    written: &'a FxHashSet<&'a str>,
    /// The shared variables that a name stands for.
    places: &'a dyn Fn(&str) -> Vec<String>,
    stores: RefCell<BTreeSet<String>>,
    /// Words that may name a variable to a command out of sight.
    named: RefCell<Vec<String>>,
    depth: Cell<u32>,
}

impl Hidden<'_> {
    fn into_stores(self) -> Option<BTreeSet<String>> {
        let stores = self.stores.into_inner();
        let names_one = |text: &String| {
            let mut stores = stores.iter();
            stores.any(|name| text.contains(tcl_syntax::naming::key_tail(name)))
        };
        let is_hidden = self.named.into_inner().iter().any(names_one);
        (!is_hidden).then_some(stores)
    }

    fn in_statement(&self, stmt: &Statement) -> bool {
        // The solve reads such a script.
        if let Some(script) = global_script(stmt, self.registry) {
            self.in_script(&script);
            return false;
        }
        if let Some(name) = constant_target(stmt) {
            if is_computed(name) {
                self.stores.borrow_mut().insert(COMPUTED_NAME.to_owned());
            }
            return false;
        }
        match stmt {
            Statement::AssignExpr { name, .. } | Statement::AssignValue { name, .. } => {
                is_computed(name)
            }
            // Kept whole, as is each loop with a command in its condition.
            Statement::UpFrame { .. }
            | Statement::While { .. }
            | Statement::For { .. }
            | Statement::Foreach { .. }
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Catch { .. }
            | Statement::Try { .. } => self.keep(|constants| self.stores_input(stmt, constants)),
            _ => statement_command_words(stmt).is_some_and(|words| self.in_command(&words)),
        }
    }

    fn in_substituted(&self, found: &EvaluatedCommandSubstitutions) -> bool {
        let is_built = |words: &Vec<CommandWord>| {
            let mut scripts = self.scripts(words).filter(|word| word.substituted);
            scripts.any(|word| !self.in_value(word))
        };
        // What such a call passes does not reach the parameters.
        let stores_an_argument = |words: &[CommandWord]| {
            words.iter().skip(1).any(|word| word.substituted) && self.calls_a_writer(words)
        };
        let mut commands = found.all_commands();
        commands.any(|words| {
            self.in_command(words) || stores_an_argument(words) || self.has_lambda(words)
        }) || (found.opaque && !found.all_commands().any(is_built))
    }

    fn callee(&self, words: &[CommandWord]) -> Option<&ProcTaintSummary> {
        let known = KnownProcs::Summaries(self.summaries);
        let name = known.resolve(words.first()?.literal()?, self.caller)?;
        self.summaries.get(&name)
    }

    fn calls_a_writer(&self, words: &[CommandWord]) -> bool {
        self.callee(words).is_some_and(is_writer)
    }

    /// The scripts among the words of a command.
    fn scripts<'w>(&self, words: &'w [CommandWord]) -> impl Iterator<Item = &'w CommandWord> {
        self.words_of(words, ArgRole::Body)
    }

    /// Whether a word is the function of an `apply`. The solve follows the body
    /// of one that a statement of the procedure runs.
    fn has_lambda(&self, words: &[CommandWord]) -> bool {
        let mut lambdas = self.words_of(words, ArgRole::LambdaLiteral);
        lambdas.next().is_some()
    }

    fn words_of<'w>(
        &self,
        words: &'w [CommandWord],
        role: ArgRole,
    ) -> impl Iterator<Item = &'w CommandWord> {
        let texts: Vec<&str> = words.iter().map(|word| &*word.text).collect();
        let found = texts
            .split_first()
            .map(|(head, args)| self.registry.arg_indices_for_role(head, args, role));
        let found = found.into_iter().flatten();
        found.filter_map(|index| words.get(index + 1))
    }

    fn in_command(&self, words: &[CommandWord]) -> bool {
        let Some((head, args)) = words.split_first() else {
            return false;
        };
        let Some(name) = head.literal() else {
            return self.in_computed_command(args);
        };
        if let Some(callee) = self.callee(words) {
            let names_a_variable = |index: usize| {
                let word = args.get(index);
                word.is_none_or(|word| word.literal().is_none())
            };
            let mut places = callee.places.iter();
            self.stores
                .borrow_mut()
                .extend(callee.stores.iter().flatten().cloned());
            return callee.stores.is_none() || places.any(|place| names_a_variable(place.param));
        }
        if self.registry.get(name).is_none() {
            for word in args {
                self.may_name(word);
            }
        }
        if let Some(is_hidden) = self.in_frame_command(name, args) {
            return is_hidden;
        }
        let literals: Vec<&str> = args.iter().map(|word| &*word.text).collect();
        let written = variable_write_effects_from_commands([&words.to_vec()], self.registry);
        // The body of a procedure runs where that is called.
        let is_definition = self.callee(args).is_some()
            && self.words_of(words, ArgRole::ParamList).next().is_some();
        let scripts = self.scripts(words).filter(|_| !is_definition);
        let mut scripts = scripts.peekable();
        let is_shared = |name: &String| !(self.places)(name).is_empty();
        let keeps_a_result = scripts.peek().is_some() && written.names.iter().any(is_shared);
        let out_of_sight = Traits::SOURCES_FILE | Traits::RUNS_EVENT_HANDLERS;
        let traits = self.registry.call_traits(name, &literals);
        let mut prefixes = self.words_of(words, ArgRole::CommandPrefix);
        written.opaque
            || keeps_a_result
            || traits.intersects(out_of_sight)
            || self
                .words_of(words, ArgRole::LambdaLiteral)
                .any(|word| word.substituted)
            || prefixes.any(|prefix| self.in_prefix(prefix, words))
            || scripts.any(|word| {
                self.in_value(word) || (!word.substituted && self.in_script(&word.text))
            })
    }

    /// Whether a command that links names or runs a script in some frame may
    /// write one. `None` where its words tell.
    fn in_frame_command(&self, name: &str, args: &[CommandWord]) -> Option<bool> {
        let registry = self.registry;
        let effect = registry.frame_effect(name)?;
        let literals: Vec<&str> = args.iter().map(|word| &*word.text).collect();
        let (level, rest) = effect.resolve_for_version(&literals, registry.runtime_version());
        let rest = &args[args.len() - rest.len()..];
        match effect.layout {
            FrameArgLayout::AliasPairs if !level.is_current_frame() && !level.is_global_frame() => {
                let mut pairs = rest.as_chunks::<2>().0.iter();
                Some(pairs.any(|[target, local]| {
                    self.written.contains(&*local.text) && !self.is_parameter(target)
                }))
            }
            FrameArgLayout::ScriptInSelectedFrame if !level.is_current_frame() => {
                let [script] = rest else {
                    return Some(true);
                };
                if script.braced_literal {
                    return Some(self.in_script(&script.text) && !level.is_global_frame());
                }
                Some(self.built(script).is_none_or(|text| self.in_script(&text)))
            }
            FrameArgLayout::ScriptInCurrentFrame if rest.len() > 1 => {
                for word in rest {
                    self.may_name(word);
                }
                Some(rest.iter().any(|word| word.substituted))
            }
            _ => None,
        }
    }

    fn is_parameter(&self, word: &CommandWord) -> bool {
        let name = word.text.strip_prefix('$').map(|name| {
            let braced = name.strip_prefix('{');
            braced.map_or(name, |name| name.trim_end_matches('}'))
        });
        let summary = self.summaries.get(self.caller);
        name.is_some_and(|name| {
            summary.is_some_and(|summary| summary.params.iter().any(|param| param == name))
        })
    }

    /// Whether `$command $word` may write one, as a procedure that does or by
    /// a name among the words.
    fn in_computed_command(&self, args: &[CommandWord]) -> bool {
        for word in args {
            self.may_name(word);
        }
        let mut others = self.summaries.iter();
        others.any(|(name, summary)| name != self.caller && is_writer(summary))
    }

    /// Whether the command that `prefix`, one of `words`, starts may write one:
    /// with the words after it (`coroutine c set x $v`) or those it gets later.
    fn in_prefix(&self, prefix: &CommandWord, words: &[CommandWord]) -> bool {
        let at = words.iter().position(|word| std::ptr::eq(word, prefix));
        prefix.substituted
            || self.in_script(&prefix.text)
            || at.is_some_and(|at| self.has_lambda(&words[at..]) || self.in_command(&words[at..]))
    }

    /// Whether a computed script may write one: `$script`, or a command that
    /// `list` builds and that writes by its own name.
    fn in_value(&self, word: &CommandWord) -> bool {
        if !word.substituted {
            return false;
        }
        if let Some(text) = self.built(word) {
            return self.in_script(&text);
        }
        let Some(command) = self.listed(word) else {
            return true;
        };
        let is_named = command.first().is_some_and(|head| !head.substituted);
        if is_named {
            for word in &command {
                self.may_name(word);
            }
        }
        is_named && self.in_command(&command)
    }

    /// The words of the command that `word` builds with `list`.
    fn listed(&self, word: &CommandWord) -> Option<Vec<CommandWord>> {
        let built = text_command_substitutions(&word.text, self.registry);
        let mut built = built.all_commands();
        let (list, None) = (built.next()?, built.next()) else {
            return None;
        };
        let head = list.first()?.literal()?;
        let kept = tcl_registry::taint::words_kept_as_elements(self.registry, head);
        (kept == Some(0)).then(|| list[1..].to_vec())
    }

    /// That command as a script, where each of its words is a plain one.
    fn built(&self, word: &CommandWord) -> Option<String> {
        let is_plain = |word: &CommandWord| {
            let mut chars = word.text.chars();
            !word.substituted
                && !word.text.is_empty()
                && chars.all(|c| c.is_alphanumeric() || "_:-./".contains(c))
        };
        let words = self.listed(word)?;
        let texts: Vec<&str> = words.iter().map(|word| &*word.text).collect();
        words.iter().all(is_plain).then(|| texts.join(" "))
    }

    fn may_name(&self, word: &CommandWord) {
        if !word.substituted {
            self.named.borrow_mut().push(word.text.clone());
        }
    }

    /// Whether the script `text`, which no solve follows, may store more than
    /// constants.
    fn in_script(&self, text: &str) -> bool {
        let depth = self.depth.get();
        if depth >= MAX_SCRIPT_DEPTH {
            return true;
        }
        self.depth.set(depth + 1);
        let profile = self.registry.profile();
        let config = tcl_lexer::LexerConfig::for_profile(profile);
        let module =
            crate::lowering::lower_to_ir_with_dialect(text, self.registry, config, profile);
        let is_hidden = !module.procedures.is_empty()
            || self.keep(|constants| self.any_stores_input(&module.top_level, constants));
        self.depth.set(depth);
        is_hidden
    }

    /// Run `test`, and where it does not hold add the names it found constants
    /// for.
    fn keep(&self, test: impl FnOnce(&mut BTreeSet<String>) -> bool) -> bool {
        let mut constants = BTreeSet::new();
        let is_hidden = test(&mut constants);
        if !is_hidden {
            self.stores.borrow_mut().extend(constants);
        }
        is_hidden
    }

    fn any_stores_input(&self, script: &Script, constants: &mut BTreeSet<String>) -> bool {
        let mut statements = script.statements.iter();
        statements.any(|stmt| self.stores_input(stmt, constants))
    }

    /// Whether `stmt`, which no solve follows, may store more than a constant.
    fn stores_input(&self, stmt: &Statement, constants: &mut BTreeSet<String>) -> bool {
        let writes = |words: &Vec<CommandWord>| {
            let written = variable_write_effects_from_commands([words], self.registry);
            written.opaque || !written.names.is_empty() || self.calls_a_writer(words)
        };
        let found = evaluated_command_substitutions(stmt, self.registry);
        if self.in_substituted(&found) || found.all_commands().any(writes) {
            return true;
        }
        if let Some(name) = constant_target(stmt) {
            if is_computed(name) {
                constants.insert(COMPUTED_NAME.to_owned());
            } else {
                constants.extend((self.places)(name));
                let is_plain = !name.contains("::");
                constants.extend(is_plain.then(|| global_key(array_of(name))));
            }
            return false;
        }
        let stores_input = match stmt {
            Statement::Call { .. } | Statement::Barrier { .. } => statement_command_words(stmt)
                .is_none_or(|words| {
                    writes(&words) || self.has_lambda(&words) || self.in_command(&words)
                }),
            Statement::If { .. }
            | Statement::For { .. }
            | Statement::While { .. }
            | Statement::Switch { .. }
            | Statement::Block { .. }
            | Statement::UpFrame { .. }
            | Statement::Return { .. }
            | Statement::ExprEval { .. } => false,
            Statement::Catch {
                result_var,
                options_var,
                ..
            } => result_var.is_some() || options_var.is_some(),
            Statement::Try { handlers, .. } => !handlers.is_empty(),
            _ => true,
        };
        let mut bodies = nested_bodies(stmt).into_iter();
        stores_input || bodies.any(|body| self.any_stores_input(body, constants))
    }
}

fn is_writer(summary: &ProcTaintSummary) -> bool {
    let stores = summary.stores.as_ref();
    stores.is_none_or(|stores| !stores.is_empty())
}

fn array_of(name: &str) -> &str {
    name.split('(').next().unwrap_or_default()
}

/// The variable that gets a value with no input in it.
fn constant_target(stmt: &Statement) -> Option<&str> {
    match stmt {
        Statement::AssignConst { name, .. } | Statement::Incr { name, .. } => Some(name),
        Statement::AssignValue { name, value, .. } => {
            (!value.contains(['$', '['])).then_some(name.as_str())
        }
        _ => None,
    }
}

fn is_computed(name: &str) -> bool {
    array_of(name).contains(['$', '['])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compilation_unit::CompilationUnit;

    /// What `f` stores, or `hidden`.
    fn stores(source: &str) -> String {
        let registry = tcl_registry::default_registry();
        let cu = CompilationUnit::build_for(source, registry, false);
        let mut summaries: HashMap<String, ProcTaintSummary> = (cu.ir_module.procedures.iter())
            .map(|(name, proc)| {
                let summary = ProcTaintSummary::untainted(name, &proc.params);
                (name.clone(), summary)
            })
            .collect();
        for _ in 0..3 {
            for (name, fu) in &cu.procedures {
                let found = written_shared(fu, registry, &summaries);
                summaries.get_mut(name).unwrap().stores = found;
            }
        }
        let found = &summaries["::f"].stores;
        found.as_ref().map_or_else(
            || "hidden".to_owned(),
            |names| names.iter().cloned().collect::<Vec<_>>().join(" "),
        )
    }

    #[test]
    fn a_constant_in_a_script_out_of_sight_is_followed() {
        let mut wrong = Vec::new();
        for body in [
            "set ::x a",
            "uplevel #0 {set x a}",
            "uplevel 1 {set x a}",
            "time {set ::x a}",
            "catch {if {1} {set ::x a}}",
            "while {[g]} {set ::x a}",
            "uplevel #0 [list set x a]",
            "proc k {} {set ::x a}; k",
            "namespace eval :: {set x a}",
            "time {if {[g]} {catch {set ::x a}}}",
        ] {
            let source = format!("proc g {{}} {{return 0}}\nproc f {{}} {{{body}}}\n");
            let found = stores(&source);
            if found != "::x" {
                wrong.push(format!("{body}: {found}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn input_in_a_script_out_of_sight_is_not() {
        for body in [
            "uplevel 1 {set x [gets stdin]}",
            "time {set ::x [gets stdin]}",
            "catch {if {1} {set ::x [gets stdin]}}",
            "while {[g]} {set ::x [gets stdin]}",
            "set ::$::n [gets stdin]",
            "upvar 1 x y; set y [gets stdin]",
            "coroutine c h",
            "coroutine c apply {{} {set ::x [gets stdin]}}",
            "set y [apply {{} {set ::x [gets stdin]}}]",
            "apply $::l",
            "lsort -command {apply {{a b} {set ::x [gets stdin]}}} {1 2}",
            "$::c ::x [gets stdin]",
            "vwait ::done",
            "set ::x a; [g] ::x",
        ] {
            let source = format!(
                "proc g {{}} {{return 0}}\nproc h {{}} {{set ::x [gets stdin]}}\nproc f {{}} {{{body}}}\n"
            );
            assert_eq!(stores(&source), "hidden", "{body}");
        }
    }
}
