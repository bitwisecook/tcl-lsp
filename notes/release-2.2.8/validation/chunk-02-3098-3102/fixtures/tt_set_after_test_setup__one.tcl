package require tcltest
namespace import ::tcltest::test
test t1 {d} -setup {puts $x} -body {}
set x 1
