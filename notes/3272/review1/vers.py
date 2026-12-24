from h2 import *
P={'incr':'proc sum {names} {\nset a 1\nset b 2\nset t 0\nforeach x $names {incr t [set $x]}\nreturn $t\n}\nputs [sum {a b}]\n',
'switch':'proc p v {\nset n 41\nswitch [set $v] {41 {puts yes}}\n}\np n\n',
'switchfe':'proc p v {\nset n 41\nswitch [foreach $v 77 {}] {"" {puts $n}}\n}\np n\n',
'str':'proc p v {\nset n 41\nif {"[set $v]" eq "41"} {puts yes}\n}\np n\n',
'str84':'proc p v {\nset n 41\nif {"[set $v]" == "41"} {puts yes}\n}\np n\n',
'lev':'proc p {lev} {\nset n 41\nupvar $lev n m\nset m 77\nputs $n\n}\np 0\n',
'rd':'proc rd {nm} {upvar 1 $nm z; puts $z}\nproc p v {\nset n 41\nrd $v\n}\np n\n',
'prec':'set v tcl_; append v precision; upvar #0 $v q; set q 3; puts [expr {1/3.0}]\n',
'prec2':'proc f {} {set v tcl_; append v precision; upvar #0 $v q; set q 3; puts [expr {1/3.0}]}\nf\n',
'prec3':'set v tcl_; append v precision; foreach $v 3 {}; puts [expr {1/3.0}]\n',
}
for k,s in P.items():
    for v in ('8.4','8.5','8.6','9.0','9.1'):
        x=fast((s,v)); r=x[2] if x else 'TO'
        print(k,v,'ok' if not r else (r[0],r[3],r[4],r[5]))
