#!/usr/bin/env python3
"""usage: tstatus.py KEY STATUS NOTE — set one status.json entry, keeping the file's indent=2 format."""
import json, sys
p = '/home/user/tracker/status.json'
key, status, note = sys.argv[1:4]
s = json.load(open(p))
s.setdefault(key, {})
s[key]['status'] = status
s[key]['note'] = note
open(p, 'w').write(json.dumps(s, indent=2, ensure_ascii=False) + '\n')
