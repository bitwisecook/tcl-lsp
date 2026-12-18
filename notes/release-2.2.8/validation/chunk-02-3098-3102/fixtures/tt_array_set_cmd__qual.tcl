package require tcltest
::tcltest::test t1 {d} -body {array set a {1 one}}
::tcltest::test t2 {d} -body {puts $a(1)}
