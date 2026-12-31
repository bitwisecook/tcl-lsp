"""Ordinary Tcl programs for renlib.py: procedures, namespaces and variables.

usage: procgen.py SERVER VERSION[,VERSION] [REGEX]     (VERSION 8.6: dialect tcl8.6; 9.0, 9.1: dialect tcl9.0)
"""
import re
from renlib import add,main,NEW
SRC='source [file join [file dirname [info script]] lib.tcl]\n'

# Procedure `work` (prints and returns its arguments): where it is defined, and the name callers use.
D={
'plain':('proc work {args} {puts "w $args"; return 1}','work'),
'ns':('namespace eval n {proc work {args} {puts "w $args"; return 1}}','n::work'),
'nsq':('namespace eval n {}\nproc n::work {args} {puts "w $args"; return 1}','::n::work'),
'imp':('namespace eval n {proc work {args} {puts "w $args"; return 1}; namespace export work}\nnamespace import n::work','work'),
'impg':('namespace eval n {proc work {args} {puts "w $args"; return 1}; namespace export *}\nnamespace import n::*','work'),
'ens':('namespace eval n {proc work {args} {puts "w $args"; return 1}; namespace export work; namespace ensemble create}','n work'),
'ensm':('namespace eval n {proc work {args} {puts "w $args"; return 1}; namespace ensemble create -map {go work}}','n go'),
'path':('namespace eval n {proc work {args} {puts "w $args"; return 1}}\nnamespace path n','work'),
'if':('if {1} {proc work {args} {puts "w $args"; return 1}} else {proc work {args} {puts "v $args"; return 1}}','work'),
'redef':('proc work {args} {return 0}\nproc work {args} {puts "w $args"; return 1}','work'),
'shadow':('proc work {args} {puts "w $args"; return 1}\nnamespace eval n {proc work {args} {puts n; return 2}; proc in {} {work a}}\nn::in','work'),
'fall':('proc work {args} {puts "w $args"; return 1}\nnamespace eval n {proc in {} {work a}}\nn::in','work'),
'rec':('proc work {args} {puts "w $args"; if {[llength $args] < 3} {return [work {*}$args z]}; return 1}','work'),
'eval':('eval {proc work {args} {puts "w $args"; return 1}}','work'),
'alias':('proc base {args} {puts "w $args"; return 1}\ninterp alias {} work {} base','work'),
'ren':('proc old {args} {puts "w $args"; return 1}\nrename old work','work'),
'maker':('proc make {n} {proc $n {args} {puts "w $args"; return 1}}\nmake work','work'),
'loop':('foreach n {work rest} {proc $n {args} {puts "w $args"; return 1}}','work'),
'argn':('proc work {args} {set work 3; puts "w $args $work"; return 1}\nset work 5\nputs $work','work'),
}
U={
'call':'@ a','sub':'puts [@ a]','str':'puts "x[@ a]y"','brace':'if {[@ a]} {puts y}','expr':'puts [expr {[@ a] + 1}]','while':'set i 0\nwhile {$i < [@ a]} {incr i}','proc':'proc c {} {@ a}\nc','tail':'proc c {} {tailcall @ a}\nc','catch':'if {[catch {@ a} r]} {puts "bad $r"}','try':'try {@ a} finally {puts f}',
'evalb':'eval {@ a}','evall':'eval [list @ a]','evals':'eval "@ a"','evalw':'eval @ a','exp':'{*}[list @ a]','cmd':'set c [list @ a]\n{*}$c','cmdb':'set c {@ a}\neval $c','cmds':'set c "@ a"\neval $c','name':'set c {@}\n{*}$c a','arr':'set h(x) {@ a}\neval $h(x)','dict':'set d [dict create x {@ a}]\neval [dict get $d x]',
'up':'proc c {} {uplevel 1 {@ a}}\nc','up0':'proc c {} {uplevel #0 [list @ a]}\nc','body':'proc c {s} {uplevel 1 $s}\nc {@ a}','with':'proc c {f} {{*}$f a}\nc {@}','withl':'proc c {args} {{*}$args}\nc @ a','each':'foreach c {{@ a} {@ b}} {eval $c}','eachn':'foreach c [list {@}] {{*}$c a}','lmap':'puts [lmap x {1 2} {@ $x}]','apply':'apply {{} {@ a}}','applyx':'puts [apply {{f} {{*}$f a}} {@}]',
'after':'after 0 {@ a; set ::z 1}\nvwait ::z','afterl':'after 0 [list @ a]\nafter 1 {set ::z 1}\nvwait ::z','trace':'trace add variable tv write {@ a}\nset tv 1','tracel':'trace add variable tv write [list @ a]\nset tv 1','tracex':'proc c0 {} {}\ntrace add execution c0 enter {@ a}\nc0',
'sort':'puts [lsort -command {@} {b}]','alias':'interp alias {} go {} @ a\ngo','slave':'set i [interp create]\ninterp alias $i go {} @\n$i eval {go a}','infoc':'puts [llength [info commands @]]','infop':'puts [llength [info procs @]]','infob':'puts [expr {[info body @] ne {}}]','infoa':'puts [info args @]','exist':'if {[info commands @] ne {}} {@ a}','which':'puts [expr {[namespace which @] ne {}}]','rename':'rename @ gone\ngone a','del':'rename @ {}\nputs [catch {@ a}]',
'text':'puts "work now"\n@ a','data':'puts [list work a]\n@ a','cmt':'# work is here\n@ a','key':'set d {work 1}\nputs [dict get $d work]\n@ a','switch':'switch x {x {@ a} default {puts no}}','switchw':'foreach m {work rest} {switch $m {work {@ $m} default {puts d}}}','cor':'coroutine co @ a','nseval':'namespace eval q {::@ a}','nscode':'set c [namespace code {@ a}]\neval $c','nsin':'namespace eval q {proc r {} {uplevel #0 {@ a}}}\nq::r','subst':'puts [subst {[@ a]}]','regsub':'puts [string map {X y} "[@ a]X"]',
'def':'proc c {{f @}} {{*}$f a}\nc','ret':'proc c {} {return {@}}\n{*}[c] a','lset':'lappend q {@ a}\nforeach c $q {eval $c}','unk':'proc unknown {args} {puts "u [lindex $args 0]"}\n@ a','semi':'set x 1; @ a; @ b','multi':'@ \\\n a \\\n b','chain':'puts [string length [@ [@ a]]]','fmt':'puts [format %s {work}]\n@ a','ifelse':'if 0 {puts n} elseif {[@ a]} {puts y}','dictfor':'dict for {k v} {a 1} {@ $k}','cap':'set s [info script]\n@ a',
'cmpv':'foreach p [info procs] {if {$p eq "@"} {puts found}}\n@ a','cmpin':'puts [expr {"@" in [info commands]}]','cmpl':'puts [expr {[lsearch -exact [info commands] @] >= 0}]','cmpsw':'foreach p [info procs] {switch -- $p {@ {puts found}}}\n@ a','cmpset':'set all [info commands]\nif {[lsearch $all @] < 0} {puts missing}',
}
for d,(dt,n) in D.items():
    for u,ut in U.items():
        if (d,u) in {('ens','def'),('ensm','def'),('path','nseval'),('rec','rename'),('alias','infob'),('alias','infoa')}: continue
        t=ut.replace('::@','::'+n.lstrip(':')).replace('@',n)
        if ' ' in n and u in('infoc','infop','infob','infoa','which','rename','del','exist'): continue
        w='work'+(' go' if d=='ensm' else '')+(' old' if d=='ren' else '')+(' base' if d=='alias' else '')+(' n' if d in('ns','nsq','imp','impg','ens','path') and u in('call','cmdb','afterl','trace','with','infoc') else '')
        add(f'p.{d}.{u}',dt+'\n'+t+'\n',w)
        if d in('plain','ns','imp','ens','redef','maker') and u not in('tracex',): add(f'q.{d}.{u}','--- lib.tcl\n'+dt+'\n--- main.tcl\n'+SRC+t+'\n','work')
        if d in('plain','ns') and u in('call','proc','cmdb','evall','with','trace','afterl','sort','def','infoc','rename'): add(f'r.{d}.{u}','--- lib.tcl\nproc use {} {'+t.replace('\n','; ')+'}\n--- main.tcl\n'+SRC+dt+'\nuse\n','work')

