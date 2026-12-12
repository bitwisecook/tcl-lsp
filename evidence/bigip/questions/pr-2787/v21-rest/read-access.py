# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Record unauthenticated GET and OPTIONS controls from BIG-IP loopback."""

import datetime
import http.client
import json

paths = (
    "/mgmt/tm",
    "/mgmt/shared",
    "/mgmt/cm",
    "/mgmt/tm/sys/version",
    "/mgmt/tm/sys/provision",
    "/mgmt/tm/cm",
    "/mgmt/tm/cm/device",
    "/mgmt/tm/cm/device-group",
    "/mgmt/tm/ltm",
    "/mgmt/tm/ltm/pool",
    "/mgmt/tm/gtm",
    "/mgmt/tm/gtm/wideip/a",
    "/mgmt/tm/security",
    "/mgmt/tm/security/firewall/rule-list",
    "/mgmt/tm/apm",
    "/mgmt/tm/apm/profile/access",
    "/mgmt/tm/access",
    "/mgmt/tm/pem",
    "/mgmt/tm/pem/policy",
    "/mgmt/tm/task/sys/ucs",
)
for path in paths:
    for method in ("GET", "OPTIONS"):
        record = dict(
            path=path,
            method=method,
            date=datetime.datetime.now(datetime.timezone.utc).isoformat(),
        )
        connection = http.client.HTTPConnection("localhost", 8100, timeout=8)
        try:
            connection.request(method, path)
            response = connection.getresponse()
            body = response.read(262145)
            headers = [
                [k, v]
                for k, v in response.getheaders()
                if k.lower()
                in (
                    "date",
                    "server",
                    "content-type",
                    "content-length",
                    "www-authenticate",
                    "allow",
                    "x-f5-api-status",
                    "retry-after",
                    "pragma",
                    "expires",
                    "cache-control",
                )
            ]
            record.update(
                status=response.status,
                reason=response.reason,
                headers=headers,
                allow=response.getheader("Allow", ""),
                mediaType=response.getheader("Content-Type", ""),
                apiStatus=response.getheader("X-F5-Api-Status", ""),
                bytesRead=len(body),
                truncated=len(body) > 262144,
            )
            # Preserve the native body only for the known unauthenticated error.
            record["body"] = None
            if response.status == 401:
                error = json.loads(body)
                expected = (
                    "Authorization failed: no user authentication header or token detected. "
                    f"Uri:http://localhost:8100{path} Referrer:Unknown Sender:Unknown"
                )
                if (
                    error.get("message") == expected
                    and error.get("referer") == "Unknown"
                    and error.get("kind") in {":resterrorresponse", "resterrorresponse"}
                    and isinstance(error.get("restOperationId"), int)
                    and set(error)
                    == {"code", "message", "referer", "restOperationId", "kind"}
                    and error.get("code") == 401
                ):
                    record["body"] = body.decode("ascii")
        except Exception as exc:
            record["error"] = type(exc).__name__
        finally:
            connection.close()
        print(json.dumps(record), flush=True)
