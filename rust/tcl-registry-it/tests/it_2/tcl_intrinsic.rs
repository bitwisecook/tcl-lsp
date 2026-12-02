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

use tcl_registry::IntrinsicId;

#[test]
fn command_spec_collects_intrinsics_from_its_subcommands() {
    super::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let string = registry.get("string").expect("string spec");
    let ids = string.intrinsic_ids();
    for expected in [
        IntrinsicId::StringCompare,
        IntrinsicId::StringEqual,
        IntrinsicId::StringIndex,
        IntrinsicId::StringIs,
        IntrinsicId::StringLength,
        IntrinsicId::StringRange,
        IntrinsicId::StringReplace,
    ] {
        assert!(ids.contains(&expected), "missing {expected:?}");
    }
}