for k,b in {'eq':'if {[lindex [info level 0] 0] eq "work"} {puts same}','sw':'switch [lindex [info level 0] 0] {work {puts same}}','var':'set me [lindex [info level 0] 0]; if {$me == "work"} {puts same}','fr':'if {[string match *work [dict get [info frame 0] proc]]} {puts same}'}.items(): add('p.self.'+k,'proc work {} {'+b+'}\nwork\n','work')

# Namespaces `box` with `inner`.
NS='namespace eval box {\n variable cnt 3\n proc get {} {variable cnt; return $cnt}\n namespace export get\n namespace eval inner {variable v 4; proc deep {} {variable v; return $v}}\n}\n'
NU={
'call':'puts [box::get]','callg':'puts [::box::get]','deep':'puts [box::inner::deep]','var':'puts $box::cnt','varb':'puts ${box::cnt}','varg':'puts $::box::cnt','set':'set box::cnt 5\nputs [box::get]','eval':'namespace eval box {puts [get]}','evali':'namespace eval box::inner {puts [deep]}','reopen':'namespace eval ::box {proc two {} {get}}\nputs [box::two]','imp':'namespace import box::*\nputs [get]','impo':'namespace import ::box::get\nputs [get]','forget':'namespace import box::*\nnamespace forget box::*\nputs [catch get]',
'exists':'puts [namespace exists box]','children':'puts [lsearch [namespace children ::] ::box]','delete':'namespace delete box\nputs [namespace exists ::box]','path':'namespace path ::box\nputs [get]','upvar':'namespace upvar box cnt c\nputs $c','upvarg':'proc f {} {upvar #0 ::box::cnt c; puts $c}\nf','global':'proc f {} {global box::cnt; puts $cnt}\nf','variable':'proc f {} {variable ::box::cnt; puts $cnt}\nf','held':'set n box\nputs [set ${n}::cnt]','held2':'set n box\nputs [${n}::get]','heldev':'set n ::box\nnamespace eval $n {puts [get]}','loop':'foreach n {box} {puts [namespace eval $n {get}]}','cur':'puts [namespace eval box {namespace current}]','tail':'puts [namespace tail [namespace eval box {namespace current}]]','ens':'namespace eval box {namespace ensemble create}\nputs [box get]','ensn':'namespace ensemble create -command bx -map {g ::box::get}\nputs [bx g]','code':'set c [namespace eval box {namespace code get}]\nputs [eval $c]','inscope':'puts [namespace inscope box get]','apply':'puts [apply {{} {get} ::box}]','which':'puts [namespace which box::get]','cb':'after 0 {puts [box::get]; set z 1}\nvwait z','cbl':'after 0 [list box::show]\nproc box::show {} {puts s; set ::z 1}\nvwait z','proc':'proc box::two {} {variable cnt; return $cnt}\nputs [box::two]','procq':'proc ::box::inner::two {} {variable v; return $v}\nputs [box::inner::two]','str':'puts "box here"\nputs "[box::get] $box::cnt"','info':'puts [info procs box::*]','infov':'puts [info vars ::box::c*]','infoe':'puts [info exists box::cnt]','arr':'array set box::a {k 1}\nputs $box::a(k)','trace':'trace add variable box::cnt write {apply {args {puts tr}}}\nset box::cnt 4','qual':'puts [namespace qualifiers ::box::get]','name':'proc box {} {return p}\nputs [box][box::get]','lapp':'lappend box::cnt 4\nputs $box::cnt','incr':'incr box::cnt\nputs $box::cnt','vw':'after 0 {set ::box::cnt 8}\nvwait ::box::cnt\nputs $box::cnt','dictk':'set d {box 1}\nputs [dict get $d box][box::get]','parent':'puts [namespace parent ::box::inner]',
'cmpc':'proc box::w {} {if {[namespace current] eq "::box"} {puts same}}\nbox::w','cmpm':'proc box::w {} {puts [string match ::box* [namespace current]]}\nbox::w','cmpp':'puts [expr {[namespace parent ::box::inner] eq {::box}}]','cmpl':'foreach n [namespace children ::] {if {$n eq "::box"} {puts found}}','cmps':'proc box::w {} {switch [namespace current] {::box {puts same}}}\nbox::w','cmpt':'proc box::w {} {puts [expr {[namespace tail [namespace current]] eq "box"}]}\nbox::w',
}
for u,ut in NU.items():
    add(f'n.one.{u}',NS+ut+'\n','box inner get cnt'); add(f'n.two.{u}','--- lib.tcl\n'+NS+'--- main.tcl\n'+SRC+ut+'\n','box get cnt')
    add(f'n.def.{u}','namespace eval box {}\nset box::cnt 3\nproc box::get {} {variable cnt; return $cnt}\nnamespace eval box {namespace export get}\nnamespace eval box::inner {variable v 4}\nproc box::inner::deep {} {variable v; return $v}\n'+ut+'\n','box get cnt')

