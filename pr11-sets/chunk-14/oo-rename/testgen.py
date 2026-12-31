"""tcltest files for renlib.py: constraints `net` and `web`, match modes, test names, helper procedures, variables.

usage: testgen.py SERVER VERSION[,VERSION] [REGEX]     (VERSION 8.6: dialect tcl8.6; 9.0, 9.1: dialect tcl9.0)
The whole output is compared: the lists of passed, skipped and failed tests, and the totals.
"""
import re
from renlib import add,main,NEW

REQ='package require tcltest 2\n'
IMP='namespace import -force ::tcltest::*\n'
SHOW='::tcltest::configure -verbose {pass body skip error}\n'
SRC='source [file join [file dirname [info script]] %s]\n'
HEAD=REQ+IMP+SHOW
END='::tcltest::cleanupTests\n'

def layouts(define,use):
    """The same program in one file, in two, and in a namespace. `define` and `use` are script texts."""
    inner=lambda s:''.join(' '+l+'\n' for l in s.strip('\n').split('\n'))
    yield 'one',HEAD+define+use+END
    yield 'lib','--- lib.tcl\n'+define+'--- main.tcl\n'+HEAD+SRC%'lib.tcl'+use+END
    yield 'use','--- a.test\n'+use+'--- main.tcl\n'+HEAD+define+SRC%'a.test'+END
    yield 'both','--- lib.tcl\n'+define+'--- a.test\n'+use+'--- main.tcl\n'+HEAD+SRC%'lib.tcl'+SRC%'a.test'+END
    yield 'nse',REQ+SHOW+'namespace eval ::ex {\n namespace import -force ::tcltest::*\n'+inner(define)+inner(use)+'}\n'+END
    yield 'self','--- lib.tcl\n'+define+'--- a.test\n'+REQ+IMP+SRC%'lib.tcl'+use+END+'--- main.tcl\n'+REQ+SHOW+SRC%'a.test'

