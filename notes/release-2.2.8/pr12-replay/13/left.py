import qlib
qlib.P.clear(); qlib.P.update({
'l1':'namespace eval a {\n    namespace eval tcl::mathfunc {proc twice x {expr {$x * 2}}}\n    proc f {} {puts [expr {twice(4)}]}\n}\na::f\n',
'l2':'namespace eval a {\n    proc k {x y} {string compare $x $y}\n    proc f {} {puts [lsort -command k {b a}]}\n}\na::f\n',
'l3':'set x {$q}\nif {$x eq {$q}} {puts 1}\n',
'l4':'proc f {} {\nset p none\ntime {\n    puts $p\n    set p 1\n} 2\nputs end\n}\nf\n',
'l5':'set p none\ntime {\n    puts $p\n    set p 1\n} 2\n'})
