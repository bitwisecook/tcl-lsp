set argc 1; package require tcltest
::tcltest::test t d -body {if {$argc} {set x 1}; if {$argc && [info exists x]} {puts $x}}
