"""replay.py TCL TCLVM OUT: run the programs of #3425 #3439 #3446 #3451 #3505, original and after `tcl opt --profile full`, and in the TclVM."""
import pathlib, subprocess, sys
T, VM, out = sys.argv[1:]
out = pathlib.Path(out); out.mkdir(parents=True, exist_ok=True)
P = lambda body, call='p': 'proc p {} {\n    ' + '\n    '.join(body) + f'\n}}\n{call}\n'
ALL = '8.4 8.5 8.6 9.0 9.1'.split(); TRY = ALL[2:]
cases = []
def add(n, rows, vs=ALL): cases.extend((n, f'{n}-{i}', s, vs) for i, s in enumerate(rows, sum(c[0] == n for c in cases) + 1))
add(3425, [P(['try {%s} %s' % (b, h), 'puts $m']) for b, h in
    [('set z 1', 'on ok m {}'), ('set z 1', 'on ok m {set y 1}'), ('set z 1', 'on ok {m o} {}'), ('puts a; set z 1', 'on ok m {}'), ('set z 1', 'on ok m {puts $m}')]], TRY)
add(3425, [P(['catch {set z 1} m', 'puts $m'])])
add(3439, [P(['set i 1', 'set arr($i) 1', 'set i 2', 'puts $i$arr(1)'])])
add(3439, [P(['set i 1', w, 'set i 2', 'puts $i[lsort [array names arr]]']) for w in
    ['set arr($i) [list 1]', 'set arr($i) [clock seconds]', 'set arr(a,$i) 1', 'incr arr($i)', 'foreach arr($i) {0 1} {}', 'lappend arr($i) x', 'append arr($i) x']])
add(3439, [P(['set i 1', 'set arr($i) 1', 'incr i', 'puts $i[array names arr]'])])
add(3446, [P(['set v abc', 'set t 0', w, 'set v 5', 'puts $v$t']) for w in
    ['incr t [expr {$v eq "abc"}]', 'incr t [expr {[string length $v] + 1}]', 'foreach q [expr {[string length $v] + 1}] {incr t}',
     'foreach q [list [expr {[string length $v]}]] {incr t}', 'for {set i 0} {$i < 2} {incr i [expr {[string length $v]}]} {}',
     'incr t [string length $v]', 'set t [expr {[string length $v]}]', 'append t [expr {[string length $v]}]', 'lappend t [expr {[string length $v]}]']])
add(3451, [P(['set i 1', w, 'if {[array exists a]} {puts yes} else {puts no}']) for w in
    ['incr a($i)', 'foreach a($i) {5 6} {}', 'catch {foo} a($i)', 'set a($i) 1', 'append a($i) x', 'incr a(1)']])
add(3451, [P(['set i 1', 'set z [lmap a($i) {1 2} {set i}]', 'if {[array exists a]} {puts yes} else {puts no}'])], TRY)
add(3505, ['proc p {line} {return [llength [split $line \\ ]]}\nproc s {x} {return [join $x \\\t]}\nputs [p "a b c"]\nputs [s {a b}]\n'])
add(3505, ['proc id x {return $x}\nproc c {} {return q}\nproc p {} {\n set v b; set {o p} b; set a(k) b\n puts <[id %s%s]>\n puts <[id %s%s][id x]>\n}\np\n' % (w, e, w, e)
    for w in ['b', '$v', '${o p}', '$a(k)', '[c]', ''] for e in ['\\ ', '\\\t']])
add(3505, ['proc id x {return $x}\nproc c {} {return q}\nproc p {} {\n set v b; set {o p} b; set a(k) b\n set r [id %s%s]\n puts [id %s%s]$r|\n}\np\n' % (w, e, w, e)
    for w in ['b', '$v', '${o p}', '$a(k)', '[c]', ''] for e in ['\\ ', '\\\t']])
add(3505, ['proc f {n x} {\n if {$n == 0} {return $x|}\n return [f [expr {$n - 1}] $x\\ ]\n}\nputs [f 3 a]\n'])
def run(c): r = subprocess.run(c, capture_output=True, timeout=60, cwd=out, stdin=subprocess.DEVNULL); return r.stdout, r.returncode != 0
tally, lines = {}, []
for n, name, src, vs in cases:
    f = out / f'{name}.tcl'; f.write_text(src)
    for v in vs:
        want = run([f'tclsh{v}', f.name])
        o = out / 'opt.tmp'; o.write_bytes(run([T, 'opt', '--profile', 'full', '--dialect', 'tcl' + v, f.name])[0])
        for how, got in ('opt', run([f'tclsh{v}', o.name])), ('tclvm', run([VM, '--tcl-version', v, f.name])):
            t = tally.setdefault((n, how), [0, 0]); t[0] += 1; t[1] += got != want
            lines.append(f'{name}.tcl {v} {how} {"match" if got == want else "DIFF"} {want}' + ('' if got == want else f' got {got}'))
    o.unlink()
lines += [f'#{n} {how}: {a} runs, {b} differ' for (n, how), (a, b) in tally.items()]
(out / 'results.txt').write_text('\n'.join(lines) + '\n')
print('\n'.join(l for l in lines if 'DIFF' in l or l[0] == '#'))
