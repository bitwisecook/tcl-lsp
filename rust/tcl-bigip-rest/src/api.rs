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

//! Typed iControl REST protocol operations over any transport.

use std::fmt::Write as _;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use ureq::http::header::{ACCEPT, CONTENT_TYPE, HeaderMap, HeaderValue};
use ureq::http::{Method, Request, Response, StatusCode};

use crate::transport::{self, Transport};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Transport(#[from] transport::Error),
    #[error("{method} {path}: HTTP {status}: {message}")]
    Http {
        method: Method,
        path: String,
        status: StatusCode,
        message: String,
        api_error: Option<i64>,
    },
    #[error("invalid iControl REST response: {0}")]
    Response(String),
}

impl Error {
    #[must_use]
    pub fn status(&self) -> Option<StatusCode> {
        match self {
            Self::Http { status, .. } => Some(*status),
            _ => None,
        }
    }
}

pub struct Api<T> {
    transport: T,
}

impl<T: Transport> Api<T> {
    #[must_use]
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    /// Send an arbitrary REST request using the transport.
    ///
    /// # Errors
    /// Returns a transport failure. HTTP status is left to the caller.
    pub fn send(&self, request: Request<Vec<u8>>) -> Result<Response<Vec<u8>>, transport::Error> {
        self.transport.send(request)
    }

    /// Send a JSON request and retain response headers for capability checks.
    ///
    /// # Errors
    /// Returns transport, HTTP or JSON errors.
    pub fn json(
        &self,
        method: Method,
        path: &str,
        payload: Option<&Value>,
        headers: HeaderMap,
    ) -> Result<Response<Value>, Error> {
        let read = method == Method::GET;
        let mut response = self.request(method, path, payload, "application/json", headers)?;
        let body = std::mem::take(response.body_mut());
        let value = if body.is_empty() && !read {
            json!({})
        } else {
            serde_json::from_slice(&body).map_err(|error| Error::Response(error.to_string()))?
        };
        Ok(response.map(|_| value))
    }

    /// Initiate a UCS save by name.
    ///
    /// # Errors
    /// Returns transport or appliance errors.
    pub fn save_ucs(&self, name: &str) -> Result<(), Error> {
        self.request(
            Method::POST,
            "/mgmt/tm/sys/ucs",
            Some(&json!({"command": "save", "name": name})),
            "application/json",
            HeaderMap::new(),
        )?;
        Ok(())
    }

    /// Request a binary transfer and preserve its response headers.
    ///
    /// # Errors
    /// Returns transport or appliance errors.
    pub fn download(&self, path: &str, headers: HeaderMap) -> Result<Response<Vec<u8>>, Error> {
        self.request(Method::GET, path, None, "application/octet-stream", headers)
    }

    /// Open an iControl REST transaction. Its identifier is kept available for recovery.
    ///
    /// # Errors
    /// Returns request or response errors.
    pub fn begin(&self) -> Result<TransactionId, Error> {
        self.json(
            Method::POST,
            TRANSACTIONS,
            Some(&json!({})),
            HeaderMap::new(),
        )
        .and_then(decode::<Transaction>)
        .map(|transaction| transaction.id)
    }

    /// Queue an operation with an explicit transaction identifier.
    ///
    /// # Errors
    /// Returns request or response errors.
    pub fn enqueue(
        &self,
        transaction: TransactionId,
        method: Method,
        path: &str,
        payload: &Value,
        mut headers: HeaderMap,
    ) -> Result<(), Error> {
        headers.insert(
            "x-f5-rest-coordination-id",
            HeaderValue::from(transaction.0),
        );
        self.request(method, path, Some(payload), "application/json", headers)?;
        Ok(())
    }

    /// Submit the transaction for validation and commit.
    ///
    /// # Errors
    /// An exchange error leaves the submitted state unknown. Read the transaction to reconcile.
    pub fn commit(&self, id: TransactionId) -> Result<TransactionState, Error> {
        self.transaction(Method::PATCH, id, Some(&json!({"state": "VALIDATING"})))
    }

