package require tcltest
puts $x
::tcltest::test t1 {d} -body {}
set x 1
