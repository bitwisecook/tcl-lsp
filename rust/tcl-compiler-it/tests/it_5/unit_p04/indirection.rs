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

//! Moved from `tcl-compiler/src/analyser/indirection.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::Analyser;
use tcl_diagnostics::analyser::indirection::{LastHop, names_reaching, walk};
use tcl_diagnostics::analyser::types::AnalysisResult;

fn analyse(src: &str) -> AnalysisResult {
    let mut a = Analyser::new();
    a.analyse(src, "tcl9.0")
}

/// Byte offset just past the last occurrence of `needle`.
fn after(src: &str, needle: &str) -> u32 {
    u32::try_from(src.rfind(needle).expect("needle present") + needle.len())
        .expect("tiny test source")
}

fn qualify(name: &str) -> String {
    tcl_compiler::naming::normalise_qualified_name(name)
}

#[test]
fn rename_destination_reaches_the_original_name() {
    crate::install_surfaces();
    let src = "proc greet {} { return hi }\nrename greet hello\nhello\n";
    let r = analyse(src);
    let hop = walk(&r, "hello", after(src, "hello"), &qualify).expect("hop");
    assert_eq!(hop.target, "::greet");
    assert_eq!(hop.last_hop, LastHop::Rename);
}

#[test]
fn a_rename_written_after_the_call_is_not_in_effect() {
    crate::install_surfaces();
    let src = "proc greet {} { return hi }\nhello\nrename greet hello\n";
    let r = analyse(src);
    let call = u32::try_from(src.find("hello").expect("call")).expect("tiny test source");
    assert!(walk(&r, "hello", call, &qualify).is_none());
}

#[test]
fn an_alias_chain_walks_through_a_rename() {
    crate::install_surfaces();
    // tclsh 8.6.16/9.0.4: `rename Dog Cat; interp alias {} Pup {} Cat`
    // makes `Pup new` build a Dog.
    let src = concat!(
        "proc Dog {args} { }\n",
        "rename Dog Cat\n",
        "interp alias {} Pup {} Cat\n",
        "Pup new\n",
    );
    let r = analyse(src);
    let hop = walk(&r, "Pup", after(src, "Pup new"), &qualify).expect("hop");
    assert_eq!(hop.target, "::Dog");
    // The final hop landed on a rename destination, so the chain ends on
    // the lenient rename-chase rule, not the strict alias one.
    assert_eq!(hop.last_hop, LastHop::Rename);
}

#[test]
fn an_argument_prepending_alias_is_declined() {
    crate::install_surfaces();
    let src = "proc target {a} { }\ninterp alias {} withextra {} target pre\nwithextra\n";
    let r = analyse(src);
    assert!(walk(&r, "withextra", after(src, "withextra\n"), &qualify).is_none());
}

#[test]
fn an_unmutated_name_is_not_a_hop() {
    crate::install_surfaces();
    let src = "proc greet {} { }\ngreet\n";
    let r = analyse(src);
    assert!(walk(&r, "greet", after(src, "greet\n"), &qualify).is_none());
}

#[test]
fn names_reaching_finds_both_hop_kinds() {
    crate::install_surfaces();
    let src = concat!(
        "proc greet {} { }\n",
        "interp alias {} sayHi {} greet\n",
        "rename greet hello\n",
    );
    let r = analyse(src);
    let reaching = names_reaching(&r, "::greet", &qualify);
    let mut names: Vec<&str> = reaching.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(names, vec!["::hello", "::sayHi"]);
}

#[test]
fn names_reaching_is_empty_for_an_unmutated_command() {
    crate::install_surfaces();
    let src = "proc greet {} { }\ngreet\n";
    let r = analyse(src);
    assert!(names_reaching(&r, "::greet", &qualify).is_empty());
}

/// tclsh 9.0.4 and 8.6.14: `proc a …; proc b …; rename a x; interp alias
/// {} x {} b; x` prints `B`.  Both records key on `::x`; only the offsets
/// say which one the slot holds.
#[test]
fn the_later_of_a_rename_and_an_alias_on_one_name_wins() {
    crate::install_surfaces();
    let src = concat!(
        "proc a {} { return A }\n",
        "proc b {} { return B }\n",
        "rename a x\n",
        "interp alias {} x {} b\n",
        "x\n",
    );
    let r = analyse(src);
    let hop = walk(&r, "x", after(src, "x\n"), &qualify).expect("hop");
    assert_eq!(hop.target, "::b");
    assert_eq!(hop.last_hop, LastHop::Alias);
}

