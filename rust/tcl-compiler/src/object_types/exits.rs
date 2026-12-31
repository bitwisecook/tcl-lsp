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

//! The ways a procedure or method body can end, read from its statements.
//!
//! What a body returns is known only when every way out is: each `return`, the
//! result of the last command of each branch, a `tailcall`, and a `return`
//! that a helper makes for its caller. A script that is known only when it
//! runs may hold another `return`.

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashSet};

use tcl_registry::completion::CompletionCode;
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::value_transfer::completion::ReturnDecoding;
use tcl_registry::{
    ArgRole, CommandBindingDefinitionKind, CommandBindingTransition, CommandRegistry,
    InvocationArguments, InvocationWord, NamespaceTransition, Traits, TransitionSubject,
};

use crate::alias::{invocation_transitions, is_unresolved_handler};
use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use crate::ir::{CommandTokens, Module, Script, Statement, for_each_statement};
use crate::ir_helpers::{
    CommandWord, commands_of_script, evaluated_command_substitutions, statement_command_words,
};

/// The commands of a module that end more than their own body.
pub(super) struct Exits<'a> {
    module: &'a Module,
    registry: &'a CommandRegistry,
    /// The simple names of the procedures and methods that may return from
    /// their caller (`return -code return`).
    leaving: OnceCell<HashSet<&'a str>>,
    /// The commands and methods that are given a text with a `return` in it.
    given_returns: OnceCell<HashSet<String>>,
    computed_commands: OnceCell<BTreeSet<String>>,
    /// The same of the other files of the program.
    computed_elsewhere: Option<&'a BTreeSet<String>>,
}

impl<'a> Exits<'a> {
    pub(super) fn of(
        cu: &'a CompilationUnit,
        registry: &'a CommandRegistry,
        computed_elsewhere: Option<&'a BTreeSet<String>>,
    ) -> Self {
        Self {
            module: &cu.ir_module,
            registry,
            leaving: OnceCell::new(),
            given_returns: OnceCell::new(),
            computed_commands: OnceCell::new(),
            computed_elsewhere,
        }
    }

    /// The value texts that `unit` can return, or `None` when it can return
    /// something that is not one of them.
    pub(super) fn returned_values(
        &self,
        unit: &FunctionUnit,
        body: &Script,
    ) -> Option<Vec<String>> {
        if unit.complexity_guarded {
            return None;
        }
        let mut walk = ExitWalk {
            exits: self,
            values: Vec::new(),
        };
        walk.script(body, true)?;
        (!walk.values.is_empty() && !self.word_leaves(body)).then_some(walk.values)
    }

    /// Whether the type lattice sees all that decides what the command `key`
    /// returns.
    pub(super) fn lattice_reads_all(&self, key: &str, body: &Script) -> bool {
        !self.leaves_unseen(key, body)
            && returned_names(body)
                .iter()
                .all(|name| !self.changes_unseen(body, name, false))
    }

    /// The names that `body` assigns and that may change in a way that no
    /// assignment shows.
    pub(super) fn assigned_names_changed_unseen(&self, body: &Script) -> HashSet<String> {
        let mut names = HashSet::new();
        for_each_statement(body, &mut |statement| {
            if let Statement::AssignValue { name, .. } = statement {
                names.insert(name.clone());
            }
        });
        names.retain(|name| self.changes_unseen(body, name, true));
        names
    }

    /// Whether a command in `body` may give the variable `name` another
    /// object. With `strict` that includes every command that is given the
    /// name and isn't known, and what the control flow shows already.
    fn changes_unseen(&self, body: &Script, name: &str, strict: bool) -> bool {
        // `set z $o; $z destroy` destroys the object of both.
        let mut same_object = vec![name.to_owned()];
        for_each_statement(body, &mut |statement| {
            if let Statement::AssignValue { name, value, .. } = statement
                && same_object.iter().any(|known| reads_only(value, known))
            {
                same_object.push(name.clone());
            }
        });
        let mut changes = self.makes_again(body, &same_object);
        for_each_statement(body, &mut |statement| {
            changes = changes
                || statement_command_words(statement).is_some_and(|words| {
                    self.command_changes(&words, &same_object, (false, strict))
                })
                || evaluated_command_substitutions(statement, self.registry)
                    .all_commands()
                    .any(|words| self.command_changes(words, &same_object, (true, strict)));
        });
        changes
    }

