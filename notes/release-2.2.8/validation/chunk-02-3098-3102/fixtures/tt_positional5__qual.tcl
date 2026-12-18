package require tcltest
::tcltest::test t1 d {} {set x 1} 1
::tcltest::test t2 d {} {puts $x} {}
