package require tcltest
set b {puts $x}
::tcltest::test t1 {d} -body $b
