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

//! Host reporting of diagnostic overlay misses.

use super::overlay_miss_message;

/// A workspace whose packs are not installed is one line on the log: the
/// overlay and the dialect it was asked for, and what waits for it.
#[test]
fn an_overlay_miss_is_reported_with_its_key_and_what_waits() {
    let message = overlay_miss_message(&tcl_registry::model::OverlayMiss {
        environment: "tcl9.0".to_owned(),
        overlay: 0xC0FF_EE01,
    });
    assert!(message.contains("0xc0ffee01"), "{message}");
    assert!(message.contains("`tcl9.0`"), "{message}");
    assert!(
        message.contains("compiler checks and optimisations wait"),
        "{message}"
    );
    assert!(
        message.contains("highlighting read the plain registry"),
        "{message}"
    );
}
