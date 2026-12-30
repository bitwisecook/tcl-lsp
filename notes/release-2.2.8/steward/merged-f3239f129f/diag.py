# i6.py BUILD...: replay of the issues of pull request 6. D: (issue, name, dialect, program, wanted CODE@line, forbidden CODE or CODE@line)
import subprocess,sys,os,re
B=os.path.expanduser(os.environ.get('BIN','~/src/tcl-lsp-steward/bin/'));os.makedirs('/tmp/steward-i6',exist_ok=True)
T='package require tcltest\n';TI=T+'namespace import ::tcltest::*\n';D=[]
def d(i,n,t,w='',f='',v='8.6'):D.append((i,n,v,t,w.split(),f.split()))
L='set l {a b c}\nset i 5\n'
for n,x in {'set':'list [set i 5] [lindex $l $i]','incr':'list [incr i 4] [lindex $l $i]','subst':'subst {[lindex $l $i]}'}.items():d(3171,n,L+x+'\n','W230@3')
d(3171,'ok','set l {a b c}\nset i 5\nlist [set i 1] [lindex $l $i]\n','','W230')
d(3284,'regexp','rename regexp zz\nproc p {} {zz a b m; puts $m}\np\n','W210@2')
d(3284,'regexp ok','rename regexp zz\nproc p {} {if {[zz a a m]} {puts $m}}\np\n','','W210')
d(3284,'unset','rename unset via\nrename via add\nproc p {} {add -nocomplain n; puts $n}\np\n','W210@3')
d(3284,'cond','if {[clock seconds] > 0} {rename incr add}\nproc p {} {puts $n[add n]}\np\n','W210@2')
for n,x in {'data':'proc p {x} { puts $b; puts [if 1 $x] }','sw':'proc p {x} { puts $b; puts [switch a [list a {set b 1}]] }','may':'proc p {c} { puts [if {$c} {set zz 1}]; puts $zz }','if0':'proc p {} { puts [if 0 {regexp a a zz}]$zz }'}.items():d(3404,n,x+'\n','W210@1')
d(3404,'sure','proc p {} { puts [if 1 {set zz 1}]; puts $zz }\n','','W210')
g=lambda b:'proc p {} {\n'+b+'\n}\np\n'
for n,x in {'if':'if {[gets stdin a] >= 0} {eval $a}','while':'while {[gets stdin a] >= 0} {eval $a}','for':'for {} {[gets stdin a] >= 0} {} {eval $a}','set':'set n [gets stdin a]; eval $a','expr':'expr {[gets stdin a] >= 0}; eval $a','catchif':'if {[catch {gets stdin a}]} return; eval $a','setcatch':'set r [catch {gets stdin a}]; eval $a','putcatch':'puts [catch {gets stdin a}]; eval $a','setb':'gets stdin a; if {[set b $a] ne {}} {eval $b}','append':'gets stdin a; set r [append b $a]; eval $b','plain':'gets stdin a; eval $a'}.items():d(3473,n,g(x),'T100@2')
d(3473,'clean',g('if {[gets stdin a] >= 0} {set a list} else {set a list}; eval $a'),'','T100')
for n,x in {'regexp':'regexp {.*} $a b','regexp2':'regexp -- {(.*)} $a -> b','regsub':'regsub x $a {} b','scan':'scan $a %s b','bscan':'binary scan $a a* b'}.items():d(3474,n,g('gets stdin a; '+x+'; eval $b'),'T100@2')
d(3474,'scan d',g('gets stdin a; scan $a %d b; eval $b'),'','T100')
d(3533,'incr','proc p {} {\n    set d [gets stdin]\n    set n 0\n    g $d [incr n 64]\n    puts [expr {$n + 1}]\n}\n','','T100 T101')
d(3548,'t100',T+'::tcltest::test t d -body {\n    set x [gets stdin]\n    eval $x\n}\n','T100@4')
I='interp create c\nproc drop {} {interp delete c}\ndrop\n'
for n,x in {'if':'if 1 {interp eval c {set y 1}}','foreach':'foreach i {1 2} {interp eval c {set y 1}}','while':'while 1 {interp eval c {set y 1}; break}','catch':'catch {interp eval c {set y 1}}','try':'try {interp eval c {set y 1}}','ns':'namespace eval q {interp eval c {set y 1}}'}.items():d(3551,n,I+x+'\n','W140@4')
d(3551,'if drop','interp create c\nproc drop {} {interp delete c}\nif 1 {drop}\ninterp eval c {set y 1}\n','W140@4')
d(3551,'body','proc p {} {\ninterp create c\ninterp delete c\nif 1 {interp eval c {set y 1}}\n}\np\n','W140@4')
for n,x in {'never':'interp eval c {set y 1}','later':'if 1 {interp eval c {set y 1}}\ndrop','if0':'if 0 {drop}\ninterp eval c {set y 1}','eval0':'drop\nif 0 {interp eval c {set y 1}}','again':'drop\ninterp create c\nif 1 {interp eval c {set y 1}}'}.items():d(3551,'silent '+n,'interp create c\nproc drop {} {interp delete c}\n'+x+'\n','','W140')
R='proc fill {c} {global state; set state(code) [gets $c]}\nproc use {} {global state; eval $state(code)}\nfill stdin\nuse\n'
d(3563,'global',R,'T100@2');d(3563,'scalar','proc fill {c} {global st; set st [gets $c]}\nproc use {} {global st; eval $st}\nfill stdin\nuse\n','T100@2')
d(3563,'upvar','proc fill {t} {upvar #0 $t s; set s(code) [gets stdin]}\nproc use {t} {upvar #0 $t s; eval $s(code)}\nfill tok\nuse tok\n','T100@2')
for n,x in {'template':'::tcltest::testConstraint c [subst {[return 1][info exists ::x]}]','div':'::tcltest::testConstraint c [catch {expr {1/[info exists ::x]}}]','quoted':'::tcltest::testConstraint c [info exists ::x]\nexpr "\\[::tcltest::testConstraint c \\"1\\"\\]"'}.items():
    t=T+x+'\n::tcltest::test t d -constraints c -body {puts $x}\n';d(3564,n,t,'W210@%d'%t.count('\n'))
