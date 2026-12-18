package require tcltest
namespace import ::tcltest::*
proc run {} {
    foreach i {1 2} {
        foreach j {a b} {
            test t$i$j {d} -body {}
        }
    }
}
run
