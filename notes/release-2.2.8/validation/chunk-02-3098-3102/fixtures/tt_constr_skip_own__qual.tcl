package require tcltest
::tcltest::test t1 {d} -constraints nope -body {puts $x}
