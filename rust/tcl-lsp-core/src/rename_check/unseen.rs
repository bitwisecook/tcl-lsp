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

//! What can change behind the values that are followed: an object that is made
//! again under its name, and a variable that is written without its name.

use tcl_compiler::naming::is_dynamic_word;
use tcl_registry::{ArgRole, Traits};

use super::flow::{Flow, Scope, WRITTEN};
use super::leftovers::Scan;
use super::program::{Kind, Program, Statement};
use crate::definition::MethodBucket;

/// What runs its words as code in the frame around it.
const RUNS_HERE: Traits = Traits::DYNAMIC_EVAL_BODY
    .union(Traits::PERFORMS_SUBSTITUTION)
    .union(Traits::SCRIPT_CONCATENATES_ARGS);

impl Flow<'_, '_> {
    /// Call after all procedures and variables are known.
    pub(super) fn add_unseen_changes(&mut self) {
        let program = self.program;
        let mut statements = Vec::new();
        for (index, file) in program.files.iter().enumerate() {
            let scan = Scan { program, file };
            for statement in &file.statements {
                let scope = self.scope_at(index, statement.command.span.start());
                statements.push((scan, statement, scope));
            }
        }
        let elsewhere: Vec<Scope> = statements
            .iter()
            .filter(|(scan, statement, _)| scan.runs_text_elsewhere(statement))
            .map(|(.., scope)| *scope)
            .collect();
        for (scan, statement, scope) in statements {
            let name = tcl_syntax::naming::key_tail(statement.command.name());
            let called = self.procedures.get(name).into_iter().flatten();
            let is_open = scan.writes_unnamed(statement)
                || called
                    .map(|known| known.scope)
                    .any(|scope| elsewhere.contains(&scope));
            if is_open {
                self.open_scopes.insert(scope);
            }
            self.is_remade |= scan.remakes_an_object(statement);
        }
        let by_name = self.writes.values().flatten();
        let unnamed: Vec<Scope> = by_name
            .filter(|write| is_computed_name(&write.name))
            .map(|write| {
                let command = &program.files[write.file].statements[write.statement].command;
                self.scope_at(write.file, command.span.start())
            })
            .collect();
        self.open_scopes.extend(unnamed);
    }
}

impl Scan<'_, '_> {
    /// Whether the statement can write a variable of its own frame that it
    /// doesn't name.
    fn writes_unnamed(&self, statement: &Statement) -> bool {
        let command = &statement.command;
        let registry = self.file.document.registry;
        if statement.definition.is_some() {
            return false;
        }
        let traits = registry.get(command.name()).map(|spec| spec.traits);
        let shifts = traits.is_some_and(|t| t.contains(Traits::EVALUATES_IN_SHIFTED_FRAME));
        let runs = !shifts && traits.is_some_and(|traits| traits.intersects(RUNS_HERE));
        let args = &command.texts[1..];
        let renames =
            tcl_compiler::var_scoping::is_scope_alias_call(registry, command.name(), args)
                && args.first().is_some_and(|level| level == "0");
        renames
            || (1..command.texts.len()).any(|word| {
                let text = &command.texts[word];
                is_computed(statement, word)
                    && (runs || !shifts && self.has_role(statement, word, &[ArgRole::Body]))
                    || self.has_role(statement, word, &WRITTEN)
                        && text.split_whitespace().any(is_computed_name)
            })
    }

    /// Whether the statement runs a computed script in the frame of a caller.
    fn runs_text_elsewhere(&self, statement: &Statement) -> bool {
        let command = &statement.command;
        let spec = self.file.document.registry.get(command.name());
        spec.is_some_and(|spec| spec.traits.contains(Traits::EVALUATES_IN_SHIFTED_FRAME))
            && (1..command.texts.len()).any(|word| is_computed(statement, word))
    }

    /// Whether an object with a computed name gets another class that answers
    /// to the renamed name.
    fn remakes_an_object(&self, statement: &Statement) -> bool {
        let document = self.file.document;
        let command = &statement.command;
        let at = command.span.start();
        let word = |index: usize| command.texts.get(index).map_or("", String::as_str);
        if crate::member_sites::object_definition_statements(document, command).is_some() {
            return is_dynamic_word(word(1))
                && command.texts[2..].iter().any(|text| {
                    text.split_whitespace().any(|name| {
                        document.receiver(name, at).is_some_and(|(class, side)| {
                            side == MethodBucket::Class && self.program.is_other(&class)
                        })
                    })
                });
        }
        let named = document
            .registry
            .uniform_manufacturer_names_instance_at(word(1));
        named.is_some_and(|index| is_dynamic_word(word(index + 1)))
            && match document.receiver(command.name(), at) {
                Some((class, side)) => side == MethodBucket::Class && self.program.is_other(&class),
                None => is_dynamic_word(command.name()),
            }
    }
}

impl Program<'_> {
    /// Whether an object of `class_q` answers to the renamed name with a member
    /// that the rename doesn't change.
    fn is_other(&self, class_q: &str) -> bool {
        let name = &self.target.name;
        let is_option = matches!(self.target.kind, Kind::Property(_));
        let classes = match &self.target.kind {
            Kind::Method(family) => &family.classes,
            Kind::Property(classes) => classes,
            _ => return false,
        };
        !self.is_related(class_q, classes)
            && self.hierarchy.mro_or_self(class_q).iter().any(|class_q| {
                self.class(class_q).is_some_and(|class| {
                    let has = |name: &str| class.methods.contains_key(name);
                    class.is_computed()
                        || is_option && class.properties.contains_key(name)
                        || !is_option && (has(name) || has("unknown"))
                })
            })
    }
}

fn is_computed_name(name: &str) -> bool {
    is_dynamic_word(name.split('(').next().unwrap_or(name))
}

fn is_computed(statement: &Statement, word: usize) -> bool {
    let command = &statement.command;
    command.argv[word].kind != tcl_lexer::TokenType::Str && is_dynamic_word(&command.texts[word])
}
