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

//! Lowering from source to the structured IR, the registry-driven lowering
//! hooks, CFG construction and the SSA family.
//!
//! - [`lowering`] turns source into a [`tcl_ir`] module ([`lowering::Lowerer`],
//!   [`lowering::lower_to_ir`]); [`lowering_hooks`] are the typed hooks a
//!   command spec names.
//! - [`cfg_builder`] flattens the structured IR into basic blocks and records
//!   the frame-effect summaries; [`cfg_layout`] orders them.
//! - [`ssa`] builds SSA over a CFG ([`ssa::SsaFunction`], [`ssa::build_ssa`]);
//!   [`memory_ssa`], [`state_ssa`], [`cell_state_ssa`] and [`effect_ssa`] are
//!   the state SSA family over it.
//! - [`def_use`], [`slot_allocation`], [`const_subst`], [`var_observability`],
//!   [`native_byte_compilation`], [`specialise_factories`],
//!   [`subst_nocommands`], [`loops`] and [`word_values`] are the helpers the
//!   group and the passes above it share.

#![recursion_limit = "256"]
#![deny(missing_docs)]

// Host diagnostics cannot observe the private transcript worker.
macro_rules! eprintln {
    ($($arg:tt)*) => {
        if ::tcl_runtime_api::diagnostic_output::host_diagnostics_enabled() {
            ::std::eprintln!($($arg)*);
        }
    };
}

pub mod cell_state_ssa;
pub mod cfg_builder;
pub mod cfg_layout;
pub mod const_subst;
pub mod def_use;
mod deferred_writes;
pub mod effect_ssa;
pub mod loops;
pub mod lowering;
pub mod lowering_hooks;
pub mod memory_ssa;
pub mod native;
pub mod native_byte_compilation;
pub mod slot_allocation;
pub mod specialise_factories;
pub mod ssa;
pub mod state_ssa;
pub mod subst_nocommands;
pub mod var_observability;
pub mod word_values;
