package require tcltest
::tcltest::test t d -body {set ::x(a) 1; puts $x(a)}
