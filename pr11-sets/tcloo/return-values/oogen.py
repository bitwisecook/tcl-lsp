"""TclOO programs for renlib.py.

usage: oogen.py SERVER VERSION[,VERSION] [REGEX]     (VERSION 8.6: dialect tcl8.6; 9.0, 9.1: dialect tcl9.0)
"""
import re
from renlib import add,main,NEW

# Where a method `work` (which prints) is defined; the class of the object is C.
DEF={
'plain':'oo::class create C {method work {} {puts w}}',
'args':'oo::class create C {\n method other {} {puts o}\n method work {{a 1} args} {puts w$a}\n}',
'define':'oo::class create C\noo::define C method work {} {puts w}',
'defblock':'oo::class create C {}\noo::define C {\n method work {} {puts w}\n export work\n}',
'super':'oo::class create A {method work {} {puts w}}\noo::class create C {superclass A}',
'super2':'oo::class create A {method work {} {puts w}}\noo::class create B {superclass A}\noo::class create C {superclass B; method x {} {}}',
'over':'oo::class create A {method work {} {puts a}}\noo::class create C {superclass A; method work {} {puts c; next}}',
'nextto':'oo::class create A {method work {} {puts a}}\noo::class create C {superclass A; method work {} {puts c; nextto A}}',
'mixin':'oo::class create M {method work {} {puts m; next}}\noo::class create C {mixin M; method work {} {puts c}}',
'mixin0':'oo::class create M {method work {} {puts m}}\noo::class create C {mixin M}',
'mixinl':'oo::class create M {method work {} {puts m; next}}\noo::class create C {method work {} {puts c}}\noo::define C mixin M',
'filter':'oo::class create C {method work {} {puts w}; method log args {puts f; next {*}$args}; filter log}',
'filterw':'oo::class create C {method go {} {puts g}; method work args {puts f; next {*}$args}; filter work}',
'filterm':'oo::class create M {method work args {puts f; next {*}$args}}\noo::class create C {method go {} {puts g}; mixin M; filter work}',
'fwd':'proc p {} {puts p}\noo::class create C {forward work p}',
'fwdmy':'oo::class create C {method Impl {} {puts i}; forward work my Impl}',
'fwdto':'oo::class create C {method work {} {puts w}; forward go my work}',
'selfcall':'oo::class create C {method work {} {puts w}; method go {} {[self] work; my work}}',
'abstract':'oo::class create A {method go {} {my work}}\noo::class create C {superclass A; method work {} {puts w}}',
'sibling':'oo::class create A {method go {} {my work}}\noo::class create C {superclass A; method work {} {puts c}}\noo::class create D {superclass A; method work {} {puts d}}\n[D new] go',
'unrelated':'oo::class create D {method work {} {puts d}}\noo::class create C {method work {} {puts c}}\n[D new] work',
'export':'oo::class create C {method Hid {} {puts h}; export Hid; method work {} {my Hid}; unexport go}',
'ren':'oo::class create C {method old {} {puts w}}\noo::define C renamemethod old work',
'del':'oo::class create A {method work {} {puts a}}\noo::class create C {superclass A; method work {} {puts c}}\noo::define C deletemethod work',
'redef':'oo::class create C {method work {} {puts one}}\noo::define C method work {} {puts two}',
'ns':'namespace eval n {oo::class create K {method work {} {puts w}}; namespace export K}\nnamespace import -force n::*\noo::class create C {superclass K}',
'nsq':'namespace eval n {}\noo::class create n::K {method work {} {puts w}}\noo::class create C {superclass n::K}',
'meta':'oo::class create Meta {superclass oo::class; method make {} {my new}}\nMeta create C {method work {} {puts w}}',
'loop':'oo::class create C {}\nforeach m {work rest} {oo::define C method $m {} [list puts $m-x]}',
'proc':'proc mkclass {n} {oo::class create $n {method work {} {puts w}}}\nmkclass C',
'uplevel':'oo::class create C {method work {} {puts w}; method go {} {uplevel 1 [list [self] work]}}',
'argname':'oo::class create C {method work {work} {puts $work}; forward go my work 1; method one {} {my work 2}}',
'varname':'oo::class create C {variable work; constructor {} {set work 5}; method work args {puts $work; incr work}}',
'procname':'proc work {} {puts proc}\noo::class create C {method work args {work}}',
'twofile':'--- lib.tcl\noo::class create A {method work {} {puts w}}\n--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\noo::class create C {superclass A}',
'twofile2':'--- lib.tcl\noo::class create A {method go {} {my work}; method work {} {puts a}}\n--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\noo::class create C {superclass A; method work {} {puts c; next}}',
'twofile3':'--- lib.tcl\noo::class create C {method work {} {puts w}}\n--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]',
'twofile4':'--- lib.tcl\nproc use {o} {$o work}\n--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\noo::class create C {method work {} {puts w}}\nuse [C new]',
}
# How the program reaches it.
USE={
'var':'set o [C new]\n$o work','named':'C create obj\nobj work','namedq':'C create obj\n::obj work','direct':'[C new] work','createv':'set o [C create obj]\nobj work\n$o work',
'mk':'proc mk {} {return [C new]}\n[mk] work','mkv':'proc mk {} {C new}\nset o [mk]\n$o work',
'loop':'foreach o [list [C new] [C new]] {$o work}','hold':'set o [C new]\nset m work\n$o $m','lmap':'set o [C new]\nforeach m {work} {$o $m}',
'dict':'set d [dict create k [C new]]\n[dict get $d k] work','arr':'set a(o) [C new]\n$a(o) work','param':'proc run {obj} {$obj work}\nrun [C new]',
'evals':'set o [C new]\neval "$o work"','evall':'set o [C new]\neval [list $o work]','evalb':'set o [C new]\neval {$o work}','exp':'set o [C new]\n{*}[list $o work]',
'cmd':'set o [C new]\nset cmd [list $o work]\n{*}$cmd','after':'set o [C new]\nafter 0 [list $o work]\nafter 1 {set done 1}\nvwait done','alias':'set o [C new]\ninterp alias {} go {} $o work\ngo',
'trace':'set o [C new]\ntrace add variable tv write [list apply {{o args} {$o work}} $o]\nset tv 1','catch':'set o [C new]\nif {[catch {$o work} r]} {puts "bad $r"}',
'nseval':'namespace eval q {variable o [C new]\n $o work}','sub':'C create obj\nset x "[obj work]"\nputs <$x>','global':'set o [C new]\nproc f {} {global o; $o work}\nf',
'objdef':'set o [C new]\noo::objdefine $o method extra {} {my work}\n$o extra','objover':'C create obj\noo::objdefine obj {method work {} {puts ob; next}}\nobj work','objfwd':'C create obj\noo::objdefine obj forward go2 my work\nobj go2',
'subcl':'oo::class create Z {superclass C; method go2 {} {my work}}\n[Z new] go2','sublate':'oo::class create Z {superclass C}\noo::define Z method work {} {puts z; next}\n[Z new] work',
'info':'set o [C new]\nputs [expr {{work} in [info object methods $o -all]}]\n$o work','copy':'set o [C new]\nset p [oo::copy $o]\n$p work',
'cond':'set o [C new]\nif {[llength [info commands $o]]} {$o work} else {puts no}','switch':'set o [C new]\nswitch [info object class $o] {default {$o work}}','ivar':'oo::class create H {variable c; constructor {} {set c [C new]}; method run {} {$c work}}\n[H new] run',
'ns2':'namespace eval w {C create obj}\nw::obj work','twice':'set o [C new]\nset o [C new]\n$o work; $o work','str':'set o [C new]\nputs "work it"\n$o work',
'both':'oo::class create Y {method work {} {puts y}}\nforeach o [list [C new] [Y new]] {$o work}','cor':'proc body {o} {yield; $o work}\ncoroutine co body [C new]\nco',
}
GO={'filterw':'go','filterm':'go'}
for d,dt in DEF.items():
    for u,ut in USE.items():
        # a filter method can't be called straight; `argname` needs an argument
        t=ut.replace(' work',' go') if d in GO and u in('var','direct','named') else ut
        if d in GO and t is ut: continue
        if d=='argname': 
            if u not in('var','named','direct'): continue
            t=ut.replace(' work',' go')+'\n'+ut.replace(' work',' work 3')
        tail='\n[C new] go' if ' go ' in dt and d not in('export',) and 'go my' not in dt and d not in GO else ''
        t=t.replace('obj work\nobj go','obj work')
        if d=='argname' and u=='named': t='C create obj\nobj go\nobj work 3'
        w='work'
        if d in('fwdmy',): w+=' Impl'
        if d in('filter',): w+=' log'
        if d=='export': w+=' Hid'
        if d=='ren': w+=' old'
        if ' go' in dt+t: w+=' go'
        add(f'm.{d}.{u}',f'{dt}\n{t}{tail}\n',w)

