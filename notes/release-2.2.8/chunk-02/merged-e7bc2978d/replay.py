"""Replay the issues of PR #3661: python3 replay.py BIN. Needs tclsh8.6 with Tcllib 2.0 in TCLLIBPATH.

Each D row is an issue, a script and the names W210 must report. tclsh says whether the script fails
on an unset variable, so a wrong row shows. Each M row is compared before and after `tcl opt`."""
import collections, re, subprocess, sys, tempfile, os
T = 'package require tcltest\nnamespace import ::tcltest::*\n'
H = 'proc h n {upvar 1 $n v; set v 1}\n'
Q = lambda body: 'proc p {} {%s}\np' % body
D = [
 (3083, Q('puts [list [info exists zz]]'), ''), (3083, Q('set r [list [info exists zz]]'), ''),
 (3099, 'proc run {} {set cmd set; $cmd absent 1; puts $absent}\nrun', ''),
 (3118, T + 'if {1} {test first {} -body {set x 1} -result 1}\ntest later {} -body {puts $x}', ''),
 (3118, T + 'if {0} {test first {} -body {set x 1} -result 1}\ntest later {} -body {puts $x}', 'x'),
 (3118, T + 'if {1} {test first {} -body {set x 1} -result 1}\nunset x\ntest later {} -body {puts $x}', 'x'),
 (3124, 'upvar 0 target alias; puts [list [set alias 7] $target]', ''),
 (3124, Q('set n 0; upvar 0 target alias; puts [list [set alias 7] $target]'), ''),
 (3124, Q('upvar 0 target alias; set r [list [set alias 7] $target]'), ''),
 (3124, Q('upvar 0 target alias; return [list [set alias 7] $target]'), ''),
 (3124, Q('upvar 0 target alias; foreach i 1 {puts [list [incr alias 7] $target]}'), ''),
 (3124, Q('upvar 0 target alias; if 1 {puts "[append alias 7] $target"}'), ''),
 (3124, Q('upvar 0 target alias; puts [expr {[set alias 7] + $target}]'), ''),
 (3124, Q('upvar 0 target alias; if {[set alias 7] && $target} {puts a}'), ''),
 (3124, Q('upvar 0 target a; upvar 0 a alias; puts [list [set alias 7] $target]'), ''),
 (3124, Q('upvar 0 target(k) alias; puts [list [set alias 7] $target(k)]'), ''),
 (3124, Q('upvar 0 target a; upvar 0 target b; puts [list [set a 7] $b $target]'), ''),
 (3125, 'proc p {} {\nrename set myset\nputs [list [myset x 1] $x]\n}\np', ''),
 (3125, Q('interp alias {} mys {} set; puts [list [mys x 1] $x]'), ''),
 (3126, Q('expr {$x + [set x 1]}'), 'x'), (3126, Q('puts [list $x [gets stdin x]]'), 'x'),
 (3126, Q('puts [list $x [regexp a a x]]'), 'x'), (3126, Q('puts [list $x [lassign 1 x]]'), 'x'),
 (3126, Q('puts [list $x [catch {error a} x]]'), 'x'), (3126, Q('while {$z && [set z 1]} {}'), 'z'),
 (3126, Q('if {$x && [set x 1]} {}'), 'x'), (3126, Q('expr {$x ? [set x 1] : 0}'), 'x'),
 (3126, Q('foreach v [list $k [set k 1]] {}'), 'k'),
 (3126, Q('upvar 0 t a; set t 1; unset a; puts $t'), 't'),
 (3142, 'proc Make {} {set c set; $c absent 1}\nMake\nputs $absent', 'absent'),
 (3142, 'proc Run {args} {eval $args}\nRun set absent 1\nputs $absent', 'absent'),
 (3143, T + 'test t1 {d} -body {regexp {a} a m(1); puts $m(2)}', 'm(2)'),
 (3148, 'proc Make {} {uplevel 1 {set absent 1}}\ncatch {Make}\nputs $absent', ''),
 (3148, 'package require tcltest\nproc Make {} {eval "set ::absent 1"}\nif {1} {Make}\nputs $absent', ''),
 (3148, 'proc Make {} {apply {{} {set ::absent 1}}}\nMake\nputs $absent', ''),
 (3148, 'proc Make {} {uplevel 1 {set absent 1}}\nforeach i 1 {Make}\nputs $absent', ''),
 (3148, 'proc Make {} {uplevel 1 {set absent 1}}\nswitch a {a {Make}}\nputs $absent', ''),
 (3152, 'proc p {} {\nfor {set it 0} {$it < 2} {incr it} {\nputs [incr a($k)]\nset k 1\n}\n}\np', 'k'),
 (3152, Q('set key a\nputs [list [incr cnt($key)] $x]'), 'x'),
 (3152, Q('while 1 {puts [set a($k) 1]; set k 1; break}'), 'k'),
 (3152, Q('set key a; foreach i {1 2} {puts [list $x [incr cnt($key)]]; set x 1}'), 'x'),
 (3152, 'foreach i {1 2} {puts [append a($k) 1]; set k 1}', 'k'),
 (3152, Q('foreach i {1 2} {puts [lappend a($k) 1]; set k 1}'), 'k'),
 (3152, Q('foreach i {1 2} {puts [dict set a($k) b 1]; set k 1}'), 'k'),
 (3228, 'proc bind {c v x} {\nupvar $v out\nif {$c} {set out $x} else {error bad}\n}\nproc use {} {\nbind 1 got 5\nreturn $got\n}\nputs [use]', ''),
 (3228, 'proc parserange {range startvar endvar} {\nupvar $startvar start $endvar end\nset rangelist [split $range :]\nswitch -- [llength $rangelist] {\n1 {set start $range; set end $range}\n2 {foreach {start end} $rangelist break}\ndefault {error "bad range"}\n}\n}\nproc fetch {range} {\nparserange $range start end\nreturn "$start:$end"\n}\nputs [fetch 1:2]', ''),
 (3270, 'proc h {l} {foreach n $l {upvar 1 $n v; set v 1}}\nproc q {} {h {a b}; puts $c}\nq', 'c'),
 (3270, 'proc h {l} {foreach n $l {upvar 1 $n v; set v 1}}\nproc q {} {h {a b}; puts $a}\nq', ''),
 (3274, 'rename info add\nproc p {} {\nadd exists x\n}\np', ''),
 (3275, 'try {puts x} on ok {} {set a 1}\nputs $a', ''),
 (3275, Q('try {puts x} on ok {} {set a 1}; puts $a'), ''),
 (3275, H + 'try {puts x} on ok {} {h a}\nputs $a', ''),
 (3275, 'try {puts x} on error {} {set a 1}\nputs $a', 'a'),
 (3279, H + 'catch {while {1} {foreach i {1} {return}}; h a}\nputs $a', 'a'),
 (3279, H + 'catch {try {while {1} {return}} on error {} {}; h a}\nputs $a', 'a'),
 (3279, H + 'catch {while {1} {foreach j {1} {break}; break}; h a}\nputs $a', ''),
 (3280, H + 'catch {for {return} {1} {} {h a; break}}\nputs $a', 'a'),
 (3280, H + 'catch {try {h a; error x} on error {} {return} finally {unset a}}\nputs $a', 'a'),
 (3280, H + 'catch {try {error x} on error {} {return} finally {h a}}\nputs $a', ''),
 (3288, 'package require tcltest\nset x 1\n::tcltest::test s d -body {unset x}\n::tcltest::test t d -body {puts $x}', 'x'),
 (3288, 'package require tcltest\nset ::x 1\n::tcltest::test s d -setup {unset ::x} -body {}\n::tcltest::test t d -body {puts $x}', 'x'),
 (3288, 'package require tcltest\nset x 1\n::tcltest::test s d -body {} -cleanup {unset x}\n::tcltest::test t d -body {puts $x}', 'x'),
 (3288, 'package require tcltest\nset x 1\n::tcltest::test s d -body {unset x; set x 2}\n::tcltest::test t d -body {puts $x}', ''),
 (3288, 'package require tcltest\nset argc 1; set x 1; if {$argc} {unset x}\n::tcltest::test t d -body {puts $x}', 'x'),
 (3470, 'proc bad {} { error no }\nproc h {n} { bad; upvar 1 $n v; set v 1 }\nproc p {} {\ncatch {h a}\nputs $a\n}\np', 'a'),
 (3470, 'proc h {n m} { upvar 1 $n v; set v 1 }\nproc p {} {\ncatch {h a [error x]}\nputs $a\n}\np', 'a'),
 (3535, 'proc load path {\nset f [open $path]\ntry {\nset data [read $f]\n} finally {\nclose $f\n}\nputs [string length $data]\n}\nload /etc/hostname', ''),
 (3535, Q('try {puts x} on ok {} {set a 1} finally {puts b}; puts $a'), ''),
 (3535, Q('try {try {set a 1} finally {puts b}} finally {puts c}; puts $a'), ''),
 (3535, Q('foreach i {1 2} {try {set a 1} finally {puts b}; puts $a}'), ''),
 (3535, Q('try {error x; set a 1} finally {puts $a}'), 'a'),
 (3541, 'proc t {args} {if {[lindex $args 0] eq "get"} {return Command}; uplevel 1 [lindex $args end]}\nproc p {t} {\n$t walk root n {\nswitch -exact -- [$t get $n type] {\nCommand {\nset cmdname [$t get $n text]\nputs $cmdname\n}\n}\n}\n}', ''),
 (3559, 'proc q {x} {\ncatch {set p 1; if {$x} {puts a}}\nlist $p\n}\nq 1', ''),
 (3559, 'proc q {x} {\ncatch {set p 1; if {$x} {puts [string length a]}} e\nlist $p\n}\nq 1', ''),
 (3559, 'proc q {x} {\ncatch {set p 1; while {$x} {puts a; break}}\nlist $p\n}\nq 1', ''),
 (3559, 'proc q {x} {\ncatch {set p 1; foreach q $x {puts $q}}\nlist $p\n}\nq 1', ''),
 (3559, 'proc clock x {}\nproc q {x} {\ncatch {set p 1; if {$x} {puts [clock a]}} e\nlist $p\n}\nq 1', ''),
 (3644, 'proc p {} { if {[info exists y]} {puts $y}; return }\nforeach n {q r} { proc $n {} {return 1} }\np', ''),
]
# What is known to stay wrong: the last form of #3126.
OPEN = [
 (3126, 'proc t {args} {upvar 1 x x; unset x}\nproc p {} {trace add variable x write t; set x 1; puts $x}\np', 'x'),
]
M = [(3400, Q(b)) for b in (
 'set a\\ b 5; set c 6; set d [expr {${a b}+$c}]; puts $d', 'set {a b} 4; puts [incr a\\ b]; puts ${a b}',
 'set {a b} 1; if {[catch {error q} a\\ b]} {puts ${a b}}', 'set {a b} 1; append {a b} c; puts ${a b}',
 'set a\\-b 5; set c 6; puts [expr {${a-b}+$c}]', 'set {a.b} 4; incr a\\.b; puts ${a.b}',
 'set {a b} 1; foreach a\\ b {2 3} {}; puts ${a b}', 'set a\\{b [expr {1+2}]; puts [set a\\{b]')]
