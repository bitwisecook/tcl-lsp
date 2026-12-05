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

//! Encode handler errors at the JSON-RPC boundary.

use tcl_lsp_session::serve_error::{ServeError, ServeErrorCode};
use tower_lsp_server::jsonrpc::{Error, ErrorCode};

pub(crate) fn encode(error: ServeError) -> Error {
    let code = match error.code {
        ServeErrorCode::InvalidRequest => ErrorCode::InvalidRequest,
        ServeErrorCode::MethodNotFound => ErrorCode::MethodNotFound,
        ServeErrorCode::InvalidParams => ErrorCode::InvalidParams,
        ServeErrorCode::InternalError => ErrorCode::InternalError,
        ServeErrorCode::ContentModified => ErrorCode::ContentModified,
    };
    Error {
        code,
        message: error.message,
        data: error.data,
    }
}
