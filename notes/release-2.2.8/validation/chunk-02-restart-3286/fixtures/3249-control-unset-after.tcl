package require tcltest
set ::x 1; unset ::x
::tcltest::test t d -body {puts $x}
