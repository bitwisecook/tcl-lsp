package require tcltest
proc clobber {} {uplevel 1 {unset -nocomplain x}}
::tcltest::test t1 {d} -body {set x 1}
clobber
::tcltest::test t2 {d} -body {puts $x}