    /// Whether `body` gives the name of the object in `same_object` to an
    /// object of another class: `set o [A create x]; …; B create x`.
    fn makes_again(&self, body: &Script, same_object: &[String]) -> bool {
        let (mut own, mut all) = (HashSet::new(), HashSet::new());
        for_each_statement(body, &mut |statement| {
            let assigned = matches!(statement, Statement::AssignValue { name, .. }
                if same_object.contains(name));
            let embedded = evaluated_command_substitutions(statement, self.registry);
            let written = statement_command_words(statement);
            for words in embedded.all_commands().chain(&written) {
                let made = words
                    .get(1)
                    .and_then(|word| word.literal())
                    .and_then(|word| self.registry.uniform_manufacturer_names_instance_at(word))
                    .and_then(|at| words.get(at + 1));
                if let Some(made) = made {
                    let creation = (words[0].text.clone(), made.text.clone());
                    if assigned {
                        own.insert(creation.clone());
                    }
                    all.insert(creation);
                }
            }
        });
        all.difference(&own).any(|(_, made)| {
            same_object.iter().any(|name| reads_only(made, name))
                || own.iter().any(|(_, known)| known == made)
        })
    }

    /// `same_object` holds the name first, then the variables that hold its
    /// object.
    fn command_changes(
        &self,
        words: &[CommandWord],
        same_object: &[String],
        (inside, strict): (bool, bool),
    ) -> bool {
        let (Some((head, args)), Some(name)) = (words.split_first(), same_object.first()) else {
            return false;
        };
        let reads =
            |word: &CommandWord| same_object.iter().any(|name| reads_only(&word.text, name));
        if reads(head) {
            // A new object can take the name of the destroyed one.
            return args
                .first()
                .and_then(|word| self.registry.object_command_method(word.literal()?))
                .is_some_and(|method| method.destructive);
        }
        let given = args.iter().any(|word| holds_name(&word.text, name));
        let Some(spec) = self.registry.get(&head.text) else {
            return given && self.may_write_for_caller(&head.text).unwrap_or(strict);
        };
        let texts: Vec<&str> = args.iter().map(|word| word.text.as_str()).collect();
        let traits = self.registry.call_traits(&head.text, &texts);
        let written = self
            .registry
            .arg_indices_for_role(&head.text, &texts, ArgRole::VarWrite);
        let mut written = written.iter().filter_map(|&at| texts.get(at));
        given && traits.intersects(Traits::DYNAMIC_EVAL_BODY)
            || given && strict && spec.traits.contains(Traits::CREATES_SCOPE_ALIAS)
            || (inside || strict)
                && written
                    .any(|word| word.contains(['$', '[']) || strict && inside && *word == name)
            || args.iter().any(reads) && self.moves_a_command(words)
    }

    /// Whether a command that gets a computed name may replace the procedure
    /// `key`, so that it is another one than its definition shows.
    pub(super) fn may_replace(&self, key: &str) -> bool {
        self.computed_commands()
            .iter()
            .chain(self.computed_elsewhere.into_iter().flatten())
            .any(|known_part| key.contains(known_part.as_str()))
    }

    /// The part in front of the first substitution of each computed name that
    /// a command gets.
    pub(super) fn computed_commands(&self) -> &BTreeSet<String> {
        self.computed_commands.get_or_init(|| {
            let mut found = BTreeSet::new();
            self.for_each_command(|_, words| self.add_computed_names(words, &mut found));
            found
        })
    }

