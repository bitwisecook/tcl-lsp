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

//! Revision-scoped identities for cooperative transaction fences.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

use super::{CheckedChange, Observation};

/// One fence creation must precede the protected mutation in the same
/// appliance transaction. Retain the fence while the baseline is reusable.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CooperativeFence {
    name: String,
}

impl CooperativeFence {
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Verify that the appliance queued this fence before the protected change.
    ///
    /// # Errors
    /// Returns an error if acknowledgements disagree about the transaction or order.
    #[cfg(not(target_family = "wasm"))]
    pub fn check_queue_order(
        fence: crate::api::QueuedCommand,
        mutation: crate::api::QueuedCommand,
    ) -> Result<(), FenceError> {
        if fence.transaction == mutation.transaction
            && fence.command_id != mutation.command_id
            && fence.evaluation_order < mutation.evaluation_order
        {
            Ok(())
        } else {
            Err(FenceError::UnverifiedOrder)
        }
    }
}

#[derive(Debug, thiserror::Error, Eq, PartialEq)]
pub enum FenceError {
    #[error("cooperative fencing needs a verified object revision")]
    UnversionedObservation,
    #[error("creation needs a verified absence epoch")]
    UnversionedAbsence,
    #[error("cannot encode cooperative fence identity")]
    Encoding,
    #[error("the queue did not place the fence before the mutation in one transaction")]
    UnverifiedOrder,
}

impl CheckedChange<'_> {
    /// Derive the same fence for competing writes against the same object and
    /// authoritative revision, regardless of the owner or intended value.
    ///
    /// # Errors
    /// Returns an error if the baseline lacks a verified revision or epoch.
    pub fn cooperative_fence(&self) -> Result<CooperativeFence, FenceError> {
        let (state, revision) = match self.expected {
            Observation::Present { revision, .. } => ("present", revision),
            Observation::VersionedAbsent { revision } => ("absent", revision),
            Observation::Absent => return Err(FenceError::UnversionedAbsence),
            Observation::Unknown => return Err(FenceError::UnversionedObservation),
        };
        if revision.trim().is_empty() {
            return Err(FenceError::UnversionedObservation);
        }
        let identity =
            serde_json::to_vec(&("tcl-lsp-cooperative-fence-v1", self.object, state, revision))
                .map_err(|_| FenceError::Encoding)?;
        let digest = URL_SAFE_NO_PAD.encode(Sha256::digest(identity));
        Ok(CooperativeFence {
            name: format!("tcl_lsp_fence_{digest}"),
        })
    }
}
