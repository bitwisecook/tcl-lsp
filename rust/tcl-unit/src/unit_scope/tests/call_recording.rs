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

//! What the scan records for a call, opaque callers included, and how the evidence merges, slices and converges.

use super::*;

#[test]
fn finite_dispatch_evidence_converges_beyond_six_dependencies() {
    let evidence = run_to_fixpoint(|previous| {
        let mut next = CallSiteEvidence {
            consulted_value_sets: true,
            ..Default::default()
        };
        next.record_call("::entry".to_owned(), &["literal".to_owned()]);
        for index in 0..9 {
            let predecessor = if index == 0 {
                "::entry".to_owned()
            } else {
                format!("::dispatch{}", index - 1)
            };
            if let Some(value) = previous
                .get(&predecessor)
                .and_then(|callee| callee.uniform_literal_at(0))
            {
                next.record_call(format!("::dispatch{index}"), &[value.to_owned()]);
            }
        }
        next
    });
    assert_eq!(
        evidence.get("::dispatch8").unwrap().uniform_literal_at(0),
        Some("literal")
    );
}
