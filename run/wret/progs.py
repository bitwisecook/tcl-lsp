# a procedure or method that returns one of two objects, and classes with a `new` or `create` of their own
import subprocess,os,re,sys
HERE=os.path.dirname(os.path.abspath(__file__));B=os.environ.get('BIN',HERE+'/../../bin')+'/';W=os.environ.get('W','/tmp/steward-wret');os.makedirs(W,exist_ok=True);os.chdir(W)
CL='oo::class create A {method m {} {return Am}; method a {} {return Aa}}\noo::class create B {method m {} {return Bm}; method b {} {return Bb}}\n'
F={
'ifret':'if {$f} {return [A new]} else {B new}','ifretrev':'if {$f} {A new} else {return [B new]}','if2':'if {$f} {A new} else {B new}','ifseq':'if {$f} {return [A new]}\nreturn [B new]','ifseqimp':'if {$f} {return [A new]}\nB new',
'elseif':'if {$f==1} {return [A new]} elseif {$f==0} {B new}','switch':'switch $f {1 {return [A new]} default {B new}}','switch2':'switch $f 1 {A new} 0 {B new}','switchfall':'switch $f {2 - 1 {A new} default {return [B new]}}',
'try':'try {if {$f} {return [A new]}; B new} finally {set z 1}','tryon':'try {if {!$f} {error x}; A new} on error {} {B new}','trytrap':'try {if {!$f} {throw X x}; return [A new]} trap X {} {B new}',
'catch':'if {[catch {if {!$f} {error x}; A new} r]} {set r [B new]}\nset r','catchret':'catch {if {$f} {return [A new]}; error x}\nB new',
'loop':'foreach x {1 2} {if {$f} {return [A new]}}\nB new','while':'while {$f} {return [A new]}\nB new','for':'for {set i 0} {$i<$f} {incr i} {return [A new]}\nB new',
'var':'set o [A new]\nif {!$f} {set o [B new]}\nreturn $o','varset':'set o [A new]\nif {!$f} {set o [B new]}\nset o','ternary':'return [expr {$f ? [A new] : [B new]}]','exprlast':'expr {$f ? [A new] : [B new]}',
'nestif':'if {$f} {if {1} {return [A new]}} else {if {1} {B new}}','list':'return [lindex [list [B new] [A new]] $f]','retcode':'if {!$f} {return -code return [B new]}\nA new','level':'if {!$f} {return -level 1 [B new]}\nA new','retcodeok':'if {!$f} {return -code ok [B new]}\nA new',
'cls':'set c [expr {$f ? "A" : "B"}]\n$c new','clsif':'set c A\nif {!$f} {set c B}\nreturn [$c new]','eval':'if {$f} {return [A new]}\neval {B new}','uplevel':'if {$f} {return [A new]}\nuplevel 1 {B new}','apply':'if {$f} {return [A new]}\napply {{} {B new}}','call':'if {$f} {return [A new]}\nmkb','tail':'if {!$f} {tailcall mkb}\nA new','create':'if {$f} {return [A create o$f$::n]} else {B create o$f$::n}','timeif':'time {if {$f} {return [A new]}}\nB new','upv':'upvar #0 g g\nset g [A new]\nif {!$f} {setg}\nreturn $g','dictfor':'dict for {k v} {a 1} {if {$f} {return [A new]}}\nB new','andor':'if {$f && [return [A new]]} {}\nB new','retinset':'set x [if {$f} {return [A new]}]\nB new'}
N={ # classes with own new/create
'selfnew':('oo::class create B {method m {} {return Bm}; method b {} {return Bb}}\noo::class create A {self method new {} {B create ::q[incr ::n]}; method m {} {return Am}; method a {} {return Aa}}\n','A new'),
'selfcreate':('oo::class create B {method m {} {return Bm}; method b {} {return Bb}}\noo::class create A {self method create {x} {B new}; method m {} {return Am}; method a {} {return Aa}}\n','A create zz'),
'objdef':('oo::class create B {method m {} {return Bm}; method b {} {return Bb}}\noo::class create A {method m {} {return Am}; method a {} {return Aa}}\noo::objdefine A method new {} {B new}\n','A new'),
'objfwd':('oo::class create B {method m {} {return Bm}; method b {} {return Bb}}\noo::class create A {method m {} {return Am}; method a {} {return Aa}}\noo::objdefine A forward new B new\n','A new'),
'selffwd':('oo::class create B {method m {} {return Bm}; method b {} {return Bb}}\noo::class create A {self forward new B new; method m {} {return Am}; method a {} {return Aa}}\n','A new'),
'meta':('oo::class create B {method m {} {return Bm}; method b {} {return Bb}}\noo::class create M {superclass oo::class; method new {} {B new}}\nM create A {method m {} {return Am}; method a {} {return Aa}}\n','A new'),
'mymeta':('oo::class create B {method m {} {return Bm}; method b {} {return Bb}}\noo::class create A {self {method new {} {B new}; method mk {} {return [my new]}}; method m {} {return Am}; method a {} {return Aa}}\n','A mk'),
'mixin':('oo::class create B {method m {} {return Bm}; method b {} {return Bb}}\noo::class create X {method new {} {B new}}\noo::class create A {method m {} {return Am}; method a {} {return Aa}}\noo::objdefine A mixin X\n','A new'),
'rename':('oo::class create B {method m {} {return Bm}; method b {} {return Bb}}\noo::class create A {method m {} {return Am}; method a {} {return Aa}}\nrename A A0\nrename B A\n','A new'),
'unk':('oo::class create B {method m {} {return Bm}; method b {} {return Bb}}\noo::class create A {method m {} {return Am}; method a {} {return Aa}; self {unexport new; method unknown {args} {B new}}}\n','A new'),
'filter':('oo::class create B {method m {} {return Bm}; method b {} {return Bb}}\noo::class create A {method m {} {return Am}; method a {} {return Aa}; self {method fl args {B create ::r[incr ::n]}; filter fl}}\n','A new'),
}
P={}
for k,body in F.items():
    for w in ('proc','meth'):
        d=CL+'set n 0\nproc mkb {} {B new}\nproc setg {} {set ::g [B new]}\n'
        if w=='proc':d+='proc mk {f} {\n%s\n}\n'%body;c='mk %s'
        else:d+='oo::class create F {method mk {f} {\n%s\n}}\nset fac [F new]\n'%body;c='$fac mk %s'
        P[f'{k}.{w}']=(d+'incr n\nset x [%s]\nputs [$x b]\nincr n\nset y [%s]\nputs [$y m]\nputs [[%s] m]\n'%((c%0),(c%0),(c%1)))
for k,(d,c) in N.items():P[k+'.n']='set n 0\n'+d+f'set x [{c}]\nputs [$x b]\nset y [{c}]\nputs [$y m]\n'
