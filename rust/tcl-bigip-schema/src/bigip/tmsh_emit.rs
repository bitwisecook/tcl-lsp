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

//! Historical TMSH configuration emission kinds.

/// A named TMSH emission selector with a bare LTM command target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TmshEmitKind {
    /// A node.
    Node,
    /// A monitor.
    Monitor,
    /// An internal or external data group.
    DataGroup,
    /// A profile.
    Profile,
    /// A SNAT pool.
    SnatPool,
    /// A persistence profile.
    Persistence,
    /// A pool.
    Pool,
    /// An iRule.
    Rule,
    /// A virtual server.
    Virtual,
}

impl TmshEmitKind {
    /// The public include token, also used as the bare delta object type.
    #[must_use]
    pub const fn selector(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::Monitor => "monitor",
            Self::DataGroup => "data-group",
            Self::Profile => "profile",
            Self::SnatPool => "snatpool",
            Self::Persistence => "persistence",
            Self::Pool => "pool",
            Self::Rule => "rule",
            Self::Virtual => "virtual",
        }
    }

    /// The historical block index and delete key. Subtype-specific create and
    /// modify commands use the concrete object header selected by their renderer.
    #[must_use]
    pub const fn delta_target(self) -> (&'static str, &'static str) {
        ("ltm", self.selector())
    }
}
