package require tcltest
::tcltest::test s d -body {set ::x 1}
::tcltest::test t d -body {puts $x}