# How a method reaches an unexported method `Help` of the same object.
IN={
'my':'my Help','var':'set m Help; my $m','exp':'{*}[list my Help]','evl':'eval my Help','evl2':'eval [list my Help]','evb':'eval {my Help}','sub':'puts <[my Help]>','tail':'tailcall my Help',
'code':'after 0 [namespace code {my Help}]; after 1 {set ::done 1}; vwait ::done','codel':'after 0 [namespace code [list my Help]]; after 1 {set ::done 1}; vwait ::done',
'whichmy':'set c [namespace which my]; $c Help','whichl':'set c [list [namespace which my] Help]; {*}$c','ns':'[self namespace]::my Help','nsc':'namespace eval [self namespace] {my Help}',
'try':'try {my Help} finally {puts z}','catch':'catch {my Help}','if':'if {[catch {my Help} r]} {puts $r}','loop':'foreach m {Help Help} {my $m}','lmap':'foreach m [list Help] {my $m}',
'apply':'apply [list {} {my Help} [self namespace]]','param':'my run2 Help','trace':'my variable t; trace add variable t write [namespace code {my Tr}]; set t 1','alias':'interp alias {} hh {} [namespace which my] Help; hh',
'switch':'switch a {a {my Help}}','dictfor':'dict for {k v} {a 1} {my Help}','uplevel':'uplevel 1 [list [namespace which my] Help]','str':'puts "Help me"; my Help','subst':'puts [subst {[my Help]}]',
'cor':'coroutine [self namespace]::co my Help','fwd':'my fw','sort':'puts [lsort -command [namespace code {my Cmp}] {2 1}]',
}
IN9={'callback':'after 0 [callback Help]; after 1 {set ::done 1}; vwait ::done','mymethod':'after 0 [mymethod Help]; after 1 {set ::done 1}; vwait ::done','link':'link Help; Help','link2':'link {hh Help}; hh','cbv':'set m Help; {*}[callback $m]','cbd':'set c [callback Help]; {*}$c'}
CL={
'one':'oo::class create C {\n method Help args {puts h}\n method Tr args {puts tr}\n method Cmp {a b} {return [expr {$a-$b}]}\n method run2 {m} {my $m}\n forward fw my Help\n method go {} {@}\n}\n[C new] go\n',
'sup':'oo::class create A {\n method Help args {puts h}\n method Tr args {puts tr}\n method Cmp {a b} {return [expr {$a-$b}]}\n}\noo::class create C {\n superclass A\n method run2 {m} {my $m}\n forward fw my Help\n method go {} {@}\n}\n[C new] go\n',
'late':'oo::class create C {\n method Tr args {puts tr}\n method Cmp {a b} {return [expr {$a-$b}]}\n method run2 {m} {my $m}\n forward fw my Help\n}\noo::define C method go {} {@}\noo::define C {method Help args {puts h}}\n[C new] go\n',
'over':'oo::class create A {method Help args {puts a}}\noo::class create C {\n superclass A\n method Help args {puts c; next}\n method Tr args {puts tr}\n method Cmp {a b} {return [expr {$a-$b}]}\n method run2 {m} {my $m}\n forward fw my Help\n method go {} {@}\n}\n[C new] go\n',
'obj':'oo::class create C {\n method Tr args {puts tr}\n method Cmp {a b} {return [expr {$a-$b}]}\n method run2 {m} {my $m}\n forward fw my Help\n}\nC create obj\noo::objdefine obj {\n method Help args {puts h}\n method go {} {@}\n export go\n}\nobj go\n',
'two':'--- lib.tcl\noo::class create A {\n method Help args {puts h}\n method Tr args {puts tr}\n method Cmp {a b} {return [expr {$a-$b}]}\n}\n--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\noo::class create C {\n superclass A\n method run2 {m} {my $m}\n forward fw my Help\n method go {} {@}\n}\n[C new] go\n',
'mix':'oo::class create M {\n method go {} {@}\n method run2 {m} {my $m}\n method Tr args {puts tr}\n method Cmp {a b} {return [expr {$a-$b}]}\n forward fw my Help\n}\noo::class create C {mixin M; method Help args {puts h}}\n[C new] go\n',
}
for c,ct in CL.items():
    for n,code in {**IN,**IN9}.items():
        w={'trace':'Tr','sort':'Cmp','param':'Help run2','fwd':'Help fw'}.get(n,'Help')
        add(f'i.{c}.{n}',ct.replace('@',code),w+' go',n in IN9)

