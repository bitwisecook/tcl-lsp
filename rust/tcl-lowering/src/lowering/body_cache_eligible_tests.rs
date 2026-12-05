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

use super::body_cache_eligible;

#[test]
fn plain_bodies_are_eligible() {
    assert!(body_cache_eligible("set x 1"));
    assert!(body_cache_eligible("puts \"hi $name\"\nreturn $x"));
    assert!(body_cache_eligible("if {$x} { foo } else { bar }"));
    assert!(body_cache_eligible(""));
}

#[test]
fn cross_item_constructs_disqualify() {
    for body in [
        "namespace eval x { }",
        "namespace import ::ns::*",
        "interp alias {} x {} y",
        "rename set myset",
        "apply {{} { }}",
        "when HTTP_REQUEST { }",
        "oo::class create C { }",
        "itcl::class C { }",
        "proc inner {} { }",
    ] {
        assert!(!body_cache_eligible(body), "should disqualify: {body}");
    }
}

#[test]
fn tab_separated_command_still_disqualifies() {
    assert!(!body_cache_eligible("interp\talias {} x {} y"));
    assert!(!body_cache_eligible("namespace\timport ::ns::*"));
}

#[test]
fn substring_only_use_is_safe() {
    assert!(body_cache_eligible("set myproclist {a b c}"));
    assert!(body_cache_eligible("set renamed 1"));
}

#[test]
fn source_may_alias_commands_flags_interp() {
    use super::source_may_alias_commands;
    // `interp alias` establishes an alias a cached body cannot see.
    assert!(source_may_alias_commands(
        "interp alias {} = {} expr\nproc f {} { = 1 }\n"
    ));
    assert!(source_may_alias_commands("interp\talias {} = {} expr"));
    // No `interp` -> safe to cache.
    assert!(!source_may_alias_commands(
        "proc f {x} { set y $x }\nproc g {} { return 1 }\n"
    ));
    // `interp` as a substring of a bareword does not trip it.
    assert!(!source_may_alias_commands("set interpreter 1"));
}

#[test]
fn source_may_alias_commands_flags_rename() {
    use super::source_may_alias_commands;
    // A static `rename` establishes an alias a cached body cannot see —
    // same hazard as `interp alias`, see `detect_rename`.
    assert!(source_may_alias_commands(
        "rename puts myputs\nproc f {x} { myputs $x }\n"
    ));
    assert!(source_may_alias_commands("rename\tputs myputs"));
    // `rename` as a substring of a bareword does not trip it.
    assert!(!source_may_alias_commands("set renamed 1"));
}
