package require tcltest
namespace import ::tcltest::test
test t1 {d} -setup {if {[llength $::argv] > 5} {set x 1}} -body {puts $x}