    fn add_computed_names(&self, words: &[CommandWord], found: &mut BTreeSet<String>) {
        let Some((head, args)) = words.split_first() else {
            return;
        };
        let Some(head) = head.literal() else {
            return;
        };
        let texts = args;
        // `uplevel #0 [list proc $name {} $body]`
        if self.registry.is_canonical_list_command(head) {
            self.add_computed_names(texts, found);
        }
        let args: Vec<InvocationWord<'_>> = args.iter().map(CommandWord::invocation_word).collect();
        for binding in invocation_transitions(self.registry, head, &args).command_bindings() {
            let name = match binding {
                CommandBindingTransition::Move { to: name, .. }
                | CommandBindingTransition::Alias { alias: name, .. }
                | CommandBindingTransition::Define {
                    name,
                    kind: CommandBindingDefinitionKind::Procedure,
                } => name,
                CommandBindingTransition::Unknown { .. } => {
                    found.insert(String::new());
                    continue;
                }
                _ => continue,
            };
            if let TransitionSubject::Unknown { argument_index, .. } = name {
                let text = texts.get(*argument_index).map_or("", |word| &word.text);
                found.insert(known_part(text));
            }
        }
    }

    /// The procedures without a `return`, where the module runs another file
    /// that can define them again.
    pub(super) fn may_be_defined_elsewhere(&self) -> HashSet<String> {
        let mut sources = false;
        self.for_each_command(|_, words| {
            sources |= words[0]
                .literal()
                .and_then(|head| self.registry.get(head))
                .is_some_and(|spec| spec.traits.contains(Traits::SOURCES_FILE));
        });
        if !sources {
            return HashSet::new();
        }
        let has_return = |body: &Script| {
            let mut found = false;
            for_each_statement(body, &mut |statement| {
                found |= matches!(statement, Statement::Return { .. });
            });
            found
        };
        let procedures = self.module.procedures.iter();
        procedures
            .filter(|(_, proc)| !has_return(&proc.body))
            .map(|(key, _)| key.clone())
            .collect()
    }

    /// The simple names of the procedures and methods with a way out that gives
    /// an empty value.
    pub(super) fn returns_nothing(&self) -> HashSet<String> {
        let procedures = self.module.procedures.iter().map(|(k, p)| (k, &p.body));
        let methods = self.module.methods.iter().map(|(k, m)| (k, &m.body));
        procedures
            .chain(methods)
            .filter(|(_, body)| {
                let mut leaves_empty = ends_empty(body);
                for_each_statement(body, &mut |statement| {
                    leaves_empty |= matches!(
                        statement,
                        Statement::Return {
                            value: None,
                            expr: None,
                            ..
                        }
                    );
                });
                leaves_empty
            })
            .map(|(name, _)| simple_name(name).to_owned())
            .collect()
    }

    /// Whether the module gives a command to run for an unknown name or for an
    /// empty one.
    pub(super) fn runs_unresolved(&self) -> bool {
        let is_handler = |name: &str| is_unresolved_handler(self.registry, name);
        let mut found = self.module.procedures.keys().any(|name| is_handler(name));
        self.for_each_command(|_, words| {
            let Some((head, args)) = words.split_first() else {
                return;
            };
            let args: Vec<InvocationWord<'_>> =
                args.iter().map(CommandWord::invocation_word).collect();
            let Some(head) = head.literal().filter(|_| !found) else {
                return;
            };
            let changes = invocation_transitions(self.registry, head, &args);
            found |= changes
                .namespace_transitions()
                .any(|change| matches!(change, NamespaceTransition::SetUnknown { .. }))
                || changes.command_bindings().any(|binding| match binding {
                    CommandBindingTransition::Move { to: name, .. }
                    | CommandBindingTransition::Alias { alias: name, .. } => {
                        name.literal().is_some_and(is_handler)
                    }
                    _ => false,
                });
        });
        found
    }

