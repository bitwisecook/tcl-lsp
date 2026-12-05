#!/bin/bash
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

for f in /var/tmp/wsc/*.conf; do
  id=$(basename $f .conf)
  OUTP=$(tmsh load sys config merge file $f 2>&1)
  if tmsh list ltm rule probe_ws_$id >/dev/null 2>&1; then
     sleep 0.4
     RES=$(grep "WSRES $id " /var/log/ltm | tail -1 | sed 's/.*WSRES //')
     echo "$id :: ACCEPT :: $RES"
     tmsh delete ltm rule probe_ws_$id >/dev/null 2>&1
  else
     M=$(echo "$OUTP"|grep -o 'error: \[[^]]*\]'|head -2|tr '\n' ' ')
     [ -z "$M" ] && M=$(echo "$OUTP"|grep -v "^Loading\|^  /var"|head -1)
     echo "$id :: REJECT :: $M"
  fi
done
