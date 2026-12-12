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

#ifndef TCL_LSP_BIGIP_BINDING_H
#define TCL_LSP_BIGIP_BINDING_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/** @file
 * Versioned offline BIG-IP requests over the f5-query process.
 */

/** Transport status for a versioned request. */
typedef enum {
    BIGIP_OK = 0, /**< A JSON response was received. */
    BIGIP_INVALID_ARGUMENT, /**< A required argument was missing. */
    BIGIP_PROCESS_ERROR, /**< The process could not run the request. */
    BIGIP_OUTPUT_ERROR /**< The response could not be read. */
} bigip_status;

/**
 * Invoke a complete UTF-8 JSON request.
 * @param executable Path or name of f5-query, or NULL to search PATH.
 * @param request NUL-terminated version 1 request.
 * @param response On success, receives a NUL-terminated JSON envelope.
 * @return Transport status. Operation errors are in the JSON envelope.
 * Release a successful response with bigip_free(). A failure sets *response to NULL.
 */
bigip_status bigip_invoke(const char *executable, const char *request, char **response);

/** Release a response returned by bigip_invoke(). */
void bigip_free(char *response);

#ifdef __cplusplus
}
#endif
#endif
