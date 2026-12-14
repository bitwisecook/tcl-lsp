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

use tcl_bigip_rest::{managed::collect_ssh_configuration, ssh::SshConnection};

use super::auth::{Credentials, xdg_config_dir};

pub(in crate::commands) fn connection(credentials: &Credentials) -> SshConnection<'_> {
    SshConnection {
        host: &credentials.host,
        port: credentials.ssh_port,
        user: &credentials.user,
        password: &credentials.password,
        known_hosts: xdg_config_dir().join("known_hosts"),
    }
}

pub fn fetch(
    credentials: &Credentials,
    fmt: &str,
    timeout: f64,
    name: &str,
) -> Result<(String, Option<Vec<u8>>), String> {
    collect_ssh_configuration(&connection(credentials), fmt, timeout, name)
}
