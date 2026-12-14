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

use std::io::{self, Write};

use serde_json::{Map, Value};
use tcl_bigip::value::ObjectPath;
use tcl_bigip_rest::{
    lifecycle::{Kind, ObjectId},
    managed::{ReadDriver, TmshDriver},
};

use crate::cli::{ProfileConnection, TmshCarrier, TmshKind};

use super::remote::{
    auth::{ResolveOptions, resolve_credentials},
    rest, ssh,
};

pub(crate) fn run(
    kind: TmshKind,
    path: &str,
    via: TmshCarrier,
    fields: &[String],
    ssh_port: Option<u16>,
    connection: &ProfileConnection,
) -> anyhow::Result<u8> {
    let object = ObjectPath::parse_qualified(path).map_err(|error| anyhow::anyhow!("{error}"))?;
    let credentials = resolve_credentials(&ResolveOptions {
        host: connection.host.as_deref(),
        user: connection.user.as_deref(),
        password: None,
        port: connection.port,
        ssh_port,
        interactive: !connection.no_prompt,
    })
    .map_err(anyhow::Error::msg)?;
    let id = ObjectId {
        authority: credentials.host.clone(),
        partition: object.partition().short_name().into(),
        kind: match kind {
            TmshKind::Rule => Kind::Rule,
            TmshKind::Virtual => Kind::Virtual,
            TmshKind::Pool => Kind::Pool,
        },
        name: object.to_string(),
    };
    let projection = Value::Object(
        fields
            .iter()
            .map(|field| (field.clone(), Value::Null))
            .collect::<Map<_, _>>(),
    );
    let observation = match via {
        TmshCarrier::Ssh => TmshDriver::new(
            credentials.host.clone(),
            ssh::connection(&credentials),
        )
        .observe(&credentials.host, &id, &projection)?,
        TmshCarrier::Rest => TmshDriver::new(
            credentials.host.clone(),
            rest::appliance(&credentials, connection.insecure, 30.0)?,
        )
        .observe(&credentials.host, &id, &projection)?,
    };
    let mut stdout = io::stdout().lock();
    serde_json::to_writer_pretty(&mut stdout, &observation)?;
    writeln!(stdout)?;
    Ok(0)
}