    /// The objects that a command makes under the name that a variable holds:
    /// where, the variable, and the class.
    pub(super) fn made_again(&self) -> Vec<(u32, String, String)> {
        let mut made = Vec::new();
        self.for_each_command(|offset, words| {
            let named = words
                .get(1)
                .and_then(|word| word.literal())
                .and_then(|word| self.registry.uniform_manufacturer_names_instance_at(word))
                .and_then(|at| words.get(at + 1));
            if let (Some(class), Some(name)) = (words[0].literal(), named)
                && let Some(variable) = read_variable(&name.text)
            {
                made.push((offset, variable.to_owned(), class.to_owned()));
            }
        });
        made
    }

    /// Every command of the module, with the start of the statement it is in.
    fn for_each_command(&self, mut visit: impl FnMut(u32, &[CommandWord])) {
        let module = self.module;
        let procedures = module.procedures.values().map(|proc| &proc.body);
        let methods = module.methods.values().map(|method| &method.body);
        let bodies = module.body_units.values().map(|unit| &unit.body);
        for body in std::iter::once(&module.top_level)
            .chain(procedures)
            .chain(methods)
            .chain(bodies)
        {
            for_each_statement(body, &mut |statement| {
                let offset = statement.span().start();
                let embedded = evaluated_command_substitutions(statement, self.registry);
                let written = statement_command_words(statement);
                for words in embedded.all_commands().chain(&written) {
                    if !words.is_empty() {
                        visit(offset, words);
                    }
                }
            });
        }
    }

    /// Whether the call renames or deletes a command.
    fn moves_a_command(&self, words: &[CommandWord]) -> bool {
        let Some((head, args)) = words.split_first() else {
            return false;
        };
        let args: Vec<InvocationWord<'_>> = args.iter().map(CommandWord::invocation_word).collect();
        head.literal().is_some_and(|head| {
            invocation_transitions(self.registry, head, &args)
                .command_bindings()
                .any(|binding| {
                    matches!(
                        binding,
                        CommandBindingTransition::Move { .. }
                            | CommandBindingTransition::Delete { .. }
                    )
                })
        })
    }

    /// Whether the procedure `head` of this module can write a variable of its
    /// caller, `None` when the module has no such procedure.
    fn may_write_for_caller(&self, head: &str) -> Option<bool> {
        let simple = simple_name(head);
        let mut found = None;
        for (_, procedure) in
            (self.module.procedures.iter()).filter(|(key, _)| simple_name(key) == simple)
        {
            let mut writes = false;
            for_each_statement(&procedure.body, &mut |statement| {
                writes |= match statement {
                    Statement::UpFrame { .. } => true,
                    Statement::Call { command, args, .. }
                    | Statement::Barrier { command, args, .. } => {
                        let words: Vec<&str> = args.iter().map(String::as_str).collect();
                        self.registry.call_traits(command, &words).intersects(
                            Traits::ALIASES_CALLER_FRAME
                                | Traits::EVALUATES_IN_SHIFTED_FRAME
                                | Traits::EVALUATES_CODE,
                        )
                    }
                    _ => false,
                };
            });
            found = Some(writes || found == Some(true));
        }
        found
    }

    /// Whether `body` runs a script that it gets from elsewhere. Only the
    /// calls in this module tell whether that script holds a `return`.
    pub(super) fn runs_given_script(&self, body: &Script) -> bool {
        let mut runs = false;
        for_each_statement(body, &mut |statement| {
            if let Statement::Call { command, args, .. } | Statement::Barrier { command, args, .. } =
                statement
                && !statement.is_return_barrier()
            {
                let words: Vec<&str> = args.iter().map(String::as_str).collect();
                let scripts = self.scripts_of(command, &words);
                runs |= scripts.iter().any(|script| script.starts_with('$'));
            }
        });
        runs
    }

