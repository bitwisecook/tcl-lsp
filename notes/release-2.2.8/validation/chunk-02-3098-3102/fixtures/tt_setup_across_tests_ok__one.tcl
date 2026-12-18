package require tcltest
namespace import ::tcltest::test
test t1 {d} -setup {set data {}} -body {lappend data 1}
test t2 {d} -body {puts $data}
