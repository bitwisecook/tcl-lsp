package require tcltest
namespace import ::tcltest::*
set i 1
test t1 {d} -body {}
test u1 "d $i" -body {}
