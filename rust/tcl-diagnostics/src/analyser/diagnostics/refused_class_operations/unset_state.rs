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

//! Reads of a class variable or a property that nothing in the document sets.

use tcl_lexer::TokenType;
use tcl_registry::{ArgRole, Traits};
use tcl_source::segment::SegmentedCommand;

use super::{Reading, Word};

/// How often `source` has the name `name`, as a read `$name` and otherwise.
fn mentions(source: &str, name: &str) -> (usize, usize) {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let (mut reads, mut others) = (0, 0);
    for (at, _) in source.match_indices(name) {
        let before = &source[..at];
        let after = &source[at + name.len()..];
        if before.ends_with(part) || after.starts_with(part) {
            continue;
        }
        if before.ends_with('$') || before.ends_with("${") {
            reads += 1;
        } else {
            others += 1;
        }
    }
    (reads, others)
}

impl Reading<'_> {
    /// The names a `classvariable NAME …` links and that the document mentions
    /// nowhere else but to read them.
    pub(super) fn unset_class_variables(&self, command: &SegmentedCommand) -> Vec<String> {
        let texts: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let traits = self.registry.call_traits(command.name(), &texts);
        if !traits.contains(Traits::CREATES_SCOPE_ALIAS | Traits::TCLOO_METHOD_CONTEXT) {
            return Vec::new();
        }
        self.registry
            .arg_indices_for_role(command.name(), &texts, ArgRole::VarWrite)
            .into_iter()
            .filter_map(|index| texts.get(index))
            .filter(|name| {
                !tcl_syntax::naming::is_dynamic_word(name)
                    && mentions(&self.analyser.source, name).1 == 1
            })
            .map(|name| (*name).to_owned())
            .collect()
    }

    /// Report the first read of one of `unset`. True when there is one.
    pub(super) fn reads_unset(&mut self, command: &SegmentedCommand, unset: &[String]) -> bool {
        let read = command.all_tokens.iter().find_map(|token| {
            let text = self.analyser.source.get(token.span.as_range())?;
            let name = tcl_syntax::naming::whole_scalar_variable_reference_name(
                text,
                self.analyser.file_lexer_config(),
            )?;
            (token.kind == TokenType::Var && unset.iter().any(|unset| unset == name))
                .then(|| (token.span, name.to_owned()))
        });
        if let Some((span, name)) = &read {
            self.refuse(*span, &format!("can't read \"{name}\": no such variable"));
        }
        read.is_some()
    }

    /// `OBJECT configure -NAME` for a property the document only declares.
    pub(super) fn unset_property(&mut self, method: &str, words: &[Word<'_>]) {
        let [_, _, option] = words else {
            return;
        };
        let Some(name) = option.literal.and_then(|word| word.strip_prefix('-')) else {
            return;
        };
        let analyser = self.analyser;
        let mut declaring = analyser
            .result
            .all_classes
            .values()
            .filter(|class| class.properties.contains_key(name));
        let (Some(class), None) = (declaring.next(), declaring.next()) else {
            return;
        };
        let accessor = analyser
            .class_definer_grammar(&class.qualified_name)
            .is_some_and(|grammar| grammar.property_accessor_methods.contains(&method));
        if accessor
            && !name.is_empty()
            && !class.properties[name].has_getter
            && class.constructors.is_empty()
            && class.superclasses.is_empty()
            && class.mixins.is_empty()
            && !analyser.method_set_unknowable(class)
            && mentions(&analyser.source, name) == (0, 2)
        {
            self.refuse(
                option.span,
                &format!("can't read \"{name}\": no such variable"),
            );
        }
    }
}
