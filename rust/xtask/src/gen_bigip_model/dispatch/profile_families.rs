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

//! Historical broad classifications for typed LTM profile descriptors.

use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, fmt::Write as _};
use tcl_bigip_schema::{BigipRegistry, ProfileType};

use super::schema_header;

const PROFILE_KINDS: &[(ProfileType, &str)] = &[
    (ProfileType::Http, "ltm_profile_http"),
    (ProfileType::Http, "ltm_profile_http2"),
    (ProfileType::Http, "ltm_profile_http_compression"),
    (ProfileType::Http, "ltm_profile_web_acceleration"),
    (ProfileType::Tcp, "ltm_profile_tcp"),
    (ProfileType::Udp, "ltm_profile_udp"),
    (ProfileType::ClientSsl, "ltm_profile_client_ssl"),
    (ProfileType::ServerSsl, "ltm_profile_server_ssl"),
    (ProfileType::Ftp, "ltm_profile_ftp"),
    (ProfileType::Dns, "ltm_profile_dns"),
    (ProfileType::Sip, "ltm_profile_sip"),
    (ProfileType::Diameter, "ltm_profile_diameter"),
    (ProfileType::Fix, "ltm_profile_fix"),
    (ProfileType::Radius, "ltm_profile_radius"),
    (ProfileType::Mqtt, "ltm_profile_mqtt"),
    (ProfileType::Websocket, "ltm_profile_websocket"),
    (ProfileType::Stream, "ltm_profile_stream"),
    (ProfileType::Sse, "ltm_profile_sse"),
    (ProfileType::Html, "ltm_profile_html"),
    (ProfileType::Json, "ltm_profile_json"),
    (ProfileType::Rewrite, "ltm_profile_rewrite"),
    (ProfileType::Fasthttp, "ltm_profile_fasthttp"),
    (ProfileType::Fastl4, "ltm_profile_fastl4"),
    (ProfileType::OneConnect, "ltm_profile_one_connect"),
];

// Classifier spellings with no corresponding LTM profile descriptor.
const HISTORICAL_SUBTYPES: &[(&str, ProfileType)] = &[
    ("aimcp", ProfileType::Aimcp),
    ("http-proxy-connect", ProfileType::Http),
];

pub(super) fn render(registry: &BigipRegistry) -> Result<String> {
    let mut variants: BTreeMap<_, _> = HISTORICAL_SUBTYPES.iter().copied().collect();
    for &(variant, kind) in PROFILE_KINDS {
        let (module, header) = schema_header(registry, kind)?;
        let subtype = header
            .strip_prefix("profile ")
            .filter(|subtype| !subtype.is_empty() && !subtype.contains(' '))
            .with_context(|| format!("expected an LTM profile subtype for {kind:?}"))?;
        ensure!(module == "ltm", "expected an LTM profile kind for {kind:?}");
        ensure!(
            variants.insert(subtype, variant).is_none(),
            "duplicate BIG-IP profile subtype {subtype:?}"
        );
    }

    let mut families = BTreeMap::<_, Vec<_>>::new();
    for (subtype, variant) in variants {
        families
            .entry(format!("{variant:?}"))
            .or_default()
            .push(format!("{subtype:?}"));
    }

    let mut output = String::new();
    for (variant, subtypes) in families {
        let _ = writeln!(
            output,
            "        {} => ProfileType::{variant},",
            subtypes.join(" | "),
        );
    }
    Ok(output)
}