# Instance variables `cnt`.
VA={
'read':'puts $cnt','braced':'puts ${cnt}','incr':'incr cnt; puts $cnt','append':'append cnt x; puts $cnt','expr':'puts [expr {$cnt+1}]','cond':'if {$cnt > 1} {puts big}','info':'puts [info exists cnt]','unset':'unset cnt; puts [info exists cnt]',
'varname':'set v [my varname cnt]; puts [set $v]','varname2':'upvar #0 [my varname cnt] loc; incr loc; puts $loc','myvar':'my variable cnt; puts $cnt','eval':'my eval {set cnt 8}; puts $cnt','evalp':'my eval {puts $cnt}','nsv':'puts [set [self namespace]::cnt]','nsv2':'namespace upvar [self namespace] cnt c; puts $c',
'str':'puts "cnt $cnt"','held':'set n cnt; puts [set $n]','loopn':'foreach n {cnt} {puts [set $n]}','trace':'trace add variable cnt write {apply {args {puts tr}}}; set cnt 2','lappend':'lappend cnt 1; puts [lindex $cnt end]','list':'puts [list $cnt cnt]','subst':'puts [subst {$cnt}]','foreach':'foreach cnt {1 2} {}; puts $cnt','lassign':'lassign {4 5} cnt; puts $cnt',
'catch':'catch {error x} cnt; puts $cnt','up':'my up cnt; puts $cnt','dict':'set cnt {a 1}; dict set cnt b 2; puts $cnt','scan':'scan 7 %d cnt; puts $cnt','regexp':'regexp {.} zz cnt; puts $cnt','apply':'puts [apply {{x} {set cnt 1; expr {$x+$cnt}}} $cnt]','vw':'after 0 [list set [my varname cnt] 6]; vwait [my varname cnt]; puts $cnt','local':'puts [llength [info vars cnt]]',
}
VC={
'decl':'oo::class create C {\n variable cnt\n constructor {} {set cnt 3}\n method up {n} {upvar 1 $n x; incr x}\n method go {} {@}\n}\n[C new] go\n',
'multi':'oo::class create C {\n variable other cnt more\n constructor {} {set cnt 3; set other 1}\n method up {n} {upvar 1 $n x; incr x}\n method go {} {@}\n}\n[C new] go\n',
'myv':'oo::class create C {\n constructor {} {my variable cnt; set cnt 3}\n method up {n} {upvar 1 $n x; incr x}\n method go {} {my variable cnt; @}\n}\n[C new] go\n',
'sup':'oo::class create A {variable cnt; constructor {} {set cnt 3}; method seen {} {puts s[info exists cnt]}}\noo::class create C {\n superclass A\n variable cnt\n method up {n} {upvar 1 $n x; incr x}\n method go {} {@}\n}\nset o [C new]\n$o go\n$o seen\n',
'mix':'oo::class create A {variable cnt; constructor {} {set cnt 3}; method seen {} {my variable cnt; puts s[info exists cnt]}}\noo::class create C {\n superclass A\n method up {n} {upvar 1 $n x; incr x}\n method go {} {my variable cnt; @}\n}\nset o [C new]\n$o go\n$o seen\n',
'late':'oo::class create C {constructor {} {set cnt 3}; variable cnt; method up {n} {upvar 1 $n x; incr x}}\noo::define C method go {} {@}\n[C new] go\n',
'late2':'oo::class create C {}\noo::define C variable cnt\noo::define C constructor {} {set cnt 3}\noo::define C method up {n} {upvar 1 $n x; incr x}\noo::define C {method go {} {@}}\n[C new] go\n',
'two':'--- lib.tcl\noo::class create A {variable cnt; constructor {} {set cnt 3}; method seen {} {puts s[info exists cnt]}}\n--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\noo::class create C {\n superclass A\n variable cnt\n method up {n} {upvar 1 $n x; incr x}\n method go {} {@}\n}\nset o [C new]\n$o go\n$o seen\n',
'unrel':'oo::class create D {variable cnt; method go {} {set cnt 1; puts d$cnt}}\noo::class create C {\n variable cnt\n constructor {} {set cnt 3}\n method up {n} {upvar 1 $n x; incr x}\n method go {} {@}\n}\n[D new] go\n[C new] go\nset cnt 9\nputs $cnt\n',
'objv':'oo::class create C {method up {n} {upvar 1 $n x; incr x}}\nC create obj\noo::objdefine obj {\n variable cnt\n method init {} {set cnt 3}\n method go {} {@}\n}\nobj init\nobj go\n',
'param':'oo::class create C {\n variable cnt\n constructor {} {set cnt 3}\n method up {n} {upvar 1 $n x; incr x}\n method set {cnt} {puts p$cnt}\n method go {} {@}\n}\nset o [C new]\n$o set 1\n$o go\n',
}
for c,ct in VC.items():
    for n,code in VA.items(): add(f'v.{c}.{n}',ct.replace('@',code),'cnt')

