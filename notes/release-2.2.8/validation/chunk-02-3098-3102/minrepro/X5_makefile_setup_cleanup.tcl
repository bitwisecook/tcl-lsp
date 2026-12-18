package require tcltest
namespace import ::tcltest::*
test t1 {d} -setup {set f [makeFile hello f.txt]} -body {} -cleanup {puts $f}
