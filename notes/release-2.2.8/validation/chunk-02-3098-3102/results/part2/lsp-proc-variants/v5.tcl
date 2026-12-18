package require tcltest
namespace import ::tcltest::*
proc run {} {
    test t1 {d} -setup {set x 1} -body {puts $x}
}
run
