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

//! The variables that a computed word may name.
//!
//! A command of a package can use an operand its registry entry says nothing
//! about as the name of its caller's variable (#3514). Where that operand is
//! computed (`htmlparse::parse -incvar $which …`), the name most likely
//! stands somewhere in the module as data (`set which total`). A computed
//! operand therefore counts as each variable the module also spells as data
//! (#3675).

use std::collections::{BTreeSet, HashMap};

use tcl_registry::{ArgRole, CommandRegistry};

use super::stored_text::words_of;
use crate::interprocedural::is_literal_var_name;

/// The names in `source` that are a variable in one place and data in
/// another; none if it mentions no command of a package.
pub(super) fn variables_spelled_as_data(
    source: &str,
    registry: &CommandRegistry,
) -> BTreeSet<String> {
    let mut commands: HashMap<&str, Head> = HashMap::new();
    let mut mentions_a_package = false;
    let (mut variables, mut data) = (BTreeSet::new(), BTreeSet::new());
    let mut previous = Head::default();
    for (start, word) in words_of(source) {
        let head = *commands
            .entry(word)
            .or_insert_with(|| Head::of(word, registry));
        mentions_a_package |= head.of_package;
        let before = &source[..start];
        let read = before.ends_with('$') || before.ends_with("${");
        let name = word
            .split_once(['(', ')', ','])
            .map_or(word, |(name, _)| name);
        if is_literal_var_name(name) {
            if read || previous.names_a_variable {
                variables.insert(name);
            } else {
                data.insert(name);
            }
        }
        previous = head;
    }
    if !mentions_a_package {
        return BTreeSet::new();
    }
    variables
        .intersection(&data)
        .map(|name| (*name).to_owned())
        .collect()
}

/// What a word means if it is the name of a command.
#[derive(Clone, Copy, Default)]
struct Head {
    of_package: bool,
    /// The word after it is the name of a variable.
    names_a_variable: bool,
}

impl Head {
    fn of(word: &str, registry: &CommandRegistry) -> Self {
        let Some(spec) = registry.get(word) else {
            return Self::default();
        };
        let names_a_variable = [ArgRole::VarWrite, ArgRole::VarRead, ArgRole::VarCell]
            .into_iter()
            .any(|role| {
                registry
                    .arg_indices_for_role(word, &["x", "x"], role)
                    .contains(&0)
            });
        Self {
            of_package: spec.owning_package().is_some(),
            names_a_variable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::variables_spelled_as_data;

    #[test]
    fn a_variable_counts_only_where_it_is_data_too() {
        let registry = tcl_registry::CommandRegistry::build_default();
        let names = |source: &str| {
            variables_spelled_as_data(source, &registry)
                .into_iter()
                .collect::<Vec<_>>()
        };
        let call = "htmlparse::parse -incvar $which x";
        assert_eq!(
            names(&format!(
                "set total 4; set other 1; set which total\n{call}"
            )),
            ["total"]
        );
        assert_eq!(
            names(&format!("set a(1) 2; set b 3; lappend l a(1)\n{call}")),
            ["a"]
        );
        assert!(names("set total 4; set which total; f $which").is_empty());
    }
}
