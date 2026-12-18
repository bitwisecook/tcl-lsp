package require tcltest
for {set i 0} {$i < 2} {incr i} {
    ::tcltest::test t$i {d} -body {}
}
