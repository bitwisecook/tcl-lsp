#!/usr/bin/env bash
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

# Expand a .probes suite into one iRule .conf per probe, exactly as lib/runner.sh
# does on the appliance. Usage: materialise.sh <suite.probes> <outdir>
set -euo pipefail
SUITE="$1"; OUT="$2"; mkdir -p "$OUT"; rm -f "$OUT"/*.conf "$OUT"/index.txt
awk -v dir="$OUT" '
/^@@ /{ line=substr($0,4); split(line,a,/\|/);
        id=a[1]; gsub(/^ +| +$/,"",id); mode=a[2]; gsub(/^ +| +$/,"",mode); desc=a[3]; gsub(/^ +| +$/,"",desc);
        print id"~~"mode"~~"desc >> (dir"/index.txt"); cur=dir"/"id".body"; next }
{ if(cur!="") print $0 >> cur }
' "$SUITE"
while read -r line; do
  id=${line%%~~*}; rest=${line#*~~}; mode=${rest%%~~*}
  B="$OUT/$id.body"; C="$OUT/$id.conf"
  if [ "$mode" = "RAW" ]; then { echo "ltm rule probe_$id {"; cat "$B"; echo "}"; } > "$C"
  else { echo "ltm rule probe_$id {"; echo "when HTTP_REQUEST {"; cat "$B"; echo "}"; echo "}"; } > "$C"; fi
  rm -f "$B"
done < "$OUT/index.txt"
echo "$(ls "$OUT"/*.conf | wc -l) iRules -> $OUT"