# Class names `Base` and `Kid`, object name `obj`.
KU={
'new':'[Kid new] m','create':'Kid create obj\nobj m','q':'[::Kid new] m','held':'set c Kid\n[$c new] m','loop':'foreach c {Base Kid} {[$c new] m}','define':'oo::define Kid method n {} {puts n}\n[Kid new] n','info':'puts [info class superclasses Kid]','isa':'puts [info object isa typeof [Kid new] Base]','isac':'puts [info object isa class Kid]',
'class':'puts [info object class [Kid new]]','inst':'Kid create o1\nputs [info class instances Kid]','destroy':'Kid destroy\nputs [llength [info commands Kid]]','again':'Kid destroy\noo::class create Kid {method m {} {puts again}}\n[Kid new] m','arg':'proc mk {c} {[$c new] m}\nmk Kid','list':'foreach c [list Base Kid] {[$c new] m}',
'mixin':'oo::class create X {mixin Kid}\n[X new] m','mixino':'oo::objdefine [Base create b] mixin Kid\nb m','objdef':'oo::objdefine Kid method s {} {puts s}\nKid s','cmds':'puts [llength [info commands ::Kid]]','subst':'puts "Kid here"\n[Kid new] m','rename':'rename Kid Kid2\n[Kid2 new] m','alias':'interp alias {} K {} Kid\n[K new] m','dict':'set d {k Kid}\n[[dict get $d k] new] m','setcls':'Base create b\noo::objdefine b class Kid\nb m','eval':'eval {[Kid new] m}','evals':'eval [list Kid create zz]\nzz m','sup2':'oo::class create Z {superclass Kid}\n[Z new] m',
}
KD={
'plain':'oo::class create Base {method m {} {puts b}}\noo::class create Kid {superclass Base; method m {} {puts k; next}}\n',
'nextto':'oo::class create Base {method m {} {puts b}}\noo::class create Kid {superclass Base; method m {} {puts k; nextto Base}}\n',
'defsup':'oo::class create Base {method m {} {puts b}}\noo::class create Kid {method m {} {puts k; next}}\noo::define Kid superclass Base\n',
'ctor':'oo::class create Base {constructor {} {puts cb}; destructor {puts db}; method m {} {puts b}}\noo::class create Kid {superclass Base; constructor {} {next; puts ck}}\n',
'two':'--- lib.tcl\noo::class create Base {method m {} {puts b}}\n--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\noo::class create Kid {superclass Base; method m {} {puts k; next}}\n',
'two2':'--- lib.tcl\noo::class create Base {method m {} {puts b}}\noo::class create Kid {superclass Base; method m {} {puts k; next}}\n--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\n',
'self':'oo::class create Base {method m {} {puts b}; method twin {} {[[info object class [self]] new] m}}\noo::class create Kid {superclass Base; method m {} {puts k; next}; method peer {} {Kid new}}\n[[Kid new] peer] m\n[Kid new] twin\n',
}
for c,ct in KD.items():
    for n,code in KU.items(): add(f'k.{c}.{n}',ct+code+'\n','Base Kid m'+(' obj' if n=='create' else ''))
