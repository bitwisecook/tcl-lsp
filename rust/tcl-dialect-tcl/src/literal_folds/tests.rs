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

use super::{fold_lrange, fold_split};
use tcl_cmd_core::literal_value::{
    fold_concat, fold_dict_create, fold_dict_keys, fold_dict_values, fold_join, fold_lindex,
    fold_llength, fold_lrepeat, fold_lreverse, fold_lsort, parse_index,
};
use tcl_registry::literal_folds::fold_list;

#[test]
fn folded_lists_quote_a_leading_hash_only_in_position_zero() {
    assert_eq!(fold_list(&["a", "#"]).as_deref(), Some("a #"));
    assert_eq!(fold_list(&["#", "a"]).as_deref(), Some("{#} a"));
    assert_eq!(fold_lreverse(&["# a"]).as_deref(), Some("a #"));
    assert_eq!(fold_lsort(&["a #"]), None);
    assert_eq!(fold_lsort(&["-decreasing", "a #"]).as_deref(), Some("a #"));
    assert_eq!(fold_lrepeat(&["2", "#"]).as_deref(), Some("{#} #"));
    // A version-neutral fold cannot choose between native C84's bare
    // leading hash and the protected C85+/Jim list-object bytes.
    assert_eq!(fold_lrange(&["x # y", "1", "2"]), None);
    assert_eq!(fold_split(&["a-#", "-"]).as_deref(), Some("a #"));
    assert_eq!(fold_concat(&["a", "#"]), "a #");
    assert_eq!(fold_dict_keys(&["a 1 # 2"]).as_deref(), Some("a #"));
    assert_eq!(fold_dict_values(&["a # b 1"]).as_deref(), Some("{#} 1"));
    assert_eq!(
        fold_dict_create(&["a", "1", "#", "2"]).as_deref(),
        Some("a 1 # 2")
    );
}
#[test]
fn list_folds_match_tcl() {
    assert_eq!(fold_concat(&["a", " b ", "c"]), "a b c");
    assert_eq!(fold_concat(&["{a b}", "c"]), "{a b} c");
    assert_eq!(fold_concat(&["a", "b\\ "]), "a b\\ ");
    assert_eq!(fold_list(&["a", "b c"]).as_deref(), Some("a {b c}"));
    assert_eq!(fold_llength(&["a b c"]).as_deref(), Some("3"));
    assert_eq!(fold_llength(&["{a b} c"]).as_deref(), Some("2"));
    assert_eq!(fold_lreverse(&["a b c"]).as_deref(), Some("c b a"));
    assert_eq!(fold_lreverse(&["{a b} c"]).as_deref(), Some("c {a b}"));
    assert_eq!(fold_join(&["a b c", "-"]).as_deref(), Some("a-b-c"));
    assert_eq!(fold_join(&["{a b} c"]).as_deref(), Some("a b c"));
    assert_eq!(fold_split(&["a,b,c", ","]).as_deref(), Some("a b c"));
    assert_eq!(fold_split(&["a b,c", ","]).as_deref(), Some("{a b} c"));
    // the default split set includes `\r`. `split "a\r\nb"`
    // → tclsh `a {} b` (empty element between \r and \n).
    assert_eq!(fold_split(&["a\r\nb"]).as_deref(), Some("a {} b"));
    assert_eq!(fold_split(&["a b\tc"]).as_deref(), Some("a b c"));
    assert_eq!(fold_lrepeat(&["3", "x"]).as_deref(), Some("x x x"));
    assert_eq!(fold_lrepeat(&["2", "a", "b"]).as_deref(), Some("a b a b"));
    assert_eq!(fold_lindex(&["a b c", "1"]).as_deref(), Some("b"));
    assert_eq!(fold_lindex(&["{a b} c", "0"]).as_deref(), Some("a b"));
    assert_eq!(fold_lindex(&["a b c", "9"]).as_deref(), Some(""));
    assert_eq!(fold_lrange(&["a b c d", "1", "2"]).as_deref(), Some("b c"));
    assert_eq!(
        fold_lrange(&["{a b} c d", "0", "1"]).as_deref(),
        Some("{a b} c")
    );
    // Malformed list arg → no fold.
    assert_eq!(fold_llength(&["{a b"]), None);
}
#[test]
fn range_folding_uses_actual_native_serialization_and_portable_agreement() {
    crate::install_test_surface();
    let args = ["x #value end", "1", "1"];
    assert_eq!(fold_lrange(&args), None);
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let supplied = tcl_registry::model::ingress::static_context_for(profile);
        let registry = supplied.commands();
        let dialect = tcl_native_model::InvocationDialect::of_profile(registry.profile().unwrap());
        let resolved = registry
            .resolve_call("lrange", &args, dialect.authoring_query())
            .unwrap();
        assert_eq!(
            resolved.spec.run_const_fold(&args, dialect.tcl_version),
            None
        );
        assert_eq!(
            resolved.spec.run_const_fold_in(&args, dialect).as_deref(),
            Some(if profile == "tcl8.4" {
                "#value"
            } else {
                "{#value}"
            }),
            "{profile}"
        );
    }
    assert_eq!(fold_lrange(&["x a b", "1", "2"]).as_deref(), Some("a b"));
    assert_eq!(fold_lrange(&["x a b", "9", "end"]).as_deref(), Some(""));
    assert_eq!(fold_lrange(&["x a b", "invalid", "end"]), None);
}
#[test]
fn index_folds_match_tclsh_oracle() {
    // The unversioned callback preserves only the native grammar
    // intersection. C8.4 rejects these arithmetic forms, so it must decline
    // even though a selected modern grammar can resolve both to index 2.
    assert_eq!(fold_lindex(&["a b c d e", "1+1"]), None);
    assert_eq!(fold_lindex(&["a b c d e", "3-1"]), None);
    let selected = tcl_dialect::IndexSyntax::for_version(tcl_dialect::TclVersion::V8_6);
    for index in ["1+1", "3-1"] {
        assert_eq!(
            tcl_cmd_core::index::resolve_opt_in(index, 5, selected),
            Some(2)
        );
    }
    assert_eq!(fold_lindex(&["a b c d e", "0x2"]).as_deref(), Some("c"));
    assert_eq!(fold_lindex(&["a b c d e", "end-1"]).as_deref(), Some("d"));
    // C end+1 and Jim's encoded positive-end sentinel both return empty.
    // Raw index equality remains unknown; container result equality holds.
    assert_eq!(parse_index("end--1", 5), None);
    assert_eq!(fold_lindex(&["a b c d e", "end--1"]).as_deref(), Some(""));
    assert_eq!(
        fold_lrange(&["a b c d e", "0", "end--1"]).as_deref(),
        Some("a b c d e")
    );
    assert_eq!(
        fold_lrange(&["a b c d e", "end--1", "end"]).as_deref(),
        Some("")
    );
    assert_eq!(
        fold_lrange(&["a b c d e", "2", "end--1"]).as_deref(),
        Some("c d e")
    );
    assert_eq!(fold_lrange(&["a b c d e", "1+1", "end"]), None);
    assert_eq!(
        fold_lrange(&["a b c d e", "2", "end"]).as_deref(),
        Some("c d e")
    );
    // Still declines genuinely bad specs.
    assert_eq!(fold_lindex(&["a b c d e", "1.0"]), None);
    assert_eq!(fold_lindex(&["a b c d e", "foo"]), None);
}
/// Fold only unanimous container outcomes, including clamped ranges whose
/// raw native indices differ. A genuinely differing result still declines.
#[test]
fn lindex_folds_only_unanimous_indices() {
    assert_eq!(
        fold_lindex(&["a b c d e f g h i j k l", "1"]).as_deref(),
        Some("b")
    );
    assert_eq!(fold_lindex(&["a b c d e f g h i j k l", "010"]), None);
    assert_eq!(fold_lrange(&["a b c d", "1", "2"]).as_deref(), Some("b c"));
    assert_eq!(
        fold_lrange(&["a b c d", "1", "010"]).as_deref(),
        Some("b c d")
    );
    assert_eq!(fold_lrange(&["a b c d e f g h i j k l", "1", "010"]), None);
    assert_eq!(
        fold_lindex(&["a b c d e f g h i j k l", "4294967295"]),
        None
    );
    assert_eq!(fold_lrange(&["a b c d", "0", "4294967296"]), None);
    assert_eq!(fold_lrange(&["a b c d", "0", "end-2147483649"]), None);
}
