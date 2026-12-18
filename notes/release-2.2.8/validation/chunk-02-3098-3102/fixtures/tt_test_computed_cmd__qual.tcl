package require tcltest
set cmd ::tcltest::test
$cmd t1 {d} -body {set x 1}
$cmd t2 {d} -body {puts $x}
