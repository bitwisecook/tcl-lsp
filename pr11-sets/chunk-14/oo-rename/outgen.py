"""A method called by a name from outside the program: input, files, arguments, environment, unknown results. usage as procgen.py"""
import pathlib,subprocess,tempfile,os
import renlib
from renlib import add,main
import oogen
renlib.P.clear()
def run(files,version):
    with tempfile.TemporaryDirectory() as d:
        for f,t in files.items(): pathlib.Path(d,f).write_text(t)
        pathlib.Path(d,'data.txt').write_text('work\n'); pathlib.Path(d,'work.x').write_text('')
        pathlib.Path(d,'conf.tcl').write_text('set cfg work\nproc nameit {} {return work}\narray set tab {k work}\n')
        try: r=subprocess.run(['tclsh'+version,d+'/main.tcl','work'],capture_output=True,text=True,timeout=20,cwd=d,input='work\nwork\n',env={**os.environ,'METH':'work'})
        except subprocess.TimeoutExpired: return (99,'','timeout')
        return (r.returncode,r.stdout.replace(d,'DIR'),r.stderr.replace(d,'DIR').split('\n')[0])
renlib.run=run
C='oo::class create C {\n method work {} {puts w; return 1}\n method go {} {puts g}\n method run m {my $m}\n method all args {my {*}$args}\n method self2 m {[self] $m}\n}\nset o [C new]\n$o work\n'
OPEN='set f [open data.txt]\n'
SRC='source [file join [file dirname [info script]] conf.tcl]\n'
IN={'gets':'set m [gets stdin]','getsv':'gets stdin m','read':OPEN+'set m [string trim [read $f]]','reads':OPEN+'set m [string trim [read $f 4]]','chanread':OPEN+'set m [string trim [chan read $f]]','changets':OPEN+'chan gets $f m',
'split':OPEN+'foreach m [split [string trim [read $f]] \\n] {}','lines':OPEN+'while {[gets $f line]>=0} {set m $line}','scan':'scan [gets stdin] %s m','regexp':'regexp {(\\w+)} [gets stdin] -> m','regsub':'regsub -all {x} [gets stdin] {} m','lassign':'lassign [split [gets stdin] ,] m',
'argv':'set m [lindex $argv 0]','argvl':'lassign $argv m','argvg':'proc p {} {global argv; return [lindex $argv 0]}\nset m [p]','argvq':'proc p {} {lindex $::argv 0}\nset m [p]','env':'set m $env(METH)','envq':'set m $::env(METH)','envi':'set m x\nif {[info exists env(METH)]} {set m $env(METH)}','enva':'array set e [array get env]\nset m $e(METH)','enveach':'foreach {k v} [array get env METH] {set m $v}','envup':'proc p {} {upvar #0 env e; return $e(METH)}\nset m [p]',
'exec':'set m [exec echo work2]\nset m [string range $m 0 3]','exec2':'set m [exec cat data.txt]','pipe':'set f [open "|cat data.txt"]\ngets $f m\nclose $f','glob':'set m [file rootname [lindex [glob *.x] 0]]','globt':'set m [file rootname [glob -tails -directory . *.x]]','fileroot':'cd [pwd]\nset m [file rootname [file tail [lindex [glob ./*.x] 0]]]',
'conf':SRC+'set m $cfg','confp':SRC+'set m [nameit]','confa':SRC+'set m $tab(k)','confarg':SRC+'proc p x {return $x}\nset m [p $cfg]',
'dict':'set d [dict create k [gets stdin]]\nset m [dict get $d k]','arr':'set a(k) [gets stdin]\nset m $a(k)','lst':'lappend l [gets stdin]\nset m [lindex $l 0]','proc':'proc p {} {return [gets stdin]}\nset m [p]','procup':'proc p v {upvar 1 $v x; set x [gets stdin]}\np m','procupg':'proc p v {upvar 1 $v x; gets stdin x}\np m','ns':'namespace eval k {variable m [gets stdin]}\nset m $k::m',
'expr':'set l [gets stdin]\nset m [expr {[string length $l] ? $l : "go"}]','exprv':'set l [gets stdin]\nset m [expr {1 ? [string trim $l] : {go}}]','append':'append m [gets stdin]','join':'set m [join [list [gets stdin]] ,]','subst':'set l [gets stdin]\nset m [subst {$l}]','quote':'set l [gets stdin]\nset m "$l"','catch':'catch {gets stdin} m','catch2':'catch {set x [gets stdin]} m','try':'try {gets stdin} on ok m {}','error':'catch {error [gets stdin]} m','switch':'switch -regexp -matchvar mm [gets stdin] {(.*) {set m [lindex $mm 1]}}',
'lsearch':'set l [gets stdin]\nset m [lsearch -inline $l wor*]','lmap':'set m [lindex [lmap x [gets stdin] {set x}] 0]','dictfor':'dict for {k v} [list a [gets stdin]] {set m $v}','apply':'set m [apply {x {return $x}} [gets stdin]]','eval':'set m [eval {gets stdin}]','uplevel':'proc p {} {uplevel 1 {gets stdin m}}\np','after':'after 0 {gets stdin ::m}\nvwait m','trace':'trace add variable t write {apply {args {gets stdin ::m}}}\nset t 1','coro':'proc g {} {yield; yield [gets stdin]}\ncoroutine k g\nset m [k]','fevent':OPEN+'set m [lindex [read $f] 0]','obj':'oo::class create R {method next2 {} {gets stdin}}\nset m [[R new] next2]','objv':'oo::class create R {variable v; constructor {} {set v [gets stdin]}; method get {} {return $v}}\nset m [[R new] get]',
'format':'set m [format %s [gets stdin]]','map':'set m [string map {x y} [gets stdin]]','lower':'set m [string tolower [gets stdin]]','infom':'set m [lindex [lsort [info class methods C]] end]','infoo':'foreach m [info object methods $o -all] {if {[string match w* $m]} break}','sock':'proc p {ch} {gets $ch}\nset m [p stdin]','fcopy':'proc p {cmd} {{*}$cmd}\nset m [p {gets stdin}]','alias':'interp alias {} rd {} gets stdin\nset m [rd]','ren':'rename gets g2\nset m [g2 stdin]','procarg':'proc rd c {set v [gets $c]; set v}\nset m [rd stdin]','slave':'interp create i\ninterp share {} stdin i\nset m [i eval {gets stdin}]','clock':'set m [string range [clock format 0 -format work] 0 3]','bin':OPEN+'binary scan [read $f 4] a4 m','info':'set m [info script]\nset m [string trim [gets stdin]]','ass':'set {m} [gets stdin]','incr':'set i 0\nset l($i) [gets stdin]\nset m $l([expr {$i}])','lset':'set l {a b}\nlset l 0 [gets stdin]\nset m [lindex $l 0]','tm':'time {gets stdin m}','cdict':'dict set d k [gets stdin]\ndict with d {}\nset m $k','cdup':'dict set d k [gets stdin]\ndict update d k m {}\nset m [dict get $d k]','lrep':'set m [lindex [lreplace {a} 0 0 [gets stdin]] 0]','whilee':'while {[set m [gets stdin]] eq ""} {}','if':'if {[gets stdin m] < 0} {set m go}'}
US={'v':'$o $m','cat':'catch {$o $m} r\nputs $r','run':'$o run $m','all':'$o all $m','self2':'$o self2 $m','ev':'eval [list $o $m]','ev2':'eval $o $m','ex':'{*}[list $o $m]','proc':'proc call {o m} {$o $m}\ncall $o $m','name':'C create c1\nc1 $m','br':'[C new] $m','up':'uplevel #0 [list $o $m]','aft':'after 0 [list $o $m]\nupdate','cb':'set c [list $o $m]\n{*}$c','fw':'oo::objdefine $o forward ff my work\n$o $m','mm':'oo::class create D {superclass C; method d m {my $m}}\n[D new] d $m','meth':'oo::define C method mr m {set r $m; my $r}\n$o mr $m','comp':'if {$m eq [lindex [info class methods C] end]} {puts same} else {puts other}\n$o $m','lit':'puts [string equal $m [lindex [lsort [info class methods C]] end]]'}
for i,it in IN.items():
    for u,ut in US.items():
        if u in('v','run','proc','ev','self2') or i in('getsv','argv','env','conf','read'):
            nine=i in()
            add(f'o.{i}.{u}',C+it+'\n'+ut+'\n','work',nine)
NEUT={'pg':'puts [gets stdin]\n$o go','pr':'foreach m {go} {$o $m}\nputs [gets stdin]','n1':'set m go\n$o $m\nset l [gets stdin]\nputs $l','n2':'proc p x {puts $x}\np $argv\n$o run go','n3':'array set a {x go}\n$o $a(x)\nputs $env(METH)'}
for n,t in NEUT.items(): add('n.'+n,C+t+'\n','work')
if __name__=='__main__': main()
