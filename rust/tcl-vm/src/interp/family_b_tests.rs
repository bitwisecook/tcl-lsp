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

use super::*;
use tcl_registry::special_vars::BootstrapDialect;

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn construction_without_a_native_engine_refuses() {
    let source = tcl_dialect::DialectProfile::irules();
    assert!(
        tcl_native_model::InvocationDialect::of_profile(source)
            .native_bootstrap_protocol()
            .is_none()
    );
    assert!(
        Vm::with_native_core(
            Box::new(std::io::sink()),
            std::rc::Rc::new(crate::host_native::NativeHost::new()),
            source,
            tcl_registry::special_vars::NativeBootstrapInputs::default(),
        )
        .is_none()
    );
}

mod native_entry_identity;
