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

static STRUCT_TREE_CLASS: ObjectClassSpec = ObjectClassSpec {
    class_name: "struct::tree",
    instance_methods: STRUCT_TREE_METHODS,
    superclasses: &[],
    allow_unknown_methods: true,
    method_prefix_matching: PrefixMatching::Strict,
};

/// Like [`creator`] but binds the created object command to an

/// [`ObjectClassSpec`] whose instance methods carry command-prefix callbacks.

/// `struct::graph name` / `struct::tree name` name the new object command

/// positionally (index 0 — the `?name?`), so `creates_instance_at` types it and

/// a later `name walk … -command cb` resolves the callback through the class.

fn object_creator(
    name: &'static str,
    synopsis: &'static [&'static str],
    summary: &'static str,
    class: &'static ObjectClassSpec,
) -> CommandSpec {
    CommandSpec {
        creates_instance_at: Some(0),
        object_class: Some(class),
        ..creator(name, synopsis, summary)
    }
}

/// `::struct::tree::prune` — the scoped completion code, modelled as far

/// as the model goes.

///

/// **What is modelled.** The command exists only in the 2.x train

/// (`tree1.tcl`, the 1.2.3 train, has no `prune` proc; `tree_tcl.tcl` and

/// `struct_tree.man` both carry it, and the tcllib `struct` `ChangeLog`

/// dates it to 2004-08-14 "Added a prune operation to the tree walk

/// command", well after the 2003-07-14 bump of the module to 2.0), so it

/// carries `introduced: "2.0"` on the **`struct::tree`** axis — its own

/// package's axis, never the Tcl core's (invariant I2).  Its completion

/// domain is the exact singleton `{5}`.

///

/// **What is not, and the exact field it needs.**  `prune` is only

/// meaningful *inside a `treeName walk` body*: there, code 5 means "skip

/// this node's children and go on", a loop-adjacent completion the walker

/// consumes.  Anywhere else, `return -code 5` propagates as an ordinary

/// non-standard completion.  Nothing in [`SubCommand`] can say that,

/// because a body slot ([`ArgRole::Body`]) carries a *timing* and a

/// *kind*, never a set of completion codes the enclosing command

/// handles.  The missing field is E-R6's, on the body slot rather than

/// on the open CFG vocabulary:

///

/// ```text

/// body_completion_codes: &'static [(u8, CompletionCode, &'static str)]

/// ```

///

/// — "at argument *n* of this invocation, completion code *c* is a named,

/// loop-adjacent completion called *name*, consumed here" — so the

/// existing `BREAKS_LOOP`-family machinery could be scoped to that body

/// and nowhere else.  Until it exists, `prune` deliberately carries **no**

/// control-flow trait: `CONTINUES_LOOP` would be a lie the CFG builder

/// would act on, lowering a `continue` edge into whatever ordinary loop

/// happened to enclose the call.

fn struct_tree_prune_spec() -> CommandSpec {
    CommandSpec {
        name: "struct::tree::prune",
        arity: Arity::exact(0),
        completion: tcl_registry::knowledge::Knowledge::Partial(CompletionDescriptor::exact(
            STRUCT_TREE_PRUNE_CODES,
        )),
        hover: Some(HoverSnippet {
            summary: "Abort the current struct::tree walk script and skip the current node's children.",
            synopsis: &["::struct::tree::prune"],
            snippet: "Provided outside the tree methods because it is not a tree method: it returns completion code 5, which `treeName walk` and `treeName walkproc` interpret as \"ignore this node's children and continue\". It is an error to use it with `-order post` or `-order in`, which visit children before their parent; the only applicable orders are `pre` and `both`. Outside a walk script, code 5 simply propagates as a non-standard completion.",
            source: "tcllib struct::tree package",
            examples: "",
            return_value: "Nothing — the call completes with Tcl code 5.",
        }),
        tcllib_package: Some("struct::tree"),
        required_package: Some("struct::tree"),
        lifecycle: Lifecycle {
            introduced: Some("2.0"),
            ..Lifecycle::UNSPECIFIED
        },
        ..CommandSpec::DEFAULT
    }
}