M += [(3401, 'proc p {} {\nset n 8\ncatch {upvar 0 n L1; set L1 6; eval {set z 3}} m\nputs $n\n}\np')]
M += [(3401, 'set g 3\ncatch {%s}\nset z 5\nputs $g' % l) for l in ('upvar #0 g z', 'upvar 0 g z', 'upvar 0 ::g z', 'namespace upvar :: g z')]
M += [(3401, 'set g 3\nputs [catch {upvar #0 g z}]\nset z 5\nputs $g'), (3401, 'set c 0\ncatch {upvar 0 c k}\nset k 45\nputs $c')]
M += [(3506, Q('set i 0\nsubst %s\nputs $i' % t)) for t in ('"\\[set i 7]"', '"x \\[set i 7]"', '"x {\\[set i 7]}"', '"\\x5bset i 7]"', '\\[set\\ i\\ 7]')]
M += [
 (3514, 'package require cmdline\n' + Q('set args {-v file}; cmdline::getopt args {v} opt val; puts $opt')),
 (3514, 'package require cmdline\n' + Q('set args {-v file}; array set o [cmdline::getoptions args {{v ""}}]; puts $o(v); puts $args')),
 (3514, 'package require asn\n' + Q('set d [::asn::asnBitString 101]; set b 1; ::asn::asnGetBitString d b; puts $b')),
 (3514, 'package require math::bignum\n' + Q('set n [math::bignum::fromstr 0]; math::bignum::setbit n 3; puts [math::bignum::tostr $n]')),
 (3514, 'package require math::linearalgebra\n' + Q('set m {{1 2} {3 4}}; math::linearalgebra::swaprows m 0 1; puts $m')),
 (3514, 'package require html\n' + Q('set b 1; html::extractParam {a="7"} a b; puts $b')),
]

