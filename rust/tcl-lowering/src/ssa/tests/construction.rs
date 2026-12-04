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

//! `build_ssa` end to end: linear code, diamonds, loops, setter reads, the complexity guard and destruction predecessors.

use super::*;

#[test]
fn destruction_predecessor_keeps_substituted_operand_use_in_def_use() {
    for substituted in [false, true] {
        let cfg = Function::new("::top", "entry");
        let mut ssa = SsaFunction::trivial("::top", cfg.entry, cfg.block_names().to_vec());
        let symbol = ssa.intern_var("x");
        let mut statement = SsaStatement {
            statement: Statement::Call {
                span: Span::new(0, 8),
                command: "unset".into(),
                canonical_command: Some("::unset".into()),
                args: vec![if substituted { "$x" } else { "x" }.into()],
                defs: Vec::new(),
                reads: Vec::new(),
                reads_own_defs: false,
                safe_on_uninit: false,
                tokens: None,
                foreach_groups: None,
            },
            uses: if substituted {
                HashMap::from([(symbol, 1)])
            } else {
                HashMap::new()
            },
            defs: HashMap::from([(symbol, 2)]),
            may_defs: HashSet::from([symbol]),
            destruction_defs: HashSet::from([symbol]),
            quoted_uses: HashSet::new(),
            name_only_uses: HashSet::new(),
        };
        record_destruction_predecessor(
            symbol,
            1,
            &mut statement.uses,
            &mut statement.name_only_uses,
        );
        ssa.blocks.insert(
            cfg.entry,
            SsaBlock {
                name: "entry".into(),
                phis: Vec::new(),
                statements: vec![statement],
                entry_versions: HashMap::new(),
                exit_versions: HashMap::new(),
            },
        );
        let chains =
            crate::def_use::build_def_use_chains(&ssa, None, tcl_lexer::LexerConfig::default());
        let uses = chains.uses_of(ssa.var_symbol("x").unwrap(), 1);
        assert_eq!(uses.len(), 1);
        assert_eq!(
            uses[0].class,
            if substituted {
                UseClass::Substituted
            } else {
                UseClass::Name
            }
        );
        assert_eq!(
            uses[0].kind,
            if substituted {
                crate::def_use::UseKind::Operand
            } else {
                crate::def_use::UseKind::VariableName
            }
        );
    }
}
