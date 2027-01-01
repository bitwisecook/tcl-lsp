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

//! What a runtime asks on its first call of a command with subcommands stays
//! far cheaper than assembling one release's context. In a program of its own,
//! because both sides are only slow once per process.

use std::time::Instant;

use tcl_dialect::{DialectProfile, TclVersion};
use tcl_registry::model::runtime_context::ReleaseSubcommandCache;
use tcl_registry::model::static_context_for;
use tcl_registry::shipped_ensembles::shipped_ensemble_map;

#[test]
fn the_first_subcommand_lookup_assembles_no_context() {
    const WORDS: &[&str] = &["length", "bytelength", "insert"];
    // Both sides need the shipped specs.
    let _ = tcl_registry::default_registry();

    let start = Instant::now();
    for name in ["string", "dict", "info", "info class"] {
        assert!(shipped_ensemble_map(name, TclVersion::V9_0).is_some());
    }
    let profile = DialectProfile::find("tcl9.0").expect("a catalogue profile");
    let cache = ReleaseSubcommandCache::new();
    assert_eq!(
        cache.available(profile, TclVersion::V9_0, "string", WORDS),
        ["length", "insert"]
    );
    let lookups = start.elapsed();

    let start = Instant::now();
    let _ = static_context_for("tcl9.0");
    let context = start.elapsed();
    assert!(
        lookups * 2 < context,
        "lookups {lookups:?}, one context {context:?}"
    );
}
