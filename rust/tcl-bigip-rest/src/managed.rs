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

//! Backend-neutral reads used by estate planning.

use serde_json::Value;

use crate::{
    api::Class,
    appliance::{self, Appliance},
    archive::ArchiveDriver,
    lifecycle::{ObjectId, Observation},
    transport::{Delivery, Transport},
};

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error(transparent)]
    Rest(#[from] appliance::Error),
    #[error("{0}")]
    Driver(String),
}

impl ReadError {
    #[must_use]
    pub fn class(&self) -> Option<Class> {
        match self {
            Self::Rest(appliance::Error::Api(error)) => error.class(),
            _ => None,
        }
    }

    #[must_use]
    pub fn delivery(&self) -> Option<Delivery> {
        match self {
            Self::Rest(appliance::Error::Api(error)) => Some(error.delivery()),
            _ => None,
        }
    }
}

/// Read the projection used to compare a desired object with an observed one.
pub trait ReadDriver {
    /// # Errors
    /// Returns the original failure when the driver cannot complete the read.
    fn observe(
        &self,
        writer: &str,
        id: &ObjectId,
        projection: &Value,
    ) -> Result<Observation, ReadError>;
}

impl<T: Transport> ReadDriver for Appliance<T> {
    fn observe(
        &self,
        writer: &str,
        id: &ObjectId,
        projection: &Value,
    ) -> Result<Observation, ReadError> {
        let observed = self.estate_observation(writer, id)?;
        if let Observation::Present { value, .. } = &observed {
            let complete = projection
                .as_object()
                .zip(value.as_object())
                .is_some_and(|(requested, observed)| requested.keys().eq(observed.keys()));
            if !complete {
                return Ok(Observation::Unknown);
            }
        }
        Ok(observed)
    }
}

impl ReadDriver for ArchiveDriver {
    fn observe(
        &self,
        _: &str,
        id: &ObjectId,
        projection: &Value,
    ) -> Result<Observation, ReadError> {
        Ok(self.observe(id, projection))
    }
}
