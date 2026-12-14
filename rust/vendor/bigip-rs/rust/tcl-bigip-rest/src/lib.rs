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

//! Native iControl REST transport, protocol adapter and checked appliance operations.

#[cfg(not(target_family = "wasm"))]
pub mod api;
#[cfg(not(target_family = "wasm"))]
pub mod appliance;
pub mod application;
pub mod archive;
pub mod bindings;
pub mod estate;
pub mod lifecycle;
pub mod managed;
#[cfg(not(target_family = "wasm"))]
pub mod objects;
pub mod profile;
#[cfg(not(target_family = "wasm"))]
pub mod routes;
#[cfg(all(not(target_family = "wasm"), feature = "ssh"))]
pub mod ssh;
#[cfg(not(target_family = "wasm"))]
pub mod transport;

#[cfg(not(target_family = "wasm"))]
mod response;

#[cfg(not(target_family = "wasm"))]
pub use ureq::http;
