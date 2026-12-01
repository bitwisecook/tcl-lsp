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

//! Folds over the retained substitution inventory: availability, namespace paths, missing receipts, object callbacks and procedure arguments.

use super::*;

#[test]
fn retained_substitution_formal_seeds_share_defaults_and_jim_rest_names() {
    use tcl_dialect::ParameterGrammar::{Jim, Tcl};
    let policy = crate::tcl_expr_eval::FoldPolicy::default();
    let parameters =
        tcl_syntax::formal_params::parse_formal_parameters_in("{value DEFAULT} args", Tcl).unwrap();
    let seed = seed_params_from_args(&parameters, &[], Tcl, policy).unwrap();
    assert_eq!(
        seed.get(&("value".into(), 0)),
        Some(&LatticeValue::Const(ConstValue::String("DEFAULT".into())))
    );
    assert_eq!(
        seed.get(&("args".into(), 0)),
        Some(&LatticeValue::Const(ConstValue::String("".into())))
    );
    let parameters =
        tcl_syntax::formal_params::parse_formal_parameters_in("{args remaining} tail", Jim)
            .unwrap();
    let seed = seed_params_from_args(
        &parameters,
        &[ConstValue::int(1), ConstValue::int(2), ConstValue::int(3)],
        Jim,
        policy,
    )
    .unwrap();
    assert_eq!(
        seed.get(&("remaining".into(), 0)),
        Some(&LatticeValue::Const(ConstValue::String("1 2".into())))
    );
    assert_eq!(
        seed.get(&("tail".into(), 0)),
        Some(&LatticeValue::Const(ConstValue::int(3)))
    );
    let parameters =
        tcl_syntax::formal_params::parse_formal_parameters_in("&reference", Jim).unwrap();
    assert!(
        seed_params_from_args(&parameters, &[ConstValue::String("x".into())], Jim, policy)
            .is_none()
    );
}
