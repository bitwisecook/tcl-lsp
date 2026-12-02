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

//! The ticklecharts surface as the shipped registry sees it.

use tcl_registry::CommandRegistry;

#[test]
fn chart_factory_and_methods_resolve() {
    crate::install_surfaces();
    let reg = CommandRegistry::build_default();
    // The factory command carries the object-class metadata.
    let class = reg
        .object_class("ticklecharts::chart")
        .expect("chart factory has an object class");
    assert_eq!(class.class_name, "ticklecharts::chart");
    // A declared instance method resolves, with its options.
    let xaxis = reg
        .instance_method("ticklecharts::chart", "Xaxis")
        .expect("Xaxis method resolves");
    assert!(
        xaxis.options.iter().any(|o| o.name == "-name"),
        "Xaxis declares -name"
    );
    assert!(
        xaxis.options.iter().any(|o| o.name == "-splitLine"),
        "Xaxis declares -splitLine"
    );
    // An undeclared method does not resolve.
    assert!(
        reg.instance_method("ticklecharts::chart", "NoSuchMethod")
            .is_none(),
        "unknown method must not resolve"
    );
}
