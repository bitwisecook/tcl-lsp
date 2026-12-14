// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
// SPDX-License-Identifier: MIT

//! Appliance-side acquisition. Archive decoding belongs to the consumer.

use std::fmt;
use std::io::Write;

use crate::api::{self, object_path};
use crate::transport::Transport;

use super::Appliance;

const UCS_DOWNLOADS: &str = "/mgmt/shared/file-transfer/ucs-downloads";

/// The stem of one UCS archive on an appliance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UcsName(String);

impl UcsName {
    /// Validate a caller-owned UCS name before any appliance request.
    ///
    /// # Errors
    /// The stem must contain only ASCII letters, digits, underscores or hyphens.
    pub fn new(stem: String) -> Result<Self, api::Error> {
        if stem.is_empty()
            || !stem
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        {
            return Err(crate::transport::Error::Request("invalid UCS archive stem".into()).into());
        }
        Ok(Self(stem))
    }
}

impl fmt::Display for UcsName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum UcsCollectionError {
    #[error("UCS save {name} was not acknowledged: {source}")]
    Save { name: UcsName, source: api::Error },
    #[error("UCS save {name} was acknowledged, download failed: {source}")]
    Download { name: UcsName, source: api::Error },
}

/// Cleanup status for an archive created by this acquisition job.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UcsCleanup {
    /// Capture the native delete operation and absence proof before enabling it.
    AwaitingDeleteEvidence,
}

#[derive(Debug, Eq, PartialEq)]
pub struct UcsReceipt {
    pub name: UcsName,
    pub bytes: u64,
    pub cleanup: UcsCleanup,
}

impl<T: Transport> Appliance<T> {
    /// Submit one synchronous UCS save and stream the associated file.
    ///
    /// # Errors
    /// Carries the remote name and phase so a caller can reconcile an
    /// uncertain save or resume downloading an acknowledged one.
    pub fn collect_ucs(
        &self,
        name: &UcsName,
        writer: &mut impl Write,
        size_limit: u64,
    ) -> Result<UcsReceipt, UcsCollectionError> {
        self.api()
            .save_ucs(&name.0)
            .map_err(|source| UcsCollectionError::Save {
                name: name.clone(),
                source,
            })?;
        let bytes = self
            .download_ucs(name, writer, size_limit)
            .map_err(|source| UcsCollectionError::Download {
                name: name.clone(),
                source,
            })?;
        Ok(UcsReceipt {
            name: name.clone(),
            bytes,
            cleanup: UcsCleanup::AwaitingDeleteEvidence,
        })
    }

    /// Retrieve a named UCS without submitting another save.
    ///
    /// # Errors
    /// Returns REST, range-validation, size-budget or writer errors.
    pub fn download_ucs(
        &self,
        name: &UcsName,
        writer: &mut impl Write,
        size_limit: u64,
    ) -> Result<u64, api::Error> {
        let path = object_path(UCS_DOWNLOADS, &format!("{name}.ucs"));
        self.api().download(&path, writer, size_limit)
    }
}
