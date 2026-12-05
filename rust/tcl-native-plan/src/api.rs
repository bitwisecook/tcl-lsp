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

//! The native-plan entries the code generators read: direct-call argument
//! values, direct expression bodies, variable-name places, the native integer
//! add proof and the 8.4 compile-failure image.

pub use crate::common_aot_plan::direct_calls::direct_call_argument_value;
pub use crate::common_aot_plan::direct_calls::original_direct_expression_body_operations;
pub use crate::compile_84::compile_failure;
pub use crate::native_lowering::cells::name_data_place;
pub use crate::native_integer_proof::{
    NativeAddComposition, NativeAddDecision, NativeAddEvidence, NativeAddExecution, NativeAddResult,
    NativeAddSite, NativeIntegerDeclineReason, NativeIntegerPolicy, NativeIntegerProof,
    NativeIntegerWidth, NativeOperandIdentity, NativeOverflowPolicy, NativeRangeSource,
    NativeValueEvidence, prove_native_integer_adds_for_body,
};
