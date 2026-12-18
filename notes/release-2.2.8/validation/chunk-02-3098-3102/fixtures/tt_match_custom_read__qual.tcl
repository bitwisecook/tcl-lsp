package require tcltest
proc mine {e a} {expr {$e eq $a}}
::tcltest::customMatch mine mine
::tcltest::test t1 {d} -body {puts $x} -match mine -result 1
