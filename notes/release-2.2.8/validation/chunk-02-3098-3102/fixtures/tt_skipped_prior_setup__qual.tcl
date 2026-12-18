package require tcltest
::tcltest::test t1 {d} -constraints nope -setup {set x 1} -body {}
::tcltest::test t2 {d} -body {puts $x}
