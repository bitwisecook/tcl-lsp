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

//! Portable bytecode cache representation. The storage owner authenticates
//! the payload, and the VM still admits each restored module against its pin.

use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use tcl_dialect::DialectProfile;
use tcl_lexer::Span;
use tcl_runtime_api::ArtefactIdentityManifest;

use crate::ModuleAsm;

/// Increment when executable assembly fields or opcodes change shape.
pub const VERSION: u64 = 2;
const MAGIC: &[u8; 8] = b"TCLVMCOD";
const MAX_PAYLOAD: usize = 32 * 1024 * 1024;

/// Serialise compiler-produced assembly and its symbolic binding identities.
#[must_use]
pub fn encode(module: &ModuleAsm) -> Option<Vec<u8>> {
    module.manifest.as_ref()?;
    let mut bytes = MAGIC.to_vec();
    bytes.extend_from_slice(&VERSION.to_le_bytes());
    let bytes = postcard::to_extend(module, bytes).ok()?;
    (bytes.len() <= MAX_PAYLOAD).then_some(bytes)
}

/// Decode a local, authenticated compiler artifact. This accepts the same
/// static profiles and manifest format the compiler uses at runtime.
#[must_use]
pub fn decode(payload: &[u8]) -> Option<ModuleAsm> {
    if payload.len() > MAX_PAYLOAD {
        return None;
    }
    let body = payload
        .strip_prefix(MAGIC)?
        .strip_prefix(&VERSION.to_le_bytes())?;
    let module: ModuleAsm = postcard::from_bytes(body).ok()?;
    module.manifest.as_ref()?;
    Some(module)
}

pub(super) mod profile {
    use super::*;

    pub(crate) fn serialize<S: Serializer>(
        value: &DialectProfile,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(value.name)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<&'static DialectProfile, D::Error> {
        let name = String::deserialize(deserializer)?;
        // The compiler also emits the permissive Tcl sink (used by the
        // SpecTcl VM) and the Tk ingress, which are outside the catalogue.
        [DialectProfile::plain_tcl(), DialectProfile::tk()]
            .into_iter()
            .find(|profile| profile.name == name)
            .or_else(|| DialectProfile::find(&name).filter(|profile| profile.name == name))
            .ok_or_else(|| D::Error::custom("unknown bytecode profile"))
    }
}

pub(super) mod span {
    use super::*;

    #[expect(clippy::ref_option, reason = "Serde passes a reference to the field")]
    pub(crate) fn serialize<S: Serializer>(
        value: &Option<Span>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value
            .map(|span| (span.start(), span.end()))
            .serialize(serializer)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Span>, D::Error> {
        Option::<(u32, u32)>::deserialize(deserializer)?
            .map(|(start, end)| {
                (start <= end)
                    .then(|| Span::new(start, end))
                    .ok_or_else(|| D::Error::custom("reversed instruction span"))
            })
            .transpose()
    }
}

pub(super) mod manifest {
    use super::*;

    #[expect(clippy::ref_option, reason = "Serde passes a reference to the field")]
    pub(crate) fn serialize<S: Serializer>(
        value: &Option<Arc<ArtefactIdentityManifest>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value
            .as_ref()
            .map(|manifest| manifest.to_bytes())
            .serialize(serializer)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Arc<ArtefactIdentityManifest>>, D::Error> {
        Option::<Vec<u8>>::deserialize(deserializer)?
            .map(|bytes| {
                ArtefactIdentityManifest::from_bytes(&bytes)
                    .map(Arc::new)
                    .map_err(D::Error::custom)
            })
            .transpose()
    }
}