NSK={'nse':'namespace eval n {\n oo::class create Kid {method m {} {puts k}}\n proc f {} {[Kid new] m}\n}\nn::f\n[n::Kid new] m\n','nsp':'namespace eval n {oo::class create Kid {method m {} {puts k}}; namespace export Kid}\nnamespace import n::Kid\n[Kid new] m\n','nst':'namespace eval n {oo::class create Kid {method m {} {puts n}}}\noo::class create Kid {method m {} {puts g}}\n[Kid new] m\n[n::Kid new] m\n','nspath':'namespace eval n {oo::class create Kid {method m {} {puts n}}}\nnamespace path n\n[Kid new] m\n'}
for n,t in NSK.items(): add(f'k.ns.{n}',t,'Kid m')

# Tcl 9.0: class methods, private members, properties, singletons.
N={
'cm':'oo::class create C {classmethod work {} {puts w}; method go {} {[self class] work}}\nC work\n[C new] go\n[C new] work',
'cmsub':'oo::class create A {classmethod work {} {puts w}}\noo::class create C {superclass A}\nC work\n[C new] work','cmmy':'oo::class create C {classmethod work {} {puts [my Help]}; classmethod Help {} {return h}}\nC work',
'selfm':'oo::class create C {self method work {} {puts w}}\nC work','selfb':'oo::class create C {self {method work {} {puts w}; method two {} {my work}}}\nC work\nC two','init':'oo::class create C {initialise {variable work 4}; method go {} {classvariable work; puts $work; incr work}}\n[C new] go\n[C new] go',
'myclass':'oo::class create C {classmethod work {} {puts w}; method go {} {myclass work}}\n[C new] go',
'priv':'oo::class create C {private method work {} {puts p}; method go {} {my work}}\n[C new] go','privb':'oo::class create C {private {method work {} {puts p}; variable x}; method go {} {my work; set x 1; puts $x}}\n[C new] go',
'privs':'oo::class create A {private method work {} {puts a}; method go {} {my work}}\noo::class create C {superclass A; method work {} {puts c}}\n[C new] go\n[C new] work','privv':'oo::class create A {private variable work; constructor {} {set work 1}; method go {} {puts $work}}\noo::class create C {superclass A; variable work; constructor {} {next; set work 2}; method two {} {puts $work}}\nset o [C new]\n$o go\n$o two',
'prive':'oo::class create C {method work -private {} {puts p}; method go {} {my work}}\n[C new] go','exp':'oo::class create C {method Work -export {} {puts p}; method work -unexport {} {puts q}; method go {} {my work}}\n[C new] Work\n[C new] go',
'privo':'oo::class create C {private method work {} {puts p}; method go {o} {$o work}}\n[C new] go [C new]',
'single':'oo::singleton create C {method work {} {puts w}}\n[C new] work\nset o [C new]\n$o work','abs':'oo::abstract create A {method go {} {my work}}\noo::class create C {superclass A; method work {} {puts w}}\n[C new] go',
}
for n,t in N.items(): add(f'n.{n}',t+'\n','work Work go',True)
PR={
'rw':'set o [C new -work 1]\nputs [$o configure -work]\n$o configure -work 2\nputs [$o cget]','my':'set o [C new -work 1]\n$o go','all':'set o [C new -work 1]\nputs [lsort [dict values [$o configure]]]\n$o go','held':'set o [C new -work 1]\nset p -work\nputs [$o configure $p]\n$o go','two':'set o [C new -work 1 -rest 2]\n$o configure -work 5 -rest 6\nputs [$o configure -work]','sub':'oo::configurable create Z {superclass C; method z {} {puts [my configure -work]}}\nset o [Z new -work 4]\n$o z\n$o go','loop':'set o [C new -work 1]\nforeach p {-work -rest} {puts [$o configure $p]}\n$o go','dict':'set d {-work 7}\nset o [C new {*}$d]\n$o go','abbr':'set o [C new -work 3]\nputs [$o configure -wor]\n$o go',
}
PB='{\n %s\n variable work rest\n constructor args {set rest 0; my configure {*}$args}\n method cget {} {return $work}\n method go {} {puts g$work}\n}\n'
PD={'plain':'property work rest','sep':'property work\n property rest','getset':'property rest\n property work -get {return $work} -set {set work x$value}','kind':'property rest\n property work -kind readwrite','getmy':'property rest\n property work -get {my cget}'}
for d,dt in PD.items():
    for n,t in PR.items(): add(f'p.{d}.{n}','oo::configurable create C '+PB%dt+t+'\n','work',True)
