package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {unset -nocomplain x; puts $x}
