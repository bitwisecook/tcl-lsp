package require tcltest
namespace eval ns {namespace import ::tcltest::*}
test t1 d -body {set x 1}
test t2 d -body {puts $x}
