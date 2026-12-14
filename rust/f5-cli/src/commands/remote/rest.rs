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

//! CLI connection options for the shared iControl REST client.

use tcl_bigip_rest::api::Error;
use tcl_bigip_rest::managed::{BasicConnection, NativeAppliance};

use super::auth::Credentials;

pub(in crate::commands) fn appliance(
    credentials: &Credentials,
    insecure: bool,
    timeout: f64,
) -> Result<NativeAppliance, Error> {
    NativeAppliance::basic(&BasicConnection {
        host: &credentials.host,
        port: credentials.port,
        username: &credentials.user,
        password: &credentials.password,
        verify_tls: !insecure,
        timeout_seconds: timeout,
    })
}