    /// Whether the body of the command `key` visibly has a `return` that its
    /// control flow does not show: one that a helper makes for it, one in a
    /// script for another frame, or one in the text of a computed script.
    fn leaves_unseen(&self, key: &str, body: &Script) -> bool {
        let (mut computed, mut mentioned, mut leaves) = (false, false, false);
        for_each_statement(body, &mut |statement| match statement {
            Statement::Barrier { command, args, .. } if !statement.is_return_barrier() => {
                let words: Vec<&str> = args.iter().map(String::as_str).collect();
                let bodies = self.scripts_of(command, &words);
                computed |= !bodies.is_empty();
                mentioned |= bodies.iter().any(|body| self.mentions_return(body));
            }
            Statement::UpFrame { body, .. } => {
                leaves |= crate::inline_uplevel::body_has_completion_escape(body, self.registry);
            }
            Statement::AssignConst { value, .. } | Statement::AssignValue { value, .. } => {
                mentioned |= self.mentions_return(value);
            }
            Statement::Call { command, args, .. } => {
                mentioned |= args.iter().any(|arg| self.mentions_return(arg));
                let words: Vec<&str> = args.iter().map(String::as_str).collect();
                leaves |= self.leaves_caller(command, words.first().copied())
                    || self.body_returns(command, &words);
            }
            _ => {}
        });
        leaves
            || computed && (mentioned || self.given_returns().contains(simple_name(key)))
            || self.word_leaves(body)
    }

    /// Whether a `[…]` in `body` runs a command that ends the body.
    fn word_leaves(&self, body: &Script) -> bool {
        let mut leaves = false;
        for_each_statement(body, &mut |statement| {
            leaves = leaves
                || evaluated_command_substitutions(statement, self.registry)
                    .all_commands()
                    .any(|words| {
                        let mut words = words.iter().map(|word| word.literal());
                        let Some(head) = words.next().flatten() else {
                            return false;
                        };
                        self.registry.get(head).is_some_and(|spec| {
                            spec.lowering_hook == Some(LoweringHookId::Return)
                                || spec.traits.contains(Traits::REPLACES_FRAME)
                        }) || self.leaves_caller(head, words.next().flatten())
                    });
        });
        leaves
    }

    /// Whether the call `head word …` may return from the body it stands in.
    fn leaves_caller(&self, head: &str, word: Option<&str>) -> bool {
        let leaving = self.leaving.get_or_init(|| self.leaving_commands());
        !leaving.is_empty()
            && (leaving.contains(simple_name(head)) || word.is_some_and(|w| leaving.contains(w)))
    }

