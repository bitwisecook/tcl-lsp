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

//! The compiled-in Jim surface: its roster of what `jimsh` has, its commands, and
//! the packs behind them, loaded against the live registry.

use std::path::PathBuf;

use tcl_dialect::model::{Family, Provenance};
use tcl_spectcl::core_surfaces::{builtin_commands, builtin_rosters};

/// The core surface packs' `SpecTcl` sources, by the name their notices report
/// against: the files the crate compiles in.
fn core_surface_sources() -> Vec<(&'static str, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tcl-spectcl/core-surfaces");
    ["jim.tclspec", "jim-own-surface.tclspec"]
        .into_iter()
        .map(|name| {
            (
                name,
                std::fs::read_to_string(dir.join(name)).expect("a core surface pack"),
            )
        })
        .collect()
}

/// The pack parses, and what it parses to is Jim's roster of Tcl's
/// surface — not an empty one, which is the failure mode that would
/// otherwise be silent (an empty roster still registers, and would
/// delete Jim's entire inherited surface).
#[test]
fn the_compiled_in_jim_roster_loads_and_is_not_empty() {
    crate::install_surfaces();
    let surfaces = builtin_rosters();
    let [jim] = surfaces.as_slice() else {
        panic!("one compiled-in roster: {surfaces:?}");
    };
    assert_eq!(jim.target, Family::Jim);
    assert_eq!(jim.source, Family::Tcl);
    assert_eq!(jim.provenance, Provenance::BuiltIn);
    assert_eq!(
        jim.names.len(),
        84,
        "the measured jim ∩ tclsh8.6 surface across 0.76-0.84"
    );
}

/// The two halves the roster exists to separate, at the pack level:
/// what `jimsh` has, and what only the inherited edge offered.
#[test]
fn the_roster_carries_what_jimsh_has_and_not_what_it_lacks() {
    crate::install_surfaces();
    let jim = builtin_rosters().pop().expect("the jim roster");
    for present in ["set", "proc", "if", "dict", "lmap", "lassign", "try"] {
        assert!(jim.admits(present, None), "{present}");
    }
    for absent in [
        "coroutine",
        "trace",
        "yield",
        "yieldto",
        "chan",
        "encoding",
        "fblocked",
        "fcopy",
        "unload",
        "case",
        "unknown",
        "tclLog",
        "auto_load",
    ] {
        assert!(
            !jim.admits(absent, None),
            "{absent} is in `tclsh8.6` and not in any `jimsh` 0.76-0.84"
        );
    }
}

/// Both compiled-in packs evaluate without a load error and declare no
/// hook body: a hook body needs a per-pack-set host these packs are never
/// loaded with, so one would abstain without saying so. The one notice
/// either raises is `proc` naming the native `Proc` lowering hook, which
/// the IR lowering and the command-binding replay both key on to treat a
/// call as a procedure definition.
#[test]
fn the_compiled_in_packs_load_clean_and_declare_no_hook_bodies() {
    crate::install_surfaces();
    let packs: Vec<_> = core_surface_sources()
        .into_iter()
        .map(|(name, source)| (name, tcl_spectcl::loader::evaluate_pack(&source)))
        .collect();
    for (name, pack) in &packs {
        assert!(pack.load_error.is_none(), "{name}: {:?}", pack.load_error);
        let unexpected: Vec<_> = pack
            .notices
            .iter()
            .filter(|notice| {
                !(notice.context == "command proc"
                    && notice.message.starts_with("names a lowering hook"))
            })
            .collect();
        assert!(unexpected.is_empty(), "{name}: {unexpected:?}");
        // A `-native` resolver names shipped engine code and needs no host;
        // only a Tcl body would.
        for command in &pack.commands {
            assert!(
                !command.hooks.iter().any(|hook| matches!(
                    hook.source,
                    tcl_spectcl::loader::HookSource::Body { .. }
                )),
                "{name}: `{}` declares a hook body",
                command.spec.name
            );
        }
    }
    assert!(
        packs[0].1.commands.is_empty(),
        "the roster pack declares no commands"
    );
}

/// The compiled-in commands are prepared once: every read hands out the
/// same rows, which the installed surface shares.
#[test]
fn the_compiled_in_commands_are_one_set_of_rows() {
    crate::install_surfaces();
    let first = builtin_commands();
    let again = builtin_commands();
    assert!(!first.is_empty());
    assert_eq!(first.len(), again.len());
    assert!(first.iter().zip(&again).all(|(a, b)| std::ptr::eq(*a, *b)));
}

/// The two names that arrived mid-ladder keep their windows through
/// the pack → model conversion.
#[test]
fn the_two_mid_ladder_names_keep_their_windows() {
    use tcl_dialect::model::Version;
    crate::install_surfaces();
    let jim = builtin_rosters().pop().expect("the jim roster");
    let at = |text: &str| Version::parse(text).expect("test version");
    assert!(!jim.admits("interp", Some(&at("0.76"))));
    assert!(jim.admits("interp", Some(&at("0.77"))));
    assert!(!jim.admits("zlib", Some(&at("0.77"))));
    assert!(jim.admits("zlib", Some(&at("0.78"))));
    // Everything else spans the whole ladder.
    assert!(jim.admits("proc", Some(&at("0.76"))));
}

#[test]
fn the_compiled_jim_alias_keeps_its_caller_namespace_transition() {
    crate::install_surfaces();
    let commands = builtin_commands();
    let alias = commands
        .iter()
        .find(|command| command.name == "alias")
        .unwrap();
    assert_eq!(
        alias.command_table_effect,
        Some(tcl_registry::CommandTableEffect::CreatesCallerAliases)
    );
    let arguments =
        tcl_registry::invocation_words::InvocationArguments::literals(&["Point", "puts"]);
    let actual = alias
        .command_table_effect
        .unwrap()
        .transitions()
        .resolve(arguments);
    assert_eq!(
        actual,
        tcl_registry::state_transition::command_binding::CREATES_CALLER_ALIASES.resolve(arguments)
    );
    assert_eq!(actual.facts().len(), 1);
}
