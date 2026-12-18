package require tcltest
namespace import ::tcltest::test
interp alias {} mytest {} test
mytest t1 {d} -body {set x 1}
mytest t2 {d} -body {puts $x}