const STRUCT_TREE_METHODS: &[SubCommand] = &[
    SubCommand {
        name: "walk",
        arity: Arity::at_least(2),
        detail: "Walk the tree from node, evaluating a script (2.x) or a %-substituted command (1.x) at each visited node.",
        synopsis: "treeName walk node ?-order pre|post|in|both? ?-type bfs|dfs? ?--? loopvar script",
        options: STRUCT_TREE_WALK_OPTIONS,
        option_prefix_words: 1,
        option_relations: STRUCT_TREE_WALK_RELATIONS,
        // `_walk {name node args}` takes the node **positionally** and then
        // reads its option run out of `$args`, so the options are not leading
        // in the invocation as written (`$t walk root -order in …`).
        option_placement: OptionPlacement::Anywhere,
        arg_role_resolver: Some(struct_tree_walk_arg_roles),
        arg_role_resolver_roles: &[ArgRole::VarWrite, ArgRole::Body],
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "walkproc",
        arity: Arity::at_least(2),
        detail: "Walk the tree from node, invoking the trailing command prefix at each node.",
        synopsis: "treeName walkproc node ?-order pre|post|in|both? ?-type bfs|dfs? cmdprefix",
        options: STRUCT_TREE_WALKPROC_OPTIONS,
        option_prefix_words: 1,
        option_relations: STRUCT_TREE_WALK_RELATIONS,
        option_placement: OptionPlacement::Anywhere,
        command_prefix_resolver: Some(struct_tree_walkproc_command_prefixes),
        // `walkproc` arrived with the 2.0 walker rework: `tree1.tcl` (the
        // 1.2.3 train) defines `_walk` and no `_walkproc` at all, while
        // `struct_tree.man` documents it beside `walk`.
        lifecycle: Lifecycle {
            introduced: Some("2.0"),
            ..Lifecycle::UNSPECIFIED
        },
        ..SubCommand::DEFAULT
    },
];

/// The completion `::struct::tree::prune` produces: **code 5**, and only

/// code 5.

///

/// `tree_tcl.tcl:181` is the whole implementation —

/// `proc ::struct::tree::prune_tcl {} { return -code 5 }` — and

/// `WalkCall`/`WalkCallProc` are the only consumers, switching on `5` to

/// turn it into a `continue` for the walker's own loop (and into an error

/// when the order is `post` or `in`, which visit children first).

///

/// The **producer** half is expressible today: a library-defined

/// completion code is exactly [`CompletionCode::Other`].  The

/// **consumer** half is the deep dive's E-R6 ruling candidate and stays a

/// recorded limit — see the `prune` spec's own note.

const STRUCT_TREE_PRUNE_CODES: &[CompletionCode] = &[CompletionCode::Other(5)];

/// A `struct::*` container creator command.  The package name is the command

/// name (matching the `struct::list` / `struct::queue` convention).

fn creator(
    name: &'static str,
    synopsis: &'static [&'static str],
    summary: &'static str,
) -> CommandSpec {
    CommandSpec {
        name,
        arity: Arity::any(),
        // Successful creation returns the object's command handle.
        return_type: Some(TclType::Object),
        hover: Some(HoverSnippet::brief(
            summary,
            synopsis,
            "tcllib struct package",
        )),
        tcllib_package: Some(name),
        required_package: Some(name),
        ..CommandSpec::DEFAULT
    }
}

/// `walkproc`'s options: `WalkOptions` (`tree_tcl.tcl`) accepts only

/// `-order`, `-type` and `--`.  `-command` is deliberately absent — it is

/// the 1.x `walk` interface, and `walkproc` postdates its removal.

const STRUCT_TREE_WALKPROC_OPTIONS: &[OptionSpec] =
    &[STRUCT_TREE_ORDER_OPTION, STRUCT_TREE_TYPE_OPTION];

/// The `walk` method's options across **both** `struct::tree` trains.

///

/// `-order` and `-type` exist in both.  `-command` is the 1.x walker

/// interface and was **removed at 2.0**: `struct_tree.man`'s "Changes for

/// 2.0" says the walker API was "streamlined and made more similar to the

/// command `foreach`" — "The superfluous option `-command` has been

/// removed.  Ditto for the place holders."  So it carries

/// `retired: "2.0"` on the `struct::tree` axis, which is what makes a

/// document declaring a 2.x floor (or a range reaching 2.x) get told the

/// option is gone.

const STRUCT_TREE_WALK_OPTIONS: &[OptionSpec] = &[
    STRUCT_TREE_ORDER_OPTION,
    STRUCT_TREE_TYPE_OPTION,
    OptionSpec {
        name: "-command",
        // `tree1.tcl` `WalkCall` is `string map {%n … %a … %t … %% %} $cmd`
        // followed by `uplevel 2` — the substituted text is *evaluated*, and
        // **nothing is appended**, so the appended arity is `Exactly(0)`
        // rather than `walkproc`'s `Exactly(3)`.  The placeholder set itself
        // has no field; see the module note on what would express it.
        value: OptionValue::command_prefix_n("cmd", AppendedArity::Exactly(0)),
        detail: "1.x only: command with %n (node), %a (action), %t (tree) substituted before evaluation. Removed in struct::tree 2.0.",
        lifecycle: Lifecycle {
            retired: Some("2.0"),
            ..Lifecycle::UNSPECIFIED
        },
        ..OptionSpec::DEFAULT
    },
];

/// The cross-option **value** legality rule both walkers share.

///

/// `tree_tcl.tcl`'s `WalkOptions` closes with

/// `if {[string equal $order "in"] && [string equal $type "bfs"]} { return

/// -code error "unable to do a ${order}-order breadth first walk" }` — a

/// relation between one option's *value* and another option's *value*, which

/// is exactly [`OptionTerm::OptionValue`]'s reason to exist.  It is written

/// directionally (`-order in` forbids `-type bfs`) because that is how the

