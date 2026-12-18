package require tcltest
namespace import ::tcltest::*
proc run {} {
    test t1 {d} -body {puts $x}
    set x 1
}
run
