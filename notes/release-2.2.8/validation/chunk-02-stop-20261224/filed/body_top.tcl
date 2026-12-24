package require tcltest
tcltest::test a {} -body { set ::x 1 } -result 1
puts $x
