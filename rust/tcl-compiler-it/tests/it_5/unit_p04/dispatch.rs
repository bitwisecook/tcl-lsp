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

//! Moved from `tcl-compiler/src/analyser/dispatch.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::BTreeSet;
use std::collections::HashMap;
use tcl_compiler::analyser::dispatch::*;
use tcl_registry::ArgRole;
use tcl_registry::Arity;
use tcl_registry::CommandRegistry;
use tcl_registry::Traits;
use tcl_registry::abbrev::Keyword;
use tcl_registry::abbrev::KeywordMatch;
use tcl_registry::abbrev::KeywordTable;
use tcl_registry::abbrev::PrefixMatching;
use tcl_registry::prelude::OptionSpec;
use tcl_registry::scoped::ScopedCommand;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default()
}

#[test]
fn unknown_command_returns_none() {
    crate::install_surfaces();
    let reg = registry();
    let plain = tcl_compiler::environment_ingress::context_for_profile(
        tcl_dialect::DialectProfile::plain_tcl(),
    );
    let sig = signature_for_command(&reg, "definitely_not_a_command_xyz", plain.context());
    assert!(sig.is_none());
}

#[test]
fn simple_command_returns_simple_sig() {
    crate::install_surfaces();
    let reg = registry();
    let plain = tcl_compiler::environment_ingress::context_for_profile(
        tcl_dialect::DialectProfile::plain_tcl(),
    );
    let sig =
        signature_for_command(&reg, "set", plain.context()).expect("set should be in registry");
    let CommandSignature::Simple(cs) = sig else {
        panic!("expected Simple, got {sig:?}");
    };
    // `set var ?value?` — arity is 1..=2.
    assert!(cs.arity.accepts(1) || cs.arity.accepts(2));
}

#[test]
fn subcommand_command_returns_with_subcommands() {
    crate::install_surfaces();
    let reg = registry();
    let plain = tcl_compiler::environment_ingress::context_for_profile(
        tcl_dialect::DialectProfile::plain_tcl(),
    );
    let sig = signature_for_command(&reg, "string", plain.context())
        .expect("string should be in registry");
    let CommandSignature::WithSubcommands(scs) = sig else {
        panic!("expected WithSubcommands, got {sig:?}");
    };
    // `string length`, `string index`, etc. should be
    // populated for any 8.5+ dialect.
    assert!(
        !scs.subcommands.is_empty(),
        "expected non-empty subcommands for `string`"
    );
}

#[test]
fn proc_returns_simple_sig_with_arity() {
    crate::install_surfaces();
    let reg = registry();
    let plain = tcl_compiler::environment_ingress::context_for_profile(
        tcl_dialect::DialectProfile::plain_tcl(),
    );
    let sig = signature_for_command(&reg, "proc", plain.context()).expect("proc should be there");
    let CommandSignature::Simple(cs) = sig else {
        panic!("proc should be Simple");
    };
    // `proc name args body` — exactly 3 args.
    assert!(cs.arity.accepts(3));
}

#[test]
fn dialect_filter_changes_subcommand_visibility() {
    crate::install_surfaces();
    let reg = registry();
    // `info` exists in every Tcl dialect; we just verify the
    // helper returns a non-empty subcommand map under a
    // narrow dialect.
    let tcl84 = tcl_compiler::environment_ingress::context_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
    );
    let sig = signature_for_command(&reg, "info", tcl84.context()).expect("info present in 8.4");
    let CommandSignature::WithSubcommands(scs) = sig else {
        panic!("info should have subcommands");
    };
    assert!(scs.subcommands.contains_key("body"));
}
