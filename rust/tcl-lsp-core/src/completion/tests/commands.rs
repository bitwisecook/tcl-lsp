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

//! Command-position candidates: procedures, built-ins, `call` targets, workspace procedures and the fuzzy fallback.

use super::*;

// usage-bucket sort-text

#[test]
fn usage_bucket_thresholds() {
    // Exhaustive bucket-table check across every threshold.
    assert_eq!(usage_bucket(0), 5);
    assert_eq!(usage_bucket(1), 4);
    assert_eq!(usage_bucket(2), 4);
    assert_eq!(usage_bucket(3), 3);
    assert_eq!(usage_bucket(7), 3);
    assert_eq!(usage_bucket(8), 2);
    assert_eq!(usage_bucket(19), 2);
    assert_eq!(usage_bucket(20), 1);
    assert_eq!(usage_bucket(49), 1);
    assert_eq!(usage_bucket(50), 0);
    assert_eq!(usage_bucket(1000), 0);
}

// built-in command completion
//
// Tests pin the contract that a non-`None` registry parameter
// extends proc-name completion with every command the
// registry knows about, filtered by the partial typed at the
// cursor.

// iRules `call PROC_NAME`
//
// When the cursor sits at word-index 1 of a command carrying
// `Traits::INVOKES_USER_PROC` (today only the iRules `call`
// command), the completion surface lists user-defined proc
// names and excludes built-in commands.

// workspace-index: cross-document proc completion

// Pinned prefix lists — the byte-identical contract for fragments
// that match something.

// Fuzzy fallback behaviour through the public entry point.