    fn leaving_commands(&self) -> HashSet<&'a str> {
        let procedures = self.module.procedures.iter().map(|(k, p)| (k, &p.body));
        let methods = self.module.methods.iter().map(|(k, m)| (k, &m.body));
        procedures
            .chain(methods)
            .filter(|(_, body)| {
                let mut leaves = false;
                for_each_statement(body, &mut |statement| {
                    leaves |= statement.is_return_barrier()
                        && match self.decode_return(statement) {
                            ReturnDecoding::Completes(done) => {
                                done.level > 1
                                    || !matches!(
                                        done.code,
                                        CompletionCode::Ok | CompletionCode::Error
                                    )
                            }
                            ReturnDecoding::Rejects => false,
                            ReturnDecoding::Unknown(_) => true,
                        };
                });
                leaves
            })
            .map(|(key, _)| simple_name(key))
            .collect()
    }

    fn given_returns(&self) -> &HashSet<String> {
        self.given_returns.get_or_init(|| {
            let module = self.module;
            let mut given = HashSet::new();
            let bodies = std::iter::once(&module.top_level)
                .chain(module.procedures.values().map(|p| &p.body))
                .chain(module.methods.values().map(|m| &m.body))
                .chain(module.body_units.values().map(|b| &b.body));
            for body in bodies {
                for_each_statement(body, &mut |statement| {
                    let calls = evaluated_command_substitutions(statement, self.registry);
                    let mut note = |words: &[&str]| {
                        let ours = words
                            .first()
                            .is_some_and(|w| self.registry.get(w).is_none());
                        if ours && words.iter().skip(1).any(|word| self.mentions_return(word)) {
                            given.extend(words.iter().take(2).map(|w| simple_name(w).to_owned()));
                        }
                    };
                    for words in calls.all_commands() {
                        note(
                            &words
                                .iter()
                                .map(|word| word.text.as_str())
                                .collect::<Vec<_>>(),
                        );
                    }
                    if let Statement::Call { command, args, .. }
                    | Statement::Barrier { command, args, .. } = statement
                    {
                        let words = std::iter::once(command).chain(args);
                        note(&words.map(String::as_str).collect::<Vec<_>>());
                    }
                });
            }
            given
        })
    }

    /// Whether a script that `command` runs in this frame may hold a `return`:
    /// `time {return $x}`.
    fn body_returns(&self, command: &str, words: &[&str]) -> bool {
        self.scripts_of(command, words)
            .iter()
            .any(|script| self.mentions_return(script))
    }

    /// The words of `command` that run as a script whose `return` leaves the
    /// body around it. The lambda of an `apply` is none of them.
    fn scripts_of<'w>(&self, command: &str, words: &[&'w str]) -> Vec<&'w str> {
        let traits = self.registry.call_traits(command, words);
        if traits.contains(Traits::EVALUATES_CODE) {
            return words.to_vec();
        }
        self.registry
            .arg_indices_for_role(command, words, ArgRole::Body)
            .iter()
            .filter_map(|&at| words.get(at).copied())
            .collect()
    }

    /// Whether the script `text`, or a script written in one of its words,
    /// holds a command that returns.
    fn mentions_return(&self, text: &str) -> bool {
        commands_of_script(text, self.registry, None)
            .all_commands()
            .any(|words| {
                let returns = words.first().is_some_and(|head| {
                    self.registry.get(&head.text).is_some_and(|spec| {
                        spec.lowering_hook == Some(LoweringHookId::Return)
                            || spec.traits.contains(Traits::REPLACES_FRAME)
                    })
                });
                returns
                    || words.iter().any(|word| {
                        (word.braced_literal || word.raw.starts_with('"'))
                            && word.text.len() < text.len()
                            && self.mentions_return(&word.text)
                    })
            })
    }

    fn decode_return(&self, statement: &Statement) -> ReturnDecoding {
        let words = argument_words(statement);
        self.registry
            .return_completion(InvocationArguments::structured(&words))
    }
}

/// The words after the head of a barrier, as its source wrote them.
fn argument_words(statement: &Statement) -> Vec<InvocationWord<'_>> {
    let Statement::Barrier { args, tokens, .. } = statement else {
        return Vec::new();
    };
    tokens
        .as_ref()
        .filter(|tokens| tokens.word_exprs.len() == args.len() + 1)
        .map_or_else(
            || args.iter().map(|_| InvocationWord::Dynamic).collect(),
            |tokens: &CommandTokens| {
                let words = tokens.word_exprs.iter().skip(1);
                words
                    .map(crate::registry_invocation::invocation_word)
                    .collect()
            },
        )
}

/// The variables whose values `body` returns.
fn returned_names(body: &Script) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut note = |text: &str| {
        let name = text.strip_prefix('$').unwrap_or_default();
        let name = name
            .strip_prefix('{')
            .map_or(name, |name| name.trim_end_matches('}'));
        if !name.is_empty() {
            names.insert(name.to_owned());
        }
    };
    for_each_statement(body, &mut |statement| {
        if let Statement::Return {
            value: Some(value), ..
        } = statement
        {
            note(value);
        }
    });
    if let Some(Statement::Call { args, .. }) = body.statements.last()
        && let [name] = args.as_slice()
    {
        note(&format!("${name}"));
    }
    names
}

