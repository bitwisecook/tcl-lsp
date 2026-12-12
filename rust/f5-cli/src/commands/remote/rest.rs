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

use tcl_bigip_rest::api::{Api, Error};
use tcl_bigip_rest::transport::{Authentication, Client, Options};

use super::auth::Credentials;

pub(in crate::commands) fn api(
    credentials: &Credentials,
    insecure: bool,
    timeout: f64,
) -> Result<Api<Client>, Error> {
    let host = &credentials.host;
    let authority = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{}", credentials.port)
    } else {
        format!("{host}:{}", credentials.port)
    };
    let timeout = if timeout > 0.0 {
        Some(
            Duration::try_from_secs_f64(timeout)
                .map_err(|error| tcl_bigip_rest::transport::Error::Request(error.to_string()))?,
        )
    } else {
        None
    };
    Ok(Api::new(Client::new(
        &authority,
        Authentication::Basic {
            user: &credentials.user,
            password: &credentials.password,
        },
        &Options {
            verify_tls: !insecure,
            timeout,
            connect_timeout: timeout.map_or(Duration::from_secs(5), |value| {
                value.min(Duration::from_secs(5))
            }),
            response_limit: 256 * 1024 * 1024,
        },
    )?))
}
