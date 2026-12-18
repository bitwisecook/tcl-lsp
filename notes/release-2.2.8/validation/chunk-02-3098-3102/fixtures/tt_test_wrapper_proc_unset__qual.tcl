package require tcltest
proc mytest {args} {uplevel 1 [list ::tcltest::test {*}$args]}
mytest t2 {d} -body {puts $x}