add('p.late.rw','oo::configurable create C {variable work; method go {} {puts $work}}\noo::define C property work\nset o [C new]\n$o configure -work 1\n$o go\nputs [$o configure -work]\n','work',True)
add('p.std.set','oo::configurable create C {variable work; property work; constructor {} {set work 1}; method go {} {puts [my <ReadProp-work>]}}\n[C new] go\n','work',True)

# Names built at run time: an accepted limit.
RT={'evals':'set x rk\n$o wo$x','fmt':'$o [format %s%s wo rk]','join':'$o [join {wo rk} {}]','sub':'eval "\\$o wo[string trim { rk }]"','def':'oo::define C method [string cat wo rk2] {} {my work}\n$o work2','info':'foreach m [info class methods C] {$o $m}','map':'$o [string map {x k} worx]'}
for n,t in RT.items(): add(f'rt.{n}','oo::class create C {method work {} {puts w}}\nset o [C new]\n'+t+'\n','work')

# Several names for a method that a rename must not change the export of, or that is taken.
def new_names(files,word):
    """(label, new name): a free one, one that changes whether Tcl exports a method, and one that is taken."""
    taken={'work':'other go Help Impl log','Help':'Tr Cmp run2','cnt':'other more','Kid':'Base','Base':'Kid','go':'work','m':'n'}.get(word,'')
    text='\n'.join(files.values())
    yield 'free','Zfresh' if word[0].isupper() else 'zfresh'
    if word in('work','m','go','Work'): yield 'case','zfresh' if word[0].isupper() else 'Zfresh'
    for t in taken.split():
        if re.search(rf'\b{t}\b',text): yield 'taken',t; break

NEW[0]=new_names
if __name__=='__main__': main()
