"""A method that no class has, on a value from a call that may return A or B. python3 nosuch.py OUTDIR writes the programs; each must keep W308."""
import sys,os
C='oo::class create B {method onlyb {} {return b}}\noo::class create A {method onlya {} {return a}}\n'
P={
'two-if':'proc mk {c} {if {$c} {return [A new]}; return [B new]}',
'two-last':'proc mk {c} {if {$c} {A new} else {B new}}',
'two-mixed':'proc mk {c} {if {$c} {B new} else {set v [A new]; return $v}}',
'try-err':'proc mk {c} {try {A new} on error {} {return [B new]}}',
'try-err-in-if':'proc mk {c} {if {$c} {try {B new} on error {} {return [A new]}} else {A new}}',
'try-fin':'proc mk {c} {try {return [A new]} finally {set z 1}}',
'switch':'proc mk {c} {switch $c {1 {return [A new]} default {return [B new]}}}',
'switch-last':'proc mk {c} {switch $c {1 {A new} default {B new}}}',
'switch-nodef':'proc mk {c} {switch $c {1 {return [A new]} 2 {return [B new]}}; A new}',
'while-ret':'proc mk {c} {while {$c == 1} {return [A new]}; B new}',
'foreach-last':'proc mk {c} {foreach x {1 2} {if {$x == $c} {return [A new]}}}',
'dead':'proc mk {c} {if {$c} {return [A new]; set z 1}}',
'dead2':'proc mk {c} {return [A new]; set z 1}',
'after-err':'proc mk {c} {if {!$c} {error no}; set r [A new]; return $r}',
'catch-before':'proc mk {c} {catch {set z [expr {$c+1}]}; return [A new]}',
'eval-before':'proc mk {c} {eval {set z 4}; return [A new]}',
'time-before':'proc mk {c} {time {set z 4}; return [A new]}',
'var-last':'proc mk {c} {set r [A new]; set r}',
'nested':'proc m1 {c} {if {$c} {A new} else {B new}}\nproc mk {c} {return [m1 $c]}',
'tailcall':'proc m1 {c} {A new}\nproc mk {c} {tailcall m1 $c}',
'create':'proc mk {c} {return [A create ::ob[incr ::cnt]]}',
}
for n,p in P.items():
    for k,u in (('var','set o [mk 1]\nputs [catch {$o nosuch}]'),('direct','puts [catch {[mk 1] nosuch}]')):
        open(os.path.join(sys.argv[1],f'{n}.{k}.tcl'),'w').write(C+p+'\n'+u+'\n')
