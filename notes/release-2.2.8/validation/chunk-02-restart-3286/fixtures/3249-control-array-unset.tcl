package require tcltest
::tcltest::test t d -body {set ::a(k) 1; if {$argc >= 0} {unset ::a}; puts $::a(k)}
