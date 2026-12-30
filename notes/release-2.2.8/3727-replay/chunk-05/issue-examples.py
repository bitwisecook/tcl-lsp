"""The examples of #3551, #3607 and #3724: python3 issue.py BUILD..."""
import subprocess, sys
P = 'interp create c\nproc drop {} {interp delete c}\n'; E = 'interp eval c {set y 1}'
C = {}
for n, w in {'if': 'if 1 {%s}', 'foreach': 'foreach i {1} {%s}', 'while': 'while 1 {%s; break}', 'catch': 'catch {%s}', 'try': 'try {%s} finally {set q 1}', 'namespace eval': 'namespace eval n {%s}'}.items():
    C['3551 ' + n] = (P + 'drop\n' + w % E, 1)
    C['3551 procedure ' + n] = ('proc p {} {\ninterp create c\ninterp delete c\n' + w % E + '\n}\np', 1)
C['3551 if 1 {drop}'] = (P + 'if 1 {drop}\n' + E, 1)
C['3551 never called'] = (P + 'if 1 {%s}' % E, 0)
C['3551 called later'] = (P + 'if 1 {%s}\ndrop' % E, 0)
C['3551 if 0 {drop}'] = (P + 'if 0 {drop}\nif 1 {%s}' % E, 0)
C['3551 eval in if 0'] = (P + 'drop\nif 0 {%s}' % E, 0)
C['3551 created again'] = (P + 'drop\ninterp create c\nif 1 {%s}' % E, 0)
D = 'interp create c\ninterp delete c\n'
C['3607 repro'] = (D + 'foreach i {1 2} {\n if {$i == 2} {%s}\n catch {interp create c}\n}' % E, 0)
C['3607 not created'] = (D + 'foreach i {1 2} {\n %s\n}' % E, 1)
C['3607 created after the loop'] = (D + 'foreach i {1 2} {\n %s\n}\ninterp create c' % E, 1)
R = 'proc run {script t} {\n%s\nputs $total\n}\nrun {incr total} {[incr total]}'
L = 'foreach i {1 2} {%s}'
C['3724 set rc, loop'] = (R % (L % 'set rc [catch $script msg]'), 0)
C['3724 append subst, loop'] = (R % (L % 'append out [subst $t]'), 0)
C['3724 if catch, loop'] = (R % (L % 'if {[catch $script err]} {puts f}'), 0)
C['3724 catch statement, loop'] = (R % (L % 'catch $script'), 0)
C['3724 if catch, no loop'] = (R % 'if {[catch $script err]} {puts f}', 0)
for n, (s, want) in C.items():
    open('/tmp/i.tcl', 'w').write(s + '\n'); code = 'W210' if n[:4] == '3724' else 'W140'
    r = []
    for b in sys.argv[1:]:
        got = code in subprocess.run([f'/tmp/steward/bin/tcl-{b}', 'diag', '--dialect', 'tcl8.6', '/tmp/i.tcl'], capture_output=True, text=True).stdout
        r.append(b + ' ' + ('right' if got == bool(want) else 'WRONG'))
    print(f'#{n}: {code} {"expected" if want else "not expected"}:', ', '.join(r))
