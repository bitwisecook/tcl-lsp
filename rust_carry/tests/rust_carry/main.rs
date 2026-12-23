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

//! The `tcl` CLI regressions that `rust` gained after `work` left it, each
//! driven through the built binary and compared with the pinned `tclsh`es.

mod common;
mod expr_word_listing;
mod hostname_regex;
mod irules_parser_recovery;
mod irules_regexp_about;
mod miscompile_cli_opt;
mod program_four;
mod rebound_builtin_variables_cli_opt;
mod regex_correctness;
mod reports;
mod rewrite;
mod sarif;
mod script_reads_cli_opt;
mod target_source_reads_cli;
mod tcltest_corpus_cli;
mod top_level_identity_cli;
mod uri_accessors;
mod value_transfers_cli_diag;
mod value_transfers_cli_opt;
mod value_transfers_cli_witnesses;
