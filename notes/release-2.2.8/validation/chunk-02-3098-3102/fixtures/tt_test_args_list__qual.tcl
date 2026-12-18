package require tcltest
set opts {-body {puts $x}}
::tcltest::test t1 {d} {*}$opts
