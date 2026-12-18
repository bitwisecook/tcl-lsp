package require tcltest
foreach {a b} {1 2 3 4} {
    ::tcltest::test t$a {d} -body {} -result $b
}
