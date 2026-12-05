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

//! The command-table facts a source call establishes, read through the public
//! analysis (`renamed_commands`, `command_aliases`), with the shipped surfaces
//! installed. Moved from `tcl-compiler/src/alias.rs` (item 264a) and rewritten
//! off the retired `command_table_transitions` bridge (item 499).

use tcl_diagnostics::analyser::Analyser;
use tcl_diagnostics::analyser::types::AnalysisResult;

fn analyse(source: &str) -> AnalysisResult {
    crate::install_surfaces();
    Analyser::new().analyse(source, "tcl8.6")
}

fn renames(result: &AnalysisResult) -> Vec<(String, String)> {
    let mut rows: Vec<_> = result
        .renamed_commands
        .iter()
        .map(|(new, old)| (new.clone(), old.clone()))
        .collect();
    rows.sort();
    rows
}

fn alias_names(result: &AnalysisResult) -> Vec<String> {
    let mut names: Vec<_> = result.command_aliases.keys().cloned().collect();
    names.sort();
    names
}

/// A `SpecTcl` pack may stamp `CommandTableEffect::CreatesAliases` on a
/// command whose words are nothing like `interp alias` — the tcllib draft
/// does it on `struct::tree` and `struct::graph`, which build their handle
/// through `interp alias` internally. The stock resolver must read that as
/// "no alias stated" rather than inventing one out of the command's own
/// arguments.
#[test]
fn a_call_that_is_not_interp_alias_shaped_states_no_alias() {
    crate::install_surfaces();
    for args in [
        vec![
            "myTree".to_string(),
            String::new(),
            "x".into(),
            String::new(),
        ],
        vec![
            "myGraph".to_string(),
            String::new(),
            "g".into(),
            String::new(),
            "puts".into(),
        ],
    ] {
        let stated = tcl_registry::CommandTableEffect::CreatesAliases
            .transitions()
            .resolve(tcl_registry::InvocationArguments::literals(
                &args.iter().map(String::as_str).collect::<Vec<_>>(),
            ));
        assert!(
            stated.command_bindings().next().is_none(),
            "a non-`interp alias`-shaped call states no alias: {args:?}",
        );
    }
    // And a genuinely unknown head states nothing at all.
    let result = analyse("myTree {}\n");
    assert_eq!(renames(&result), Vec::<(String, String)>::new());
    assert_eq!(alias_names(&result), Vec::<String>::new());
}

#[test]
fn a_deleting_alias_in_a_foreign_interpreter_is_stated_as_foreign() {
    let result = analyse("interp alias {} bar {} puts\ninterp alias slave bar {}\n");
    assert!(
        result.command_aliases.contains_key("::bar"),
        "a delete in `slave` leaves the current interpreter's alias: {:?}",
        alias_names(&result)
    );
}

#[test]
fn a_dynamic_alias_name_is_a_typed_unknown() {
    let result = analyse("interp alias {} $name {} eval\n");
    assert!(
        alias_names(&result)
            .iter()
            .all(|name| !name.contains("$name")),
        "{:?}",
        alias_names(&result)
    );
}

#[test]
fn a_dynamic_alias_target_is_a_typed_unknown_not_a_source_spelling() {
    // `interp alias {} myEval {} $target` — the true target isn't known
    // statically; the alias must never carry the literal string
    // `"$target"`, which would silently map `myEval` onto a
    // never-registered command name.
    let result = analyse("interp alias {} myEval {} $target\n");
    if let Some(alias) = result.command_aliases.get("::myEval") {
        assert!(
            !format!("{:?}", alias.target).contains("$target"),
            "{alias:?}"
        );
    }
}

#[test]
fn a_dynamic_rename_operand_is_a_typed_unknown_at_either_end() {
    // A dynamic *source* still states the move (the destination is known);
    // a dynamic *destination* makes the whole shape unknown.
    let result = analyse("rename $old eval\n");
    assert!(
        renames(&result)
            .iter()
            .all(|(_, old)| !old.contains("$old")),
        "{:?}",
        renames(&result)
    );
    let result = analyse("rename eval myEval[x]\n");
    assert!(
        renames(&result)
            .iter()
            .all(|(new, _)| !new.contains("myEval")),
        "{:?}",
        renames(&result)
    );
}

#[test]
fn a_foreign_source_interpreter_is_stated_as_such() {
    // `interp alias slave x {} y` binds a name in a child interpreter; the
    // current interpreter gains no `x`.
    let result = analyse("interp alias slave x {} y\n");
    assert!(
        !result.command_aliases.contains_key("::x"),
        "{:?}",
        alias_names(&result)
    );
}

#[test]
fn a_qualified_rename_target_keeps_its_global_root() {
    let result = analyse("rename eval ::ns::myEval\n");
    assert_eq!(
        result
            .renamed_commands
            .get("::ns::myEval")
            .map(String::as_str),
        Some("::eval"),
        "{:?}",
        renames(&result)
    );
}

#[test]
fn a_wrong_arity_rename_states_nothing() {
    // Any arity but two is `wrong # args`, which moves nothing.
    for source in ["rename eval\n", "rename\n", "rename a b c\n"] {
        assert!(renames(&analyse(source)).is_empty(), "{source}");
    }
}

#[test]
fn interp_alias_creation_states_the_alias_with_its_baked_arguments() {
    let result = analyse("interp alias {} myalias {} puts -nonewline\n");
    let alias = result
        .command_aliases
        .get("::myalias")
        .expect("alias stated");
    assert_eq!(alias.extras, ["-nonewline"]);
    assert!(format!("{:?}", alias.target).contains("puts"), "{alias:?}");
}

#[test]
fn rename_states_a_move_of_both_names() {
    let result = analyse("rename eval myEval\n");
    assert_eq!(
        renames(&result),
        [("::myEval".to_owned(), "::eval".to_owned())]
    );
}

#[test]
fn renaming_to_the_empty_name_is_a_deletion_not_a_move() {
    let result = analyse("rename eval {}\n");
    assert!(renames(&result).is_empty(), "{:?}", renames(&result));
}

#[test]
fn the_three_word_alias_form_queries_and_the_five_word_form_creates() {
    // The four-word deleting form leaves `command_aliases` as written (a
    // cumulative record), so the deletion itself is not observable here
    // (item 499).
    // Only two words after `alias` — a query, which deletes nothing.
    let result = analyse("interp alias {} bar {} foo\ninterp alias {} bar\n");
    assert!(
        result.command_aliases.contains_key("::bar"),
        "{:?}",
        alias_names(&result)
    );
    // Five words — a creation, not a deletion.
    let result = analyse("interp alias {} bar {} foo\n");
    assert!(
        result.command_aliases.contains_key("::bar"),
        "{:?}",
        alias_names(&result)
    );
}