    /// Read the transaction without a coordination header.
    ///
    /// # Errors
    /// Returns request or response errors.
    pub fn transaction_state(&self, id: TransactionId) -> Result<TransactionState, Error> {
        self.transaction(Method::GET, id, None)
    }

    /// Delete an unsubmitted transaction.
    ///
    /// # Errors
    /// Returns request or appliance errors.
    pub fn discard(&self, id: TransactionId) -> Result<(), Error> {
        match self.request(
            Method::DELETE,
            &id.path(),
            None,
            "application/json",
            HeaderMap::new(),
        ) {
            Ok(_) => Ok(()),
            Err(error) if error.status() == Some(StatusCode::NOT_FOUND) => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn transaction(
        &self,
        method: Method,
        id: TransactionId,
        payload: Option<&Value>,
    ) -> Result<TransactionState, Error> {
        let transaction: Transaction =
            decode(self.json(method, &id.path(), payload, HeaderMap::new())?)?;
        if transaction.id != id {
            return Err(Error::Response(
                "transaction response named a different transaction".into(),
            ));
        }
        Ok(transaction.state)
    }

    fn request(
        &self,
        method: Method,
        path: &str,
        payload: Option<&Value>,
        accept: &'static str,
        headers: HeaderMap,
    ) -> Result<Response<Vec<u8>>, Error> {
        let mut request = Request::builder().method(method.clone()).uri(path);
        *request
            .headers_mut()
            .ok_or_else(|| transport::Error::Request("invalid HTTP path".into()))? = headers;
        request = request.header(ACCEPT, accept);
        if payload.is_some() {
            request = request.header(CONTENT_TYPE, "application/json");
        }
        let body = payload.map_or_else(Vec::new, |value| value.to_string().into_bytes());
        let request = request
            .body(body)
            .map_err(|error| transport::Error::Request(error.to_string()))?;
        let response = self.send(request)?;
        if response.status().is_success() {
            return Ok(response);
        }
        let detail = serde_json::from_slice::<Value>(response.body()).ok();
        let api_error = detail
            .as_ref()
            .and_then(|value| value.get("apiError"))
            .and_then(Value::as_i64);
        let message = detail
            .as_ref()
            .and_then(|value| value.get("message"))
            .and_then(Value::as_str)
            .map_or_else(
                || {
                    String::from_utf8_lossy(&response.body()[..response.body().len().min(200)])
                        .into_owned()
                },
                str::to_owned,
            );
        Err(Error::Http {
            method,
            path: path.to_owned(),
            status: response.status(),
            message,
            api_error,
        })
    }
}

fn decode<R: DeserializeOwned>(response: Response<Value>) -> Result<R, Error> {
    serde_json::from_value(response.into_body()).map_err(|error| Error::Response(error.to_string()))
}

const TRANSACTIONS: &str = "/mgmt/tm/transaction";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(transparent)]
pub struct TransactionId(pub u64);

impl TransactionId {
    fn path(self) -> String {
        format!("{TRANSACTIONS}/{}", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransactionState {
    Started,
    Updating,
    Validating,
    Committing,
    Completed,
    Failed,
    RollingBack,
    RolledBack,
    #[serde(other)]
    Unknown,
}

#[derive(serde::Deserialize)]
struct Transaction {
    #[serde(rename = "transId")]
    id: TransactionId,
    state: TransactionState,
}

/// Address one object in an iControl REST collection.
#[must_use]
pub fn object_path(collection: &str, name: &str) -> String {
    format!("{collection}/{}", object_id(name))
}

/// Encode a BIG-IP object name as one URI segment.
#[must_use]
pub fn object_id(name: &str) -> String {
    let mut encoded = String::with_capacity(name.len());
    for byte in name.bytes() {
        if byte == b'/' && name.starts_with('/') {
            encoded.push('~');
        } else if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    if matches!(encoded.as_str(), "." | "..") {
        return encoded.replace('.', "%2E");
    }
    encoded
}
