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

use std::time::Duration;

use bigip_control::api::{Api, Error};
use bigip_control::managed::NativeAppliance;
use bigip_control::transport::{Authentication, Client, Options};

use super::auth::Credentials;

pub(in crate::commands) fn appliance(
    credentials: &Credentials,
    insecure: bool,
    timeout: f64,
) -> Result<NativeAppliance, Error> {
    let host = &credentials.host;
    let port = credentials.port;
    let authority = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let timeout = if timeout > 0.0 {
        Some(Duration::try_from_secs_f64(timeout).map_err(|error| Error::Response(error.into()))?)
    } else {
        None
    };
    let defaults = Options::default();
    let client = Client::new(
        &authority,
        Authentication::Basic {
            user: &credentials.user,
            password: &credentials.password,
        },
        &Options {
            verify_tls: !insecure,
            timeout,
            connect_timeout: timeout.map_or(defaults.connect_timeout, |value| {
                value.min(defaults.connect_timeout)
            }),
            response_limit: 256 * 1024 * 1024,
            ..defaults
        },
    )?;
    Ok(NativeAppliance::new(Api::new(client)))
}
