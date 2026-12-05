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
//! The native plan: what a backend reads to compile a function natively.
//!
//! - [`native_lowering`] projects executable IR into the native lowered IR
//!   and its representation and cell-storage lattices.
//! - [`common_aot_plan`] and `native_integer_proof` are the target-neutral
//!   proof plans for direct calls, materialisable slots and integer adds.
//! - [`representation_plan`], [`backend_registry`] and [`mixed_region_plan`]
//!   choose a backend plan per operation and per region.
//! - [`codegen_helpers`] are the folding helpers the emitters share, and
//!   `compile_84` the scripts Tcl 8.4's compiler refuses.
//! - [`api`] names the entries the code generators read from modules that
//!   are otherwise internal.

#![recursion_limit = "256"]
#![deny(missing_docs)]

pub mod api;
pub mod backend_registry;
pub mod codegen_helpers;
pub mod common_aot_plan;
mod compile_84;
pub mod mixed_region_plan;
mod native_integer_proof;
pub mod native_lowering;
pub mod original_slots;
pub mod representation_plan;
