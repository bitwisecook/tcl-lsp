package require tcltest
namespace import ::tcltest::test
set n 1
test t1 {d} -body {}
test u1 {d} -body {} -cleanup {puts $n}
