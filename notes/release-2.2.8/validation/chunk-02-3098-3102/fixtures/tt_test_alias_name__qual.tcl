package require tcltest
interp alias {} mytest {} ::tcltest::test
mytest t1 {d} -body {set x 1}
mytest t2 {d} -body {puts $x}
