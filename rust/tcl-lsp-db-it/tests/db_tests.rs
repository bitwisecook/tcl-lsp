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

#[path = "common/registry.rs"]
mod common;

use std::sync::Arc;

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_diagnostics::analyser::{Analyser, AnalysisResult, NonAsciiMode};
use tcl_diagnostics::compiler_checks::{DiagCode, Diagnostic as CompilerCheck};
use tcl_ide_tokens::SemanticTokens;
use tcl_ide_tokens::semantic_tokens::VarNameArgRoles;
use tcl_lsp_db::*;

#[path = "db_tests/compiler_snapshot.rs"]
mod compiler_snapshot;
#[path = "db_tests/original_project_callback_projection.rs"]
mod original_project_callback_projection;
#[path = "db_tests/original_tracked_metadata.rs"]
mod original_tracked_metadata;
#[path = "db_tests/original_uncached_metadata.rs"]
mod original_uncached_metadata;
#[path = "db_tests/project_call_inputs.rs"]
mod project_call_inputs;
#[path = "db_tests/project_source_inputs.rs"]
mod project_source_inputs;
#[path = "db_tests/project_token_inputs.rs"]
mod project_token_inputs;
#[path = "db_tests/function_lattices.rs"]
mod public_function_lattices;
#[path = "db_tests/tests.rs"]
mod tests;
#[path = "db_tests/value_transfer_parity.rs"]
mod value_transfer_parity;
