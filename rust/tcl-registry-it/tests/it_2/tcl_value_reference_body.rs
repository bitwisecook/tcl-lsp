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

//! Reference-body callback contract.

use tcl_registry::value_transfer::reference_body::{Inexpressible, SANDBOX_WORDS, hook_of};

fn derived(
    definition: &str,
) -> Result<tcl_registry::value_transfer::reference_body::ReferenceHook, Inexpressible> {
    hook_of("vendor::f", definition, &|name| {
        tcl_registry::default_registry().get(name)
    })
}

/// A subcommand and a switch are read as the command reads them, so an
/// abbreviation that runs a callback is refused as the exact spelling is, and
/// one that cannot is not refused for looking like it.
#[test]
fn a_callback_is_found_under_any_abbreviation_the_command_accepts() {
    super::install_surfaces();
    let body = |inner: &str| format!("proc vendor::f {{x}} {{{inner}}}");
    for callback in [
        "dict for {k v} $x {set y $v}",
        "dict fo {k v} $x {set y $v}",
        "dict map {k v} $x {set v}",
        "dict ma {k v} $x {set v}",
        "dict wi x {set y 1}",
        "dict w x {set y 1}",
        "dict update x k v {set y 1}",
        "dict upd x k v {set y 1}",
        "dict fi $x key *",
        // Ambiguous between a script's and a value's: no release is read to settle it.
        "dict f $x key *",
        "dict m {k v} $x {set v}",
        "lsort -command cmp $x",
        "lsort -comm cmp $x",
        "lsort -c cmp $x",
        "lsort -nocase -comm cmp $x",
        "lsort -index 1 -command cmp $x",
    ] {
        assert!(
            matches!(derived(&body(callback)), Err(Inexpressible::Script(_))),
            "{callback}: {:?}",
            derived(&body(callback))
        );
    }
    for plain in [
        "dict get $x k",
        "dict ge $x k",
        "dict mer $x $x",
        "dict v $x",
        "dict k $x",
        "lsort -nocase $x",
        "lsort -d $x",
        "lsort -integer $x",
        // After the switches a word is data, whatever it looks like.
        "lsearch $x -command",
        "lsort -decreasing -index 0 $x",
    ] {
        assert!(
            derived(&body(plain)).is_ok(),
            "{plain}: {:?}",
            derived(&body(plain))
        );
    }
}

#[test]
fn what_the_scan_cannot_read_to_the_end_derives_nothing() {
    super::install_surfaces();
    let refused =
        |body: &str| derived(&format!("proc vendor::f {{x}} {{{body}}}")).expect_err(body);
    assert_eq!(refused("$x a b"), Inexpressible::ComputedCommand);
    assert_eq!(refused("[set x set] y 1"), Inexpressible::ComputedCommand);
    assert_eq!(refused("{*}$x"), Inexpressible::ComputedCommand);
    assert!(matches!(refused("if {$x} $x"), Inexpressible::Script(_)));
    assert!(matches!(
        refused("dict for {k v} $x {set y $v}"),
        Inexpressible::Script(_)
    ));
    assert!(matches!(
        refused("lsort -command cmp $x"),
        Inexpressible::Script(_)
    ));
    assert_eq!(
        refused("if {$x} {return 1}; return 2"),
        Inexpressible::EarlyReturn
    );
    assert_eq!(refused("return 1; set y 2"), Inexpressible::EarlyReturn);
    assert_eq!(
        refused("return -code error oops"),
        Inexpressible::ReturnOptions
    );
}

/// The scan is a whitelist and never a blacklist: of every command the shipped
/// registry knows, the ones the list does not name are each refused as a
/// command off the list, whatever they do — so a command the registry gains
/// later is outside the sandbox until someone lists it — and the ones it
/// names are not.
#[test]
fn every_command_the_registry_knows_is_refused_unless_the_whitelist_lists_it() {
    super::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let mut refused = 0;
    for name in registry.command_names() {
        if SANDBOX_WORDS.contains(&name)
            || name
                .chars()
                .any(|c| c.is_whitespace() || "{}[]\"$;\\#".contains(c))
        {
            continue;
        }
        let outcome = derived(&format!("proc vendor::f {{x}} {{{name} $x}}"));
        assert!(
            matches!(&outcome, Err(Inexpressible::Command { word, .. }) if word == name),
            "{name}: {outcome:?}"
        );
        refused += 1;
    }
    assert!(refused > 100, "the registry's own commands: {refused}");
    for word in SANDBOX_WORDS {
        let outcome = derived(&format!("proc vendor::f {{x}} {{{word}}}"));
        assert!(
            !matches!(outcome, Err(Inexpressible::Command { .. })),
            "{word}: {outcome:?}"
        );
    }
}
