# more ways: the object in a local is replaced, redefinitions, class changes
from progs import CL,W,B,HERE
import os,re,sys,subprocess
H='set n 0\nproc mkb {} {B new}\nproc swapn v {upvar 1 $v o; set o [B new]; return 1}\nproc swapu {} {uplevel 1 {set o [B new]}; return 1}\nproc swaps s {uplevel 1 $s; return 1}\n'
F={
'brset':'set o [A new]\nif {!$f} {set n [swapn o]}\nreturn $o','brif':'set o [A new]\nif {!$f && [swapn o]} {}\nreturn $o','brup':'set o [A new]\nif {!$f} {swapu}\nreturn $o','brupset':'set o [A new]\nif {!$f} {set n [swapu]}\nreturn $o',
'brscr':'set o [A new]\nif {!$f} {swaps {set o [B new]}}\nreturn $o','brscrset':'set o [A new]\nif {!$f} {set n [swaps {set o [B new]}]}\nreturn $o','evalset':'set o [A new]\nif {!$f} {eval {set o [B new]}}\nreturn $o','evalcomp':'set o [A new]\nset s {set o [B new]}\nif {!$f} {eval $s}\nreturn $o',
'compname':'set o [A new]\nset v o\nif {!$f} {set $v [B new]}\nreturn $o','brcompname':'set o [A new]\nset v o\nif {!$f} {set n [set $v [B new]]}\nreturn $o','innerset':'set o [A new]\nif {!$f} {list [set o [B new]]}\nreturn $o','innerset2':'set o [A new]\nif {!$f && [string length [set o [B new]]]} {}\nset o',
'upv0':'set o [A new]\nupvar 0 o p\nif {!$f} {set p [B new]}\nreturn $o','foreach':'set o [A new]\nif {!$f} {foreach o [list [B new]] {}}\nreturn $o','lassign':'set o [A new]\nif {!$f} {lassign [list [B new]] o}\nreturn $o','catchv':'set o [A new]\nif {!$f} {catch {B new} o}\nreturn $o',
'dictup':'set o [A new]\nset d [dict create k [B new]]\nif {!$f} {dict with d {}; set o $k}\nreturn $o','dictwith':'set o [A new]\nset d [dict create o [B new]]\nif {!$f} {dict with d {}}\nreturn $o','apply1':'set o [A new]\nif {!$f} {apply {{} {upvar 1 o p; set p [B new]}}}\nreturn $o','trace':'set o [A new]\ntrace add variable o read {apply {{n a b} {upvar 1 $n v; if {!$::tf} {set v [B new]}}}}\nset ::tf $f\nreturn $o',
'tryv':'set o [A new]\ntry {if {!$f} {set o [B new]}} finally {}\nreturn $o','arr':'set a(x) [A new]\nif {!$f} {set a(x) [B new]}\nreturn $a(x)','arr2':'array set a [list x [A new]]\nif {!$f} {array set a [list x [B new]]}\nreturn $a(x)','glob':'global g\nset g [A new]\nif {!$f} {mkg}\nreturn $g','nsv':'variable w\nset w [A new]\nif {!$f} {set ::w [B new]}\nreturn $w',
'compcls':'foreach c {A B} {if {$c eq [lindex {B A} $f]} {return [$c new]}}','params':'pick $f [A new] [B new]','subst':'subst {[if {$f} {A new} else {B new}]}','concat':'if {$f} {concat [A new]} else {concat [B new]}','substr':'if {$f} {return "[A new]"}\nreturn "[mkb]"','idn':'if {$f} {string trim [A new]} else {string trim [B new]}','copy':'if {$f} {oo::copy [A new]} else {oo::copy [B new]}',
'mklist':'lindex [mk2] $f','retset':'if {$f} {return [set z [A new]]}\nreturn [set z [B new]]','semis':'if {$f} {return [A new]}; B new','switchre':'switch -regexp -- $f {^1$ {A new} . {B new}}','dictget':'dict get [dict create 1 [A new] 0 [B new]] $f','incrd':'if {[incr f]>1} {A new} {B new}','thenkw':'if $f then {A new} else {B new}','lm':'lindex [lmap c {B A} {$c new}] $f','ens':'maker $f','alias':'aliasb\nif {$f} {return [A new]}\nahead','objm':'set o [A new]\nif {!$f} {$o turn}\nreturn $o','destroyre':'set o [A create ::ob$f]\nif {!$f} {$o destroy; B create ::ob$f}\nreturn $o',
}
H+='proc mkg {} {set ::g [B new]}\nproc pick {f a b} {if {$f} {return $a}; return $b}\nproc mk2 {} {list [B new] [A new]}\nnamespace eval mks {namespace export 0 1; proc 1 {} {A new}; proc 0 {} {B new}; namespace ensemble create}\nproc maker f {mks $f}\nproc aliasb {} {interp alias {} ahead {} mkb}\noo::define A method turn {} {oo::objdefine [self] class ::B}\n'
HL=H.replace('namespace eval mks {namespace','namespace eval mks {namespace').split('\n')
def need(body):
    out=[];seen=body;
    for _ in range(3):
        for l in HL:
            m=re.match(r'(?:proc|namespace eval|set) (\w+)',l)
            nm=m.group(1) if m else ('turn' if 'turn' in l else None)
            if l and l not in out and nm and re.search(r'(?<![\w])'+nm+r'(?![\w])',seen): out.append(l);seen+=l
    return ''.join(l+'\n' for l in HL if l in out)
P={}
for k,body in F.items():
    for w in ('proc','meth'):
        d=CL+need(body)
        if w=='proc':d+='proc mk {f} {\n%s\n}\n'%body;c='mk %s'
        else:d+='oo::class create F {method mk {f} {\n%s\n}}\nset fac [F new]\n'%body;c='$fac mk %s'
        P[f'{k}.{w}']=(d+'set x [%s]\nputs [$x b]\nset y [%s]\nputs [$y m]\nputs [[%s] m]\n'%((c%0),(c%0),(c%1)))
X={'redefproc':'proc mk {} {A new}\nproc mk {} {B new}\n','renproc':'proc mk {} {A new}\nrename mk mko\nrename mkb mk\n','evproc':'proc mk {} {A new}\neval {proc mk {} {B new}}\n','ifproc':'if {[info exists ::zz]} {proc mk {} {A new}} else {proc mk {} {B new}}\n','aliasproc':'proc mk {} {A new}\nrename mk {}\ninterp alias {} mk {} mkb\n','redefcls':'proc mk {} {A new}\nA destroy\noo::class create A {method m {} {return A2m}; method b {} {return A2b}}\n','defm':'proc mk {} {A new}\noo::define A method b {} {return Ab2}\n','objmix':'proc mk {} {set o [A new]; oo::objdefine $o mixin ::Mx; return $o}\noo::class create Mx {method b {} {return Mb}}\n','objcls':'proc mk {} {set o [A new]; oo::objdefine $o class ::B; return $o}\n','sub':'oo::class create C {superclass A; method b {} {return Cb}}\nproc mk {} {C new}\n','nsproc':'namespace eval q {proc mk {} {A new}}\nproc mk {} {B new}\n'}
for k,d in X.items():P[k+'.n']=CL+need(d)+d+'set x [mk]\nputs [$x b]\nputs [$x m]\n'
