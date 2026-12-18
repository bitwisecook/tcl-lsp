package require tcltest
::tcltest::test t1 {d} -body {set d {a 1}; dict with d {}; puts $a}
