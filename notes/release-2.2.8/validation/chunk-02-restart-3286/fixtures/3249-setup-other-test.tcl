package require tcltest
::tcltest::test s d -setup {set ::x 1} -body {}
::tcltest::test t d -body {puts $x}
