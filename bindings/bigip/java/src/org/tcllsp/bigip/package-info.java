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

/**
 * Offline BIG-IP planning and profiler requests through {@link org.tcllsp.bigip.Client}.
 * Compile with the JDK and put f5-query on PATH. Generate the manual with
 * {@code javadoc -d api src/org/tcllsp/bigip/*.java}.
 *
 * <pre>{@code
 * var client = new org.tcllsp.bigip.Client("f5-query");
 * var response = client.invoke(
 *     "{\"version\":1,\"operation\":\"monitor_policy\",\"input\":\"/Common/tcp\"}");
 * }</pre>
 *
 * Supply a request from the application's JSON library. The response uses
 * the versioned result or error envelope. Transport failures are checked
 * exceptions.
 */
package org.tcllsp.bigip;
