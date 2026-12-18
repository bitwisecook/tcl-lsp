package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set x 1}
set opts [list -body {puts $x}]
test t2 {d} {*}$opts
