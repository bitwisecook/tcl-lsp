package require tcltest
namespace import ::tcltest::test
proc clobber {} {uplevel 1 {unset -nocomplain x}}
test t1 {d} -body {set x 1}
clobber
test t2 {d} -body {puts $x}
