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

//! The Tcl core's value-transfer specialisations: what each command's spec
//! declares on the value axis (`docs/design/compiler/value-transfers.md`).
//! The trait, its vocabulary and the implementations several surfaces share
//! are the registry core's ([`tcl_registry::value_transfer`]); the driver
//! that runs them is `tcl-analysis`'s.

pub mod body;
pub mod builtins;
pub mod cell_write;
pub mod completion;
pub mod destructure;
pub mod iteration;
pub mod keyed_update;
pub mod list_update;
pub mod regex;
pub mod scope_alias;
pub mod selection;
pub mod template;
pub mod unbind;
