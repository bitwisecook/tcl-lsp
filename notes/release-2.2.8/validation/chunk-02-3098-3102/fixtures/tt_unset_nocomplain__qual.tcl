package require tcltest
::tcltest::test t1 {d} -body {unset -nocomplain x; puts $x}
