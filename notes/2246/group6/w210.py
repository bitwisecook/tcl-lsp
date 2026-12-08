import json, os, subprocess, sys
"""Usage: w210.py WORKTREE FILE... -> per file/dialect W210 rows (1-based) + tclsh 8.6/9.0 verdict."""
wt, files = sys.argv[1], sys.argv[2:]
cmd = ['python3', f'{wt}/.claude/skills/tcl-probe/tcl_probe.py', 'diag', *files,
       '--dialect', 'tcl8.6', '--dialect', 'tcl9.0', '--require-fresh', '--show-suppressed', '--oracle', '--json']
d = json.loads(subprocess.run(cmd, cwd=wt, capture_output=True, text=True, check=True).stdout)
by = {}
for r in d['diagnostics']:
    if r.get('code') in ('W210', 'W213'):
        by.setdefault((r['file'], r['dialect']), []).append(f"{r['code']}@{r['line1']}:{r['col1']}{'(supp)' if r.get('suppressed') else ''}")
orc = {(o['file'], o['dialect']): (o.get('status'), o.get('first_line') or '') for o in d['oracle']}
for f in files:
    for dl in ('tcl8.6', 'tcl9.0'):
        st = orc.get((f, dl), ('?', ''))
        print(f"{os.path.basename(f):22} {dl}  {','.join(by.get((f, dl), [])) or '-':24} tclsh={st[0]} {st[1]}")
print('binary', d['binary'].get('path') if isinstance(d['binary'], dict) else d['binary'])
