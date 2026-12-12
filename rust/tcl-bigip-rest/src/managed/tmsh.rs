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

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use tcl_bigip::{parser::driver::parse_single_bigip_conf, value::ObjectPath};

use crate::{
    api::{self, Api},
    appliance,
    archive::{model_kind, project},
    lifecycle::{Kind, ObjectId, Observation},
    transport::Transport,
};

use super::{ReadDriver, ReadError, projected};

const MAX_OUTPUT: usize = 8 * 1024 * 1024;

#[derive(Debug)]
pub struct TmshList<'a> {
    kind: Kind,
    collection: &'static str,
    path: &'a str,
}

impl<'a> TmshList<'a> {
    fn new(id: &'a ObjectId) -> Option<Self> {
        let path = ObjectPath::parse_qualified(&id.name).ok()?;
        if path.partition().short_name() != id.partition {
            return None;
        }
        let collection = match id.kind {
            Kind::Rule => "ltm rule",
            Kind::Virtual => "ltm virtual",
            Kind::Pool => "ltm pool",
            _ => return None,
        };
        Some(Self {
            kind: id.kind,
            collection,
            path: &id.name,
        })
    }

    #[must_use]
    pub fn shell_command(&self) -> String {
        format!("tmsh list {} {}", self.collection, self.path)
    }
}

/// Invoke a typed read command through the authorised management carrier.
pub trait TmshTransport {
    /// # Errors
    /// Returns an error for a failed command or incomplete exchange.
    fn list(&self, request: &TmshList<'_>) -> Result<String, ReadError>;
}

impl<T: Transport> TmshTransport for Api<T> {
    fn list(&self, request: &TmshList<'_>) -> Result<String, ReadError> {
        const TRAILER: &str = "__tcl_lsp_tmsh_status=";
        let command = request.shell_command();
        let arguments = format!(
            "-c \"if {command} 2>&1; then printf '\\n{TRAILER}ok\\n'; else printf '\\n{TRAILER}failed\\n'; fi\""
        );
        let result = self
            .bash_command_result(&arguments)
            .map_err(appliance::Error::from)?;
        let unrecognised =
            |message| ReadError::from(appliance::Error::from(api::Error::Response(message)));
        let (output, status) = result
            .rsplit_once(&format!("\n{TRAILER}"))
            .ok_or_else(|| unrecognised("tmsh command exit status is missing".into()))?;
        match status.trim_end() {
            "ok" => Ok(output.into()),
            "failed" => {
                let diagnostic = output.trim().chars().take(512).collect::<String>();
                Err(unrecognised(format!("tmsh list failed: {diagnostic}")))
            }
            _ => Err(unrecognised(
                "tmsh command status trailer is malformed".into(),
            )),
        }
    }
}

pub struct TmshDriver<T> {
    transport: T,
    writer: String,
}

impl<T> TmshDriver<T> {
    /// Bind the transport to the writer selected by the caller.
    #[must_use]
    pub fn new(writer: String, transport: T) -> Self {
        Self { transport, writer }
    }
}

impl<T: TmshTransport> ReadDriver for TmshDriver<T> {
    fn observe(
        &self,
        writer: &str,
        id: &ObjectId,
        projection: &Value,
    ) -> Result<Observation, ReadError> {
        if self.writer != writer {
            return Err(ReadError::Driver(
                "tmsh transport is bound to a different writer".into(),
            ));
        }
        let Some(request) = TmshList::new(id) else {
            return Ok(Observation::Unknown);
        };
        projected(id.kind, projection, |native| {
            let output = self.transport.list(&request)?;
            if output.len() > MAX_OUTPUT {
                return Err(ReadError::Driver("tmsh response exceeds 8 MiB".into()));
            }
            decode(&request, &id.partition, &output, native)
        })
    }
}

fn decode(
    request: &TmshList<'_>,
    partition: &str,
    output: &str,
    projection: &Value,
) -> Result<Observation, ReadError> {
    let unexpected = || ReadError::Driver("tmsh list did not return the requested object".into());
    let config = parse_single_bigip_conf(output, partition).ok_or_else(unexpected)?;
    let [row] = config.objects.as_slice() else {
        return Err(unexpected());
    };
    if config.generic_objects.len() != 1
        || row.full_path != request.path
        || model_kind(&row.object) != Some(request.kind)
    {
        return Err(unexpected());
    }
    let fields: Option<Map<_, _>> = projection
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, _)| project(&row.object, key, false).map(|value| (key.clone(), value)))
        .collect();
    Ok(
        fields.map_or(Observation::Unknown, |fields| Observation::Present {
            revision: format!("tmsh:{}", hex::encode(Sha256::digest(output))),
            owner: None,
            value: Value::Object(fields),
            restorable: false,
        }),
    )
}
