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

#[allow(unused_imports)]
use std::collections::{HashMap, HashSet};
#[allow(unused_imports)]
use tcl_codegen::codegen::{CodegenCtx, Op, Operand};
#[allow(unused_imports)]
use tcl_compiler::expr_ast::ExprNode;
#[allow(unused_imports)]
use tcl_lexer::{LexerConfig, Span};
#[allow(unused_imports)]
use tcl_registry::CommandRegistry;

#[test]
fn only_a_wide_release_widens() {
    crate::install_surfaces();
    // A constant `incr` of a local is `incrScalar1Imm` up to 9.0 and the
    // wide `incrScalar4Imm` in 9.1.
    for (release, op) in [
        ("tcl9.0", Op::INCR_SCALAR1_IMM),
        ("tcl9.1", Op::INCR_SCALAR4_IMM),
    ] {
        let body = crate::compiled::proc_body(release, "", "set x 0; incr x");
        assert!(
            crate::compiled::ops(&body).contains(&op),
            "{release}: {:?}",
            crate::compiled::ops(&body)
        );
    }
}
