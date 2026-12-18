package require tcltest
namespace import ::tcltest::*
proc run {} {
    test t2 {d} -body {puts $x}
}
run
