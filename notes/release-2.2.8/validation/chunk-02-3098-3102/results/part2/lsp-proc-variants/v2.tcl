package require tcltest
namespace import ::tcltest::*
proc run {} {
    test t1 {d} -body {set x 1}
    test t2 {d} -body {set y $x}
    test t3 {d} -body {puts $x$y}
}
run
