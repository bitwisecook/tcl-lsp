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

//! Moved from `tcl-compiler/src/analyser/diagnostics/widget_command.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::Analyser;

// Each fixture runs with Tk loaded: without `package require Tk`,
// tclsh 8.6.18, 9.0.4 and 9.1.0 answer `invalid command name
// "ttk::treeview"` and no widget exists.
fn codes(src: &str) -> Vec<(String, String)> {
    Analyser::new()
        .analyse(&format!("package require Tk\n{src}"), "tcl8.6")
        .diagnostics
        .iter()
        .map(|d| (d.code.to_string(), d.message.clone()))
        .collect()
}

fn has(src: &str, code: &str) -> bool {
    codes(src).iter().any(|(c, _)| c == code)
}

#[test]
fn w001_fires_for_unknown_widget_subcommand_bareword() {
    crate::install_surfaces();
    // naming.source.original-registered-instance-words
    // docs/design/analysis/name-resolution-proofs/source-original-registered-instance-words.md
    let src = "ttk::treeview .t\n.t bogus\n";
    assert!(has(src, "W001"), "{:?}", codes(src));
}

#[test]
fn w001_fires_for_unknown_widget_subcommand_var() {
    crate::install_surfaces();
    // naming.source.original-registered-instance-words
    // docs/design/analysis/name-resolution-proofs/source-original-registered-instance-words.md
    let src = "set lb [listbox .l]\n$lb bogus\n";
    assert!(has(src, "W001"), "{:?}", codes(src));
}

#[test]
fn w001_silent_for_known_widget_subcommand() {
    crate::install_surfaces();
    let src = "ttk::treeview .t\n.t instate {selected} {}\n";
    assert!(!has(src, "W001"), "{:?}", codes(src));
}

#[test]
fn w001_silent_for_configure_and_cget_though_unmodelled() {
    crate::install_surfaces();
    // The selected Registry instance table supplies both methods.
    let src = "ttk::treeview .t\n.t configure -show tree\n.t cget -show\n";
    assert!(!has(src, "W001"), "{:?}", codes(src));
}

#[test]
fn e002_fires_for_widget_subcommand_arity() {
    crate::install_surfaces();
    // naming.source.original-registered-instance-words
    // docs/design/analysis/name-resolution-proofs/source-original-registered-instance-words.md
    // `curselection` takes no further arguments.
    let src = "set lb [listbox .l]\n$lb curselection extra\n";
    assert!(has(src, "E003"), "{:?}", codes(src));
}

#[test]
fn e002_fires_for_too_few_widget_subcommand_args() {
    crate::install_surfaces();
    // naming.source.original-registered-instance-words
    // docs/design/analysis/name-resolution-proofs/source-original-registered-instance-words.md
    // `move` requires exactly 3 args (item parent index).
    let src = "ttk::treeview .t\n.t move onlyone\n";
    assert!(has(src, "E002"), "{:?}", codes(src));
}

#[test]
fn each_proc_diagnoses_the_widget_it_just_created() {
    crate::install_surfaces();
    // `.t` is a treeview in one proc and a listbox in another. Window
    // names are global, so whichever proc runs second fails at its
    // constructor and never reaches the call; the one that reaches it
    // calls the widget it just created. Tk 9.0.3: `a` raises `bad command
    // "bogus": must be bbox, ...`, then after `destroy .t`, `b` raises
    // `bad option "alsobogus": must be activate, ...`, and `a` after `b`
    // raises `window name "t" already exists in parent`.
    let src = "proc a {} {\n    ttk::treeview .t\n    .t bogus\n}\nproc b {} {\n    listbox .t\n    .t alsobogus\n}\n";
    let found = codes(src);
    let unknown = |method: &str| {
        found
            .iter()
            .any(|(code, message)| code == "W001" && message.contains(method))
    };
    assert!(unknown("'bogus'") && unknown("'alsobogus'"), "{found:?}");
}

#[test]
fn resolves_when_widget_created_after_the_proc_that_uses_it_is_defined() {
    crate::install_surfaces();
    // The proc dispatching `.t` is *defined* (and so walked) before the
    // `ttk::treeview .t` call that creates it — only valid because the
    // proc isn't actually *called* until after — proving the post-walk
    // two-phase design, not a single top-to-bottom pass, is what makes
    // this resolve.
    let src = "proc setup {} {\n    .t bogus\n}\nttk::treeview .t\nsetup\n";
    assert!(has(src, "W001"), "{:?}", codes(src));
}

#[test]
fn abstains_for_untracked_bareword() {
    crate::install_surfaces();
    // `.q` was never created by anything — must not be confused with an
    // ordinary unknown-command (that's W123's job, not this module's).
    let src = ".q bogus\n";
    assert!(!has(src, "W001"), "{:?}", codes(src));
}

#[test]
fn abstains_for_expanded_dispatch() {
    crate::install_surfaces();
    let src = "ttk::treeview .t\nset args {selected}\n.t instate {*}$args bogus_extra_bogus\n";
    // Whatever this resolves to, the `{*}`-expanded tail's true count
    // is unknowable — must not fire a false arity diagnostic.
    assert!(!has(src, "E002") && !has(src, "E003"), "{:?}", codes(src));
}

#[test]
fn tcloo_dispatch_is_unaffected() {
    crate::install_surfaces();
    // A plain TclOO `$obj method` dispatch must keep going through
    // `var_command.rs`'s W308, not this module (registry.get(class)
    // finds no CommandSpec for a user class, so this module silently
    // no-ops for it).
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\n$d meow\n";
    assert!(has(src, "W308"), "{:?}", codes(src));
    assert!(!has(src, "W001"), "{:?}", codes(src));
}
