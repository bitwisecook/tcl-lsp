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

package bigip_test

import (
	"context"
	"errors"
	"fmt"

	"github.com/bitwisecook/tcl-lsp/bindings/bigip/go"
)

func ExampleClient_ParseMonitorPolicy() {
	client := bigip.Client{}
	policy, err := client.ParseMonitorPolicy(context.Background(), "/Common/tcp")
	if err != nil {
		fmt.Println(err)
		return
	}
	fmt.Println(policy.Mode, policy.Monitors)
}

func ExampleAPIError() {
	var err error = &bigip.APIError{
		Code:    "invalid_request",
		Message: "expected a monitor expression",
	}
	var rejection *bigip.APIError
	if errors.As(err, &rejection) {
		fmt.Println(rejection.Code)
	}
	// Output: invalid_request
}
