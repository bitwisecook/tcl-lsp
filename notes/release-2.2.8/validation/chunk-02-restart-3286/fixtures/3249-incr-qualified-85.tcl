package require tcltest
incr ::x
::tcltest::test t d -body {puts $x}
