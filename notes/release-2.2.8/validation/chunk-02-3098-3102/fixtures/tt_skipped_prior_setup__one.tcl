package require tcltest
namespace import ::tcltest::test
test t1 {d} -constraints nope -setup {set x 1} -body {}
test t2 {d} -body {puts $x}