/// library phrases the failure, and because `-order in` is the word the

/// author has to change.

const STRUCT_TREE_WALK_RELATIONS: &[OptionRelation] = &[OptionRelation {
    kind: RelationKind::Forbids,
    subject: Some(OptionTerm::OptionValue("-order", "in")),
    terms: &[OptionTerm::OptionValue("-type", "bfs")],
    message: Some("unable to do a in-order breadth first walk"),
    ..OptionRelation::DEFAULT
}];

/// `walk`'s script argument is the **last** word, and the option prefix in

/// front of it is variable-length, so the body position cannot be a fixed

/// index.

///

/// 2.x shape: `node ?-order o? ?-type t? ?--? loopvar script` — the final

/// word is a script evaluated with `uplevel 2` (in the caller's frame), and

/// the word before it is the loop-variable list, written not read.

/// 1.x shape: `node ?-type t? ?-order o? -command cmd` — the callback

/// arrives through the option, so there is no trailing body at all and this

/// resolver correctly declines.

fn struct_tree_walk_arg_roles(args: &[&str]) -> Vec<(u8, ArgRole)> {
    // Anything after the `node` word that begins an option pair is consumed
    // two words at a time; the remainder is `loopvar script`.
    let mut index = 1usize;
    while index + 1 < args.len() && matches!(args[index], "-order" | "-type") {
        index += 2;
    }
    if index < args.len() && args[index] == "--" {
        index += 1;
    }
    // The 1.x `-command` form leaves nothing trailing.
    if args.get(index).is_some_and(|word| word.starts_with('-')) {
        return Vec::new();
    }
    let (Ok(loopvar), Ok(script)) = (u8::try_from(index), u8::try_from(index + 1)) else {
        return Vec::new();
    };
    if usize::from(script) + 1 != args.len() {
        return Vec::new();
    }
    vec![(loopvar, ArgRole::VarWrite), (script, ArgRole::Body)]
}

/// `struct::tree` instance `walkproc node … cmdprefix` (`tree_tcl.tcl` `_walkproc`,

/// 1856).  The trailing `cmdprefix` is a positional command prefix invoked as

/// `lappend cmd $tree $node $action; uplevel 2 $cmd` — three appended words

/// (tree, node, action) ⇒ `Exactly(3)`.

fn struct_tree_walkproc_command_prefixes(
    args: CommandPrefixArguments<'_>,
) -> Vec<(u8, AppendedArity)> {
    // args are the words after `walkproc`: `node ?-order o? ?-type t? ?--?
    // cmdprefix`.  The prefix is always the final word (node is required, so
    // len ≥ 2 for a real prefix).
    match u8::try_from(args.len()) {
        Ok(n) if n >= 2 => vec![(n - 1, AppendedArity::Exactly(3))],
        _ => Vec::new(),
    }
}

/// The shared `-order` descriptor (both methods, both trains).

const STRUCT_TREE_ORDER_OPTION: OptionSpec = OptionSpec {
    name: "-order",
    value: OptionValue::enumerated(STRUCT_TREE_ORDER_VALUES, true, "pre|post|in|both"),
    detail: "Visit order: pre (default), post, in, or both.",
    ..OptionSpec::DEFAULT
};

/// The shared `-type` descriptor (both methods, both trains).

const STRUCT_TREE_TYPE_OPTION: OptionSpec = OptionSpec {
    name: "-type",
    value: OptionValue::enumerated(STRUCT_TREE_TYPE_VALUES, true, "bfs|dfs"),
    detail: "Traversal type: dfs (default) or bfs.",
    ..OptionSpec::DEFAULT
};

/// Traversal orders both trains accept (`struct_tree.man`; `WalkOptions`

/// in `tree_tcl.tcl`).  `in` is illegal with `-type bfs` — declared as

/// [`STRUCT_TREE_WALK_RELATIONS`] under E-R14 — and `post`/`in` are the two

/// orders `::struct::tree::prune` may not be used with, which is body-scoped

/// and still has no field (see the module note).

const STRUCT_TREE_ORDER_VALUES: &[ArgValue] = &[
    ArgValue {
        value: "pre",
        detail: "visit a parent before its children (default)",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "post",
        detail: "visit a parent after its children",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "in",
        detail: "visit a parent between its first and second child (dfs only)",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "both",
        detail: "visit a parent before and after its children",
        ..ArgValue::DEFAULT
    },
];

/// `bfs`/`dfs`, the two traversal types.

const STRUCT_TREE_TYPE_VALUES: &[ArgValue] = &[
    ArgValue {
        value: "dfs",
        detail: "depth-first (default)",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "bfs",
        detail: "breadth-first",
        ..ArgValue::DEFAULT
    },
];

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(vec![
        object_creator(
            "struct::tree",
            &["struct::tree ?name? ?=|:=|as|deserialize source?"],
            "Create a tree object command.",
            &STRUCT_TREE_CLASS,
        ),
        struct_tree_prune_spec(),
    ]);
    specs
}
