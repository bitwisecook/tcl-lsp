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

use tcl_registry::prelude::*;

/// The `generator` ensemble command.

fn generator_spec() -> CommandSpec {
    CommandSpec {
        name: "generator",
        arity: Arity::at_least(1),
        subcommands: GENERATOR_SUBS,
        hover: Some(HoverSnippet::brief(
            "Create and drive lazy generator procedures (streams).",
            &["generator subcommand ?arg ...?"],
            "tcllib generator package",
        )),
        tcllib_package: Some("generator"),
        required_package: Some("generator"),
        ..CommandSpec::DEFAULT
    }
}

/// The `generator` ensemble's sub-commands.

const GENERATOR_SUBS: &[SubCommand] = &[
    SubCommand {
        name: "define",
        arity: Arity::exact(3),
        detail: "Creates a new generator procedure.",
        synopsis: "generator define name params body",
        // `generator define name params body` is proc-shaped: mark the
        // parameter list and body so the generic registry-driven body
        // recursion (semantic tokens, folding, diagnostics) descends into the
        // generator body, as it does for `proc` / `lambda`.
        arg_roles: &[(1, ArgRole::ParamList), (2, ArgRole::Body)],
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "yield",
        arity: Arity::at_least(1),
        detail: "Used in the definition of a generator, this command returns the next set of values to the consumer.",
        synopsis: "generator yield arg",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "foreach",
        // `generator foreach varList generator ?varList generator ...? body`:
        // the single-generator form is three words (one pair plus the body).
        arity: Arity::at_least(3),
        detail: "Loops through one or more generators, assigning the next values to variables and then executing the loop body.",
        synopsis: "generator foreach varList generator ?varList generator ...? body",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "next",
        arity: Arity::at_least(1),
        detail: "Manually retrieves the next values from a generator.",
        synopsis: "generator next generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "exists",
        arity: Arity::exact(1),
        detail: "Returns 1 if the generator (still) exists, or 0 otherwise.",
        synopsis: "generator exists generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "names",
        arity: Arity::exact(0),
        detail: "Returns a list of all currently existing generator commands.",
        synopsis: "generator names",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "destroy",
        arity: Arity::at_least(0),
        detail: "Destroys one or more generators, freeing any associated resources.",
        synopsis: "generator destroy",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "finally",
        arity: Arity::at_least(1),
        detail: "Used in the definition of a generator procedure, this command arranges for a resource to be cleaned up whenever the",
        synopsis: "generator finally cmd",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "from",
        arity: Arity::exact(2),
        detail: "Creates a generator from a data structure.",
        synopsis: "generator from format value",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "to",
        arity: Arity::exact(2),
        detail: "Converts a generator into a data structure.",
        synopsis: "generator to format generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "map",
        arity: Arity::exact(2),
        detail: "Apply a function to every element of a generator, returning a new generator of the results.",
        synopsis: "generator map function generator",
        // `function` (index 0) is applied per element.  The generator may yield
        // multiple values per step, so the appended count is not statically
        // fixed ⇒ Unknown (a reference, not arity-checked).
        command_prefixes: &[(0, AppendedArity::Unknown)],
        script_timing_resolver: Some(deferred_first_arg),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "filter",
        arity: Arity::exact(2),
        detail: "Another classic functional programming gem.",
        synopsis: "generator filter predicate generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        script_timing_resolver: Some(deferred_first_arg),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "reduce",
        arity: Arity::exact(3),
        detail: "This is the classic left-fold operation.",
        synopsis: "generator reduce function zero generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "foldl",
        arity: Arity::exact(3),
        detail: "This is an alias for the reduce command.",
        synopsis: "generator foldl function zero generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "foldr",
        arity: Arity::exact(3),
        detail: "This is the right-associative version of reduce.",
        synopsis: "generator foldr function zero generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "all",
        arity: Arity::exact(2),
        detail: "Returns true if all elements of the generator satisfy the given predicate.",
        synopsis: "generator all predicate generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "and",
        arity: Arity::exact(1),
        detail: "Returns true if all elements of the generator are true (i.e., takes the logical conjunction of the elements).",
        synopsis: "generator and generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "any",
        arity: Arity::exact(1),
        detail: "Returns true if any of the elements of the generator are true (i.e., logical disjunction).",
        synopsis: "generator any generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "concat",
        arity: Arity::at_least(1),
        detail: "Returns a generator which is the concatenation of each of the argument generators.",
        synopsis: "generator concat generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "concatMap",
        arity: Arity::exact(2),
        detail: "Given a function which maps a value to a series of values, and a generator of values of that type, returns a genera",
        synopsis: "generator concatMap function generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        script_timing_resolver: Some(deferred_first_arg),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "drop",
        arity: Arity::exact(2),
        detail: "Removes the given number of elements from the front of the generator and returns the resulting generator with those",
        synopsis: "generator drop n generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "dropWhile",
        arity: Arity::exact(2),
        detail: "Removes all elements from the front of the generator that satisfy the predicate.",
        synopsis: "generator dropWhile predicate generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        script_timing_resolver: Some(deferred_first_arg),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "contains",
        arity: Arity::exact(2),
        detail: "Returns true if the generator contains the given element.",
        synopsis: "generator contains element generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "foldl1",
        arity: Arity::exact(2),
        detail: "A version of foldl that takes the zero argument from the first element of the generator.",
        synopsis: "generator foldl1 function generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "foldli",
        arity: Arity::exact(3),
        detail: "A version of foldl that supplies the integer index of each element as the first argument to the function.",
        synopsis: "generator foldli function zero generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "foldri",
        arity: Arity::exact(3),
        detail: "Right-associative version of foldli.",
        synopsis: "generator foldri function zero generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "head",
        arity: Arity::exact(1),
        detail: "Returns the first element of the generator.",
        synopsis: "generator head generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "tail",
        arity: Arity::exact(1),
        detail: "Removes the first element of the generator, returning the rest.",
        synopsis: "generator tail generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "init",
        arity: Arity::exact(1),
        detail: "Returns a new generator consisting of all elements except the last of the argument generator.",
        synopsis: "generator init generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "takeList",
        arity: Arity::exact(2),
        detail: "Returns the next n elements of the generator as a list.",
        synopsis: "generator takeList n generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "take",
        arity: Arity::exact(2),
        detail: "Returns the next n elements of the generator as a new generator.",
        synopsis: "generator take n generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "iterate",
        arity: Arity::exact(2),
        detail: "Returns an infinite generator formed by repeatedly applying the function to the initial argument.",
        synopsis: "generator iterate function init",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        script_timing_resolver: Some(deferred_first_arg),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "last",
        arity: Arity::exact(1),
        detail: "Returns the last element of the generator (if it exists).",
        synopsis: "generator last generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "length",
        arity: Arity::exact(1),
        detail: "Returns the length of the generator, destroying it in the process.",
        synopsis: "generator length generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "or",
        arity: Arity::exact(2),
        detail: "Returns 1 if any of the elements of the generator satisfy the predicate.",
        synopsis: "generator or predicate generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "product",
        arity: Arity::exact(1),
        detail: "Returns the product of the numbers in a generator.",
        synopsis: "generator product generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "repeat",
        // `generator repeat n value ?value ...?` — one or more repeated values.
        arity: Arity::at_least(2),
        detail: "Returns a generator that consists of n copies of the given elements.",
        synopsis: "generator repeat n value ?value ...?",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "sum",
        arity: Arity::exact(1),
        detail: "Returns the sum of the values in the generator.",
        synopsis: "generator sum generator",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "takeWhile",
        arity: Arity::exact(2),
        detail: "Returns a generator of the first elements in the argument generator that satisfy the predicate.",
        synopsis: "generator takeWhile predicate generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        script_timing_resolver: Some(deferred_first_arg),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "splitWhen",
        arity: Arity::exact(2),
        detail: "Splits the generator into lists of elements using the predicate to identify delimiters.",
        synopsis: "generator splitWhen predicate generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        script_timing_resolver: Some(deferred_first_arg),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "scanl",
        arity: Arity::exact(3),
        detail: "Similar to foldl, but returns a generator of all of the intermediate values for the accumulator argument.",
        synopsis: "generator scanl function zero generator",
        command_prefixes: &[(0, AppendedArity::Unknown)],
        script_timing_resolver: Some(deferred_first_arg),
        ..SubCommand::DEFAULT
    },
];

fn deferred_first_arg(args: tcl_registry::InvocationArguments<'_>) -> Vec<(u8, ScriptTiming)> {
    let Some(count) = args.exact_argv_len() else {
        return Vec::new();
    };
    (count != 0)
        .then_some((0, ScriptTiming::Deferred))
        .into_iter()
        .collect()
}

pub fn specs() -> Vec<CommandSpec> {
    let specs = vec![generator_spec()];
    specs
}
