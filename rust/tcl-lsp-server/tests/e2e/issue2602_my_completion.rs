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

//! Issue #2602 over the wire — completion after `my ` inside a method offers
//! the object's methods (unexported included) rather than every command, while
//! `$obj ` stays exported-only.  Issue #2601 — go-to-definition on the class
//! names of `mixin` / `superclass`.

use crate::common::helpers::{completion_labels, locations};
use crate::common::{Lsp, unique_uri};

const SRC: &str = "oo::class create Shape {\n    method area {} { return 0 }\n    method Internal {} {}\n    method go {} { my  }\n}\noo::class create Sq { superclass Shape; method side {} {} }\nset q [Sq new]\n$q \n";

#[test]
fn my_completion_lists_the_objects_methods_2602() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, SRC);
    let after_my = completion_labels(&lsp.completion(&uri, 3, 22));
    for want in ["area", "Internal", "go", "destroy", "variable", "varname"] {
        assert!(after_my.iter().any(|l| l == want), "{want} in {after_my:?}");
    }
    assert!(after_my.len() < 40, "{} items", after_my.len());
    let after_obj = completion_labels(&lsp.completion(&uri, 7, 3));
    assert!(after_obj.iter().any(|l| l == "area"), "{after_obj:?}");
    assert!(!after_obj.iter().any(|l| l == "Internal"), "{after_obj:?}");
}

#[test]
fn mixin_class_name_definition_2601() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "oo::class create M {\n    method mm {} { return 1 }\n}\noo::class create C {\n    mixin M\n    method go {} { my mm }\n}\n";
    lsp.open_ready(&uri, src);
    let defs = locations(&lsp.definition(&uri, 4, 10));
    assert_eq!(defs.len(), 1, "{defs:?}");
    assert_eq!(defs[0].range["start"]["line"], 0);
    assert_eq!(defs[0].range["start"]["character"], 17);
}
