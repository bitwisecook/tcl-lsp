"""First and second call in a fresh process, best of 15, in microseconds.

usage: first-error-time.py name=run_script...
"""
import subprocess, sys, tempfile, re
calls = ['string length', 'array get', 'namespace eval', 'dict get', 'dict get {a 1} a']
print('call', *(f'{a.split("=")[0]}:first/second' for a in sys.argv[1:]), sep='\t')
for call in calls:
    row = [call]
    for arg in sys.argv[1:]:
        with tempfile.NamedTemporaryFile('w', suffix='.tcl') as f:
            f.write('puts [time {catch {%s}}]\nputs [time {catch {%s}}]\n' % (call, call)); f.flush()
            got = [[float(x) for x in re.findall(r'^([\d.]+) micro', subprocess.run([arg.split('=')[1], '--quiet', '--tcl-version', '9.0', f.name], capture_output=True, text=True).stdout, re.M)] for _ in range(15)]
        row.append('/'.join(f'{min(c):.0f}' for c in zip(*got)))
    print(*row, sep='\t')
