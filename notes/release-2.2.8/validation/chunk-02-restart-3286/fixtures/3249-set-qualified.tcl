package require tcltest
set ::x 1
::tcltest::test t d -body {puts $x}
