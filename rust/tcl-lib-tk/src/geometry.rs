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

use tcl_registry::tk_geometry::{TkGeometryContainerPolicy, TkGeometryManagerSpec};

/// `pack`: direct/configure place widgets; `forget` releases them.
pub const PACK_GEOMETRY: TkGeometryManagerSpec = TkGeometryManagerSpec {
    container_policy: TkGeometryContainerPolicy::Exclusive,
    container_option: Some("-in"),
    direct_form: true,
    placement_subcommand: Some("configure"),
    release_subcommands: &["forget"],
};

/// `grid`: direct/configure place widgets; `forget` and `remove` release them.
pub const GRID_GEOMETRY: TkGeometryManagerSpec = TkGeometryManagerSpec {
    container_policy: TkGeometryContainerPolicy::Exclusive,
    container_option: Some("-in"),
    direct_form: true,
    placement_subcommand: Some("configure"),
    release_subcommands: &["forget", "remove"],
};

/// `place`: direct/configure place widgets; `forget` releases them.
pub const PLACE_GEOMETRY: TkGeometryManagerSpec = TkGeometryManagerSpec {
    container_policy: TkGeometryContainerPolicy::Independent,
    container_option: Some("-in"),
    direct_form: true,
    placement_subcommand: Some("configure"),
    release_subcommands: &["forget"],
};