A = 'when CLIENT_ACCEPTED { set %s a1 }\nwhen HTTP_REQUEST { %s }\n'
IRULE = [(3397, A % ('v', r)) for r in ('upvar 0 v w; log local0. $w', 'set n v; log local0. [set $n]', 'log local0. [info vars]')]
IRULE += [(3397, A % ('v(k)', 'log local0. [array %s v]' % r)) for r in ('get', 'names', 'size', 'exists')]
R = 'when %s {\n    log local0. $v\n}\n'
S = 'when HTTP_REQUEST {\n    set v 1\n}\n'
P = 'when CLIENT_ACCEPTED priority %d {\n    %s\n}\n'
IREAD = [
 (3413, R % 'CLIENT_ACCEPTED' + S + R % 'HTTP_RESPONSE', [2]),
 (3413, R % 'CLIENT_ACCEPTED' + S, [2]),
 (3413, S + R % 'HTTP_RESPONSE', []),
 (3413, P % (100, 'log local0. $v') + P % (200, 'set v 1') + P % (300, 'log local0. $v'), [2]),
]

def call(binary, *args):
    return subprocess.run([binary, *args], capture_output=True, text=True, timeout=60)

def tclsh(script):
    with tempfile.NamedTemporaryFile('w', suffix='.tcl') as f:
        f.write(script + '\n'); f.flush()
        r = subprocess.run(['tclsh8.6', f.name], capture_output=True, text=True, timeout=20, stdin=subprocess.DEVNULL)
    return r.stdout, (r.stderr.splitlines() or [''])[0]