# Constraints. Every program also has a test that must be skipped and one that must run.
CD={
'plain':'testConstraint net 1','brace':'testConstraint {net} [expr {1 > 0}]','quote':'testConstraint "net" 1','qual':'::tcltest::testConstraint net 1','if':'if {1} {testConstraint net 1} else {testConstraint net 0}','catch':'testConstraint net [catch {error x}]',
'arr':'set ::tcltest::testConstraints(net) 1','arrset':'array set ::tcltest::testConstraints {net 1}','loop':'foreach c {net other} {testConstraint $c 1}','proc':'proc need {c} {testConstraint $c 1}\nneed net','evall':'eval [list testConstraint net 1]','evals':'eval "testConstraint net 1"','exp':'testConstraint {*}{net 1}',
'conf':'::tcltest::configure -constraints net','confl':'::tcltest::configure -constraints [list net other]','limit':'::tcltest::configure -constraints {net other} -limitconstraints 1','init':'::tcltest::ConstraintInitializer net {expr 1}\ntestConstraint net','twice':'testConstraint net 0\ntestConstraint net 1',
'var':'set c net\ntestConstraint $c 1','alias':'interp alias {} tc {} ::tcltest::testConstraint\ntc net 1','dict':'dict for {c v} {net 1 other 1} {testConstraint $c $v}','lib':'proc setup {} {testConstraint net 1}\nsetup',
}
CU={
'opt':'test a-1 d -constraints net -body {set x 1} -result 1','brace':'test a-1 d -constraints {net} -body {set x 1} -result 1','two':'test a-1 d -constraints {net other} -body {set x 1} -result 1','not':'test a-1 d -constraints {!net} -body {set x 1} -result 1','or':'test a-1 d -constraints {web || net} -body {set x 1} -result 1','and':'test a-1 d -constraints {net&&!web} -body {set x 1} -result 1',
'dollar':'test a-1 d -constraints {$net && !$web} -body {set x 1} -result 1','old':'test a-1 d net {set x 1} 1','old2':'test a-1 d {net other} {\n set x 1\n} 1','list':'test a-1 d -constraints [list net other] -body {set x 1} -result 1','var':'set need net\ntest a-1 d -constraints $need -body {set x 1} -result 1','opts':'set opts {-constraints net -result 1}\ntest a-1 d -body {set x 1} {*}$opts',
'multi':'test a-1 d -constraints {\n net\n other\n} -body {\n set x 1\n} -result 1','ask':'if {[testConstraint net]} {\n test a-1 d -body {set x 1} -result 1\n}','askq':'if {![::tcltest::testConstraint net]} {puts no}','read':'if {$::tcltest::testConstraints(net)} {puts yes}','exists':'puts [info exists ::tcltest::testConstraints(net)]',
'body':'test a-1 d -body {testConstraint net} -result 1','wrap':'proc t {n c b r} {test $n d -constraints $c -body $b -result $r}\nt a-1 net {set x 1} 1','wrapargs':'proc t {n args} {test $n d {*}$args}\nt a-1 -constraints net -body {set x 1} -result 1','loop':'foreach {n c} {1 net 2 web} {test a-$n d -constraints $c -body {set x 1} -result 1}','loop2':'foreach n {1 2} {test a-$n d -constraints net -body {set x 1} -result 1}',
'same':'proc net {} {return p}\nset net 5\ntest net-1 {net here} -constraints net -body {puts net; list [net] $net} -match glob -result {p 5}','qual':'::tcltest::test a-1 d -constraints net -body {set x 1} -result 1','bodytext':'test a-1 {the net} -constraints other -body {set x net} -result net','quote':'test a-1 d -constraints "net other" -body {set x 1} -result 1','append':'set need other\nlappend need net\ntest a-1 d -constraints $need -body {set x 1} -result 1',
'derive':'testConstraint both [expr {[testConstraint net] && [testConstraint other]}]\ntest a-1 d -constraints both -body {set x 1} -result 1',
}
BASE='testConstraint other 1\ntestConstraint web 0\n'
CTAIL='test z-1 d -constraints web -body {set x 1} -result 1\ntest z-2 d -constraints {net other} -body {set x 2} -result 2\n'
full={'one','lib','both'}
for d,dt in CD.items():
    for u,ut in CU.items():
        for l,t in layouts(BASE+dt+'\n',ut+'\n'+CTAIL):
            if l in full or d=='plain' or u=='opt': add(f'c{l}.{d}.{u}',t,'net web')
LIM='{argv0}'
add('cx.argv','--- a.test\n'+HEAD+'test a-1 d -constraints net -body {set x 1} -result 1\n'+END+'--- main.tcl\nset argv {-constraints net}\nset argc 2\n'+SRC%'a.test','net')
add('cx.exec','--- a.test\n'+HEAD+'test a-1 d -constraints net -body {set x 1} -result 1\n'+END+'--- main.tcl\nputs [exec [info nameofexecutable] [file join [file dirname [info script]] a.test] -constraints net]\n','net')
add('cx.all','--- a.test\n'+REQ+IMP+'testConstraint net 1\ntest a-1 d -constraints net -body {set x 1} -result 1\n'+END+'--- b.test\n'+REQ+IMP+'testConstraint net 1\ntest b-1 d -constraints net -body {set x 1} -result 1\n'+END+'--- main.tcl\n'+HEAD+'configure -singleproc 1 -testdir [file dirname [file normalize [info script]]]\nrunAllTests\n','net a-1')
add('cx.all2','--- a.test\n'+REQ+IMP+'test a-1 d -constraints net -body {set x 1} -result 1\n'+END+'--- main.tcl\n'+HEAD+'testConstraint net 1\nconfigure -singleproc 1 -testdir [file dirname [file normalize [info script]]]\nrunAllTests\n','net a-1')

