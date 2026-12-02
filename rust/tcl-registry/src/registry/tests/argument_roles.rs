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

//! Argument roles of a call: role queries, resolver capabilities, format and pattern arguments, option values and command prefixes.

use super::*;

mod command_prefixes;

// The complement of `arg_indices_for_role`: what the *next* words would
// mean, which is the question a splice-a-trailing-argument quick fix asks.

#[test]
fn option_value_role_emits_body_index() {
    use crate::hover::OptionValue;
    let options = [
        opt("-command", OptionValue::script()),
        opt("-flag", OptionValue::flag()),
    ];
    let args = ["-command", "{puts hi}", "-flag", "x"];
    // The `-command` value is a Body; the flag consumes nothing.
    assert_eq!(indices(&options, &args, ArgRole::Body), vec![1]);
    // It is not a generic Value role.
    assert_eq!(indices(&options, &args, ArgRole::Value).len(), 0);
}

#[test]
fn option_value_fixed_arity_emits_n_indices() {
    use crate::hover::OptionValue;
    let options = [opt("-rect", OptionValue::fixed(4, ArgRole::Value, "coord"))];
    let args = ["-rect", "1", "2", "3", "4", "tail"];
    assert_eq!(indices(&options, &args, ArgRole::Value), vec![1, 2, 3, 4]);
}

/// An authored hook owns its own termination policy.
fn rest_value(args: &[&str], start: usize) -> crate::hover::OptionValueOutcome {
    crate::hover::OptionValueOutcome {
        words: args[start..]
            .iter()
            .position(|word| *word == "--")
            .unwrap_or(args.len() - start),
        invalid: None,
    }
}

#[test]
fn option_value_rest_arity_stops_at_terminator() {
    let rest = crate::hover::OptionSpec {
        name: "-rest",
        value: crate::hover::OptionValue::Takes(crate::hover::OptionArg {
            arity: crate::hover::OptionArity::Hook(rest_value),
            ..crate::hover::OptionArg::DEFAULT
        }),
        ..crate::hover::OptionSpec::DEFAULT
    };
    let options = [rest];
    let args = ["-rest", "a", "b", "c", "--", "d"];
    // Consumes a, b, c up to `--`, not d.
    assert_eq!(indices(&options, &args, ArgRole::Value), vec![1, 2, 3]);
}

#[test]
fn option_value_terminator_stops_scan() {
    use crate::hover::OptionValue;
    let options = [opt("-command", OptionValue::script())];
    let args = ["--", "-command", "{x}"];
    assert_eq!(indices(&options, &args, ArgRole::Body).len(), 0);
}

#[test]
fn option_value_two_way_var_name_emits_for_both_roles() {
    use crate::hover::OptionValue;
    let options = [opt("-textvariable", OptionValue::var_name())];
    let args = ["-textvariable", "myvar"];
    assert_eq!(indices(&options, &args, ArgRole::VarWrite), vec![1]);
    assert_eq!(indices(&options, &args, ArgRole::VarRead), vec![1]);
}

#[test]
fn option_value_alias_matches_and_dynamic_flag_skipped() {
    use crate::hover::OptionValue;
    let options = [opt_with_alias("-command", &["-cmd"], OptionValue::script())];
    // Alias resolves to the same value role.
    assert_eq!(indices(&options, &["-cmd", "{x}"], ArgRole::Body), vec![1]);
    // A `$var` in flag position isn't an option name → treated as a
    // positional, so the real `-command` after it still resolves.
    assert_eq!(
        indices(&options, &["$opt", "v", "-command", "{x}"], ArgRole::Body),
        vec![3]
    );
}
