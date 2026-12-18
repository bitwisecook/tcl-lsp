package require tcltest
namespace import ::tcltest::*
proc mytest {args} {uplevel 1 [list test {*}$args]}
mytest t2 {d} -body {puts $x}
