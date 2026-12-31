import qlib
qlib.P.clear()
qlib.P.update({
'lp_01':'proc f {} {\n    set s 0\n    foreach i {1 2 3} {\n        puts $s\n        incr s $i\n    }\n}\nf\n',
'lp_02':'proc f {} {\n    set i 0\n    while {$i < 3} {\n        puts $i\n        incr i\n    }\n}\nf\n',
'lp_03':'proc f {} {\n    set prev none\n    foreach i {a b c} {\n        puts "$prev $i"\n        set prev $i\n    }\n}\nf\n',
'lp_04':'proc f {} {\n    foreach i {a b c} {\n        if {[info exists prev]} {puts $prev}\n        set prev $i\n    }\n}\nf\n',
'lp_05':'proc f {} {\n    set l {}\n    for {set i 0} {$i < 3} {incr i} {\n        lappend l $i\n        puts $l\n    }\n}\nf\n',
'lp_06':'set prev none\nforeach i {a b c} {\n    puts "$prev $i"\n    set prev $i\n}\n',
'lp_07':'proc f {} {\n    set d {}\n    foreach i {a b a} {\n        dict incr d $i\n        puts $d\n    }\n}\nf\n',
'lp_08':'proc f {} {\n    set s 0\n    foreach i {1 2 3} {\n        puts $s\n        incr s $i\n    }\n    return $s\n}\nputs [f]\n',
'ns_01':'namespace eval a {variable v 1; proc f {} {variable v; puts $v}}\na::f\n',
'ns_02':'namespace eval a {proc g {} {}; proc f {} {puts [namespace which g]}}\na::f\n',
'ns_03':'namespace eval a {proc f {} {namespace eval b {puts [namespace current]}}}\na::f\n',
'ns_04':'namespace eval a {proc f {} {puts [namespace qualifiers x::y]}}\na::f\n',
'ns_05':'namespace eval a {proc g {} {puts hi}; proc f {} {eval [namespace code g]}}\na::f\n',
'ns_06':'namespace eval a {proc f {} {proc h {} {puts h}}}\na::f\nputs [info commands h]\n',
'ns_07':'namespace eval a {proc f {} {set ::a::z 1; puts [info vars z]}}\na::f\n',
'ns_08':'namespace eval a {proc f {} {puts [uplevel 1 {namespace current}]}}\na::f\n',
'br_01':'set x {$z}\nputs $x\n',
'br_02':'proc f {} {\n    set x {$z}\n    puts $x\n}\nf\n',
'br_03':'proc f {} {\n    puts {cost: $5 $total}\n    return 1\n}\nf\n',
'br_04':'proc f {} {\n    regexp {a$b} x\n    puts {[$cmd]}\n}\nf\n',
})
