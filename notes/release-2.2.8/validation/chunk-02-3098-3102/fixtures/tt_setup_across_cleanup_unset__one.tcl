package require tcltest
namespace import ::tcltest::test
test t1 {d} -setup {set data {}} -body {} -cleanup {unset data}
test t2 {d} -setup {lappend data 1} -body {puts $data}
