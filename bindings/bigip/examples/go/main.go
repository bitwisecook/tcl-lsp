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

package main

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"time"

	"github.com/bitwisecook/tcl-lsp/bindings/bigip/go"
)

func replay(client bigip.Client, filename string, output io.Writer) error {
	data, err := os.ReadFile(filename)
	if err != nil {
		return err
	}
	var req struct {
		Operation string          `json:"operation"`
		Input     json.RawMessage `json:"input"`
	}
	if err := json.Unmarshal(data, &req); err != nil {
		return err
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()

	var result json.RawMessage
	reply := map[string]any{"version": 1}
	if err := client.Invoke(ctx, req.Operation, req.Input, &result); err != nil {
		var rejection *bigip.APIError
		if !errors.As(err, &rejection) {
			return err
		}
		reply["error"] = map[string]string{"code": rejection.Code, "message": rejection.Message}
	} else {
		reply["result"] = result
	}
	return json.NewEncoder(output).Encode(reply)
}

func main() {
	for _, filename := range os.Args[1:] {
		if err := replay(bigip.Client{}, filename, os.Stdout); err != nil {
			fmt.Fprintln(os.Stderr, err)
			os.Exit(1)
		}
	}
}