/// The same document read between the two mutations: only the rename has
/// run, so the earlier binding is still the live one.
#[test]
fn the_earlier_binding_governs_until_the_later_one_runs() {
    crate::install_surfaces();
    let src = concat!(
        "proc a {} { return A }\n",
        "proc b {} { return B }\n",
        "rename a x\n",
        "x\n",
        "interp alias {} x {} b\n",
    );
    let r = analyse(src);
    let call = u32::try_from(src.find("\nx\n").expect("call") + 1).expect("tiny test source");
    let hop = walk(&r, "x", call, &qualify).expect("hop");
    assert_eq!(hop.target, "::a");
    assert_eq!(hop.last_hop, LastHop::Rename);
}

/// A rename freezes the as-of time at the rename itself: `oldp` holds the
/// object `p` had *then*, so a later `proc p` cannot change it (oracle:
/// `oldp` → `first`, `p` → `second` on 9.0.4 and 8.6.14).
#[test]
fn a_rename_hop_resolves_the_target_as_of_the_rename() {
    crate::install_surfaces();
    let src = concat!(
        "proc p {} { return first }\n",
        "rename p oldp\n",
        "proc p {} { return second }\n",
        "oldp\n",
    );
    let r = analyse(src);
    let hop = walk(&r, "oldp", after(src, "oldp\n"), &qualify).expect("hop");
    assert_eq!(hop.target, "::p");
    let rename_off = u32::try_from(src.find("rename").expect("rename")).expect("tiny");
    assert!(
        hop.resolve_at >= rename_off && hop.resolve_at < after(src, "rename p oldp"),
        "as-of time is the rename statement, not the call site"
    );
    let captured = r
        .proc_def_in_effect_at("::p", hop.resolve_at)
        .expect("captured definition");
    assert_eq!(
        captured.name_span.start(),
        u32::try_from(src.find("p {}").expect("first header")).expect("tiny"),
        "the chain captured the first declaration"
    );
}

/// An alias looks its target up by name on every invocation, so its as-of
/// time is the call site, not the alias statement.
#[test]
fn an_alias_hop_resolves_the_target_as_of_the_call() {
    crate::install_surfaces();
    let src = concat!(
        "proc greet {} { }\n",
        "interp alias {} sayHi {} greet\n",
        "sayHi\n",
    );
    let r = analyse(src);
    let call = after(src, "sayHi\n");
    let hop = walk(&r, "sayHi", call, &qualify).expect("hop");
    assert_eq!(hop.last_hop, LastHop::Alias);
    assert_eq!(hop.resolve_at, call);
}

/// A mutation that is a statement of the body now executing is ordinary
/// script order — the load-before-body shortcut stops at the body's edge.
#[test]
fn a_same_body_mutation_below_the_call_is_not_in_effect() {
    crate::install_surfaces();
    let src = concat!(
        "proc a {} { return A }\n",
        "proc outer {} {\n",
        "    x\n",
        "    rename a x\n",
        "}\n",
    );
    let r = analyse(src);
    let call = u32::try_from(src.find("    x\n").expect("call") + 4).expect("tiny");
    assert!(walk(&r, "x", call, &qualify).is_none());
}

/// …but a mutation in some *other* body stays leniently in effect: whether
/// that body ever runs is not statically decidable.
#[test]
fn a_mutation_in_another_body_is_still_in_effect() {
    crate::install_surfaces();
    let src = concat!(
        "proc a {} { return A }\n",
        "proc installer {} {\n",
        "    rename a x\n",
        "}\n",
        "proc caller {} {\n",
        "    x\n",
        "}\n",
    );
    let r = analyse(src);
    let call = u32::try_from(src.rfind("    x\n").expect("call") + 4).expect("tiny");
    let hop = walk(&r, "x", call, &qualify).expect("hop");
    assert_eq!(hop.target, "::a");
}
