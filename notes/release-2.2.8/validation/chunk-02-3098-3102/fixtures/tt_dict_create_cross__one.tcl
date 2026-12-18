package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set d [dict create a 1]}
test t2 {d} -body {dict for {k v} $d {puts $k}}
