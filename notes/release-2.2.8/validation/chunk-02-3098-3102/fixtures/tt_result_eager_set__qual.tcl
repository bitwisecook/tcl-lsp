package require tcltest
set r 5
::tcltest::test t1 {d} -body {set x 5} -result $r
