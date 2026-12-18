package require tcltest
::tcltest::test t1 {d} -body {set x 1}
puts hi
::tcltest::test t2 {d} -body {puts $x}
