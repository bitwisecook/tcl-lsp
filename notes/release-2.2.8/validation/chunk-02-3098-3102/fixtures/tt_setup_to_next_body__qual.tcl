package require tcltest
::tcltest::test t1 {d} -setup {set x 1} -body {}
::tcltest::test t2 {d} -body {puts $x}