# Variable `val`. `other` exists beside it.
V={
'read':'puts $val','brace':'puts ${val}','str':'puts "v=$val."','incr':'incr val; puts $val','append':'append val x; puts $val','lappend':'lappend val 2; puts $val','expr':'puts [expr {$val*2}]','cond':'if {$val > 1} {puts big}','while':'while {$val < 6} {incr val}; puts $val','for':'for {set val 0} {$val < 2} {incr val} {puts $val}','foreach':'foreach val {7 8} {puts $val}','foreach2':'foreach {a val} {1 2} {puts $val}','lassign':'lassign {4 5} a val; puts $val','unset':'unset val; puts [info exists val]','unsetn':'unset -nocomplain -- val; puts [info exists val]','exists':'puts [info exists val]','set1':'puts [set val]','scan':'scan 7 %d val; puts $val','regexp':'regexp {.} zz val; puts $val','regsub':'regsub z zz y val; puts $val','catch':'catch {error x} val; puts $val','catcho':'catch {error x} r val; puts [dict get $val -code]','gets':'set f [open [info script]]; gets $f val; close $f; puts [string length $val]','binary':'binary scan ab a1 val; puts $val','dictset':'set val {}; dict set val k 1; puts $val','dictw':'set val {k 1}; dict with val {puts $k}','dictu':'set d {k 1}; dict update d k val {puts $val}','dictfor':'dict for {k val} {a 1} {puts $val}','lset':'set val {1 2}; lset val 0 5; puts $val','lmap':'puts [lmap val {1 2} {expr {$val+1}}]','try':'try {error e} on error {val o} {puts $val}',
'arr':'array set arr {val 1}; puts $arr(val)$val','arrix':'set arr($val) 1; puts [array names arr]','evalb':'eval {puts $val}','evall':'eval [list set val 4]; puts $val','evals':'eval "set val 4"; puts $val','subst':'puts [subst {$val}]','held':'set n val; puts [set $n]','loopn':'foreach n {val} {puts [set $n]}','infov':'puts [llength [info vars val]]','trace':'trace add variable val write {apply {{n args} {puts $n}}}; set val 2','tracel':'trace add variable val write [list apply {{n a o} {upvar 1 $n x; puts $x}}]; set val 2',
'up':'inc val; puts $val','up1':'uplevel 0 {set val 5}; puts $val','upblk':'blk {incr val}; puts $val','upvar0':'upvar 0 val alias; incr alias; puts $val','text':'puts "val"; puts {val}; puts $val','list':'puts [list val $val]','switch':'switch $val {3 {puts three} default {puts d}}','cmdsub':'puts [string length [set val]]$val','apply':'puts [apply {{val} {expr {$val+1}}} $val]','key':'puts [dict get {val 9} val]$val','ns':'namespace eval q {set val 8}; puts $val','default':'proc h {{val 6}} {return $val}; puts [h]$val','exprv':'puts [expr {$val > 2 ? "$val" : "n"}]','expru':'set e {$val+1}; puts [expr $e]','names':'set val2 1; puts $val2$val','q':'set {val} 5; puts $val','inco':'incr val $val; puts $val','semi':'set val 1; set val [expr {$val + $val}]; puts $val','vwait':'after 0 {set ::val 9}; vwait ::val; puts ok','rename':'puts [info exists other][set other]$val','json':'puts "{\\"val\\": $val}"','ifdef':'if {![info exists val]} {set val 0}; puts $val','fmt':'puts [format {%s val} $val]','cmpv':'foreach v [info vars] {if {$v eq "val"} {puts found}}','cmpin':'puts [expr {"val" in [info vars]}]','cmpl':'puts [expr {[lsearch -exact [info vars] val] >= 0}]',
}
HP='proc inc {n} {upvar 1 $n x; incr x}\nproc blk {s} {uplevel 1 $s}\n'
S={
'top':HP+'set val 3\nset other 1\n@\n',
'loc':HP+'proc f {} {\n set val 3\n set other 1\n @\n}\nset val 0\nf\nputs $val\n',
'param':HP+'proc f {val {other 1}} {\n @\n}\nf 3\n',
'glob':HP+'set val 3\nset other 1\nproc f {} {\n global val other\n @\n}\nf\nputs [info exists val]\n',
'globq':HP+'set val 3\nset other 1\nproc f {} {\n upvar #0 val val other other\n @\n}\nf\nputs [info exists ::val]\n',
'nsv':HP+'namespace eval n {\n variable val 3 other 1\n proc inc {x} {upvar 1 $x y; incr y}\n proc f {} {\n  variable val\n  variable other\n  @\n }\n}\nn::f\nputs [info exists ::n::val]\n',
'lam':HP+'apply {{} {\n set val 3\n set other 1\n @\n}}\n',
'two':'--- lib.tcl\n'+HP+'set val 3\nset other 1\n--- main.tcl\n'+SRC+'proc f {} {\n global val other\n @\n}\nf\nputs [info exists ::val]\n',
'twons':'--- lib.tcl\n'+HP+'namespace eval n {variable val 3; variable other 1}\n--- main.tcl\n'+SRC+'proc n::f {} {\n variable val\n variable other\n @\n}\nn::f\nputs [info exists ::n::val]\n',
}
for s,st in S.items():
    for u,ut in V.items(): add(f'v.{s}.{u}',st.replace('@',ut),'val')

