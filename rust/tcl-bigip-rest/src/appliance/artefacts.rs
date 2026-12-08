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

//! Appliance-side acquisition. Archive decoding belongs to the consumer.

use std::fmt;
use std::time::{Duration, Instant};

use ureq::http::StatusCode;
use ureq::http::header::{CONTENT_RANGE, HeaderMap};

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

impl<T: Transport> Appliance<T> {
    /// Save a UCS once, then poll for its associated file.
    ///
    /// # Errors
    /// Carries the remote name and phase so a caller can reconcile an
    /// uncertain save or resume downloading an acknowledged one.
    pub fn collect_ucs(
        &self,
        name: &UcsName,
        wait: Duration,
    ) -> Result<Vec<u8>, UcsCollectionError> {
        self.api()
            .save_ucs(&name.0)
            .map_err(|source| UcsCollectionError::Save {
                name: name.clone(),
                source,
            })?;
        self.download_ucs(name, wait)
            .map_err(|source| UcsCollectionError::Download {
                name: name.clone(),
                source,
            })
    }

    /// Retrieve a named UCS without submitting another save.
    ///
    /// # Errors
    /// Returns REST or transfer validation errors. The wait bounds polling
    /// for the file to become available. Request timeouts belong to the transport.
    pub fn download_ucs(&self, name: &UcsName, wait: Duration) -> Result<Vec<u8>, api::Error> {
        let path = object_path(UCS_DOWNLOADS, &format!("{name}.ucs"));
        let started = Instant::now();
        loop {
            match self.api().download(&path, HeaderMap::new()) {
                Ok(response) => {
                    let range = response.headers().get(CONTENT_RANGE);
                    if response.body().is_empty()
                        || !matches!(
                            response.status(),
                            StatusCode::OK | StatusCode::PARTIAL_CONTENT
                        )
                        || range.map_or(response.status() != StatusCode::OK, |value| {
                            !value
                                .to_str()
                                .is_ok_and(|value| complete_range(value, response.body().len()))
                        })
                    {
                        return Err(api::Error::Response(format!(
                            "UCS {name} did not return a complete file"
                        )));
                    }
                    return Ok(response.into_body());
                }
                Err(error) => {
                    let remaining = wait.saturating_sub(started.elapsed());
                    if remaining.is_zero()
                        || !matches!(
                            error.status(),
                            Some(StatusCode::NOT_FOUND | StatusCode::SERVICE_UNAVAILABLE)
                        )
                    {
                        return Err(error);
                    }
                    std::thread::sleep(remaining.min(Duration::from_millis(500)));
                }
            }
        }
    }
}

fn complete_range(value: &str, body_len: usize) -> bool {
    let identity = value.strip_prefix("bytes ").unwrap_or(value);
    let Some((range, total)) = identity.split_once('/') else {
        return false;
    };
    let Some((start, end)) = range.split_once('-') else {
        return false;
    };
    start.parse::<usize>() == Ok(0)
        && end.parse::<usize>().ok().and_then(|end| end.checked_add(1)) == Some(body_len)
        && total.parse::<usize>() == Ok(body_len)
}
