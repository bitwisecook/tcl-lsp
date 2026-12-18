package require tcltest
proc run {} {
    foreach i {1 2} {
        foreach j {a b} {
            ::tcltest::test t$i$j {d} -body {}
        }
    }
}
run
