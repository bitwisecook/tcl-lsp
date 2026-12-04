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

use rustc_lexer::TokenKind;

use super::Gate;

pub(super) const GRAMMARS: &[&str] = &[
    "completion-codes",
    "docstrings",
    "elements",
    "encodings",
    "expressions",
    "globs",
    "indices",
    "interp-create",
    "interp-paths",
    "levels",
    "lists",
    "numbers",
    "options",
    "paths",
    "pipelines",
    "positions",
    "regex",
    "script-files",
    "scripts",
    "subcommands",
    "tclindex",
    "tcllibpath",
    "tsv",
    "value-grammars",
    "variables",
    "versions",
    "waivers",
    "words",
];

const ANALYSIS: &[&str] = &[
    "tcl-cli-support",
    "tcl-codegen",
    "tcl-compiler",
    "tcl-ir",
    "tcl-binding",
