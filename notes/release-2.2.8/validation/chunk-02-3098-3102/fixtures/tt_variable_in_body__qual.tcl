package require tcltest
::tcltest::test t1 {d} -body {variable vv; set vv 1}
::tcltest::test t2 {d} -body {variable vv; puts $vv}