# Match modes `near`; `cmp` compares.
MD={
'plain':'proc cmp {want got} {expr {[string trim $got] eq $want}}\ncustomMatch near cmp','list':'proc cmp {n want got} {expr {abs($got-$want) <= $n}}\ncustomMatch near [list cmp 1]','brace':'proc cmp {n want got} {expr {abs($got-$want) <= $n}}\ncustomMatch near {cmp 1}','apply':'customMatch near {apply {{want got} {expr {$got == $want}}}}','qual':'proc cmp {want got} {expr {$got == $want}}\n::tcltest::customMatch near ::cmp','code':'proc cmp {want got} {expr {$got == $want}}\ncustomMatch near [namespace code cmp]',
'loop':'proc cmp {want got} {expr {$got == $want}}\nforeach m {near far} {customMatch $m cmp}','var':'proc cmp {want got} {expr {$got == $want}}\nset m near\ncustomMatch $m cmp','proc':'proc cmp {want got} {expr {$got == $want}}\nproc mode {n c} {customMatch $n $c}\nmode near cmp','evall':'proc cmp {want got} {expr {$got == $want}}\neval [list customMatch near cmp]','builtin':'customMatch near {string match}','two':'proc cmp {want got} {expr {$got == $want}}\ncustomMatch near cmp\ncustomMatch far cmp',
}
MU={
'opt':'test a-1 d -match near -body {set x 1} -result 1','brace':'test a-1 d -body {set x 1} -result 1 -match {near}','quote':'test a-1 d -body {set x 1} -match "near" -result 1','var':'set how near\ntest a-1 d -match $how -body {set x 1} -result 1','opts':'set o {-match near}\ntest a-1 d {*}$o -body {set x 1} -result 1','wrap':'proc t {n m b r} {test $n d -match $m -body $b -result $r}\nt a-1 near {set x 1} 1','wrapargs':'proc t {n args} {test $n d {*}$args}\nt a-1 -match near -body {set x 1} -result 1',
'loop':'foreach m {near exact} {test a-$m d -match $m -body {set x 1} -result 1}','fail':'test a-1 {near miss} -match near -body {set x 1} -result 5','qual':'::tcltest::test a-1 d -match near -body {set x 1} -result 1','again':'customMatch near {string match}\ntest a-1 d -match near -body {set x 1} -result 1','glob':'test a-1 d -match glob -body {set x near} -result n*',
}
for d,dt in MD.items():
    for u,ut in MU.items():
        for l,t in layouts(dt+'\n',ut+'\ntest z-1 d -body {set x 1} -match near -result 1\n'):
            if l!='nse' or d not in('plain','list','brace','loop','var','proc','evall','two'): add(f'm{l}.{d}.{u}',t,'near'+(' cmp' if 'cmp' in dt else ''))

# Test names.
ND={
'plain':'test a-1 d -body {set x 1} -result 1','old':'test a-1 d {set x 1} 1','twice':'test a-1 d {set x 1} 1\ntest a-1 e {set x 2} 2','skip':'configure -skip a-1\ntest a-1 d {set x 1} 1','skipg':'configure -skip {a-*}\ntest a-1 d {set x 1} 1','match':'configure -match {a-1 b-*}\ntest a-1 d {set x 1} 1','matchg':'::tcltest::configure -match a-*\ntest a-1 d {set x 1} 1','fn':'::tcltest::skip a-1\ntest a-1 d {set x 1} 1','fnm':'match {a-1}\ntest a-1 d {set x 1} 1',
'var':'set no a-1\nconfigure -skip $no\ntest a-1 d {set x 1} 1','lapp':'configure -skip [concat [configure -skip] a-1]\ntest a-1 d {set x 1} 1','loop':'foreach n {a-1 a-2} {test $n d {set x 1} 1}','held':'set n a-1\ntest $n d {set x 1} 1','text':'test a-1 {see a-1} {set x a-1} a-1','brace':'test {a-1} d {set x 1} 1','quote':'test "a-1" d {set x 1} 1','wrap':'proc t {n b r} {test $n d $b $r}\nt a-1 {set x 1} 1','con':'testConstraint a-1 1\ntest a-1 d -constraints other -body {set x 1} -result 1',
'fail':'test a-1 d {set x 1} 2','nsv':'set ::tcltest::skip a-1\ntest a-1 d {set x 1} 1','trace':'test a-1 d {lindex [info level 1] 1} a-1','makef':'test a-1 d -setup {set f [makeFile {} a-1.txt]} -body {file tail $f} -cleanup {removeFile a-1.txt} -result a-1.txt',
}
for d,dt in ND.items():
    for l,t in layouts('testConstraint other 1\n',dt+'\ntest b-1 d {set x 2} 2\ntest c-1 d {set x 3} 3\n'): add(f'n{l}.{d}',t,'a-1 b-1')

