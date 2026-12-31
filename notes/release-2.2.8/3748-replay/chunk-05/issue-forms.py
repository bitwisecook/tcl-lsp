"""Replay of #3574: python3 run.py BUILD... ; tclsh 8.6 says whether the read or unset of f fails."""
import re, subprocess, sys
B = '/tmp/steward/bin/'
UN = {'catch': 'catch {unset f}', 'nocomplain': 'unset -nocomplain f'}
RUN = {'[switch]': ('set r [switch $t $body]', 'a {set f 1}'), '[if]': ('set r [if {$t} $body]', 'set f 1'), 'switch': ('switch $t $body', 'a {set f 1}'), '[eval]': ('set r [eval $body]', 'set f 1')}
LOOP = {'for': 'for {set i 0} {$i < $n} {incr i} {\n%s\n}', 'foreach': 'foreach i {1 2} {\n%s\n}', 'while': 'while {[incr n -1] >= 0} {\n%s\n}', 'none': '%s'}
def prog(l, u, r, after):
    run, body = RUN[r]; t = 1 if r == '[if]' else 'a'
    lines = [UN[u], run, 'puts $f'] if after else [UN[u], 'puts $f', run]
    return 'proc m {n t body} {\n' + LOOP[l] % '\n'.join(lines) + '\n}\nputs [catch {m 2 %s {%s}} e]:$e\n' % (t, body)
for after in (False, True):
    print('read after the script' if after else 'read before the script')
    for l in LOOP:
        for u in UN:
            for r in RUN:
                p = prog(l, u, r, after); f = f"{l}-{u}-{r.strip('[]')}{r[0] == '['}-{after}.tcl"; open(f, 'w').write(p)
                fails = "can't read" in subprocess.run([B + 'tclsh8.6', f], capture_output=True, text=True).stdout
                out = []
                for b in sys.argv[1:]:
                    o = subprocess.run([f'{B}tcl-{b}', 'diag', '--dialect', 'tcl8.6', f], capture_output=True, text=True).stdout
                    out.append(b + ' ' + ('+'.join(f'{c}@{x}' for x, c in re.findall(r':(\d+:\d+): \w+\s+(W21[03])', o)) or '-'))
                print(' ', l, u, r, 'fails' if fails else 'runs', *out, sep='\t')
