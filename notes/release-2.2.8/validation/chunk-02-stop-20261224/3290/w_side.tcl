set argc 1; package require tcltest
::tcltest::test t d -body {if {$argc} {set x 1}; if {[info exists x] && [unset x; expr 1]} {puts $x}}