# A helper procedure `mk` (and `rm`) that tests call, and a variable `val` that they share.
HD={'plain':'proc mk {{n 1}} {return $n}\nproc rm {args} {puts rm}','nsq':'namespace eval h {proc mk {{n 1}} {return $n}; proc rm {args} {puts rm}; namespace export mk rm}\nnamespace import -force h::*','late':'proc rm {args} {puts rm}\nif {[info commands mk] eq {}} {proc mk {{n 1}} {return $n}}','setup':'proc rm {args} {puts rm}\ntest s-1 d -setup {proc mk {{n 1}} {return $n}} -body {mk 4} -result 4'}
HU={
'body':'test a-1 d -body {mk 1} -result 1','setup':'test a-1 d -setup {set v [mk 1]} -body {set v} -cleanup {rm $v; unset v} -result 1','cleanup':'test a-1 d -body {set v 1} -cleanup {mk; rm} -result 1','res':'test a-1 d -body {set v 1} -result [mk 1]','old':'test a-1 d {mk 1} 1','old2':'test a-1 d {\n set x [mk 1]\n set x\n} [mk 1]','quote':'test a-1 d -body "mk 1" -result 1','list':'test a-1 d -body [list mk 1] -result 1',
'var':'set b {mk 1}\ntest a-1 d -body $b -result 1','opts':'set o {-setup {mk 1} -cleanup rm}\ntest a-1 d -body {set v 1} -result 1 {*}$o','word':'test a-1 d -setup mk -body {set v 1} -cleanup rm -result 1','wrap':'proc t {n b r} {test $n d -body $b -result $r}\nt a-1 {mk 1} 1','wrapargs':'proc t {n args} {test $n d {*}$args}\nt a-1 -setup {mk} -body {mk 1} -result 1','loop':'foreach {n b} {1 {mk 1} 2 {mk 1}} {test a-$n d -body $b -result 1}',
'con':'testConstraint net [mk 1]\ntest a-1 d -constraints net -body {set x 1} -result 1','conx':'test a-1 d -constraints {[mk 1]} -body {set x 1} -result 1','cm':'customMatch near [list mk]\ntest a-1 d -body {catch {mk 1}} -match exact -result 0','rename':'test a-1 d -body {mk 1} -cleanup {rename mk {}} -result 1','info':'test a-1 d -body {info commands mk} -result mk','err':'test a-1 d -body {mk 1 2} -returnCodes error -result {wrong # args: should be "mk ?n?"}','errg':'test a-1 d -body {mk 1 2} -returnCodes 1 -match glob -result {*mk*}',
'out':'test a-1 d -body {puts [mk 1]} -output 1\\n -result {}','slave':'test a-1 d -setup {interp create i; interp alias i mk {} mk} -body {i eval {mk 1}} -cleanup {interp delete i} -result 1','file':'test a-1 d -setup {set f [makeFile {set q [mk 1]} s.tcl]} -body {source $f; set q} -cleanup {removeFile s.tcl} -result 1','load':'configure -load {proc mk2 {} {mk 1}}\nloadTestedCommands\ntest a-1 d -body {mk2} -result 1','after':'test a-1 d -body {after 0 {set r [mk 1]}; vwait r; set r} -result 1','redef':'test a-1 d -setup {proc mk {{n 1}} {return $n$n}} -body {mk 1} -result 11','subst':'test a-1 d -body [subst {mk [expr 1]}] -result 1',
'lam':'test a-1 d -body {apply {{} {mk 1}}} -result 1','unames':'test mk-1 {mk does} -body {set x mk} -result mk','if':'if {[mk 1]} {test a-1 d -body {mk 1} -result 1}',
}
for d,dt in HD.items():
    for u,ut in HU.items():
        for l,t in layouts(dt+'\n',ut+'\ntest z-1 d -body {catch {mk 7} r; set r} -match glob -result *\n'):
            if l=='nse' and (d in('nsq','late') or u in('load','cm','file','slave','after')): continue
            add(f'h{l}.{d}.{u}',t,'mk rm')
