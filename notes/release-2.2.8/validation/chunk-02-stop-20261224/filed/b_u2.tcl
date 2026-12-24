package require tcltest
proc drop {} { unset -nocomplain ::x }
tcltest::test a {} -body { set x 1; drop; set x } -result 1
