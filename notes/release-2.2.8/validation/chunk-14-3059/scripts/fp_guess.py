#!/usr/bin/env python3
"""Show that the [external] fingerprint is sha256('file://' + percent-encoded directory), unsalted,
so a candidate path list confirms/recovers the directory. usage: fp_guess.py FINGERPRINT"""
import hashlib, sys, urllib.parse
fp = sys.argv[1]
cands = ["/opt/tcl3059-ext/lib", "/opt/tcl3059-ext", "/usr/lib/tcl8.6", "/usr/local/lib", "/opt/f5/lib", "/opt/tcl/lib", "/opt/customer/lib"]
for c in cands:
    h = hashlib.sha256(("file://" + urllib.parse.quote(c, safe="/")).encode()).hexdigest()
    print(("MATCH " if h == fp else "no    ") + c)
