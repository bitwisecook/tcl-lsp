package require tcltest
namespace import ::tcltest::*
foreach i {1} {
    test t1 {d} -body {set x 1}
    test t2 {d} -body {puts $x}
}
