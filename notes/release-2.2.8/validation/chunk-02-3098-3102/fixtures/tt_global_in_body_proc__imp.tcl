package require tcltest
namespace import ::tcltest::*
proc run {} {
    test t1 {d} -body {global gg; set gg 1}
    test t2 {d} -body {global gg; puts $gg}
}
run
