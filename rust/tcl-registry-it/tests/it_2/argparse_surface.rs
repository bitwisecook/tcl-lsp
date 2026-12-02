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

//! The argparse surface's own rows, through `tcl_lib_argparse`'s public
//! spec list.

use tcl_lib_argparse::argparse_command_specs;
use tcl_registry::CommandSpec;
use tcl_registry::hover::OptionSpec;
use tcl_registry::model::DeclaredFrameEffect;

fn argparse() -> CommandSpec {
    argparse_command_specs()
        .into_iter()
        .find(|spec| spec.name == "argparse")
        .expect("the argparse command")
}

#[test]
fn argparse_is_gated_and_has_global_switches() {
    let s = argparse();
    assert_eq!(s.required_package, Some("argparse"));
    let names = s.switch_names(None);
    for expected in [
        "-inline",
        "-mixed",
        "-pfirst",
        "-boolean",
        "-template",
        "--",
    ] {
        assert!(
            names.contains(&expected),
            "missing global switch {expected}"
        );
    }
}

#[test]
fn value_taking_switches_are_marked() {
    let s = argparse();
    let takes = |name: &str| {
        s.options
            .iter()
            .find(|o| o.name == name)
            .is_some_and(OptionSpec::takes_value)
    };
    for v in [
        "-level",
        "-template",
        "-pass",
        "-validate",
        "-enum",
        "-help",
        "-helplevel",
    ] {
        assert!(takes(v), "{v} should take a value");
    }
    assert!(!takes("-inline"));
    assert!(!takes("-mixed"));
}

/// `argparse`'s own frame effect is the vocabulary a stub's `-frame caller`
/// names.
#[test]
fn argparse_writes_into_its_caller_as_a_caller_stub_says() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    assert_eq!(
        registry.frame_effect("argparse"),
        Some(DeclaredFrameEffect::CALLER)
    );
    assert_eq!(
        DeclaredFrameEffect::from_stub_word("caller"),
        Some(DeclaredFrameEffect::Stated(Some(
            DeclaredFrameEffect::CALLER
        )))
    );
}
