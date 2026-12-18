#!/usr/bin/env python3
"""Replay of cli.rs `diag_follows_taint_through_a_same_frame_alias` (79 cases) WITHOUT cargo: cases are parsed out of the
test source at fc403abd and run with `tcl diag --json --dialect D --source SRC`; tclsh run for the oracle.
usage: part1_regress.py fixed|base"""
import re, json, subprocess, sys, tempfile, os, pathlib
which = sys.argv[1]
BIN = {'fixed': '/home/user/rc3/target/debug/tcl', 'base': '/home/user/rc2/target/debug/tcl'}[which]
src = open('/tmp/claude-0/s/252694261972/scratchpad/cli_rs_fc403abd.rs').read()
blk = src[src.index('const SAME_FRAME_ALIAS_CASES'):src.index('/// A read of a cell another spelling')]
cases = []
for m in re.finditer(r'\(\s*"((?:[^"\\]|\\.)*)",\s*(None|Some\(\((\d+), (\d+)\)\)),?\s*\)', blk):
    s = m.group(1)
    s = re.sub(r'\\(.)', lambda k: {'n': '\n', '"': '"', '\\': '\\', 't': '\t'}.get(k.group(1), k.group(1)), s)
    cases.append((s, None if m.group(2) == 'None' else (int(m.group(3)), int(m.group(4)))))
assert len(cases) == 79, len(cases)
tmp = tempfile.mkdtemp()
rows = []
for i, (s, exp) in enumerate(cases):
    f = os.path.join(tmp, f'c{i}.tcl'); open(f, 'w').write(s)
    ora = {}
    for v in ['8.4', '8.5', '8.6', '9.0', '9.1']:
        p = subprocess.run([f'/root/.local/bin/tclsh{v}', f], input='puts MARK\n', capture_output=True, text=True, timeout=20)
        ora[v] = ('MARK' in p.stdout, 'clean' in p.stdout, p.returncode)
    res = {}
    for d in ['tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1']:
        if d == 'tcl8.4' and ('{*}' in s or 'namespace upvar' in s):
            continue
        p = subprocess.run([BIN, 'diag', '--json', '--dialect', d, '--source', s], capture_output=True, text=True, timeout=120)
        j = json.loads(p.stdout)
        res[d] = sorted((x['line'], x['column']) for e in j for x in e['diagnostics'] if x['code'] == 'T100')
    rows.append(dict(i=i, src=s, exp=exp, oracle=ora, res=res))
json.dump(rows, open(f'/home/user/audit/notes/release-2.2.8/validation/chunk-03-2823/part1/regress-{which}.json', 'w'), indent=1)
ok = sum(1 for r in rows for d, t in r['res'].items() if t == ([r['exp']] if r['exp'] else []))
tot = sum(len(r['res']) for r in rows)
print(which, 'cases', len(rows), 'case*dialect', tot, 'match-test-expectation', ok)
# tclsh agreement: expected-T100 iff MARK in tclsh (except the 2 documented clean-overwrite cases)
dis = []
for r in rows:
    for v, (mk, cl, rc) in r['oracle'].items():
        if v == '8.4' and ('{*}' in r['src'] or 'namespace upvar' in r['src']): continue
        if bool(r['exp']) != mk: dis.append((r['i'], v, 'exp', bool(r['exp']), 'tclsh MARK', mk, 'rc', rc))
print('expected-vs-tclsh disagreements:', len(dis))
for d in dis[:40]: print(d)
