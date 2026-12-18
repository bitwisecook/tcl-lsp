package require tcltest
namespace import ::tcltest::*
proc run {} {
    set y 0
    test t1 {d} -body {set x 1}
    test t2 {d} -body {puts $x}
}
run
