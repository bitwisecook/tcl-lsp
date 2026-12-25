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

//! Work on many documents of a workspace, several at a time.

use futures_util::StreamExt as _;

use crate::documents::DocumentSourceResult;

/// The results of `captures` in their order, or `None` from the first that has
/// none. As many run at once as there are processors.
pub(crate) async fn capture_all<T>(
    captures: Vec<impl Future<Output = DocumentSourceResult<Option<T>>>>,
) -> DocumentSourceResult<Option<Vec<T>>> {
    let at_once = std::thread::available_parallelism().map_or(1, usize::from);
    let mut results = Vec::with_capacity(captures.len());
    let mut captures = futures_util::stream::iter(captures).buffered(at_once);
    while let Some(result) = captures.next().await {
        let Some(result) = result? else {
            return Ok(None);
        };
        results.push(result);
    }
    Ok(Some(results))
}