# Names behind the first word of a text, options from a list, and messages with the name.
LP='proc other {args} {puts "o $args"; return o}\nproc work {{n 1}} {puts "w $n"; return $n}\nproc tie {n} {upvar 1 $n x; set x 9}\n'
L={
'loop':'foreach h {other work} {$h}','held':'set l {other work}\n[lindex $l 1]','quote':'set l "other work"\nforeach h $l {$h 2}','dict':'set d {a other b work}\n[dict get $d b] 3','arr':'array set h {a other b work}\n$h(b)','lines':'set l {\n other\n work\n}\nforeach h $l {$h}','pairs':'foreach {k h} {a other b work} {$h 4}','nest':'foreach p {{a other} {b work}} {[lindex $p 1]}','eval':'foreach h {other work} {eval $h 5}','evall':'foreach h {other work} {eval [list $h 5]}',
'after':'foreach h {other work} {after 0 $h}\nafter 5 {set z 1}\nvwait z','param':'proc run {l} {foreach h $l {$h}}\nrun {other work}','deflt':'proc run {{l {other work}}} {foreach h $l {$h}}\nrun','ret':'proc names {} {return {other work}}\nforeach h [names] {$h}','glob':'set ::l {other work}\nproc run {} {foreach h $::l {$h}}\nrun','split':'foreach h [split other,work ,] {$h}','switch':'switch b {a {set h other} b {set h work}}\n$h','map':'foreach h [lmap x {other work} {set x}] {$h}','lapp':'set l other\nlappend l work\nforeach h $l {$h}','exp':'set c {eval work}\n{*}$c','expo':'set c {-increasing -command work}\nproc work {a b} {string compare $a $b}\nputs [lsort {*}$c {b a}]','ren':'set p {work fresh}\nrename {*}$p\nfresh','renv':'set c {x work}\nrename [lindex $c 1] fresh\nfresh','renh':'set c work\nrename $c fresh\nfresh','tryv':'try {work 1 2} on error {m} {}\nputs [string match {*be "work *} $m]','tryh':'try {set x {other work}} on ok {l} {[lindex $l 1]}','catchh':'catch {set x {other work}} l\n[lindex $l 1]','alias':'set p {{} al {} work}\ninterp alias {*}$p\nal 6','trace':'proc work {args} {puts traced}\nset o {write work}\nset v 1\ntrace add variable v {*}$o\nset v 2',
'eqv':'set w work\nif {[info procs work] eq $w} {puts same}','eql':'foreach w {other work} {if {[info procs work] eq $w} {puts same}}','in':'set l {other work}\nputs [expr {[info commands work] in $l}]','search':'puts [lsearch {other work} [info procs wor*]]','lev':'proc work {} {expr {[lindex [info level 0] 0] in {other work}}}\nputs [work]','usage':'catch {work 1 2} m\nputs [expr {$m eq {wrong # args: should be "work ?n?"}}]','usageq':'catch {work 1 2} m\nputs [string equal $m "wrong # args: should be \\"work ?n?\\""]','usageg':'catch {work 1 2} m\nputs [string match {wrong # args*"work *} $m]','msg':'puts "call work now"\nputs {other work}','err':'catch {error {other work}} m\nputs [string length $m]',
'val':'set val 3\nforeach n {n val} {puts [set $n]}','valp':'set val 3\nset p {val 7}\nset {*}$p\nputs $val','vali':'set val 3\nset p {x val}\nputs [info exists [lindex $p 1]]','valt':'set val 1\ntie val\nputs $val','valtl':'set val 1\nforeach n {n val} {tie $n}\nputs $val','valu':'set val 1\nset l {val}\nunset {*}$l\nputs [info exists val]','valg':'set val 5\nset l {n val}\nproc f {} {foreach k $::l {global $k}; puts $val}\nf','vald':'set d {n 1 val 2}\ndict with d {puts $val}','valy':'try {error boom} on error {m val} {puts [dict get $val -code]}','valz':'try {error boom} on error {val} {puts $val}','valk':'catch {error boom} val\nputs $val','valw':'proc f {} {set d {n 1 val 2}; dict with d {puts $val}; puts $d}\nf','valx':'set d {q {n 1 val 2}}\ndict with d q {incr val}\nputs $d','valua':'set d {n 1 val 2}\ndict update d val w {incr w}\nputs $d','vala':'foreach {n v} {n 1 val 2} {set $n $v}\nputs $val',
'ns':'namespace eval box {proc get {} {puts g}}\nnamespace eval q {proc get {} {puts q}}\nforeach n {q box} {${n}::get}','nsl':'namespace eval box {proc get {} {puts g}}\nset l {q box}\nnamespace eval [lindex $l 1] {get}','nsx':'namespace eval box {proc get {} {puts g}}\nforeach n {q box} {puts [namespace exists $n]}','nsc':'namespace eval box {proc get {} {puts [string trim [namespace current] :]}}\nputs [expr {[string trim [namespace qualifiers [namespace which box::get]] :] in {q box}}]',
}
for u,ut in L.items():
    w=('val' if u.startswith('val') else 'box' if u.startswith('ns') else 'work')
    if u!='trace' and u!='lev': add(f'l.one.{u}',LP+ut+'\n',w)
    else: add(f'l.one.{u}',ut+'\n',w)
    if w=='work' and 'proc work' not in ut: add(f'l.two.{u}','--- lib.tcl\n'+LP+'--- main.tcl\n'+SRC+ut+'\n',w)

# Names built at run time: an accepted limit.
RT={'p1':'proc work {} {puts w}\nset x rk\nwo$x','p2':'proc work {} {puts w}\n[join {wo rk} {}]','p3':'proc work {} {puts w}\nforeach s {rk} {eval wo$s}','v1':'set val 1\nset x al\nputs [set v$x]','v2':'proc f {} {set val 1; foreach s {l} {puts [set va$s]}}\nf','n1':'namespace eval box {proc get {} {puts g}}\nset x ox\nb${x}::get'}
for n,t in RT.items(): add(f'rt.{n}',t+'\n','work val box')

def new_names(files,word):
    """(label, new name): a free one, and one that is taken."""
    text='\n'.join(files.values())
    yield 'free','zfresh'
    for t in {'work':'c base rest old in go','val':'other','box':'q','get':'deep two show','cnt':'a','n':'q','base':'work','old':'work'}.get(word,'').split():
        if re.search(rf'(?:proc |set |variable |eval |\brename old )(?:n::|box::)?{t}(?!\w)',text) or t=='rest' and '{work rest}' in text or word=='val' and '{other 1}' in text: yield 'taken',t; break
NEW[0]=new_names
if __name__=='__main__': main()
