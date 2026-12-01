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

mod class_members;
mod const_map;
mod dialect_grammar;
mod procedures;
mod structured_hooks;

/// Every C-Tcl dialect folds a brace-word line continuation; the Jim
/// answer is asserted in `jim_brace_continuation_binds_different_names`.
const FOLD_RULES: WordValueRules = WordValueRules::TCL;

/// `JimTcl`: the braced word keeps its bytes, and a malformed remainder is
/// split rather than raised.
const LITERAL_RULES: WordValueRules = WordValueRules::JIM;

use super::*;
