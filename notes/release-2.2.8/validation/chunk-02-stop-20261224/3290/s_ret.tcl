set argc 1; package require tcltest
::tcltest::test t d -body {if {$argc} {set x 1; set y 1}; if {![info exists x] || ![info exists y]} return; puts $x$y}
