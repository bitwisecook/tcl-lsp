set argc 1; package require tcltest
::tcltest::test t d -body {unset -nocomplain a; set a(k) 1; if {[info exists a(k)]} {puts $a(k)}}
