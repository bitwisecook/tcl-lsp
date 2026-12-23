package require tcltest
::tcltest::test t d -body {set ::a(k) 1; if {$argc} {unset ::a; set ::a(k) 2}; puts $::a(k)}
