import subprocess, sys, re
NOTICE = " ".join("""This program is free software: you can redistribute it and/or modify
it under the terms of the GNU Affero General Public License as published by
the Free Software Foundation, either version 3 of the License, or
(at your option) any later version.
This program is distributed in the hope that it will be useful,
but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
GNU Affero General Public License for more details.
You should have received a copy of the GNU Affero General Public License
along with this program.  If not, see <https://www.gnu.org/licenses/>.""".split())
EX = {"corpus","fixture","fixtures","node_modules","samples","testdata","vendor"}
files = subprocess.run(["git","ls-files","-z","*.rs"],capture_output=True,text=True).stdout.split("\0")
bad = []
for f in files:
    if not f: continue
    seg = f.split("/")
    if any(s in EX or s.startswith("testFixture") for s in seg) or any(seg[i:i+2]==["tests","data"] for i in range(len(seg)-1)): continue
    try: t = open(f,encoding="utf-8",errors="replace").read()
    except Exception: continue
    lead = []
    for line in t.splitlines():
        s = line.lstrip()
        if s == "" or any(s.startswith(k) for k in ("//","/*","*","#",";")): lead.append(s)
        else: break
    spdx = [l for l in lead if "SPDX-License-Identifier:" in l]
    if not spdx: continue
    lic = spdx[0].split("SPDX-License-Identifier:",1)[1].replace("*/","").strip()
    if lic != "AGPL-3.0-or-later": continue
    words = " ".join(" ".join(l.lstrip("/*").rstrip("*/").split()) for l in lead)
    words = " ".join(words.split())
    if NOTICE not in words: bad.append(f)
print(len(bad)); [print(b) for b in bad[: int(sys.argv[1]) if len(sys.argv)>1 else 400]]