VU={
'setup':'test a-1 d -setup {set val 1} -body {incr val} -cleanup {unset val} -result 2','global':'set val 1\ntest a-1 d -body {set val} -result 1','next':'test a-1 d -setup {set val 1} -body {set val} -result 1\ntest a-2 d -body {incr val} -result 2','old':'set val 1\ntest a-1 d {set val} 1','res':'set val 1\ntest a-1 d -body {set x 1} -result $val','quote':'set val 1\ntest a-1 d -body "set x $val" -result 1','proc':'set val 1\nproc g {} {global val; return $val}\ntest a-1 d -body {g} -result 1','procset':'proc g {} {set ::val 3}\ntest a-1 d -setup g -body {set val} -cleanup {unset val} -result 3',
'up':'proc g {n} {upvar 1 $n x; set x 3}\ntest a-1 d -setup {g val} -body {set val} -cleanup {unset -nocomplain val} -result 3','list':'set val 1\ntest a-1 d -body [list set val] -result 1','str':'set b {set val 1}\ntest a-1 d -body $b -result 1','loop':'foreach val {1 2} {test a-$val d -body {expr {$val > 0}} -result 1}','opts':'set o {-setup {set val 1}}\ntest a-1 d {*}$o -body {set val} -result 1','wrap':'proc t {n b r} {uplevel 1 [list test $n d -body $b -result $r]}\nset val 1\nt a-1 {set val} 1','trace':'test a-1 d -setup {set val 0; trace add variable val write {apply {args {puts tr}}}} -body {incr val} -cleanup {unset val} -result 1','arr':'test a-1 d -setup {array set val {a 1}} -body {set val(a)} -cleanup {array unset val} -result 1','ex':'set val 1\ntest a-1 d -body {info exists val} -result 1','names':'test a-1 d -setup {set val 1} -body {llength [info vars val]} -result 1','vwait':'test a-1 d -body {after 0 {set val 1}; vwait val; set val} -result 1','con':'set val 1\ntestConstraint net $val\ntest a-1 d -constraints net -body {set val} -result 1',
}
for u,ut in VU.items():
    for l,t in layouts('set other 1\n',ut+'\ntest z-1 d -body {info exists val} -match glob -result *\n'):
        if l!='nse' or u not in('up','vwait','procset'): add(f'v{l}.{u}',t,'val')

# Names built at run time: an accepted limit.
RT={'c':'testConstraint [string cat n et] 1\ntest a-1 d -constraints net -body {set x 1} -result 1','c2':'testConstraint net 1\nset p n\ntest a-1 d -constraints ${p}et -body {set x 1} -result 1','m':'customMatch near {string match}\ntest a-1 d -match [join {ne ar} {}] -body {set x 1} -result 1','h':'proc mk {} {return 1}\nset p m\ntest a-1 d -body "${p}k" -result 1','n':'configure -skip [join {a 1} -]\ntest a-1 d {set x 1} 1'}
for n,t in RT.items(): add(f'rt.{n}',HEAD+t+'\n'+END,'net near mk a-1')

def new_names(files,word):
    """(label, new name): a free one, and one that is taken."""
    text='\n'.join(files.values())
    yield 'free','q-7' if '-' in word else 'zfresh'
    for t in {'net':'web other unix','web':'net','near':'glob','a-1':'b-1','mk':'rm','rm':'mk','cmp':'near','val':'other'}.get(word,'').split():
        if t in('unix','glob') or re.search(rf'(?<!\w){t}(?!\w)',text): yield 'taken',t; break
    if word=='net': yield 'predef','unix'
NEW[0]=new_names
if __name__=='__main__': main()
