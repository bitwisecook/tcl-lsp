package require tcltest
::tcltest::test t1 {d} -body {set x 1}
set opts [list -body {puts $x}]
::tcltest::test t2 {d} {*}$opts
