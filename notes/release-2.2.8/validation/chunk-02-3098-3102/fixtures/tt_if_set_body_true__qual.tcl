package require tcltest
::tcltest::test t1 {d} -body {if {1} {set x 1}; puts $x}
