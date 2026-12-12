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

#include "../c/bigip.h"

#include <stdio.h>
#include <stdlib.h>

static int run_request(const char *path) {
    FILE *file = fopen(path, "rb");
    if (!file) {
        perror(path);
        return 1;
    }
    if (fseek(file, 0, SEEK_END) != 0) {
        fclose(file);
        return 1;
    }
    long length = ftell(file);
    if (length < 0 || length > 16 * 1024 * 1024 || fseek(file, 0, SEEK_SET) != 0) {
        fclose(file);
        return 1;
    }
    char *request = malloc((size_t)length + 1);
    if (!request) {
        fclose(file);
        return 1;
    }
    size_t size = fread(request, 1, (size_t)length, file);
    fclose(file);
    if (size != (size_t)length) {
        free(request);
        return 1;
    }
    request[size] = '\0';

    char *response = NULL;
    bigip_status status = bigip_invoke(NULL, request, &response);
    free(request);
    if (status != BIGIP_OK) {
        fprintf(stderr, "%s: BIG-IP transport status %d\n", path, status);
        return 1;
    }
    fputs(response, stdout);
    bigip_free(response);
    return 0;
}

int main(int argc, char **argv) {
    for (int i = 1; i < argc; ++i) {
        if (run_request(argv[i]) != 0) {
            return 1;
        }
    }
    return 0;
}
