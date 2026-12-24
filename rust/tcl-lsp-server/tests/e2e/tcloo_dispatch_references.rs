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

//! Find All References for `next` / `nextto` dispatch, end to end. Runtime
//! behaviour of every snippet is pinned against tclsh 8.6.18 and 9.0.4.

use crate::common::{Lsp, unique_uri};
use crate::tcloo_class_references::sites;

type Sites = std::collections::BTreeSet<(String, i64, i64)>;

fn at(uri: &str, points: &[(i64, i64)]) -> Sites {
    points
        .iter()
        .map(|&(l, c)| (uri.to_owned(), l, c))
        .collect()
}

const SHAPE_SRC: &str = "oo::class create Shape {\n    method area {} { return 0 }\n}\n";

#[test]
fn cross_file_nextto_is_a_reference_to_the_named_class_method_2596() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let b = unique_uri("tcl");
    lsp.open_ready(&a, SHAPE_SRC);
    lsp.open_ready(
        &b,
        "oo::class create Sq {\n    superclass Shape\n    method area {} { nextto Shape }\n}\n",
    );
    assert_eq!(sites(&lsp.references(&a, 1, 12, false)), at(&b, &[(2, 21)]));
}
