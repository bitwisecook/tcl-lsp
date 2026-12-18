package require tcltest
namespace import ::tcltest::test
set cmd test
$cmd t1 {d} -body {set x 1}
$cmd t2 {d} -body {puts $x}
