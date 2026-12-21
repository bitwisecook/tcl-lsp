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

use bigip_control::appliance::UcsName;
use bigip_control::managed::timeout_from_seconds;
use bigip_control::ssh::{self, Collect, SshConnection, SshError};

use super::auth::{Credentials, xdg_config_dir};

fn connection(credentials: &Credentials) -> SshConnection {
    SshConnection {
        host: credentials.host.clone(),
        port: credentials.ssh_port,
        username: credentials.user.clone(),
        password: credentials.password.clone(),
        known_hosts: xdg_config_dir().join("known_hosts"),
    }
}

pub fn fetch(
    credentials: &Credentials,
    fmt: &str,
    timeout: f64,
    name: &str,
) -> Result<(String, Option<Vec<u8>>), String> {
    let collect = match fmt {
        "scf" => Collect::Scf,
        "ucs" => Collect::Ucs,
        "both" => Collect::Both,
        _ => return Err(format!("unsupported fetch format: {fmt}")),
    };
    let timeout = if timeout > 0.0 {
        Some(timeout_from_seconds(timeout).map_err(|error| error.to_string())?)
    } else {
        None
    };
    let name = name.parse::<UcsName>().map_err(|error| error.to_string())?;
    let collected =
        ssh::fetch(&connection(credentials), collect, &name, timeout).map_err(|error| {
            let connection_error = matches!(error, SshError::Protocol(_) | SshError::Io(_));
            let error = anyhow::Error::new(error);
            if connection_error {
                format!(
                    "ssh connect to {}:{}: {error:#}",
                    credentials.host, credentials.ssh_port
                )
            } else {
                format!("{error:#}")
            }
        })?;
    Ok((collected.scf, collected.ucs))
}