def w210(binary, script, dialect='tcl8.6'):
    out = call(binary, 'diag', '--enable', 'W210', '--dialect', dialect, '--source', script)
    assert 'diagnostics=' in out.stderr, out.stderr[:300]
    return re.findall(r"^<inline[^>]*>:(\d+):(\d+): \w+ +W210 +Variable '([^']*)'", out.stdout, re.M)

def irules(binary, bad):
    """The iRules cases. Their right answers come from the event order and from James's rule for #3453."""
    def check(n, right, what):
        bad[n] += not right
        print(n, 'irule', 'ok ' if right else 'BAD', repr(what)[:150])
    diag = lambda s: call(binary, 'diag', '--dialect', 'f5-irules', '--source', s).stdout
    opt = lambda *a: call(binary, 'opt', '--profile', 'full', '--dialect', 'f5-irules', *a)
    for n, script in IRULE:
        check(n, 'W211' not in diag(script), script)
        check(n, 'set v' in opt('--source', script).stdout, script)
    for n, script, lines in IREAD:
        got = [int(x) for x in re.findall(r'^<inline[^>]*>:(\d+):\d+: \w+ +W210', diag(script), re.M)]
        check(n, got == lines and (script.count('$v') < 2 or 'W211' not in diag(script)), (got, script))
    with tempfile.TemporaryDirectory() as d:
        os.mkdir(d + '/reads'); os.mkdir(d + '/other')
        for name, text in (('a.irul', 'when HTTP_REQUEST { set mode a }\n'),
                           ('reads/b.irul', 'when HTTP_RESPONSE { log local0. $mode }\n'),
                           ('other/c.irul', 'when HTTP_RESPONSE { log local0. $host }\n'),
                           ('bigip.conf', 'ltm rule /Common/b {\nwhen HTTP_RESPONSE { log local0. $mode }\n}\n')):
            open(d + '/' + name, 'w').write(text)
        alone = opt(d + '/a.irul').stdout
        check(3453, 'set mode a' in alone and 'without access to all iRules' in alone, 'one file: kept, with a comment')
        out = opt('--all-irules', d + '/reads', d + '/a.irul').stdout
        check(3453, 'set mode a' in out and 'O126' not in out, 'all iRules, one reads it: kept')
        out = opt('--all-irules', d + '/bigip.conf', d + '/a.irul').stdout
        check(3453, 'set mode a' in out and 'O126' not in out, 'a configuration whose iRule reads it: kept')
        out = opt('--all-irules', d + '/other', d + '/a.irul').stdout
        check(3453, 'set mode a' not in out and out, 'all iRules, none reads it: removed')

def main():
    binary = sys.argv[1]
    bad = collections.Counter()
    print(call(binary, '--version').stdout.strip())
    for rows, known in ((D, False), (OPEN, True)):
        for n, script, want in rows:
            out, err = tclsh(script)
            unset = re.search(r'can\'t read "', out + err)
            if n != 3541 and bool(unset) != bool(want):
                bad[n] += 1; print(n, 'ROW WRONG', repr(script), out[-200:], err)
            for dialect in ('tcl8.6', 'tcl9.0'):
                got = w210(binary, script, dialect)
                right = [g[2] for g in got] == want.split()
                bad[n] += not right and not known
                if not right or dialect == 'tcl8.6':
                    print(n, dialect, 'ok ' if right else 'OPEN' if known else 'BAD', got, 'want', want or '-', repr(script[-60:]))
    for n, script in M:
        text = call(binary, 'opt', '--profile', 'full', '--dialect', 'tcl8.6', '--source', script).stdout
        before, after = tclsh(script), tclsh(text)
        right = before == after and not before[1]
        bad[n] += not right
        print(n, 'ok ' if right else 'BAD', before, '' if right else (after, text))
    irules(binary, bad)
    print('wrong:', {n: c for n, c in bad.items() if c} or 'none')

if __name__ == '__main__':
    main()
