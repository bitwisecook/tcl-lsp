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

use tcl_registry::f5::BigIpExecutionContext::{
    HostShellTcl, IAppImplementation, TmmIRule, TmshCliScript,
};
use tcl_registry::f5::CommandPresence::{CompilerRefused, InterpreterAbsent, Present};
use tcl_registry::f5::{BigIpBuild, RuntimeFact, RuntimeFactKind, evidence_for, measured_fact};

#[test]
fn command_surface_facts_do_not_cross_contexts() {
    crate::install_surfaces();
    let kind = RuntimeFactKind::CommandSurface("exec");
    let build = BigIpBuild::MEASURED_21_1_0_1;
    let presence = |context| match measured_fact(context, build, kind)
        .unwrap_or_else(|| panic!("{context}: no exec row"))
        .fact
    {
        RuntimeFact::CommandSurface { presence, .. } => presence,
        other => panic!("{other:?}"),
    };
    assert_eq!(presence(TmmIRule), InterpreterAbsent);
    assert_eq!(presence(TmshCliScript), Present);
    assert_eq!(presence(IAppImplementation), Present);
    assert_eq!(measured_fact(HostShellTcl, build, kind), None);

    // The §4b split is complete for TMM: 16 + 15 command rows.
    let absent = evidence_for(TmmIRule)
        .filter(|row| {
            matches!(
                row.fact,
                RuntimeFact::CommandSurface {
                    presence: InterpreterAbsent,
                    ..
                }
            )
        })
        .count();
    let refused = evidence_for(TmmIRule)
        .filter(|row| {
            matches!(
                row.fact,
                RuntimeFact::CommandSurface {
                    presence: CompilerRefused,
                    ..
                }
            )
        })
        .count();
    assert_eq!((absent, refused), (16, 15));
}
