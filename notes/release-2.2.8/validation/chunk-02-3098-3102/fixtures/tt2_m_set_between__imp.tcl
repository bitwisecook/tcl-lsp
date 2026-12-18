package require tcltest
namespace import ::tcltest::*
set n 1
test t1 {d} -body {}
set n 2
test u$n {d} -body {}
