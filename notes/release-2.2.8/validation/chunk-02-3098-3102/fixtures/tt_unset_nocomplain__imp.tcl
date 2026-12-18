package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {unset -nocomplain x; puts $x}