d(3564,'ok',T+'::tcltest::testConstraint c [info exists ::x]\n::tcltest::test t d -constraints c -body {puts $x}\n','','W210')
for n,x in {'unset':'catch {unset f}','nocompl':'unset -nocomplain f'}.items():d(3574,n,'proc m {n t body} {\n    for {set i 0} {$i < $n} {incr i} {\n        '+x+'\n        puts $f\n        set r [switch $t $body]\n    }\n    return $r\n}\nputs [catch {m 2 a {a {set f 1}}} e]:$e\n','W210@4')
d(3574,'after','proc m {n t body} {\n    for {set i 0} {$i < $n} {incr i} {\n        set r [switch $t $body]\n        puts $f\n    }\n}\nm 2 a {a {set f 1}}\n','','W210')
for n,x in {'after0':'catch {after 0 {puts $x}}','idle':'catch {after idle {puts $x}}','upl':'catch {uplevel #0 {puts $x}}','ns':'catch {namespace eval q {puts $x}}','plain0':'after 0 {puts $x}'}.items():d(3590,n,x+'\n','W210@1');d(3590,n+' set','set x 1\n'+x+'\n','','W210')
d(3598,'one',TI+'cleanupTests 1\n','','E003');d(3598,'two',TI+'cleanupTests 1 2\n','E003@3');d(3598,'all',T+'::tcltest::runAllTests sh\n','','E003')
d(3599,'code',TI+'test a-1 {} -body {string length} -errorCode {TCL WRONGARGS} -result {wrong # args: should be "string length string"}\n','','error');d(3599,'catch',TI+'test a-2 {} {list [catch {string length} msg] $msg} {1 {wrong # args: should be "string length string"}}\n','','error');d(3599,'outside','list [catch {string length} msg] $msg\n','E002@1')
d(3600,'lambda',TI+'customMatch same {apply {{e a} {string equal $e $a}}}\n','','W210')
d(3601,'word',TI+'test a-1 {} {\n    -body {string length}\n    -result 1\n}\n','E002@4')
d(3602,'twice','proc foo {} {return 1}\nfoo\nrename foo {}\noo::class create foo\nfoo create bar\nfoo destroy\nproc foo {x} {return $x}\nfoo 3\nrename foo {}\n','','E002 E003')
d(3607,'loop','interp create c\ninterp delete c\nforeach i {1 2} {\n    if {$i == 2} {interp eval c {set y 1}}\n    catch {interp create c}\n}\n','','W140');d(3607,'stays','interp create c\ninterp delete c\nforeach i {1 2} {\n    interp eval c {set y 1}\n}\ninterp create c\n','W140@4')
for v in ('8.5','8.6','9.0','9.1'):d(3609,v,'package vsatisfies 8.4 8.4 7.3\n','','E003',v)
d(3609,'8.4','package vsatisfies 8.4 8.4 7.3\n','W149@1','','8.4')
for v,x in (('8.6','namespace which -command'),('8.6','namespace which -variable'),('8.4','string equal -nocase $x'),('8.6','string compare -length x'),('8.6','string match -nocase x'),('8.6','tcl::prefix match -exact -exact'),('9.0','encoding convertfrom -profile'),('9.1','unicode tonfc -profile')):d(3610,x,'set x a\n'+x+'\n','','E002 E003',v)
d(3610,'bad','namespace which\nstring equal -nocase\n','E002@1 E002@2');d(3610,'8.4','namespace which -command\n','E002@1','','8.4')
d(3611,'lit','if {*}{1 {puts y}}\nif 0 {puts y} {*}{else {puts n}}\nset words {1 {puts y}}\nif {*}$words\n','','E004');d(3611,'bad','if {*}{1}\nif {*}{}\n','E004@1 E004@2')
d(3612,'ok','fileevent stdin r {}\nchan event stdin w {}\nchan pending i stdin\npackage prefer s\nzlib stream c\ntry {list} fin {list}\n','','W127');d(3612,'bad','zlib stream d\nfileevent stdin x {}\n','W127@1 W127@2')
d(3613,'ok','package require Tk\nlabel .l -anchor c -relief sun -justify l\n','','W127');d(3613,'bad','package require Tk\nlabel .l -anchor nort\n','W127@2')
d(3614,'if','if 0 {puts y} {*}{else {puts n}}\nset words {1 {puts y}}\nif {*}$words\n','','W100 W123 W125');d(3614,'val','fileevent {*}{stdin readable} foo\nstring is {*}{integer -strict} 5\nfconfigure stdout -buffering {*}{line -blocking 0}\n','','W126 W127')
d(3623,'all','proc p {a b} {}\nproc t {ns vs} {\nuplevel 1 [list namespace upvar $ns {*}$vs]\nuplevel 1 [list foreach {*}$vs]\neval [list string equal {*}$vs]\nuplevel 1 [list p {*}$vs]\nuplevel 1 [list if {*}$vs]\n}\n','','E002 E003 E004 E005');d(3623,'bad','eval [list string length]\n','E002@1')
for n,x in {'plain':'q a','set':'set r [q a]','if':'if 1 {q a}','setcatch':'set r [catch {q a}]','catch':'catch {q a}','setif':'set r [if 1 {q a}]'}.items():d(3629,n,'proc q {v} {upvar 1 $v x; list 1}\nproc p {} {\n  set a [gets stdin]\n  '+x+'\n  eval $a\n}\np\n','T100@5')
d(3629,'over','proc q {v} {upvar 1 $v x; set x list}\nproc p {} {\n  set a [gets stdin]\n  q a\n  eval $a\n}\np\n','','T100')
d(3656,'with','proc p d {\n    dict with d {}\n    set r [list $r]\n    return $r\n}\nputs [p {r 5}]\n','','W210')
d(3095,'1','proc p {} {\n    upvar 0 x y\n    set y [gets stdin]\n    set x {puts clean}\n    eval $y\n}\np\n','','T100')
d(3095,'2','proc p {} {\n    upvar 0 x y\n    set x [gets stdin]\n    set y {puts clean}\n    eval $x\n}\np\n','','T100')
d(3095,'keep','proc p {} {\n    upvar 0 x y\n    set y [gets stdin]\n    eval $x\n}\np\n','T100@4')
d(3095,'shadow','proc upvar args {return {}}\nproc p {} {\n    set x [list puts clean]\n    set ignored [upvar 0 x a]\n    set a [gets stdin]\n    eval $x\n}\np\n','','T100')
d(3095,'late','proc p {} {\n    list [set x [gets stdin]] [set x list]\n    eval $x\n}\np\n','','T100')
H='::tcltest::test t d -constraints c -body {puts $x}\n'
for n,x in {'eq0':'[expr {[info exists ::x] == 0}]','or1':'[expr {[info exists ::x] || 1}]','err':'[catch {expr {[info exists ::x] + [error e]}}]','subst':'[subst {[return 1][info exists ::x]}]'}.items():d(3250,n,T+'::tcltest::testConstraint c '+x+'\n'+H,'W210@3')
for n,x in {'eq1':'[expr {[info exists ::x] == 1}]','and':'[expr {[info exists ::x] && 1}]'}.items():d(3250,'silent '+n,T+'::tcltest::testConstraint c '+x+'\n'+H,'','W210')
for n,x in {'name':'::tcltest::testConstraint [format c] 1','proc':'proc r {} {::tcltest::testConstraint c 1}; r','body':'::tcltest::test s d -body {::tcltest::testConstraint c 1}','quoted':'expr "\\[::tcltest::testConstraint c \\"1\\"\\]"'}.items():d(3251,n,T+'::tcltest::testConstraint c [info exists ::x]\n'+x+'\n'+H,'W210@4')
d(3251,'silent if',T+'::tcltest::testConstraint c [info exists ::x]\nif {[clock seconds] < 0} {::tcltest::testConstraint c 1}\n'+H,'','W210')
V='proc never {v} {upvar 1 $v x; return 1}\nproc p {} {\n    %s\n    puts $a\n}\np\n'
for n,x,l in (('never','never a',4),('never in','set r [never a]',4),('append','append a',3),('append in','set r [if 1 {append a}]',4),('lset','lset a 0 1',3),('lset in','set r [if 1 {lset a 0 1}]',3),('dict','set r [catch {dict with d {set a 1}}]',3)):d(3575,n,V%x,'W210@%d'%l)
d(3575,'silent','proc ever {v} {upvar 1 $v x; set x 1}\nproc p {} {\n    ever a\n    append a\n    puts $a\n}\np\n','','W210')
def diag(b,t,v,k):
    f=f'/tmp/steward-i6/{k}.tcl';open(f,'w').write(t);r=subprocess.run([B+'tcl-'+b,'diag','--dialect','tcl'+v,f],capture_output=True,text=True,timeout=40);o=[]
    for l in r.stdout.split('\n'):
        m=re.search(r'(\d+):\d+: (\w+) +([A-Z]+\d+)',l)
        if m:o.append((m[3],int(m[1]),m[2]))
    return o
def ok(o,w,f):
    for x in w:
        c,_,n=x.partition('@')
        if not any(a==c and str(l)==n for a,l,_ in o):return 'missing '+x
    for x in f:
        if any(a==x or s==x for a,_,s in o):return 'false '+x
    return ''
if __name__=='__main__':
    W={}
    for b in sys.argv[1:]:
        bad=[(i,n,e) for j,(i,n,v,t,w,f) in enumerate(D) if (e:=ok(diag(b,t,v,f'{i}-{j}'),w,f))];W[b]=bad
        print(b,len(D),'cases, wrong',len(bad),'issues',sorted({x[0] for x in bad}))
    for x in W[sys.argv[1]]:print('  ',x)
