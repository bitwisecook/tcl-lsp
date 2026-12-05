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

//! The lowering entries native compilation reads: the codegen CFG build, the
//! native byte-command plan, and the source-script helpers codegen and the
//! native plan share.

pub use crate::cfg_builder::build_cfg_codegen_with_registry_and_context;
pub use crate::cfg_builder::cfg_lower::loops::matches_foreach_header;
pub use crate::cfg_builder::prepared_context::prepare_cfg_context_bundle;
pub use crate::const_subst::folded_literal_reads_apart;
pub use crate::lowering::command_at_time_script_image;
pub use crate::lowering::command_at_time_script_with_config;
pub use crate::native_byte_compilation::NativeByteCommandPlan;
pub use crate::native_byte_compilation::NativeByteCommandUnavailable;
pub use crate::native_byte_compilation::NativeByteNamedInvocation;
pub use crate::native_byte_compilation::NativeByteRegisteredCommand;
pub use crate::native_byte_compilation::native_byte_command_plan;
pub use crate::ssa::is_effect_marker;