/// Whether the last command of `script` can give an empty value because no
/// branch of it runs.
fn ends_empty(script: &Script) -> bool {
    let mut branches = match script.statements.last() {
        None
        | Some(
            Statement::Foreach { is_lmap: false, .. }
            | Statement::While { .. }
            | Statement::For { .. }
            | Statement::If {
                else_body: None, ..
            }
            | Statement::Switch {
                default_body: None, ..
            },
        ) => return true,
        Some(Statement::If {
            clauses, else_body, ..
        }) => clauses
            .iter()
            .map(|clause| &clause.body)
            .chain(else_body)
            .collect::<Vec<_>>(),
        Some(Statement::Switch {
            arms, default_body, ..
        }) => {
            let bodies = arms.iter().filter_map(|arm| arm.body.as_ref());
            bodies.chain(default_body).collect()
        }
        Some(Statement::Try { body, handlers, .. }) => {
            let bodies = handlers.iter().map(|handler| &handler.body);
            std::iter::once(body).chain(bodies).collect()
        }
        Some(_) => Vec::new(),
    };
    branches.drain(..).any(ends_empty)
}

/// Whether `text` is a read of the variable `name` and nothing else.
fn reads_only(text: &str, name: &str) -> bool {
    text.strip_prefix('$').is_some_and(|read| {
        read == name
            || read
                .strip_prefix('{')
                .and_then(|read| read.strip_suffix('}'))
                == Some(name)
    })
}

/// The variable that `text` is a read of.
fn read_variable(text: &str) -> Option<&str> {
    let read = text.strip_prefix('$')?;
    let braced = read
        .strip_prefix('{')
        .and_then(|read| read.strip_suffix('}'));
    let name = braced.unwrap_or(read);
    (!name.contains(['$', '[', '(', '{'])).then_some(name)
}

/// Whether `text` holds `name` as a word that is not a read of the variable.
fn holds_name(text: &str, name: &str) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name).any(|(at, _)| {
        let before = &text[..at];
        !before.ends_with(is_word)
            && !before.ends_with('$')
            && !before.ends_with("${")
            && !text[at + name.len()..].starts_with(is_word)
    })
}

/// The text in front of the first substitution of a computed name, without the
/// colons that it starts with.
fn known_part(name: &str) -> String {
    let known = name.find(['$', '[', '\\']).map_or(name, |end| &name[..end]);
    let mut known = known.trim_start_matches(':').to_owned();
    while known.contains(":::") {
        known = known.replace(":::", "::");
    }
    known
}

