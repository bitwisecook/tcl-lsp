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

//! Whether the class that an object variable is known by holds for every value
//! that can reach a call. The class comes from the values that are understood,
//! so one that is not can belong to another class.

use std::collections::HashSet;

use tcl_compiler::naming::is_dynamic_word;
use tcl_compiler::value_shapes::parse_command_substitution_with_config;
use tcl_registry::MethodDispatchKind;
use tcl_registry::spec::ClassObjectReceiver;

use super::flow::{Flow, Scope, TOP, Write, bare_name};
use super::moved::changes_an_object;
use crate::definition::{self as def, MethodBucket};
use crate::member_sites::{Receiver, contains};

/// One place that gives a variable a value.
struct Source<'p> {
    file: usize,
    offset: u32,
    /// `None` when no word is the value.
    value: Option<&'p str>,
}

type Seen = HashSet<(usize, u32)>;

impl<'p> Flow<'p, '_> {
    /// Whether the call at `offset` in front of a method's name reaches the
    /// class that `head` is known by, whatever happened before.
    pub(super) fn is_certain(&self, file: usize, head: &str, offset: u32) -> bool {
        let Some(class) = self.receiver(file, head, offset) else {
            return true;
        };
        !(self.is_remade && head.starts_with(['$', '[']))
            && self.has_class(file, head, offset, &class, &mut Seen::new())
            && self.is_made_here(file, head, offset, &mut Seen::new())
    }

    /// Whether no value of `head` is another command than an object of the
    /// class that it is known by.
    pub(super) fn holds_objects(&self, file: usize, head: &str, offset: u32) -> bool {
        self.receiver(file, head, offset)
            .is_none_or(|class| self.has_class(file, head, offset, &class, &mut Seen::new()))
    }

    /// Whether each step from the object in `word` back to the constructor
    /// that made it is known, without the result of another call. Too much can
    /// change what a procedure returns unseen: it can get another body, and the
    /// object another class.
    fn is_made_here(&self, file: usize, word: &str, offset: u32, seen: &mut Seen) -> bool {
        let document = self.program.files[file].document;
        let config = tcl_lexer::LexerConfig::for_profile(Some(document.dialect));
        if let Some((head, args)) = parse_command_substitution_with_config(word, config) {
            return self.is_made_by(file, word, (&head, &args), offset, seen);
        }
        if !is_dynamic_word(word) {
            return true;
        }
        let whole = tcl_lexer::whole_var_ref(word, config).is_some();
        let Some(name) = word.strip_prefix('$').filter(|_| whole) else {
            return false;
        };
        if self.open_scopes.contains(&self.scope_at(file, offset)) {
            return false;
        }
        let first = seen.is_empty();
        let (sources, _) = self.sources(file, name, offset, seen);
        if sources.is_empty() {
            // Only a write that is looked at already is no reason to doubt.
            let name = bare_name(name);
            return !first
                && self
                    .writes
                    .contains_key(tcl_syntax::naming::key_tail(&name));
        }
        sources.iter().all(|source| {
            source
                .value
                .is_some_and(|value| self.is_made_here(source.file, value, source.offset, seen))
        })
    }

    /// The same for `word`, the call of `head` with `args`.
    fn is_made_by(
        &self,
        file: usize,
        word: &str,
        (head, args): (&str, &[String]),
        offset: u32,
        seen: &mut Seen,
    ) -> bool {
        let registry = self.program.files[file].document.registry;
        let texts: Vec<&str> = args.iter().map(String::as_str).collect();
        if let Some(ClassObjectReceiver::ClassOfObject { object_arg }) =
            registry.class_object_receiver(head, &texts)
        {
            return self.is_made_here(file, texts[object_arg], offset, seen)
                && !changes_an_object(self.program);
        }
        if registry.method_dispatch_keyword(head) == Some(MethodDispatchKind::Introspection) {
            return true;
        }
        if !(texts.first()).is_some_and(|method| registry.is_manufacturer_method(method)) {
            return false;
        }
        // The new name of a renamed class is no class of its own.
        let is_other_name = || {
            !is_dynamic_word(head)
                && self.receiver(file, head, offset).is_none()
                && !(self.procedures).contains_key(tcl_syntax::naming::key_tail(head))
                && self.receiver(file, word, offset).is_some()
        };
        def::is_self_dispatch_keyword(head)
            || (self.receiver(file, head, offset))
                .is_some_and(|(_, side)| side == MethodBucket::Class)
            || is_other_name()
    }

    fn receiver(&self, file: usize, word: &str, offset: u32) -> Option<Receiver> {
        self.program.files[file].document.receiver(word, offset)
    }

    /// Whether every value of `word` is of `class`, as far as the variables in
    /// it say.
    fn has_class(
        &self,
        file: usize,
        word: &str,
        offset: u32,
        class: &Receiver,
        seen: &mut Seen,
    ) -> bool {
        let document = self.program.files[file].document;
        let config = tcl_lexer::LexerConfig::for_profile(Some(document.dialect));
        if let Some((head, args)) = parse_command_substitution_with_config(word, config) {
            let mut names = args.iter().take(1).chain([&head]);
            // Another definition can return an object of another class.
            if names.any(|name| {
                let name = tcl_syntax::naming::key_tail(name);
                self.replaced_names.contains(name)
            }) {
                return false;
            }
            return !head.starts_with(['$', '['])
                || self
                    .receiver(file, &head, offset)
                    .is_none_or(|class| self.has_class(file, &head, offset, &class, seen));
        }
        let Some(name) = word.strip_prefix('$') else {
            return true;
        };
        let (sources, only) = self.sources(file, name, offset, seen);
        sources.iter().all(|source| {
            let Some(value) = source.value else {
                return only;
            };
            if !is_dynamic_word(value) && self.receiver(source.file, value, source.offset).is_none()
            {
                return !self.program.is_command(value);
            }
            match self.receiver(source.file, value, source.offset) {
                Some(known) if known == *class => {
                    self.has_class(source.file, value, source.offset, class, seen)
                }
                Some(_) => false,
                None => only,
            }
        })
    }

    /// The places whose value the variable `name` can have at `offset`, and
    /// whether the program gives it only one value at all.
    fn sources(
        &self,
        file: usize,
        name: &str,
        offset: u32,
        seen: &mut Seen,
    ) -> (Vec<Source<'p>>, bool) {
        let scope = self.scope_at(file, offset);
        let linked = self.is_linked(file, scope, name, offset);
        let class = |file: usize, offset| {
            def::enclosing_class_at(self.program.files[file].document.analysis, offset)
        };
        let owner = class(file, offset);
        let writes: Vec<&Write> = self
            .writes
            .get(tcl_syntax::naming::key_tail(&bare_name(name)))
            .into_iter()
            .flatten()
            .filter(|write| !are_two_elements(&write.name, name))
            .filter(|write| {
                let at = self.start(write.file, write.statement);
                let there = self.scope_at(write.file, at);
                if there == scope {
                    return true;
                }
                linked
                    && self.is_linked(write.file, there, name, at)
                    && match (owner, class(write.file, at)) {
                        (Some(a), Some(b)) => self.program.related(a, b),
                        _ => true,
                    }
            })
            .collect();
        let arguments = self.arguments(file, scope, &bare_name(name));
        let is_only = writes.len() + arguments.len() == 1;
        let last = (!linked)
            .then(|| self.decided_by(file, &writes, offset))
            .flatten();
        let mut sources: Vec<Source<'p>> = writes
            .iter()
            .filter(|write| {
                last.is_none_or(|(first, end)| {
                    let at = self.start(write.file, write.statement);
                    write.file == file && at >= self.start(file, first) && at < end
                })
            })
            .filter(|write| seen.insert((write.file, self.start(write.file, write.statement))))
            .map(|write| self.written_value(write))
            .collect();
        if last.is_none() {
            sources.extend(arguments);
        }
        // Its calls can come before the other definition, or use another name.
        let has_other_calls = last.is_none()
            && !linked
            && (self.replaced.contains(&scope) || self.is_called_by_name(scope, name));
        if has_other_calls {
            sources.push(Source {
                file,
                offset,
                value: None,
            });
        }
        (sources, is_only && !has_other_calls)
    }

    /// Whether `name` is a parameter of a procedure whose name some word holds,
    /// so that not all its calls are known.
    fn is_called_by_name(&self, scope: Scope, name: &str) -> bool {
        let name = bare_name(name);
        self.procedures.values().flatten().any(|procedure| {
            procedure.scope == scope
                && procedure.parameters.contains(&name)
                && self.words.contains(procedure.name)
        })
    }

    fn start(&self, file: usize, index: usize) -> u32 {
        self.program.files[file].statements[index]
            .command
            .span
            .start()
    }

    /// The last write that always runs before `offset`, and the end of the
    /// code that can run between the two.
    fn decided_by(&self, file: usize, writes: &[&Write], offset: u32) -> Option<(usize, u32)> {
        let statements = &self.program.files[file].statements;
        let mut around: Vec<usize> = (0..statements.len())
            .filter(|index| contains(statements[*index].command.span, offset))
            .collect();
        around.sort_by_key(|index| {
            let span = statements[*index].command.span;
            span.end() - span.start()
        });
        around.iter().find_map(|index| {
            let place = self.places[file].get(index);
            let before = writes
                .iter()
                .filter(|write| write.file == file)
                .map(|write| write.statement)
                .filter(|write| {
                    self.places[file].get(write) == place
                        && self.start(file, *write) < self.start(file, *index)
                })
                .max_by_key(|write| self.start(file, *write))?;
            Some((before, statements[*index].command.span.end()))
        })
    }

    /// Whether other code can write the variable too.
    fn is_linked(&self, file: usize, scope: Scope, name: &str, offset: u32) -> bool {
        let name = bare_name(name);
        let tail = tcl_syntax::naming::key_tail(&name);
        if name.contains("::") {
            return true;
        }
        if scope == TOP {
            return self.shared.contains(tail) || self.linked.contains(&(TOP, tail.to_owned()));
        }
        let analysis = self.program.files[file].document.analysis;
        let is_member = def::enclosing_class_at(analysis, offset).is_some_and(|class| {
            self.program
                .hierarchy
                .mro_or_self(class)
                .iter()
                .filter_map(|class| self.program.class(class))
                .any(|class| class.variables.iter().any(|variable| variable == tail))
        });
        is_member || self.links.contains(&(file, scope, tail.to_owned()))
    }

    fn written_value(&self, write: &Write) -> Source<'p> {
        let command = &self.program.files[write.file].statements[write.statement].command;
        Source {
            file: write.file,
            offset: command.span.start(),
            value: write.value.map(|word| command.texts[word].as_str()),
        }
    }

    /// The arguments of the calls for the parameter `name` of the procedure or
    /// constructor at `scope`.
    fn arguments(&self, file: usize, scope: Scope, name: &str) -> Vec<Source<'p>> {
        let mut found = Vec::new();
        let callables = self.procedures.values().flatten().chain(&self.methods);
        for callable in callables.filter(|callable| callable.scope == scope) {
            let Some(at) = callable.parameters.iter().position(|known| *known == name) else {
                continue;
            };
            let class =
                def::enclosing_class_at(self.program.files[file].document.analysis, scope.1 + 1);
            for (index, other) in self.program.files.iter().enumerate() {
                for statement in &other.statements {
                    let command = &statement.command;
                    let offset = command.span.start();
                    let first = match class {
                        None => (tcl_syntax::naming::key_tail(command.name()) == callable.name)
                            .then_some(1),
                        Some(class) => command
                            .texts
                            .get(1)
                            .and_then(|word| {
                                let registry = other.document.registry;
                                registry.uniform_manufacturer_constructor_args_from(word)
                            })
                            .filter(|_| {
                                self.receiver(index, command.name(), offset).is_some_and(
                                    |(made, side)| {
                                        side == MethodBucket::Class
                                            && self.program.related(&made, class)
                                    },
                                )
                            })
                            .map(|first| first + 1),
                    };
                    let Some(first) = first.filter(|_| statement.definition.is_none()) else {
                        continue;
                    };
                    if let Some(value) = command.texts.get(first + at) {
                        found.push(Source {
                            file: index,
                            offset,
                            value: Some(value),
                        });
                    }
                }
            }
        }
        found
    }
}

/// Whether the two names are different elements of an array.
fn are_two_elements(a: &str, b: &str) -> bool {
    let index = |name: &str| {
        let (_, index) = name.split_once('(')?;
        (!is_dynamic_word(index)).then(|| index.trim_end_matches([')', '}']).to_owned())
    };
    matches!((index(a), index(b)), (Some(a), Some(b)) if a != b)
}
