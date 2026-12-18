package require tcltest
namespace import ::tcltest::test
puts $x
test t1 {d} -body {}
set x 1
