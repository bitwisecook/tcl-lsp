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

//! Error returned by a language server handler before transport encoding.

use std::borrow::Cow;
use std::fmt;

use serde_json::Value;

/// How a handler request failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServeErrorCode {
    InvalidRequest,
    MethodNotFound,
    InvalidParams,
    InternalError,
    ContentModified,
}

/// A handler refusal or failure with optional structured evidence.
#[derive(Debug)]
pub struct ServeError {
    pub code: ServeErrorCode,
    pub message: Cow<'static, str>,
    pub data: Option<Value>,
}

pub type ServeResult<T> = Result<T, ServeError>;

impl ServeError {
    /// Reject a request whose arguments do not fit the handler's contract.
    #[must_use]
    pub fn invalid_params(message: impl Into<Cow<'static, str>>) -> Self {
        Self {
            code: ServeErrorCode::InvalidParams,
            message: message.into(),
            data: None,
        }
    }

    /// Report that the handler could not complete an operation.
    #[must_use]
    pub const fn internal_error() -> Self {
        Self {
            code: ServeErrorCode::InternalError,
            message: Cow::Borrowed("Internal error"),
            data: None,
        }
    }
}

impl fmt::Display for ServeError {
    fn fmt(&self, writer: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.message.fmt(writer)
    }
}

impl std::error::Error for ServeError {}
