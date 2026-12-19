import json, subprocess, sys
tcl = sys.argv[1]
D = 'notes/3199/fixtures'
names = ['memory','registry','re_quote','regex_quote','disabled_in_irules','filename','http','unload','timerate','puts']
pins = {'tcl8.4':'8.4.20','tcl8.5':'8.5.19','tcl8.6':'8.6.18','tcl9.0':'9.0.5','tcl9.1':'9.1.0'}
def diag(f, d):
    out = subprocess.run([tcl,'diag','--dialect',d,'--json',f],capture_output=True,text=True).stdout
    return [(x['code'],x['line'],x['column']) for e in json.loads(out) for x in e['diagnostics']]
bad = 0
for n in names:
    for d, v in pins.items():
        r = subprocess.run([f'/home/user/tcl-lsp/tmp/tcl{v}/unix/tclsh', f'{D}/a_{n}.tcl'],capture_output=True,text=True)
        renamed = r.returncode == 0 or 'already exists' not in r.stderr
        a = [c for c in diag(f'{D}/a_{n}.tcl', d) if c[0].startswith('E')]
        w = [c[0] for c in diag(f'{D}/w_{n}.tcl', d)]
        # rename succeeds natively -> no E-codes on the call, W123 on the stale call; fails -> no W123
        ok = (not a and 'W123' in w) if renamed else ('W123' not in w)
        bad += not ok
        print(f"{n:19} {d}: tclsh {v} {'renamed' if renamed else 'exists'} ({(r.stdout or r.stderr).strip().splitlines()[0][:40]}) | a-E {a} | w {w} | {'MATCH' if ok else 'MISMATCH'}")
print('mismatches', bad)
