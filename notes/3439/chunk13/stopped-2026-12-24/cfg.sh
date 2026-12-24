$T explore $1 --dialect tcl${2:-8.6} --json 2>/dev/null | python3 -c "
import json,sys
d=json.load(sys.stdin)
for f in d['cfgPreSsa']:
  print(f['name'])
  for b in f['blocks']: print('  ',b['name'],[s['summary'] for s in b['statements']],b['terminator'] and (b['terminator'].get('type'),b['terminator'].get('condition')),b['successors'])"
