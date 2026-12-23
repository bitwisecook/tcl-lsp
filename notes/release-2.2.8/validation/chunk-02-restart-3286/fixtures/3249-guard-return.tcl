package require tcltest
if {![info exists ::x]} return
::tcltest::test t d -body {puts $x}
