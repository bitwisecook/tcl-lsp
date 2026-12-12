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

// Package bigip runs offline BIG-IP operations using f5-query from PATH or
// a caller-selected executable. Import this module from a local Go module
// replacement and run go doc for the API. Calls accept contexts and cancel
// the child process when the context expires.
//
//	client := bigip.Client{}
//	policy, err := client.ParseMonitorPolicy(ctx, "min 1 of { /Common/tcp /Common/https }")
//
// The generic Invoke method accepts the input shapes in the parent README.
// Pass a result pointer. Protocol rejection returns *APIError.
package bigip
