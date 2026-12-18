package require tcltest
::tcltest::test t1 {d} -body {catch {set x 1}; puts $x}
