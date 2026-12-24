set argc 1; package require tcltest
::tcltest::test t d -body {rename info info2; proc info args {return 1}; if {[info exists zz] && [info exists yy]} {puts $zz}}
