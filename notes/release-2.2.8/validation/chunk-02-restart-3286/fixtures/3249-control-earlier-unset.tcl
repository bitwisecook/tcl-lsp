package require tcltest
::tcltest::test s d -body {set ::x 1; unset x}
::tcltest::test t d -body {puts $x}
