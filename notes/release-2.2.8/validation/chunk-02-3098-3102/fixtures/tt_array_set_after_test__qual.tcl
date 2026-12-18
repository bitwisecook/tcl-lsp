package require tcltest
::tcltest::test t1 {d} -body {puts $a(1)}
array set a {1 one}
