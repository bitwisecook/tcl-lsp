package require tcltest
proc mytest {args} {uplevel 1 [list ::tcltest::test {*}$args]}
mytest t1 {d} -body {set x 1}
mytest t2 {d} -body {puts $x}
