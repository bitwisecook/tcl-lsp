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

//! Alias creation covered by an original effect: publication, prefix owners and refusals.

use super::*;

#[test]
fn original_covered_alias_effect_keeps_rebinding_unknown_and_callback_opacity() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    for source in [
        "proc selected {prefix value} {}; interp alias {} forwarded {} selected PREFIX; interp alias {} forwarded {} selected PREFIX; forwarded FIXED",
        "proc selected {prefix value} {}; interp alias {} forwarded {} selected PREFIX; rename forwarded moved; moved FIXED",
        "proc selected {prefix value} {}; interp alias {} forwarded {} selected PREFIX; unknown; forwarded FIXED",
        "proc selected {prefix value} {}; interp alias {} forwarded {} selected PREFIX; after 0 forwarded; forwarded FIXED",
        "proc selected {prefix value} {}; interp alias {} forwarded FOREIGN selected PREFIX; forwarded FIXED",
    ] {
        let (_, unit) = native_argument_caller_unit(source);
        assert!(
            unit.caller_scope
                .call_sites
                .get("::selected")
                .unwrap()
                .opaque_caller,
            "{source}"
        );
    }
}
