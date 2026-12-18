"""Replay the three C347 command shapes and synchronous controls against Tcl."""
import subprocess
import sys
from pathlib import Path

native = Path(sys.argv[1]).resolve()
root = Path(sys.argv[2]).resolve()
root.mkdir(parents=True, exist_ok=True)
pins = [
    ('8.4.20', native / 'current/bin/tclsh8.4'),
    ('8.5.19', native / 'current/bin/tclsh8.5'),
    ('8.6.16', native / 'archive/src/tcl8.6.16/unix/tclsh'),
    ('8.6.18', native / 'current/bin/tclsh8.6'),
    ('9.0.4', native / 'archive/bin/tclsh9.0'),
    ('9.0.5', native / 'current/bin/tclsh9.0'),
    ('9.1b0', native / 'archive/bin/tclsh9.1'),
    ('9.1.0', native / 'current/bin/tclsh9.1'),
]
proc = "proc ::value {k} { return $k }\n"
setup = (
    "set saved [namespace ensemble configure ::dict -map]\n"
    "namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]\n"
)
add = "namespace ensemble configure ::dict -map [dict replace [namespace ensemble configure ::dict -map] beta ::value]"
cases = {
    'idle-map': proc + f"after idle {{{add}}}\nputs [dict beta x]\n",
    'timer-map': proc + f"after 0 {{{add}}}\nputs [dict beta x]\n",
    'fileevent-map': proc + f"fileevent stdin readable {{{add}}}\nputs [dict beta x]\n",
    'time-zero-map': proc + f"time {{{add}}} 0\nputs [dict beta x]\n",
    'time-negative-map': proc + f"time {{{add}}} -1\nputs [dict beta x]\n",
    'foreach-map': proc + f"foreach item $::argv {{{add}}}\nputs [dict beta x]\n",
    'time-implicit-control': proc + f"time {{{add}}}\nputs [dict beta x]\n",
    'time-positive-control': proc + f"time {{{add}}} 0x2\nputs [dict beta x]\n",
}
for option, value in [('subcommands', 'size'), ('parameters', 'param')]:
    clear = f"namespace ensemble configure ::dict -{option} {{}}"
    preamble = proc + setup + f"namespace ensemble configure ::dict -{option} {{{value}}}\n"
    for label, command, suffix in [
        ('idle', 'after idle', ''),
        ('fileevent', 'fileevent stdin readable', ''),
        ('time-zero', 'time', ' 0'),
        ('foreach', 'foreach item $::argv', ''),
        ('immediate-control', 'namespace eval ::', ''),
    ]:
        cases[f'{label}-{option}'] = preamble + f"{command} {{{clear}}}{suffix}\nputs [dict alpha x]\n"

print("release\tcase\tstatus\tstdout\tfirst_stderr")
for release, shell in pins:
    for name, script in cases.items():
        path = root / f'{name}.tcl'
        path.write_text(script)
        result = subprocess.run(['env', '-u', 'TCL_LIBRARY', shell, path], stdin=subprocess.DEVNULL, capture_output=True, timeout=15)
        first_err = result.stderr.decode().splitlines()[:1]
        print(release, name, result.returncode, repr(result.stdout), repr(first_err[0] if first_err else ''), sep='\t')
        if release == '8.4.20':
            assert result.returncode == 1 and ('bad option "ensemble"' in first_err[0] or 'invalid command name "dict"' in first_err[0]), (release, name, first_err)
        elif release == '8.5.19' and name.endswith('-parameters'):
            assert result.returncode == 1 and '-parameters' in first_err[0], (release, name, first_err)
        elif 'control' in name:
            assert (result.returncode, result.stdout, result.stderr) == (0, b'x\n', b''), (release, name, result)
        else:
            assert result.returncode == 1 and b'unknown or ambiguous subcommand' in result.stderr, (release, name, result)
