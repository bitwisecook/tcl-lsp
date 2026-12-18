package require tcltest
proc mine {e a} {expr {$e eq $a}}
::tcltest::customMatch mine mine
::tcltest::test t1 {d} -body {set x 1} -match mine -result 1
::tcltest::test t2 {d} -body {puts $x}
