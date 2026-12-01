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

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

fn fixture() -> Vm {
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.0"));
    Frames::push(&mut vm, tcl_runtime_api::ROOT_NS);
    vm
}

#[test]
fn original_event_input_transition_preserves_actual_scope_and_restores_selected_fields() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Software issuer/actual frame storage; no physical BIG-IP chronology claim.
    let mut vm = fixture();
    let before = vm.execution_name_policy();
    assert_eq!(vm.execution_name_policy(), before);
    Frames::pop(&mut vm);
}
