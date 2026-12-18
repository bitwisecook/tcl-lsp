package require tcltest
namespace import ::tcltest::*
proc run {} {
    test t1 {d} -body {set x 1}
    puts hi
    test t2 {d} -body {puts $x}
}
run
