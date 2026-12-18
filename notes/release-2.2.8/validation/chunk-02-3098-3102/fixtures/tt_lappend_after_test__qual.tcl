package require tcltest
::tcltest::test t1 {d} -body {puts $x}
lappend x 1