fn simple_name(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// Collects the values of a body. Each step gives `None` when the body may
/// return a value that its statements do not tell.
struct ExitWalk<'e, 'a> {
    exits: &'e Exits<'a>,
    values: Vec<String>,
}

impl ExitWalk<'_, '_> {
    /// `last` says whether the result of `script` is the result of the body.
    fn script(&mut self, script: &Script, last: bool) -> Option<()> {
        let count = script.statements.len();
        for (index, statement) in script.statements.iter().enumerate() {
            self.statement(statement, last && index + 1 == count)?;
        }
        Some(())
    }

    fn scripts<'s>(
        &mut self,
        scripts: impl IntoIterator<Item = &'s Script>,
        last: bool,
    ) -> Option<()> {
        scripts
            .into_iter()
            .try_for_each(|script| self.script(script, last))
    }

    /// Walk a script that runs in another frame or namespace, where a value
    /// would mean something else.
    fn elsewhere(&mut self, script: &Script, last: bool) -> Option<()> {
        let known = self.values.len();
        self.script(script, last)?;
        (self.values.len() == known).then_some(())
    }

    fn statement(&mut self, statement: &Statement, last: bool) -> Option<()> {
        match statement {
            Statement::Return { expr: Some(_), .. } => return None,
            Statement::Return { value, .. } => self.values.extend(value.clone()),
            Statement::AssignConst { value, .. } | Statement::AssignValue { value, .. } if last => {
                self.values.push(value.clone());
            }
            Statement::AssignExpr { .. }
            | Statement::ExprEval { .. }
            | Statement::Foreach { is_lmap: true, .. }
                if last =>
            {
                return None;
            }
            Statement::Call { command, args, .. } => return self.call(command, args, last),
            Statement::Barrier { .. } => return self.barrier(statement, last),
            Statement::Block { body, .. } | Statement::UpFrame { body, .. } => {
                return self.elsewhere(body, last);
            }
            Statement::If {
                clauses, else_body, ..
            } => {
                let bodies = clauses.iter().map(|clause| &clause.body).chain(else_body);
                return self.scripts(bodies, last);
            }
            Statement::Switch {
                arms, default_body, ..
            } => {
                let bodies = arms.iter().filter_map(|arm| arm.body.as_ref());
                return self.scripts(bodies.chain(default_body), last);
            }
            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => {
                let bodies = handlers.iter().map(|handler| &handler.body);
                self.scripts(std::iter::once(body).chain(bodies), last)?;
                return self.scripts(finally_body, false);
            }
            Statement::Foreach { body, .. } | Statement::While { body, .. } => {
                return self.script(body, false);
            }
            Statement::For {
                init, next, body, ..
            } => return self.scripts([init, next, body], false),
            // A `catch` keeps what its script returns, and gives a number.
            Statement::Catch { .. }
            | Statement::Incr { .. }
            | Statement::AssignConst { .. }
            | Statement::AssignValue { .. }
            | Statement::AssignExpr { .. }
            | Statement::ExprEval { .. } => {}
        }
        Some(())
    }

    fn call(&mut self, command: &str, args: &[String], last: bool) -> Option<()> {
        let registry = self.exits.registry;
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        if self.exits.leaves_caller(command, words.first().copied()) {
            return None;
        }
        let returns = registry
            .get(command)
            .is_some_and(|spec| spec.lowering_hook == Some(LoweringHookId::Return));
        let traits = registry.call_traits(command, &words);
        if returns {
            return (!last).then_some(());
        }
        if traits.contains(Traits::EVALUATES_CODE) || self.exits.body_returns(command, &words) {
            return None;
        }
        if last && !traits.intersects(Traits::TERMINATES_BLOCK | Traits::TERMINATES_PROCESS) {
            self.values.push(format!("[{command} {}]", args.join(" ")));
        }
        Some(())
    }

    fn barrier(&mut self, statement: &Statement, last: bool) -> Option<()> {
        let Statement::Barrier {
            command,
            args,
            tokens,
            ..
        } = statement
        else {
            return Some(());
        };
        let expanded = tokens.as_ref().is_none_or(|tokens| {
            tokens.word_exprs.len() != args.len() + 1 || tokens.has_argument_expansion()
        });
        if statement.is_return_barrier() {
            return match self.exits.decode_return(statement) {
                _ if expanded => None,
                ReturnDecoding::Completes(done) if done.code == CompletionCode::Error => Some(()),
                ReturnDecoding::Completes(done)
                    if done.code == CompletionCode::Ok && done.level == 1 =>
                {
                    self.values.extend(done.result.map(|at| args[at].clone()));
                    Some(())
                }
                ReturnDecoding::Completes(_) | ReturnDecoding::Unknown(_) => None,
                ReturnDecoding::Rejects => Some(()),
            };
        }
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let traits = self.exits.registry.call_traits(command, &words);
        if traits.contains(Traits::REPLACES_FRAME) && !expanded {
            self.values.push(format!("[{}]", args.join(" ")));
            return Some(());
        }
        if traits.intersects(Traits::TERMINATES_BLOCK | Traits::TERMINATES_PROCESS) {
            return Some(());
        }
        let plain = expanded
            && !command.contains(['$', '['])
            && !traits.intersects(
                Traits::EVALUATES_CODE | Traits::DYNAMIC_EVAL_BODY | Traits::CONTROL_FLOW,
            );
        (plain && !last && !self.exits.leaves_caller(command, words.first().copied())).then_some(())
    }
}
